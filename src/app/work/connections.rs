use super::{ConnectionCommand, ConnectionUpdate, Reporter};
use crate::connections::{Collector, Highlight, Publication, etw, pipe};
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

/// A map on the desktop shows this much time as one sample. Each update costs a
/// new map, and a background does not need one every two seconds. Samples take a
/// little over two seconds, so this joins three of them.
const BACKGROUND_SAMPLE: Duration = Duration::from_millis(5500);

type Latest = Arc<Mutex<Option<Result<ConnectionUpdate, String>>>>;

/// One worker chooses the available source. Both roles use the same Collector;
/// switching source retires old identities and never merges measurement clocks.
pub(super) fn run(
    mut highlight: Highlight,
    requests: mpsc::Receiver<ConnectionCommand>,
    consumers: mpsc::SyncSender<(u64, etw::Consumer)>,
    latest: Latest,
    reporter: Reporter,
    background: Arc<AtomicBool>,
    retired: Arc<AtomicBool>,
) {
    let mut collector: Option<Collector> = None;
    let mut client: Option<pipe::Client> = None;
    let mut generation = 0u64;
    let mut source = None;
    let mut last_broker = None;
    let mut next_probe = Instant::now();
    let mut next_sample = Instant::now();
    let mut next_accumulate = Instant::now();
    let mut pace = Pace::new(background);
    while !retired.load(Ordering::Acquire) {
        while let Ok(command) = requests.try_recv() {
            command.apply(&mut highlight, source, collector.as_mut());
        }
        if client.is_none() && Instant::now() >= next_probe {
            next_probe = Instant::now() + Duration::from_secs(5);
            if let Ok(connected) = pipe::Client::connect(&retired) {
                // Drop the owned local trace before subscribing to the shared
                // source. Its consumer can finish on its registered worker.
                collector.take();
                client = Some(connected);
            }
        }
        if let Some(connected) = client.as_mut() {
            match connected.read(&retired) {
                Ok(received) => {
                    #[cfg(test)]
                    crate::host::native_broker::received(received.epoch, received.sequence);
                    if last_broker.is_some_and(|(epoch, sequence)| {
                        epoch == received.epoch && sequence >= received.sequence
                    }) {
                        continue;
                    }
                    last_broker = Some((received.epoch, received.sequence));
                    let current = Source::Broker(received.epoch);
                    source = Some(current);
                    let Some(publication) = pace.accept(current, received.publication) else {
                        continue;
                    };
                    let update = ConnectionUpdate {
                        publication,
                        source: current,
                    };
                    publish(&latest, &reporter, Ok(update));
                }
                Err(error) => {
                    client.take();
                    publish(
                        &latest,
                        &reporter,
                        Err(format!("Shared collection disconnected: {error}")),
                    );
                    next_sample = Instant::now();
                }
            }
            continue;
        }
        if collector.is_none() {
            match Collector::new() {
                Ok((value, consumer)) => {
                    generation = generation.wrapping_add(1);
                    source = Some(Source::Local(generation));
                    collector = Some(value);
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
        if let Some(collector) = collector.as_mut() {
            collector.poll();
            if Instant::now() >= next_accumulate {
                if let Err(error) = collector.accumulate() {
                    publish(
                        &latest,
                        &reporter,
                        Err(format!("Traffic collection update failed: {error}")),
                    );
                }
                next_accumulate = Instant::now() + Collector::ACCUMULATE_INTERVAL;
            }
            if Instant::now() >= next_sample {
                let current = Source::Local(generation);
                let result = collector
                    .sample(highlight)
                    .map(|publication| pace.accept(current, publication))
                    .transpose();
                if let Some(result) = result {
                    let result = result
                        .map(|publication| ConnectionUpdate {
                            publication,
                            source: current,
                        })
                        .map_err(|error| error.to_string());
                    publish(&latest, &reporter, result);
                }
                next_sample = Instant::now() + Duration::from_secs(2);
            }
        }
        match requests.recv_timeout(Collector::POLL_INTERVAL) {
            Ok(command) => command.apply(&mut highlight, source, collector.as_mut()),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}

/// Joins samples for a map on the desktop.
struct Pace {
    background: Arc<AtomicBool>,
    /// The source whose first measured sample the map already has.
    started: Option<Source>,
    held: Option<(Source, Publication)>,
}

impl Pace {
    fn new(background: Arc<AtomicBool>) -> Self {
        Self {
            background,
            started: None,
            held: None,
        }
    }

    /// Returns the sample to show now, or keeps it for the next one.
    fn accept(&mut self, source: Source, mut publication: Publication) -> Option<Publication> {
        if let Some((_, earlier)) = self.held.take().filter(|(held, _)| *held == source) {
            Arc::make_mut(&mut publication.snapshot).extend_back(&earlier.snapshot);
            publication.limitation = publication.limitation.or(earlier.limitation);
        }
        let interval = publication.snapshot.interval;
        let measured = interval.end.saturating_sub(interval.begin);
        if self.started == Some(source)
            && self.background.load(Ordering::Acquire)
            && measured < BACKGROUND_SAMPLE
        {
            self.held = Some((source, publication));
            return None;
        }
        if !measured.is_zero() {
            self.started = Some(source);
        }
        Some(publication)
    }
}

impl ConnectionCommand {
    fn apply(
        self,
        highlight: &mut Highlight,
        source: Option<Source>,
        collector: Option<&mut Collector>,
    ) {
        match self {
            Self::Configure(value) => *highlight = value,
            Self::Failed(generation, error) if source == Some(Source::Local(generation)) => {
                if let Some(collector) = collector {
                    collector.source_failed(error);
                }
            }
            _ => {}
        }
    }
}

fn publish(latest: &Latest, reporter: &Reporter, result: Result<ConnectionUpdate, String>) {
    let old = latest.lock().ok().and_then(|mut slot| slot.replace(result));
    drop(old);
    reporter.wake();
}
