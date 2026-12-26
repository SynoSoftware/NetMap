use super::{ConnectionCommand, ConnectionUpdate, Reporter, usage::Meter};
use crate::connections::{Collector, Highlight, etw, pipe};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::core::GUID;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Local(u64),
    Broker(GUID),
}

/// The source that the worker reads now. Each one measures the processor use
/// from its own start.
enum Active {
    Local {
        generation: u64,
        collector: Box<Collector>,
        meter: Meter,
    },
    Broker {
        client: pipe::Client,
        meter: Meter,
    },
}

type Latest = Arc<Mutex<Option<Result<ConnectionUpdate, String>>>>;

/// One worker chooses the available source. Both roles use the same Collector;
/// switching source retires old identities and never merges measurement clocks.
pub(super) fn run(
    mut highlight: Highlight,
    requests: mpsc::Receiver<ConnectionCommand>,
    consumers: mpsc::SyncSender<(u64, etw::Consumer)>,
    latest: Latest,
    reporter: Reporter,
    retired: Arc<AtomicBool>,
) {
    let mut active: Option<Active> = None;
    // It only counts up, so a late failure of an earlier trace never matches
    // the collector in use.
    let mut generation = 0u64;
    let mut last_broker = None;
    let mut next_probe = Instant::now();
    while !retired.load(Ordering::Acquire) {
        while let Ok(command) = requests.try_recv() {
            command.apply(&mut highlight, active.as_mut());
        }
        if !matches!(active, Some(Active::Broker { .. })) && Instant::now() >= next_probe {
            next_probe = Instant::now() + Duration::from_secs(5);
            if let Ok(client) = pipe::Client::connect(&retired) {
                // This drops the owned local trace before the first read from
                // the shared source. Its consumer can finish on its registered
                // worker.
                active = Some(Active::Broker {
                    client,
                    meter: Meter::default(),
                });
            }
        }
        if let Some(Active::Broker { client, meter }) = &mut active {
            match client.read(&retired) {
                Ok(received) => {
                    #[cfg(test)]
                    crate::host::native_broker::received(received.epoch, received.sequence);
                    if last_broker.is_some_and(|(epoch, sequence)| {
                        epoch == received.epoch && sequence >= received.sequence
                    }) {
                        continue;
                    }
                    last_broker = Some((received.epoch, received.sequence));
                    let update = ConnectionUpdate {
                        publication: received.publication,
                        source: Source::Broker(received.epoch),
                        usage: meter.sample(Some(client.server())),
                    };
                    publish(&latest, &reporter, Ok(update));
                }
                Err(error) => {
                    active = None;
                    publish(
                        &latest,
                        &reporter,
                        Err(format!("Shared collection disconnected: {error}")),
                    );
                }
            }
            continue;
        }
        if active.is_none() {
            match Collector::new() {
                Ok((collector, consumer)) => {
                    generation = generation.wrapping_add(1);
                    active = Some(Active::Local {
                        generation,
                        collector: Box::new(collector),
                        meter: Meter::default(),
                    });
                    if let Some(consumer) = consumer
                        && consumers.send((generation, consumer)).is_err()
                    {
                        break;
                    }
                }
                Err(error) => {
                    publish(&latest, &reporter, Err(error.to_string()));
                    break;
                }
            }
        }
        if let Some(Active::Local {
            generation,
            collector,
            meter,
        }) = &mut active
        {
            let result = match collector.collect(|| highlight) {
                Ok(None) => None,
                Ok(Some(publication)) => Some(Ok(ConnectionUpdate {
                    publication,
                    source: Source::Local(*generation),
                    usage: meter.sample(None),
                })),
                Err(error) => Some(Err(error.to_string())),
            };
            if let Some(result) = result {
                publish(&latest, &reporter, result);
            }
        }
        match requests.recv_timeout(Collector::POLL_INTERVAL) {
            Ok(command) => command.apply(&mut highlight, active.as_mut()),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}

impl ConnectionCommand {
    fn apply(self, highlight: &mut Highlight, active: Option<&mut Active>) {
        match self {
            Self::Configure(value) => *highlight = value,
            Self::Failed(failed, error) => {
                if let Some(Active::Local {
                    generation,
                    collector,
                    ..
                }) = active
                    && *generation == failed
                {
                    collector.source_failed(error);
                }
            }
        }
    }
}

fn publish(latest: &Latest, reporter: &Reporter, result: Result<ConnectionUpdate, String>) {
    let old = latest.lock().ok().and_then(|mut slot| slot.replace(result));
    drop(old);
    reporter.wake();
}
