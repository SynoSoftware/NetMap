use std::{
    io,
    sync::Arc,
    time::{Duration, Instant},
};

use super::{
    Coverage, Highlight, Model, Snapshot,
    adapters::Adapters,
    clock::Clock,
    etw::{self, Fact, Kind},
    tables,
};

#[derive(Clone, Debug)]
pub(crate) struct Publication {
    pub snapshot: Arc<Snapshot>,
    pub sampled: Instant,
}

/// A trace session, with the events that its consumer delivers.
struct Trace {
    session: etw::Session,
    control: Arc<etw::Control>,
    started: Instant,
    /// What Windows and the consumer had lost at the last look.
    losses: u64,
}

impl Trace {
    /// Windows delivers events at least this often, so before this time an
    /// interval without events says nothing.
    const WARM_UP: Duration = Duration::from_secs(1);

    fn start(clock: Clock) -> io::Result<(Self, etw::Consumer)> {
        let session = etw::Session::start()?;
        let (consumer, control) = session.consumer(clock)?;
        Ok((Self::new(session, control), consumer))
    }

    fn new(session: etw::Session, control: Arc<etw::Control>) -> Self {
        Self {
            session,
            control,
            started: Instant::now(),
            losses: 0,
        }
    }

    /// Whether events were lost since the last call, or can have been.
    fn lost(&mut self) -> bool {
        let Ok(statistics) = self.session.statistics() else {
            return true;
        };
        let losses = self.control.lost()
            + u64::from(statistics.events_lost)
            + u64::from(statistics.buffers_lost);
        std::mem::replace(&mut self.losses, losses) != losses
    }
}

impl Drop for Trace {
    fn drop(&mut self) {
        // Consumption closes first, then the session stops as it drops. The
        // consumer retains its callback inputs until ProcessTrace has returned.
        let _ = self.control.close();
    }
}

/// One native source coordinator. Work launches its consumer separately; this
/// worker owns table reconciliation, identity evidence and measurement cadence.
pub(crate) struct Collector {
    /// None without tracing rights, and after the trace has failed. It is the
    /// first field, so at exit it closes before the facts are freed.
    trace: Option<Trace>,
    clock: Clock,
    model: Model,
    /// The worst coverage since the last publication.
    coverage: Coverage,
    /// Measures the total while there is no trace.
    adapters: Adapters,
    next_accumulate: Instant,
    next_sample: Instant,
}

impl Collector {
    const ACCUMULATE_INTERVAL: Duration = Duration::from_millis(250);
    const SAMPLE_INTERVAL: Duration = Duration::from_secs(2);
    #[cfg(test)]
    pub(crate) fn trace_name(&self) -> Option<String> {
        self.trace.as_ref().map(|trace| trace.session.trace_name())
    }
    #[cfg(test)]
    pub(crate) fn trace_statistics(&mut self) -> io::Result<etw::Statistics> {
        self.trace
            .as_mut()
            .ok_or_else(|| io::Error::other("Owned trace unavailable"))?
            .session
            .statistics()
    }
    pub fn new() -> (Self, Option<etw::Consumer>) {
        let clock = Clock::new();
        // Without tracing rights the tables still give the connections, and
        // the network adapters give the total.
        let (trace, consumer) = Trace::start(clock).ok().unzip();
        (Self::with(clock, trace), consumer)
    }

    fn with(clock: Clock, trace: Option<Trace>) -> Self {
        let now = Instant::now();
        Self {
            trace,
            clock,
            model: Model::new(clock.now()),
            coverage: Coverage::Complete,
            adapters: Adapters::default(),
            next_accumulate: now,
            next_sample: now,
        }
    }

    /// The consumer has ended, so the trace ends too. What it delivered and
    /// what it lost before that still count.
    pub fn source_failed(&mut self, error: String) {
        eprintln!("Traffic consumer stopped: {error}");
        self.accumulate();
        self.trace = None;
    }

    /// Does the work that is due; call it again after `wait`. It gives a
    /// publication when a sample is due, at once for a new collector, and asks
    /// for the highlight only then.
    pub fn collect(&mut self, highlight: impl FnOnce() -> Highlight) -> Option<Publication> {
        // Both intervals count from the end of the work.
        if Instant::now() >= self.next_sample {
            let publication = self.sample(highlight());
            let now = Instant::now();
            self.next_accumulate = now + Self::ACCUMULATE_INTERVAL;
            self.next_sample = now + Self::SAMPLE_INTERVAL;
            return Some(publication);
        }
        if Instant::now() >= self.next_accumulate {
            self.accumulate();
            self.next_accumulate = Instant::now() + Self::ACCUMULATE_INTERVAL;
        }
        None
    }

    /// How long until work is due.
    pub fn wait(&self) -> Duration {
        self.next_accumulate
            .min(self.next_sample)
            .saturating_duration_since(Instant::now())
    }

    fn accumulate(&mut self) {
        let table = tables::read(|| self.clock.now());
        let events = self
            .trace
            .as_ref()
            .map_or_else(Vec::new, |trace| trace.control.take());
        let lost = self.trace.as_mut().is_some_and(Trace::lost);
        if lost {
            // A loss has no time of its own, so it can be as late as now.
            self.model.gap(self.clock.now());
        }
        self.settle(events);
        self.model.reconcile(table);
        let coverage = match &self.trace {
            _ if lost => Coverage::Lost,
            None => Coverage::Restricted,
            Some(trace) if trace.started.elapsed() < Trace::WARM_UP => Coverage::WarmingUp,
            Some(_) => Coverage::Complete,
        };
        self.coverage = self.coverage.max(coverage);
    }

    /// Gives the model its events. Windows can deliver them late and out of
    /// order, and a batch can hold a whole TCP lifetime. Its opening and its
    /// close come first, because they decide which connection a transfer
    /// belongs to.
    fn settle(&mut self, mut events: Vec<Fact>) {
        events.sort_by_key(|fact| (matches!(fact.kind, Kind::Transfer(_)), fact.at));
        for fact in events {
            let tuple = fact.tuple;
            match fact.kind {
                Kind::Opened => self.model.open(tuple, fact.at),
                Kind::Closed => self.model.close(tuple, fact.at),
                Kind::Transfer(bytes) => self.model.transfer(tuple, fact.protocol, fact.at, bytes),
            }
        }
    }

    pub fn sample(&mut self, highlight: Highlight) -> Publication {
        self.accumulate();
        let now = self.clock.now();
        let sampled = Instant::now();
        let coverage = std::mem::replace(&mut self.coverage, Coverage::Complete);
        let mut snapshot = self.model.publish(now, highlight, coverage);
        if self.trace.is_none() {
            // The connections stay useful without the total.
            snapshot.rates = self.adapters.sample(now).unwrap_or_default();
        }
        Publication {
            snapshot: Arc::new(snapshot),
            sampled,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::{Bytes, Endpoint, Life, Protocol, Table, Tuple, Window};

    const HIGHLIGHT: Highlight = Highlight {
        bright: Duration::from_secs(10),
        fade: Duration::from_secs(20),
    };

    fn source() -> Collector {
        Collector::with(Clock::new(), None)
    }

    /// Its model starts at zero, so a check can choose the times of its events.
    fn settled(events: Vec<Fact>) -> Collector {
        let mut source = source();
        source.model = Model::new(Duration::ZERO);
        source.settle(events);
        source
    }

    /// A trace that needs no tracing rights. The check sends its events, and
    /// its session has no statistics.
    fn trace() -> Trace {
        let (session, control) = etw::Session::stopped();
        Trace::new(session, control)
    }

    fn fact(at: Duration, kind: Kind) -> Fact {
        Fact {
            at,
            protocol: Protocol::Tcp,
            tuple: Tuple {
                local: Endpoint::new("127.0.0.1:50000".parse().unwrap()),
                remote: Endpoint::new("127.0.0.1:50001".parse().unwrap()),
            },
            kind,
        }
    }

    fn transfer(received: u64, sent: u64) -> Kind {
        Kind::Transfer(Bytes { received, sent })
    }

    #[test]
    fn a_new_collector_samples_at_once_and_then_waits_for_the_next_interval() {
        let mut source = source();
        assert_eq!(source.wait(), Duration::ZERO);
        assert!(source.collect(|| HIGHLIGHT).is_some());
        // The sample did a pass, so the next one also waits for its interval.
        assert_eq!(
            source.next_sample - source.next_accumulate,
            Collector::SAMPLE_INTERVAL - Collector::ACCUMULATE_INTERVAL
        );
        assert!(source.wait() <= Collector::ACCUMULATE_INTERVAL);
        assert!(source.collect(|| panic!("No sample is due")).is_none());
    }

    #[test]
    fn a_failed_trace_restricts_coverage_and_keeps_its_last_events_and_losses() {
        let mut source = source();
        let trace = trace();
        // Later than the loss, which the failure finds.
        let at = source.clock.now() + Duration::from_secs(60);
        trace.control.push(fact(at, transfer(10, 20)));
        source.trace = Some(trace);
        source.source_failed("Trace consumption ended unexpectedly".into());
        assert!(source.trace.is_none());
        let last = source.sample(HIGHLIGHT).snapshot;
        assert_eq!(last.coverage, Coverage::Lost);
        assert_eq!((last.bytes.received, last.bytes.sent), (10, 20));
        assert_eq!(
            source.sample(HIGHLIGHT).snapshot.coverage,
            Coverage::Restricted
        );
    }

    #[test]
    fn a_trace_without_statistics_stays_in_place_and_can_have_lost_events() {
        let mut source = source();
        source.trace = Some(trace());
        source.accumulate();
        assert!(source.trace.is_some());
        assert_eq!(source.coverage, Coverage::Lost);
    }

    #[test]
    fn many_passes_keep_every_byte_and_the_two_second_interval() {
        let mut source = settled(vec![fact(Duration::from_millis(1), Kind::Opened)]);
        for pass in 0..8 {
            let at = Duration::from_millis(100 + pass * 200);
            source.settle(vec![fact(at, transfer(1, 2)); 8192]);
        }
        let publication =
            source
                .model
                .publish(Duration::from_secs(2), HIGHLIGHT, Coverage::Complete);
        assert_eq!(
            publication.bytes,
            Bytes {
                received: 65536,
                sent: 131072
            }
        );
        assert_eq!(publication.observations[0].bytes, publication.bytes);
        assert_eq!(
            publication.observations[0].rates,
            publication.bytes.rates(Duration::from_secs(2))
        );
    }

    #[test]
    fn delayed_completed_tcp_lifetimes_keep_their_bytes_after_a_later_empty_table() {
        let at = Duration::from_secs;
        let mut source = settled(Vec::new());
        source.model.reconcile(Table {
            capture: Window {
                begin: at(10),
                end: at(11),
            },
            complete: true,
            rows: vec![],
        });
        // In the order in which two processors can deliver them.
        source.settle(vec![
            fact(at(4), transfer(10, 20)),
            fact(at(7), transfer(30, 40)),
            fact(at(3), Kind::Opened),
            fact(at(5), Kind::Closed),
            fact(at(6), Kind::Opened),
            fact(at(8), Kind::Closed),
        ]);
        let snapshot = source.model.publish(at(22), HIGHLIGHT, Coverage::Complete);
        assert_eq!(
            snapshot.bytes,
            Bytes {
                received: 40,
                sent: 60
            }
        );
        let rows: Vec<_> = snapshot
            .observations
            .iter()
            .map(|row| (row.life, row.bytes.received))
            .collect();
        assert_eq!(rows, [(Life::EndedTcp, 10), (Life::EndedTcp, 30)]);
    }
}
