use std::{
    collections::VecDeque,
    io,
    net::IpAddr,
    sync::{Arc, mpsc::Receiver},
    time::{Duration, Instant},
};

use super::{
    Bytes, Coverage, Highlight, Model, Protocol, Snapshot, Table, TcpRow, Tuple,
    adapters::Adapters,
    clock::Clock,
    etw::{self, Kind},
    processes::{Census, Processes},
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
    events: Receiver<etw::Record>,
    control: Arc<etw::Control>,
}

impl Trace {
    fn start(clock: Clock) -> io::Result<(Self, etw::Consumer)> {
        let session = etw::Session::start()?;
        let (consumer, events, control) = session.consumer(clock)?;
        let trace = Self {
            session,
            events,
            control,
        };
        Ok((trace, consumer))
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
    processes: Processes,
    pending: VecDeque<etw::Record>,
    last_losses: u64,
    discarded: u64,
    loss_boundary: Duration,
    /// The worst coverage since the last publication.
    coverage: Coverage,
    /// Events and buffers that Windows lost, from the last statistics.
    native_losses: u64,
    /// Events that the trace consumer dropped or could not read.
    consumer_losses: u64,
    /// Measures the total while there is no trace.
    adapters: Adapters,
    next_accumulate: Instant,
    next_sample: Instant,
}

impl Collector {
    const ACCUMULATE_INTERVAL: Duration = Duration::from_millis(250);
    const SAMPLE_INTERVAL: Duration = Duration::from_secs(2);
    pub const POLL_INTERVAL: Duration = Duration::from_millis(10);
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
    pub fn new() -> io::Result<(Self, Option<etw::Consumer>)> {
        let clock = Clock::new()?;
        let model = Model::new(clock.now()?);
        // Without tracing rights the tables still give the connections, and
        // the network adapters give the total.
        let (trace, consumer) = Trace::start(clock).ok().unzip();
        let now = Instant::now();
        let collector = Self {
            clock,
            model,
            processes: Processes::default(),
            pending: VecDeque::new(),
            trace,
            last_losses: 0,
            discarded: 0,
            loss_boundary: Duration::ZERO,
            coverage: Coverage::Complete,
            native_losses: 0,
            consumer_losses: 0,
            adapters: Adapters::default(),
            next_accumulate: now,
            next_sample: now,
        };
        Ok((collector, consumer))
    }

    /// The consumer has ended, so the trace ends too. What it delivered and
    /// what it lost before that still count.
    pub fn source_failed(&mut self, error: String) {
        eprintln!("Traffic consumer stopped: {error}");
        self.poll();
        self.read_consumer_losses();
        // Windows' own count is read a last time, so a loss since the last
        // pass still marks the events that wait. A failed read keeps the
        // earlier count.
        let _ = self.read_statistics();
        self.trace = None;
    }

    /// Does the work that is due; call it every `POLL_INTERVAL`. It gives a
    /// publication when a sample is due, at once for a new collector, and asks
    /// for the highlight only then.
    pub fn collect(
        &mut self,
        highlight: impl FnOnce() -> Highlight,
    ) -> io::Result<Option<Publication>> {
        self.poll();
        // Both intervals count from the end of the work, also when it failed.
        if Instant::now() >= self.next_sample {
            let publication = self.sample(highlight());
            let now = Instant::now();
            self.next_accumulate = now + Self::ACCUMULATE_INTERVAL;
            self.next_sample = now + Self::SAMPLE_INTERVAL;
            return publication.map(Some);
        }
        if Instant::now() >= self.next_accumulate {
            let accumulated = self.accumulate();
            self.next_accumulate = Instant::now() + Self::ACCUMULATE_INTERVAL;
            accumulated.map_err(|error| {
                io::Error::other(format!("Traffic collection update failed: {error}"))
            })?;
        }
        Ok(None)
    }

    pub fn poll(&mut self) {
        for _ in 0..4096 {
            let Some(event) = self
                .trace
                .as_ref()
                .and_then(|trace| trace.events.try_recv().ok())
            else {
                break;
            };
            if self.pending.len() == 32768
                && let Some(discarded) = self.pending.pop_front()
            {
                self.discarded += 1;
                if let etw::Record::Network(fact) = discarded
                    && let Kind::Transfer(bytes) = fact.kind
                {
                    self.unattributed(fact, bytes);
                }
            }
            self.pending.push_back(event);
        }
    }

    fn accumulate(&mut self) -> io::Result<()> {
        let before = Census::read(self.clock);
        if let Ok(census) = &before {
            self.processes.observe(census);
        }
        let capture = tables::read(|| self.clock.now().unwrap_or_default());
        let after = Census::read(self.clock);
        if let Ok(census) = &after {
            self.processes.observe(census);
        }
        self.poll();
        let now = self.clock.now()?;
        let statistics_failed = self.read_statistics().is_err();
        self.read_consumer_losses();
        let losses = self.discarded + self.consumer_losses + self.native_losses;
        let lost = losses != self.last_losses;
        self.last_losses = losses;
        let continuity_uncertain = lost || statistics_failed;
        if continuity_uncertain {
            self.loss_boundary = now;
            self.processes.invalidate_trace(now);
            self.model.gap(self.loss_boundary);
        }
        // Lifecycle facts and census evidence settle identity before any row or
        // network event escapes into a snapshot. Timestamp ties stay ambiguous.
        let mut pending: Vec<_> = self.pending.drain(..).collect();
        pending.sort_by_key(|record| record.at());
        for record in &pending {
            if let etw::Record::Process(fact) = record {
                self.processes.event(*fact);
            }
        }
        self.processes.link(now);
        let (rows, identities_complete) =
            self.table_rows(&capture.rows, before.as_ref().ok(), after.as_ref().ok());
        // A census closes a conservative continuity interval. Events newer than
        // it wait for the next census; old ambiguous events stay in byte totals
        // without being attached to an arbitrary current PID owner.
        let cutoff = before.as_ref().map_or(now, |census| census.window.begin);
        self.accept_network(pending, cutoff);
        let complete_table = capture.failures.is_empty() && identities_complete;
        self.model.reconcile(Table {
            capture: capture.window,
            complete: complete_table,
            rows,
        });
        if continuity_uncertain {
            // Include openings and table rows first seen in this lost batch.
            self.model.gap(self.loss_boundary);
        }
        let coverage = if lost {
            Coverage::Lost
        } else if self.trace.is_none() || !complete_table || statistics_failed {
            Coverage::Restricted
        } else if self.processes.has_rundown() {
            Coverage::Complete
        } else {
            Coverage::WarmingUp
        };
        self.coverage = self.coverage.max(coverage);
        Ok(())
    }

    fn table_rows(
        &mut self,
        captured: &[tables::Row],
        before: Option<&Census>,
        after: Option<&Census>,
    ) -> (Vec<TcpRow>, bool) {
        let mut rows = Vec::with_capacity(captured.len());
        let mut complete = before.is_some() && after.is_some();
        for row in captured {
            // Windows keeps a connection for minutes after its program closed
            // it, and then names no owner. The connection itself has ended.
            if row.pid == 0 {
                continue;
            }
            let Some(process) = before
                .zip(after)
                .and_then(|(first, second)| first.stable(second, row.pid))
                .and_then(|sequence| self.processes.sequence(row.pid, sequence))
            else {
                complete = false;
                continue;
            };
            rows.push(TcpRow {
                tuple: Tuple {
                    process: Some(process),
                    local: row.local,
                    remote: row.remote,
                },
                state: row.state,
            });
        }
        (rows, complete)
    }

    pub fn sample(&mut self, highlight: Highlight) -> io::Result<Publication> {
        self.accumulate()?;
        let now = self.clock.now()?;
        let sampled = Instant::now();
        let coverage = std::mem::replace(&mut self.coverage, Coverage::Complete);
        let mut snapshot = self.model.publish(now, highlight, coverage);
        if self.trace.is_none() {
            // The connections stay useful without the total.
            snapshot.rates = self.adapters.sample(now).unwrap_or_default();
        }
        Ok(Publication {
            snapshot: Arc::new(snapshot),
            sampled,
        })
    }

    fn accept_network(&mut self, pending: Vec<etw::Record>, cutoff: Duration) {
        // A late batch can describe a complete TCP lifetime before the latest
        // empty table capture. Settle its exact lifecycle bounds before bytes:
        // an inferred close interval alone cannot safely assign those transfers.
        for record in &pending {
            if let etw::Record::Network(fact) = record
                && fact.at < cutoff
                && !matches!(fact.kind, Kind::Transfer(_))
            {
                self.accept(*fact);
            }
        }
        for record in pending {
            let etw::Record::Network(fact) = record else {
                continue;
            };
            if fact.at >= cutoff {
                self.pending.push_back(record);
            } else if matches!(fact.kind, Kind::Transfer(_)) {
                self.accept(fact);
            }
        }
    }

    fn read_statistics(&mut self) -> io::Result<()> {
        if let Some(trace) = &mut self.trace {
            let statistics = trace.session.statistics()?;
            self.native_losses =
                u64::from(statistics.events_lost) + u64::from(statistics.buffers_lost);
        }
        Ok(())
    }

    fn read_consumer_losses(&mut self) {
        if let Some(trace) = &self.trace {
            let (dropped, invalid) = trace.control.losses();
            self.consumer_losses = dropped + invalid;
        }
    }

    fn accept(&mut self, fact: etw::Fact) {
        // Loss has no event timestamp. Keep the boundary across publications:
        // some queued facts wait for a later census before reaching this path.
        let uncertain = fact.protocol == Protocol::Tcp && fact.at <= self.loss_boundary;
        if uncertain && let Kind::Transfer(bytes) = fact.kind {
            self.unattributed(fact, bytes);
            return;
        }
        // PID 4 does not prove another application's socket ownership. Accept
        // correlation only inside one independently observed TCP lifetime and
        // that same process episode. Unmatched native tuples stay unattributed;
        // neither traffic volume nor a UDP flow establishes TCP ownership.
        let process =
            if fact.protocol == Protocol::Tcp && fact.pid == 4 && fact.kind != Kind::Opened {
                self.model
                    .tcp_owner(fact.local, fact.remote, fact.at)
                    .filter(|owner| self.processes.resolve(owner.pid, fact.at) == Some(*owner))
            } else {
                self.processes.resolve(fact.pid, fact.at)
            };
        // The trace gives no IPv6 scope, so an address that needs one does not
        // identify its endpoint.
        let needs_scope = [fact.local.address(), fact.remote.address()]
            .iter()
            .any(|address| match address {
                IpAddr::V4(_) => false,
                IpAddr::V6(ip) => ip.is_unicast_link_local() || ip.is_multicast(),
            });
        let Some(process) = process.filter(|_| !needs_scope) else {
            if let Kind::Transfer(bytes) = fact.kind {
                self.unattributed(fact, bytes);
            }
            return;
        };
        let tuple = Tuple {
            process: Some(process),
            local: fact.local,
            remote: fact.remote,
        };
        match fact.kind {
            Kind::Opened => self.model.open(tuple, fact.at),
            Kind::Closed => self.model.close(tuple, fact.at),
            Kind::Transfer(bytes) => self.model.transfer(tuple, fact.protocol, fact.at, bytes),
        }
        if uncertain && fact.kind == Kind::Opened {
            self.model.gap(self.loss_boundary);
        }
    }

    fn unattributed(&mut self, fact: etw::Fact, bytes: Bytes) {
        self.model
            .unattributed(fact.protocol, fact.local, fact.remote, fact.at, bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::{Bytes, Endpoint, Window};
    use std::collections::HashMap;

    fn source() -> Collector {
        Collector {
            clock: Clock::new().unwrap(),
            model: Model::new(Duration::ZERO),
            processes: Processes::default(),
            pending: VecDeque::new(),
            trace: None,
            last_losses: 0,
            discarded: 0,
            loss_boundary: Duration::ZERO,
            coverage: Coverage::Complete,
            native_losses: 0,
            consumer_losses: 0,
            adapters: Adapters::default(),
            next_accumulate: Instant::now(),
            next_sample: Instant::now(),
        }
    }

    /// A trace that needs no tracing rights. The check sends its events, and
    /// its session has no statistics.
    fn trace(events: Receiver<etw::Record>, dropped: u64) -> Trace {
        let (session, control) = etw::Session::stopped(dropped);
        Trace {
            session,
            events,
            control,
        }
    }

    #[test]
    fn a_new_collector_samples_at_once_and_then_waits_for_the_next_interval() {
        let highlight = Highlight {
            bright: Duration::from_secs(10),
            fade: Duration::from_secs(20),
        };
        let mut source = source();
        assert!(source.collect(|| highlight).unwrap().is_some());
        // The sample did a pass, so the next one also waits for its interval.
        assert_eq!(
            source.next_sample - source.next_accumulate,
            Collector::SAMPLE_INTERVAL - Collector::ACCUMULATE_INTERVAL
        );
        let early = source.collect(|| panic!("No sample is due"));
        assert!(early.unwrap().is_none());
    }

    #[test]
    fn a_failed_trace_restricts_coverage_and_keeps_its_last_events_and_losses() {
        let mut source = source();
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        source.trace = Some(trace(receiver, 3));
        let at = source.clock.now().unwrap() + Duration::from_secs(60);
        sender
            .try_send(etw::Record::Process(etw::ProcessFact {
                at,
                pid: 42,
                key: Some(900),
                kind: etw::ProcessKind::Existing,
            }))
            .unwrap();
        source.source_failed("Trace consumption ended unexpectedly".into());
        assert!(source.trace.is_none());
        assert_eq!(source.pending.len(), 1);
        // Only the failure read the three events that the consumer dropped.
        source.accumulate().unwrap();
        assert!(source.processes.has_rundown());
        assert_eq!(source.coverage, Coverage::Lost);
        source.coverage = Coverage::Complete;
        source.accumulate().unwrap();
        assert_eq!(source.coverage, Coverage::Restricted);
    }

    #[test]
    fn a_trace_without_statistics_stays_in_place() {
        let mut source = source();
        let (_sender, receiver) = std::sync::mpsc::sync_channel(1);
        source.trace = Some(trace(receiver, 0));
        source.accumulate().unwrap();
        assert!(source.trace.is_some());
    }

    #[test]
    fn closed_connections_without_an_owner_are_left_out_of_a_complete_capture() {
        let mut source = source();
        let census = Census {
            window: Window {
                begin: Duration::from_secs(1),
                end: Duration::from_secs(2),
            },
            sequences: HashMap::from([(42, 100)]),
        };
        source.processes.observe(&census);
        let row = |pid| tables::Row {
            pid,
            local: Endpoint::new("127.0.0.1:40000".parse().unwrap()),
            remote: Endpoint::new("127.0.0.1:443".parse().unwrap()),
            state: super::super::TcpState::TimeWait,
        };
        let (rows, complete) = source.table_rows(&[row(0), row(42)], Some(&census), Some(&census));
        assert!(complete);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].tuple.process.unwrap().pid, 42);
        let (rows, complete) = source.table_rows(&[row(0), row(99)], Some(&census), Some(&census));
        assert!(!complete);
        assert!(rows.is_empty());
        assert!(!source.table_rows(&[row(0)], None, Some(&census)).1);
    }

    #[test]
    fn subpasses_settle_more_than_the_raw_buffer_limit_without_resetting_the_two_second_byte_interval()
     {
        let mut source = source();
        for moment in [Duration::ZERO, Duration::from_secs(3)] {
            source.processes.observe(&Census {
                window: Window {
                    begin: moment,
                    end: moment,
                },
                sequences: HashMap::from([(42, 100)]),
            });
        }
        let fact = |at, kind| etw::Fact {
            at,
            pid: 42,
            protocol: Protocol::Tcp,
            local: Endpoint::new("127.0.0.1:40000".parse().unwrap()),
            remote: Endpoint::new("127.0.0.1:443".parse().unwrap()),
            kind,
        };
        source.accept(fact(Duration::from_millis(1), Kind::Opened));
        let (sender, receiver) = std::sync::mpsc::sync_channel(4096);
        source.trace = Some(trace(receiver, 0));
        for pass in 0..8 {
            for _ in 0..2 {
                for _ in 0..4096 {
                    sender
                        .try_send(etw::Record::Network(fact(
                            Duration::from_millis(100 + pass * 200),
                            Kind::Transfer(Bytes {
                                received: 1,
                                sent: 2,
                            }),
                        )))
                        .unwrap();
                }
                source.poll();
            }
            let pending = source.pending.drain(..).collect();
            source.accept_network(pending, Duration::from_secs(3));
            source.coverage = source.coverage.max(if pass == 2 {
                Coverage::Lost
            } else {
                Coverage::Complete
            });
        }
        assert_eq!(source.discarded, 0);
        assert!(source.pending.is_empty());
        let publication = source.model.publish(
            Duration::from_secs(2),
            Highlight {
                bright: Duration::from_secs(10),
                fade: Duration::from_secs(20),
            },
            source.coverage,
        );
        assert_eq!(publication.coverage, Coverage::Lost);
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
        let mut source = source();
        for (begin, end) in [(1, 2), (20, 21)] {
            source.processes.observe(&Census {
                window: Window {
                    begin: at(begin),
                    end: at(end),
                },
                sequences: HashMap::from([(42, 100)]),
            });
        }
        source.model.reconcile(Table {
            capture: Window {
                begin: at(10),
                end: at(11),
            },
            complete: true,
            rows: vec![],
        });
        let fact = |time, kind| {
            etw::Record::Network(etw::Fact {
                at: at(time),
                pid: 42,
                protocol: Protocol::Tcp,
                local: Endpoint::new("127.0.0.1:50000".parse().unwrap()),
                remote: Endpoint::new("127.0.0.1:50001".parse().unwrap()),
                kind,
            })
        };
        source.accept_network(
            vec![
                fact(3, Kind::Opened),
                fact(
                    4,
                    Kind::Transfer(Bytes {
                        received: 10,
                        sent: 20,
                    }),
                ),
                fact(5, Kind::Closed),
                fact(6, Kind::Opened),
                fact(
                    7,
                    Kind::Transfer(Bytes {
                        received: 30,
                        sent: 40,
                    }),
                ),
                fact(8, Kind::Closed),
            ],
            at(20),
        );
        let snapshot = source.model.publish(
            at(22),
            Highlight {
                bright: at(10),
                fade: at(20),
            },
            Coverage::Complete,
        );
        assert_eq!(
            snapshot.bytes,
            Bytes {
                received: 40,
                sent: 60
            }
        );
        assert_eq!(snapshot.unattributed(), Bytes::default());
        let mut assigned: Vec<_> = snapshot
            .observations
            .iter()
            .map(|row| {
                assert_eq!(row.life, super::super::Life::EndedTcp);
                row.bytes.received
            })
            .collect();
        assigned.sort_unstable();
        assert_eq!(assigned, [10, 30]);
        assert_ne!(snapshot.observations[0].id, snapshot.observations[1].id);
    }

    #[test]
    fn system_context_traffic_uses_socket_lifetimes_without_inheriting_reused_or_lost_ownership() {
        let at = Duration::from_secs;
        let mut source = source();
        for (begin, end) in [(1, 2), (20, 21)] {
            source.processes.observe(&Census {
                window: Window {
                    begin: at(begin),
                    end: at(end),
                },
                sequences: HashMap::from([(4, 1), (42, 100), (43, 101)]),
            });
        }
        let fact = |pid, time, kind| etw::Fact {
            at: at(time),
            pid,
            protocol: Protocol::Tcp,
            local: Endpoint::new("192.168.1.2:50000".parse().unwrap()),
            remote: Endpoint::new("8.8.8.8:443".parse().unwrap()),
            kind,
        };
        let received = |bytes| {
            Kind::Transfer(Bytes {
                received: bytes,
                sent: 0,
            })
        };
        source.accept(fact(4, 3, received(7))); // No ownership evidence.
        source.accept(fact(42, 4, Kind::Opened));
        source.accept(fact(4, 5, received(100)));
        source.accept(fact(4, 6, Kind::Closed));
        source.accept(fact(43, 8, Kind::Opened));
        source.accept(fact(4, 5, received(50))); // Late delivery belongs to 42.
        source.accept(fact(4, 9, received(200)));
        source.accept(fact(4, 8, received(30))); // Opening boundary is ambiguous.
        source.model.gap(at(10));
        source.accept(fact(4, 11, received(40)));
        source.accept(fact(43, 12, Kind::Opened));
        source.accept(fact(4, 13, received(300)));
        source.accept(fact(43, 14, Kind::Closed));
        source.accept(fact(4, 16, Kind::Opened)); // A genuinely System-owned socket.
        source.accept(fact(4, 17, received(20)));
        let snapshot = source.model.publish(
            at(19),
            Highlight {
                bright: at(10),
                fade: at(20),
            },
            Coverage::Complete,
        );
        assert_eq!(snapshot.bytes.received, 747);
        assert_eq!(snapshot.unattributed().received, 77);
        let mut assigned: Vec<_> = snapshot
            .observations
            .iter()
            .filter_map(|row| {
                row.tuple
                    .process
                    .map(|process| (process.pid, row.bytes.received))
            })
            .collect();
        assigned.sort_unstable();
        assert_eq!(assigned, [(4, 20), (42, 150), (43, 200), (43, 300)]);
        assert_eq!(
            snapshot.bytes.received,
            snapshot.unattributed().received + assigned.iter().map(|(_, bytes)| bytes).sum::<u64>()
        );
    }

    #[test]
    fn an_address_that_needs_a_scope_gets_a_row_without_a_process() {
        let mut source = source();
        for moment in [1, 3] {
            source.processes.observe(&Census {
                window: Window {
                    begin: Duration::from_secs(moment),
                    end: Duration::from_secs(moment),
                },
                sequences: HashMap::from([(42, 100)]),
            });
        }
        let bytes = Bytes {
            received: 10,
            sent: 20,
        };
        let cases = [
            (Endpoint::new("[fe80::2]:443".parse().unwrap()), None),
            (
                Endpoint::new("[2001:db8::2]:443".parse().unwrap()),
                Some(42),
            ),
        ];
        for (remote, _) in cases {
            source.accept(etw::Fact {
                at: Duration::from_secs(2),
                pid: 42,
                protocol: Protocol::Tcp,
                local: Endpoint::new("[2001:db8::1]:50000".parse().unwrap()),
                remote,
                kind: Kind::Transfer(bytes),
            });
        }
        let snapshot = source.model.publish(
            Duration::from_secs(4),
            Highlight {
                bright: Duration::from_secs(10),
                fade: Duration::from_secs(20),
            },
            Coverage::Complete,
        );
        assert_eq!(snapshot.observations.len(), 2);
        for (remote, pid) in cases {
            let row = snapshot
                .observations
                .iter()
                .find(|row| row.tuple.remote == remote)
                .unwrap();
            assert_eq!(row.tuple.process.map(|process| process.pid), pid);
            assert_eq!(row.bytes, bytes);
        }
    }

    #[test]
    fn queued_openings_cannot_escape_a_loss_boundary_in_a_later_publication() {
        let at = Duration::from_secs;
        let mut source = source();
        source.loss_boundary = at(5);
        for (begin, end) in [(1, 2), (12, 13)] {
            source.processes.observe(&Census {
                window: Window {
                    begin: at(begin),
                    end: at(end),
                },
                sequences: HashMap::from([(42, 100)]),
            });
        }
        let fact = |time, kind| etw::Fact {
            at: at(time),
            pid: 42,
            protocol: Protocol::Tcp,
            local: Endpoint::new("192.168.1.2:50000".parse().unwrap()),
            remote: Endpoint::new("8.8.8.8:443".parse().unwrap()),
            kind,
        };
        source.accept(fact(3, Kind::Opened));
        source.accept(fact(
            4,
            Kind::Transfer(Bytes {
                received: 90,
                sent: 10,
            }),
        ));
        // The missed successor opening happened inside the gap. Its later
        // traffic must not attach to the queued old opening either.
        source.accept(fact(
            6,
            Kind::Transfer(Bytes {
                received: 40,
                sent: 20,
            }),
        ));
        let highlight = Highlight {
            bright: at(10),
            fade: at(20),
        };
        let missing = source.model.publish(at(7), highlight, Coverage::Complete);
        assert_eq!(
            missing.unattributed(),
            Bytes {
                received: 130,
                sent: 30
            }
        );
        assert!(
            missing
                .observations
                .iter()
                .filter(|row| row.tuple.process.is_some())
                .all(|row| !row.bytes.active() && row.rates.is_none())
        );
        source.accept(fact(7, Kind::Opened));
        // A later delivery of an old opening must not taint the independently
        // established successor that is already present after the boundary.
        source.accept(fact(4, Kind::Opened));
        source.accept(fact(
            8,
            Kind::Transfer(Bytes {
                received: 500,
                sent: 100,
            }),
        ));
        let next = source.model.publish(at(10), highlight, Coverage::Complete);
        assert_eq!(
            next.bytes,
            Bytes {
                received: 500,
                sent: 100
            }
        );
        assert!(next.observations.iter().any(|row| row.bytes
            == Bytes {
                received: 500,
                sent: 100
            }
            && row.rates.is_some()));
    }
}
