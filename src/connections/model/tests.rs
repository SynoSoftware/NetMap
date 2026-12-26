use super::*;

const HIGHLIGHT: Highlight = Highlight {
    bright: Duration::from_secs(10),
    fade: Duration::from_secs(20),
};

fn time(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn tuple() -> Tuple {
    Tuple {
        local: Endpoint::new("192.168.1.2:50000".parse().unwrap()),
        remote: Endpoint::new("8.8.8.8:443".parse().unwrap()),
    }
}

fn open(model: &mut Model, at: u64) {
    model.open(tuple(), time(at));
}

fn close(model: &mut Model, at: u64) {
    model.close(tuple(), time(at));
}

fn transfer(model: &mut Model, protocol: Protocol, at: u64, received: u64, sent: u64) {
    model.transfer(tuple(), protocol, time(at), Bytes { received, sent });
}

fn publish(model: &mut Model, at: u64) -> Snapshot {
    model.publish(time(at), HIGHLIGHT, Coverage::Complete)
}

fn scan(begin: u64, end: u64, present: bool, complete: bool) -> Table {
    Table {
        capture: Window {
            begin: time(begin),
            end: time(end),
        },
        complete,
        rows: if present {
            vec![TcpRow {
                tuple: tuple(),
                phase: Phase::Open,
            }]
        } else {
            vec![]
        },
    }
}

/// The bytes that belong to no certain connection, and the snapshot, in which
/// they show at their endpoints.
fn publish_with_unassigned(model: &mut Model, at: u64) -> (Bytes, Snapshot) {
    let unassigned = model.unassigned();
    (unassigned, publish(model, at))
}

/// Endpoints that the trace gives without the scope that they need.
fn scopeless() -> Tuple {
    Tuple {
        local: Endpoint::new("[fe80::1]:50000".parse().unwrap()),
        remote: Endpoint::new("[fe80::2]:443".parse().unwrap()),
    }
}

#[test]
fn traffic_without_a_connection_keeps_its_endpoints_bytes_and_partial_rate() {
    let mut model = Model::new(time(0));
    let tuple = scopeless();
    let bytes = Bytes {
        received: 13 * 1024 * 1024,
        sent: 40,
    };
    // Without the scope, neither event names a connection.
    model.open(tuple, time(1));
    model.close(tuple, time(1));
    model.transfer(tuple, Protocol::Tcp, time(1), bytes);
    let first = model.publish(time(2), HIGHLIGHT, Coverage::Restricted);
    assert_eq!(first.observations.len(), 1);
    assert_eq!(first.bytes, bytes);
    let row = &first.observations[0];
    assert_eq!(row.tuple, tuple);
    assert_eq!(
        row.life,
        Life::ObservedTraffic {
            protocol: Protocol::Tcp,
            last_seen: time(1)
        }
    );
    assert_eq!(row.bytes, bytes);
    assert_eq!(row.rates, bytes.rates(time(2)));
    model.gap(time(2));
    let idle = model.publish(time(4), HIGHLIGHT, Coverage::Restricted);
    assert_eq!(idle.observations[0].id, row.id);
    assert_eq!(idle.observations[0].bytes, Bytes::default());
    assert!(idle.observations[0].rates.is_none());
    assert!(
        model
            .publish(time(34), HIGHLIGHT, Coverage::Complete)
            .observations
            .is_empty()
    );
    // With its scope, the same address does name a connection.
    let scoped = Tuple {
        local: Endpoint::new("[fe80::1%3]:50000".parse().unwrap()),
        remote: Endpoint::new("[fe80::2%3]:443".parse().unwrap()),
    };
    model.open(scoped, time(35));
    assert_eq!(publish(&mut model, 36).observations[0].life, Life::Tcp);
}

#[test]
fn transferring_counts_positive_measured_observations_once_including_unplottable_endpoints() {
    let mut model = Model::new(time(0));
    let mut flows = Vec::new();
    for (index, (protocol, received, sent)) in [
        (Protocol::Tcp, 0, 0),
        (Protocol::Tcp, 0, 12),
        (Protocol::Udp, 13, 0),
        (Protocol::Tcp, 14, 15),
        (Protocol::Tcp, 16, 0),
    ]
    .into_iter()
    .enumerate()
    {
        let flow = Tuple {
            local: Endpoint::new("127.0.0.1:50000".parse().unwrap()),
            remote: Endpoint::new(std::net::SocketAddr::from((
                [127, 0, 0, 1],
                9000 + index as u16,
            ))),
        };
        if protocol == Protocol::Tcp {
            model.open(flow, time(1));
        }
        model.transfer(flow, protocol, time(2), Bytes { received, sent });
        flows.push(flow);
    }
    model.close(flows[3], time(3));
    // Its opening has the same time, so these bytes are not certainly its own.
    let uncertain = flows[4];
    let extra = Bytes {
        received: 1,
        sent: 0,
    };
    model.transfer(uncertain, Protocol::Tcp, time(1), extra);
    let active = publish(&mut model, 4);
    assert_eq!(active.observations.len(), 5);
    assert_eq!(active.transferring, 4);
    let uncertain = active
        .observations
        .iter()
        .find(|observation| observation.tuple == uncertain)
        .unwrap();
    assert_eq!(uncertain.bytes.received, 17);
    assert_eq!(uncertain.rates, uncertain.bytes.rates(time(4)));
    assert_eq!(publish(&mut model, 5).transferring, 0);
    model.transfer(
        flows[1],
        Protocol::Tcp,
        time(6),
        Bytes {
            received: 10,
            sent: 0,
        },
    );
    let restricted = model.publish(time(7), HIGHLIGHT, Coverage::Restricted);
    assert!(restricted.bytes.active());
    assert_eq!(restricted.transferring, 1);
    assert!(
        restricted
            .observations
            .iter()
            .filter(|row| !row.bytes.active())
            .all(|row| row.rates.is_none())
    );
}

#[test]
fn a_trace_gap_never_assigns_unseen_tcp_replacements_to_the_previous_incarnation() {
    let mut model = Model::new(time(0));
    open(&mut model, 1);
    let before = publish(&mut model, 2);
    let previous = &before.observations[0];
    model.gap(time(2));
    transfer(&mut model, Protocol::Tcp, 3, 90, 10);
    let (unassigned, missing) = publish_with_unassigned(&mut model, 4);
    let measured = Bytes {
        received: 90,
        sent: 10,
    };
    assert_eq!(unassigned, measured);
    // The place still shows one connection, with its age and what it carried.
    assert_eq!(missing.observations.len(), 1);
    assert_eq!(missing.observations[0].id, previous.id);
    assert_eq!(missing.observations[0].introduced, previous.introduced);
    assert_eq!(missing.observations[0].bytes, measured);
    assert_eq!(missing.observations[0].rates, measured.rates(time(2)));
    assert_eq!(missing.transferring, 1);
    // It can't claim that it carried nothing.
    assert!(publish(&mut model, 5).observations[0].rates.is_none());
    open(&mut model, 6);
    transfer(&mut model, Protocol::Tcp, 7, 500, 100);
    // Late evidence inside the old gap must not mask or change the successor.
    transfer(&mut model, Protocol::Tcp, 2, 70, 30);
    let (unassigned, next) = publish_with_unassigned(&mut model, 8);
    assert_eq!(unassigned.received, 70);
    assert_eq!(next.observations.len(), 2);
    assert_eq!(next.observations[0].id, previous.id);
    assert_eq!(next.observations[0].life, Life::EndedTcp);
    assert_eq!(next.observations[1].life, Life::Tcp);
    assert_eq!(
        next.bytes,
        Bytes {
            received: 570,
            sent: 130
        }
    );
    assert_eq!(next.observations[1].bytes, next.bytes);
}

#[test]
fn a_connection_that_a_later_capture_lists_gets_its_traffic_again_after_a_gap() {
    let mut model = Model::new(time(0));
    open(&mut model, 1);
    let id = publish(&mut model, 2).observations[0].id;
    // The capture that ran while events were lost proves nothing after it.
    model.gap(time(5));
    model.reconcile(scan(3, 4, true, true));
    transfer(&mut model, Protocol::Tcp, 6, 90, 10);
    assert_eq!(publish_with_unassigned(&mut model, 7).0.received, 90);
    model.reconcile(scan(8, 9, true, true));
    // Traffic from the gap that arrives late stays without an owner.
    transfer(&mut model, Protocol::Tcp, 4, 70, 30);
    assert_eq!(publish_with_unassigned(&mut model, 10).0.received, 70);
    transfer(&mut model, Protocol::Tcp, 11, 500, 100);
    let (unassigned, next) = publish_with_unassigned(&mut model, 12);
    assert_eq!(unassigned, Bytes::default());
    assert_eq!(next.observations.len(), 1);
    let row = &next.observations[0];
    assert_eq!((row.id, row.bytes.received), (id, 500));
    assert!(row.rates.is_some());
    // Its zero is certain again too.
    assert!(publish(&mut model, 13).observations[0].rates.is_some());
}

#[test]
fn an_opening_from_before_a_loss_does_not_get_the_traffic_after_it() {
    let mut model = Model::new(time(0));
    model.gap(time(5));
    open(&mut model, 3);
    transfer(&mut model, Protocol::Tcp, 4, 90, 10);
    // The loss can hide that another connection replaced this one.
    transfer(&mut model, Protocol::Tcp, 6, 40, 20);
    let (unassigned, missing) = publish_with_unassigned(&mut model, 7);
    assert_eq!(
        unassigned,
        Bytes {
            received: 130,
            sent: 30
        }
    );
    assert_eq!(missing.observations.len(), 1);
    open(&mut model, 7);
    // An old opening that arrives late does not change the new connection.
    open(&mut model, 4);
    transfer(&mut model, Protocol::Tcp, 8, 500, 100);
    let (unassigned, next) = publish_with_unassigned(&mut model, 10);
    assert_eq!(unassigned, Bytes::default());
    let mut rows = next.observations.iter();
    let row = rows.find(|row| row.life == Life::Tcp).unwrap();
    assert_eq!(row.bytes, next.bytes);
    assert!(row.rates.is_some());
}

#[test]
fn one_connection_that_stays_listed_does_not_keep_the_others_from_ending() {
    let mut model = Model::new(time(0));
    let other = Tuple {
        remote: Endpoint::new("9.9.9.9:443".parse().unwrap()),
        ..tuple()
    };
    let mut both = scan(1, 2, true, true);
    both.rows.push(TcpRow {
        tuple: other,
        phase: Phase::Open,
    });
    model.reconcile(both);
    let first = publish(&mut model, 3);
    model.reconcile(scan(4, 5, true, true));
    let next = publish(&mut model, 6);
    assert_eq!(next.observations[0].id, first.observations[0].id);
    assert_eq!(next.observations[0].introduced, time(3));
    assert_eq!(next.observations[0].life, Life::Tcp);
    assert_eq!(next.observations[1].tuple, other);
    assert_eq!(next.observations[1].life, Life::EndedTcp);
}

fn in_phase(begin: u64, end: u64, phase: Phase) -> Table {
    let mut table = scan(begin, end, true, true);
    table.rows[0].phase = phase;
    table
}

#[test]
fn a_connection_that_a_capture_lists_before_its_opening_is_one_connection() {
    // The opening arrives before or after the capture that lists it as open.
    for late in [false, true] {
        let mut model = Model::new(time(0));
        model.reconcile(in_phase(1, 2, Phase::Opening));
        model.reconcile(in_phase(3, 4, Phase::Opening));
        let id = publish(&mut model, 5).observations[0].id;
        if !late {
            open(&mut model, 6);
        }
        model.reconcile(in_phase(7, 8, Phase::Open));
        if late {
            open(&mut model, 6);
        }
        transfer(&mut model, Protocol::Tcp, 9, 10, 20);
        let (unassigned, snapshot) = publish_with_unassigned(&mut model, 10);
        assert_eq!(unassigned, Bytes::default());
        assert_eq!(snapshot.observations.len(), 1);
        assert_eq!(snapshot.observations[0].id, id);
        assert_eq!(snapshot.observations[0].life, Life::Tcp);
    }
}

#[test]
fn a_late_close_of_an_old_connection_does_not_light_it_again() {
    let mut model = Model::new(time(0));
    open(&mut model, 1);
    let first = publish(&mut model, 2);
    // The capture misses the connection before its close arrives.
    model.reconcile(scan(40, 41, false, true));
    let ended = publish(&mut model, 42);
    assert_eq!(ended.observations[0].id, first.observations[0].id);
    assert_eq!(ended.observations[0].introduced, time(2));
    assert_eq!(ended.observations[0].life, Life::EndedTcp);
    close(&mut model, 39);
    assert!(publish(&mut model, 43).observations.is_empty());
}

#[test]
fn traffic_of_a_connection_that_is_closing_at_the_start_belongs_to_it() {
    let mut model = Model::new(time(0));
    model.reconcile(in_phase(1, 2, Phase::Closing));
    transfer(&mut model, Protocol::Tcp, 3, 10, 0);
    let first = publish(&mut model, 4);
    assert_eq!(first.observations[0].life, Life::Tcp);
    model.reconcile(in_phase(50, 51, Phase::Closing));
    transfer(&mut model, Protocol::Tcp, 52, 10, 0);
    let next = publish(&mut model, 53);
    assert_eq!(next.observations.len(), 1);
    assert_eq!(next.observations[0].id, first.observations[0].id);
}

#[test]
fn what_is_left_of_a_closed_connection_is_not_a_new_one() {
    let mut model = Model::new(time(0));
    let closing = |begin, end| in_phase(begin, end, Phase::Closing);
    open(&mut model, 1);
    // A connection that this PC only stopped sending on can still receive.
    model.reconcile(closing(2, 3));
    assert_eq!(publish(&mut model, 4).observations[0].life, Life::Tcp);
    // Its close can arrive after a capture that is later than it.
    model.reconcile(closing(6, 7));
    close(&mut model, 5);
    let ended = publish(&mut model, 8);
    assert_eq!(ended.observations.len(), 1);
    assert_eq!(ended.observations[0].life, Life::EndedTcp);
    // Also after its row has gone.
    assert!(publish(&mut model, 40).observations.is_empty());
    model.reconcile(closing(41, 42));
    assert!(publish(&mut model, 43).observations.is_empty());
}

#[test]
fn an_opening_inside_the_capture_that_lists_it_is_the_same_connection() {
    let mut model = Model::new(time(0));
    model.reconcile(scan(3, 6, true, true));
    let first = publish(&mut model, 7);
    open(&mut model, 5);
    close(&mut model, 8);
    let next = publish(&mut model, 9);
    assert_eq!(next.observations.len(), 1);
    assert_eq!(next.observations[0].id, first.observations[0].id);
    assert_eq!(next.observations[0].life, Life::EndedTcp);
}

#[test]
fn traffic_that_no_capture_lists_lights_its_place_only_once() {
    let mut model = Model::new(time(0));
    let mut introduced = HashSet::new();
    for second in (1..90).step_by(3) {
        transfer(&mut model, Protocol::Tcp, second, 10, 0);
        model.reconcile(scan(second + 1, second + 1, false, true));
        let snapshot = publish(&mut model, second + 2);
        assert_eq!(snapshot.observations.len(), 1);
        assert_eq!(snapshot.observations[0].bytes.received, 10);
        introduced.insert(snapshot.observations[0].introduced);
    }
    assert_eq!(introduced.len(), 1);
}

#[test]
fn a_connection_ended_before_sampling_gets_one_first_publication_and_no_replayed_bytes() {
    let mut model = Model::new(time(0));
    open(&mut model, 1);
    transfer(&mut model, Protocol::Tcp, 2, 2048, 4096);
    close(&mut model, 3);
    let first = publish(&mut model, 4);
    assert_eq!(first.observations.len(), 1);
    let connection = &first.observations[0];
    assert_eq!(connection.introduced, time(4));
    assert_eq!(connection.life, Life::EndedTcp);
    assert_eq!(
        connection.rates,
        Some(Rates {
            received: 512.0,
            sent: 1024.0
        })
    );
    assert_eq!(
        HIGHLIGHT.opacity(connection.introduced, time(14), false),
        1.0
    );
    assert_eq!(
        HIGHLIGHT.opacity(connection.introduced, time(24), false),
        0.5
    );
    let next = publish(&mut model, 6);
    assert_eq!(next.observations[0].id, connection.id);
    assert_eq!(next.observations[0].introduced, time(4));
    assert_eq!(next.bytes, Bytes::default());
    assert_eq!(
        next.observations[0].rates,
        Some(Rates {
            received: 0.0,
            sent: 0.0
        })
    );
    let expired = publish(&mut model, 34);
    assert!(expired.observations.is_empty());
    let longer = Highlight {
        bright: time(60),
        fade: time(60),
    };
    assert!(
        model
            .publish(time(35), longer, Coverage::Complete)
            .observations
            .is_empty()
    );
    // A retained earlier snapshot cannot extend the collector's deadline.
    assert_eq!(first.observations[0].life, Life::EndedTcp);
}

#[test]
fn live_idle_tcp_survives_its_highlight_and_duration_changes_do_not_restart_it() {
    let mut model = Model::new(time(0));
    open(&mut model, 1);
    let first = publish(&mut model, 2);
    let current = publish(&mut model, 45);
    assert_eq!(current.observations[0].id, first.observations[0].id);
    assert_eq!(current.observations[0].introduced, time(2));
    assert_eq!(current.observations[0].life, Life::Tcp);
    assert_eq!(HIGHLIGHT.opacity(time(2), time(45), false), 0.0);
    assert_eq!(HIGHLIGHT.deadline(time(2), time(3), false), Some(time(12)));
    assert_eq!(HIGHLIGHT.deadline(time(2), time(3), true), Some(time(32)));
    assert_eq!(HIGHLIGHT.opacity(time(2), time(31), true), 1.0);
    assert_eq!(HIGHLIGHT.opacity(time(2), time(32), true), 0.0);
    let immediate = Highlight {
        bright: time(10),
        fade: time(0),
    };
    assert_eq!(immediate.opacity(time(2), time(11), false), 1.0);
    assert_eq!(immediate.opacity(time(2), time(12), false), 0.0);
    assert_eq!(immediate.deadline(time(2), time(12), false), None);
    assert_eq!(current.observations[0].introduced, time(2));
}

#[test]
fn same_tuple_reconnect_keeps_ended_and_live_identities_and_routes_late_old_events() {
    let mut model = Model::new(time(0));
    open(&mut model, 1);
    transfer(&mut model, Protocol::Tcp, 2, 100, 0);
    close(&mut model, 3);
    let old = publish(&mut model, 4).observations[0].clone();
    open(&mut model, 5);
    transfer(&mut model, Protocol::Tcp, 6, 0, 200);
    transfer(&mut model, Protocol::Tcp, 2, 70, 0);
    close(&mut model, 3);
    let (unassigned, snapshot) = publish_with_unassigned(&mut model, 8);
    assert_eq!(snapshot.observations.len(), 2);
    assert_eq!(snapshot.observations[0].id, old.id);
    assert_eq!(snapshot.observations[0].introduced, old.introduced);
    assert_eq!(snapshot.observations[0].life, Life::EndedTcp);
    assert_eq!(
        snapshot.observations[0].bytes,
        Bytes {
            received: 70,
            sent: 0
        }
    );
    assert_ne!(snapshot.observations[1].id, old.id);
    assert_eq!(snapshot.observations[1].life, Life::Tcp);
    assert_eq!(
        snapshot.observations[1].bytes,
        Bytes {
            received: 0,
            sent: 200
        }
    );
    assert_eq!(unassigned, Bytes::default());
    let current = publish(&mut model, 34);
    assert_eq!(current.observations.len(), 1);
    assert_eq!(current.observations[0].id, snapshot.observations[1].id);
}

#[test]
fn equal_birth_timestamps_keep_measured_totals_at_their_endpoints() {
    let mut model = Model::new(time(0));
    open(&mut model, 1);
    transfer(&mut model, Protocol::Tcp, 1, 10, 20);
    close(&mut model, 1);
    let (unassigned, snapshot) = publish_with_unassigned(&mut model, 2);
    assert_eq!(
        snapshot.bytes,
        Bytes {
            received: 10,
            sent: 20
        }
    );
    assert_eq!(unassigned, snapshot.bytes);
    assert_eq!(
        snapshot.rates,
        Some(Rates {
            received: 5.0,
            sent: 10.0
        })
    );
    assert_eq!(snapshot.observations.len(), 1);
    assert_eq!(snapshot.observations[0].bytes, snapshot.bytes);
    assert_eq!(snapshot.observations[0].life, Life::Tcp);
}

#[test]
fn delayed_unique_opening_refines_a_startup_row_without_a_second_highlight() {
    let mut model = Model::new(time(0));
    model.reconcile(scan(3, 4, true, true));
    let first = publish(&mut model, 5);
    open(&mut model, 2);
    open(&mut model, 2);
    transfer(&mut model, Protocol::Tcp, 3, 40, 80);
    let next = publish(&mut model, 6);
    assert_eq!(next.observations.len(), 1);
    assert_eq!(next.observations[0].id, first.observations[0].id);
    assert_eq!(
        next.observations[0].introduced,
        first.observations[0].introduced
    );
    assert_eq!(next.observations[0].bytes, next.bytes);
}

#[test]
fn table_seed_reconnect_counts_ambiguous_old_bytes_once_at_the_newest_connection() {
    let mut model = Model::new(time(0));
    model.reconcile(scan(1, 2, true, true));
    let old = publish(&mut model, 3).observations[0].id;
    open(&mut model, 10);
    transfer(&mut model, Protocol::Tcp, 5, 90, 0);
    close(&mut model, 5);
    transfer(&mut model, Protocol::Tcp, 11, 0, 100);
    let (unassigned, snapshot) = publish_with_unassigned(&mut model, 12);
    assert_eq!(snapshot.observations[0].id, old);
    assert_eq!(snapshot.observations[0].life, Life::EndedTcp);
    assert_eq!(snapshot.observations[0].bytes, Bytes::default());
    assert_eq!(snapshot.observations[1].life, Life::Tcp);
    assert_eq!(
        snapshot.observations[1].bytes,
        Bytes {
            received: 90,
            sent: 100
        }
    );
    assert_eq!(
        unassigned,
        Bytes {
            received: 90,
            sent: 0
        }
    );
}

#[test]
fn stale_table_presence_never_resurrects_closed_tcp_or_retires_a_newer_opening() {
    let mut model = Model::new(time(0));
    open(&mut model, 1);
    close(&mut model, 5);
    open(&mut model, 8);
    model.reconcile(scan(3, 4, true, true));
    model.reconcile(scan(6, 7, false, true));
    let snapshot = publish(&mut model, 9);
    assert_eq!(snapshot.observations.len(), 2);
    assert_eq!(snapshot.observations[0].life, Life::EndedTcp);
    assert_eq!(snapshot.observations[1].life, Life::Tcp);
}

#[test]
fn a_later_empty_table_leaves_the_exact_end_of_a_closed_connection() {
    let mut model = Model::new(time(0));
    open(&mut model, 1);
    close(&mut model, 5);
    model.reconcile(scan(6, 7, false, true));
    transfer(&mut model, Protocol::Tcp, 3, 40, 60);
    let (unassigned, snapshot) = publish_with_unassigned(&mut model, 8);
    assert_eq!(snapshot.observations.len(), 1);
    assert_eq!(snapshot.observations[0].life, Life::EndedTcp);
    assert_eq!(
        snapshot.observations[0].bytes,
        Bytes {
            received: 40,
            sent: 60
        }
    );
    assert_eq!(unassigned, Bytes::default());
}

#[test]
fn partial_tables_retire_nothing_and_reappearance_after_an_absence_gets_a_new_id() {
    let mut model = Model::new(time(0));
    model.reconcile(scan(1, 2, true, true));
    let first = publish(&mut model, 3).observations[0].id;
    model.reconcile(scan(4, 5, false, false));
    assert_eq!(publish(&mut model, 6).observations[0].life, Life::Tcp);
    model.reconcile(scan(7, 8, false, true));
    model.reconcile(scan(10, 11, true, true));
    let snapshot = publish(&mut model, 12);
    assert_eq!(snapshot.observations.len(), 2);
    assert_eq!(snapshot.observations[0].id, first);
    assert_eq!(snapshot.observations[0].life, Life::EndedTcp);
    assert_ne!(snapshot.observations[1].id, first);
    assert_eq!(snapshot.observations[1].life, Life::Tcp);
}

#[test]
fn a_close_seen_during_startup_without_its_opening_is_still_published_as_ended() {
    let mut model = Model::new(time(0));
    close(&mut model, 1);
    model.reconcile(scan(2, 3, false, true));
    let snapshot = publish(&mut model, 4);
    assert_eq!(snapshot.observations.len(), 1);
    assert_eq!(snapshot.observations[0].life, Life::EndedTcp);
    assert_eq!(snapshot.observations[0].introduced, time(4));
}

#[test]
fn udp_inactivity_creates_a_successor_without_claiming_a_tcp_socket_closed() {
    let mut model = Model::new(time(0));
    let long = Highlight {
        bright: time(90),
        fade: time(10),
    };
    transfer(&mut model, Protocol::Udp, 1, 20, 50);
    let first = model.publish(time(2), long, Coverage::Complete);
    transfer(&mut model, Protocol::Udp, 30, 30, 60);
    transfer(&mut model, Protocol::Udp, 60, 40, 70);
    transfer(&mut model, Protocol::Udp, 20, 7, 0);
    let next = model.publish(time(62), long, Coverage::Complete);
    assert_eq!(next.observations.len(), 2);
    assert_eq!(next.observations[0].id, first.observations[0].id);
    assert_eq!(
        next.observations[0].life,
        Life::ExpiredUdp {
            last_seen: time(30)
        }
    );
    assert_eq!(next.observations[0].introduced, time(2));
    assert_eq!(
        next.observations[0].bytes,
        Bytes {
            received: 37,
            sent: 60
        }
    );
    assert_eq!(
        next.observations[1].life,
        Life::Udp {
            last_seen: time(60)
        }
    );
    assert_ne!(next.observations[1].id, first.observations[0].id);
    assert_eq!(next.observations[1].introduced, time(62));
}

#[test]
fn each_snapshot_has_only_its_own_bytes_and_unavailable_rates_stay_missing() {
    let mut model = Model::new(time(0));
    open(&mut model, 1);
    transfer(&mut model, Protocol::Tcp, 2, 100, 200);
    publish(&mut model, 3);
    transfer(&mut model, Protocol::Tcp, 4, 20, 30);
    let latest = model.publish(time(5), HIGHLIGHT, Coverage::Lost);
    assert_eq!(
        latest.bytes,
        Bytes {
            received: 20,
            sent: 30
        }
    );
    assert_eq!(latest.rates, latest.bytes.rates(time(2)));
    assert_eq!(latest.observations[0].rates, latest.bytes.rates(time(2)));
    let next = model.publish(time(7), HIGHLIGHT, Coverage::Restricted);
    assert_eq!(next.bytes, Bytes::default());
    assert!(next.rates.is_none());
    assert!(next.observations[0].rates.is_none());
}

#[test]
fn mapped_ipv4_has_one_identity_and_ipv6_endpoint_scopes_stay_distinct() {
    let plain = Endpoint::new("192.0.2.1:443".parse().unwrap());
    let mapped = Endpoint::new("[::ffff:192.0.2.1]:443".parse().unwrap());
    assert_eq!(plain, mapped);
    assert_eq!(mapped.address(), "192.0.2.1".parse::<IpAddr>().unwrap());
    assert_eq!(mapped.port(), 443);
    assert_eq!(mapped.scope(), 0);
    assert_ne!(
        Endpoint::new("[fe80::1%3]:443".parse().unwrap()),
        Endpoint::new("[fe80::1%4]:443".parse().unwrap())
    );
}

#[test]
fn many_connections_conserve_totals_and_keep_stable_publication_order() {
    let mut model = Model::new(time(0));
    for port in 1024..6024 {
        let mut tuple = tuple();
        tuple.local = Endpoint::new(SocketAddr::new(tuple.local.address(), port));
        model.open(tuple, time(1));
        model.transfer(
            tuple,
            Protocol::Tcp,
            time(2),
            Bytes {
                received: port as u64,
                sent: 100,
            },
        );
    }
    let first = publish(&mut model, 3);
    let next = publish(&mut model, 5);
    assert_eq!(first.observations.len(), 5000);
    assert_eq!(first.bytes.sent, 500_000);
    assert_eq!(
        first.bytes.received,
        first
            .observations
            .iter()
            .map(|observation| observation.bytes.received)
            .sum()
    );
    assert!(
        first
            .observations
            .iter()
            .map(|observation| observation.id)
            .eq(next.observations.iter().map(|observation| observation.id))
    );
    assert_eq!(next.bytes, Bytes::default());
}

#[test]
fn delayed_open_after_table_absence_cannot_create_a_phantom_live_incarnation() {
    let mut model = Model::new(time(0));
    model.reconcile(scan(1, 2, true, true));
    model.reconcile(scan(3, 4, false, true));
    model.reconcile(scan(5, 6, true, true));
    open(&mut model, 0);
    let snapshot = publish(&mut model, 7);
    assert_eq!(snapshot.observations.len(), 2);
    assert_eq!(snapshot.observations[0].life, Life::EndedTcp);
    assert_eq!(snapshot.observations[1].life, Life::Tcp);
    transfer(&mut model, Protocol::Tcp, 0, 100, 0);
    let (unassigned, later) = publish_with_unassigned(&mut model, 8);
    assert_eq!(unassigned.received, 100);
    assert_eq!(later.observations.len(), 2);
}

#[test]
fn delayed_close_before_a_successor_preserves_its_separate_ended_startup_fact() {
    let mut model = Model::new(time(0));
    open(&mut model, 5);
    close(&mut model, 3);
    let snapshot = publish(&mut model, 6);
    assert_eq!(snapshot.observations.len(), 2);
    assert_eq!(snapshot.observations[0].life, Life::Tcp);
    assert_eq!(snapshot.observations[1].life, Life::EndedTcp);
    assert_ne!(snapshot.observations[0].id, snapshot.observations[1].id);
}

#[test]
fn late_udp_evidence_updates_last_seen_and_expiry_from_one_timestamp() {
    let mut model = Model::new(time(0));
    let long = Highlight {
        bright: time(60),
        fade: time(20),
    };
    transfer(&mut model, Protocol::Udp, 1, 10, 20);
    let first = model.publish(time(2), long, Coverage::Complete);
    let expired = model.publish(time(32), long, Coverage::Complete);
    assert_eq!(
        expired.observations[0].life,
        Life::ExpiredUdp { last_seen: time(1) }
    );
    transfer(&mut model, Protocol::Udp, 20, 30, 40);
    let updated = model.publish(time(33), long, Coverage::Complete);
    assert_eq!(updated.observations[0].id, first.observations[0].id);
    assert_eq!(updated.observations[0].introduced, time(2));
    assert_eq!(
        updated.observations[0].life,
        Life::Udp {
            last_seen: time(20)
        }
    );
    assert_eq!(
        updated.observations[0].bytes,
        Bytes {
            received: 30,
            sent: 40
        }
    );
    assert_eq!(
        model
            .publish(time(50), long, Coverage::Complete)
            .observations[0]
            .life,
        Life::ExpiredUdp {
            last_seen: time(20)
        }
    );
}

#[test]
fn late_events_of_a_retired_connection_add_only_their_bytes_to_its_successor() {
    let mut model = Model::new(time(0));
    open(&mut model, 1);
    close(&mut model, 2);
    publish(&mut model, 3);
    open(&mut model, 10);
    let successor = publish(&mut model, 34).observations[0].id;
    open(&mut model, 1);
    close(&mut model, 2);
    transfer(&mut model, Protocol::Tcp, 35, 200, 400);
    transfer(&mut model, Protocol::Tcp, 1, 100, 200);
    let (unassigned, next) = publish_with_unassigned(&mut model, 36);
    assert_eq!(next.observations.len(), 1);
    assert_eq!(next.observations[0].id, successor);
    assert_eq!(next.observations[0].life, Life::Tcp);
    assert_eq!(
        next.observations[0].bytes,
        Bytes {
            received: 300,
            sent: 600
        }
    );
    assert_eq!(
        next.observations[0].rates,
        Some(Rates {
            received: 150.0,
            sent: 300.0
        })
    );
    assert_eq!(
        unassigned,
        Bytes {
            received: 100,
            sent: 200
        }
    );
}

#[test]
fn a_delayed_open_is_ended_by_known_absence_even_without_a_successor() {
    let mut model = Model::new(time(0));
    model.reconcile(scan(5, 6, false, true));
    open(&mut model, 1);
    let first = publish(&mut model, 7);
    assert_eq!(first.observations.len(), 1);
    assert_eq!(first.observations[0].life, Life::EndedTcp);
    assert_eq!(first.observations[0].introduced, time(7));
    assert!(publish(&mut model, 37).observations.is_empty());
}

#[test]
fn a_late_udp_bridge_preserves_identities_and_counts_the_overlap_once() {
    let mut model = Model::new(time(0));
    let long = Highlight {
        bright: time(90),
        fade: time(20),
    };
    transfer(&mut model, Protocol::Udp, 1, 10, 0);
    let first = model.publish(time(2), long, Coverage::Complete);
    transfer(&mut model, Protocol::Udp, 40, 20, 0);
    let successor = model.publish(time(41), long, Coverage::Complete);
    let ids = [first.observations[0].id, successor.observations[1].id];
    // The bridge makes the two flows overlap, so neither can claim a zero.
    transfer(&mut model, Protocol::Udp, 20, 30, 0);
    let bridged = model.publish(time(42), long, Coverage::Complete);
    let of = |snapshot: &Snapshot| -> Vec<_> {
        let rows = snapshot.observations.iter();
        rows.map(|row| (row.id, row.bytes.received, row.rates.is_some()))
            .collect()
    };
    assert_eq!(of(&bridged), [(ids[0], 30, true), (ids[1], 0, false)]);
    transfer(&mut model, Protocol::Udp, 45, 40, 0);
    assert_eq!(model.unassigned().received, 40);
    let ambiguous = model.publish(time(46), long, Coverage::Complete);
    assert_eq!(of(&ambiguous), [(ids[0], 0, false), (ids[1], 40, true)]);
    assert_eq!(ambiguous.bytes.received, 40);
}

#[test]
fn a_delayed_close_refines_an_inferred_end_without_changing_identity_or_age() {
    let mut model = Model::new(time(0));
    open(&mut model, 1);
    let first = publish(&mut model, 2);
    model.reconcile(scan(5, 6, false, true));
    close(&mut model, 4);
    transfer(&mut model, Protocol::Tcp, 3, 40, 60);
    open(&mut model, 7);
    let (unassigned, refined) = publish_with_unassigned(&mut model, 8);
    assert_eq!(refined.observations.len(), 2);
    assert_eq!(refined.observations[0].id, first.observations[0].id);
    assert_eq!(refined.observations[0].introduced, time(2));
    assert_eq!(refined.observations[0].life, Life::EndedTcp);
    assert_eq!(
        refined.observations[0].bytes,
        Bytes {
            received: 40,
            sent: 60
        }
    );
    assert_eq!(refined.observations[1].life, Life::Tcp);
    assert_eq!(refined.observations[1].bytes, Bytes::default());
    assert_eq!(unassigned, Bytes::default());
    assert!(refined.observations.iter().all(|row| row.rates.is_some()));
}

#[test]
fn contradictory_closes_do_not_overwrite_an_explicit_end() {
    let mut model = Model::new(time(0));
    open(&mut model, 1);
    close(&mut model, 4);
    close(&mut model, 2);
    transfer(&mut model, Protocol::Tcp, 3, 40, 60);
    let (unassigned, snapshot) = publish_with_unassigned(&mut model, 5);
    assert_eq!(snapshot.observations.len(), 1);
    assert_eq!(snapshot.observations[0].life, Life::EndedTcp);
    assert_eq!(
        snapshot.observations[0].bytes,
        Bytes {
            received: 40,
            sent: 60
        }
    );
    assert_eq!(unassigned, Bytes::default());
}
