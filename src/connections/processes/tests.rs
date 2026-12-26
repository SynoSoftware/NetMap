use super::*;

fn at(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}
fn census(begin: u64, end: u64, entries: &[(u32, u64)]) -> Census {
    Census {
        window: Window {
            begin: at(begin),
            end: at(end),
        },
        sequences: entries.iter().copied().collect(),
    }
}
fn fact(time: u64, pid: u32, key: u64, kind: ProcessKind) -> ProcessFact {
    ProcessFact {
        at: at(time),
        pid,
        key: Some(key),
        kind,
    }
}

#[test]
fn the_idle_process_owns_nothing() {
    let mut processes = Processes::default();
    processes.observe(&census(1, 2, &[(0, 1)]));
    processes.event(fact(1, 0, 1, ProcessKind::Started));
    processes.link(at(3));
    assert!(processes.sequence(0, 1).is_none());
    assert!(processes.resolve(0, at(2)).is_none());
}

#[test]
fn lifecycle_binding_preserves_the_already_published_census_identity() {
    let mut processes = Processes::default();
    processes.observe(&census(2, 3, &[(42, 100)]));
    let original = processes.sequence(42, 100).unwrap();
    processes.event(fact(1, 42, 900, ProcessKind::Existing));
    processes.link(at(4));
    assert_eq!(processes.resolve(42, at(3)), Some(original));
    processes.observe(&census(6, 7, &[(42, 100)]));
    processes.event(fact(8, 42, 900, ProcessKind::Ended));
    processes.event(fact(10, 42, 901, ProcessKind::Started));
    processes.observe(&census(11, 12, &[(42, 101)]));
    processes.link(at(13));
    let successor = processes.sequence(42, 101).unwrap();
    assert_ne!(successor, original);
    assert_eq!(processes.resolve(42, at(5)), Some(original));
    assert_eq!(processes.resolve(42, at(9)), None);
    assert_eq!(processes.resolve(42, at(11)), Some(successor));
}

#[test]
fn a_pid_replacement_gap_is_not_filled_with_the_current_census_owner() {
    let mut processes = Processes::default();
    processes.observe(&census(1, 2, &[(42, 100)]));
    processes.observe(&census(5, 6, &[(42, 101)]));
    assert!(processes.resolve(42, at(3)).is_none());
    processes.observe(&census(9, 10, &[(42, 101)]));
    assert_eq!(processes.resolve(42, at(7)), processes.sequence(42, 101));
}

#[test]
fn short_lived_processes_and_reused_object_keys_keep_separate_episodes() {
    let mut processes = Processes::default();
    processes.event(fact(1, 42, 900, ProcessKind::Started));
    processes.event(fact(3, 42, 900, ProcessKind::Ended));
    processes.event(fact(5, 42, 900, ProcessKind::Started));
    // The old exit can arrive after the new start without closing it.
    processes.event(fact(3, 42, 900, ProcessKind::Ended));
    processes.link(at(8));
    let original = processes.resolve(42, at(2)).unwrap();
    let successor = processes.resolve(42, at(6)).unwrap();
    assert_ne!(original, successor);
    assert!(processes.resolve(42, at(1)).is_none());
    assert!(processes.resolve(42, at(3)).is_none());
    assert!(processes.resolve(42, at(4)).is_none());
}

#[test]
fn a_later_census_cannot_replace_an_identity_already_published_from_start_evidence() {
    let mut processes = Processes::default();
    processes.event(fact(1, 42, 900, ProcessKind::Started));
    processes.link(at(4));
    let original = processes.resolve(42, at(2)).unwrap();
    processes.observe(&census(5, 6, &[(42, 100)]));
    processes.link(at(7));
    assert_eq!(processes.sequence(42, 100), Some(original));
}

#[test]
fn rundown_is_observation_evidence_until_continuity_can_bind_it() {
    let mut processes = Processes::default();
    processes.observe(&census(1, 2, &[(42, 100)]));
    let original = processes.sequence(42, 100).unwrap();
    processes.event(fact(3, 42, 900, ProcessKind::Existing));
    processes.link(at(5));
    assert!(processes.resolve(42, at(4)).is_none());
    processes.observe(&census(6, 7, &[(42, 100)]));
    processes.link(at(8));
    assert_eq!(processes.resolve(42, at(4)), Some(original));
}

#[test]
fn trace_loss_retires_lifecycle_continuity_without_destroying_census_proof() {
    let mut processes = Processes::default();
    processes.event(fact(1, 42, 900, ProcessKind::Started));
    processes.observe(&census(2, 3, &[(42, 100)]));
    processes.link(at(4));
    let original = processes.sequence(42, 100).unwrap();
    processes.invalidate_trace(at(5));
    processes.event(fact(1, 42, 900, ProcessKind::Started));
    processes.link(at(7));
    assert!(processes.resolve(42, at(6)).is_none());
    processes.observe(&census(8, 9, &[(42, 100)]));
    assert_eq!(processes.resolve(42, at(6)), Some(original));
}

#[test]
fn a_rundown_that_a_trace_loss_overtakes_still_counts_as_received() {
    let mut processes = Processes::default();
    processes.invalidate_trace(at(5));
    processes.event(fact(1, 42, 900, ProcessKind::Existing));
    processes.link(at(7));
    assert!(processes.has_rundown());
    assert!(processes.resolve(42, at(6)).is_none());
}

#[test]
fn an_exit_delivered_before_its_start_still_bounds_the_lifetime() {
    for ended in [1, 3] {
        let mut processes = Processes::default();
        processes.event(fact(ended, 42, 900, ProcessKind::Ended));
        processes.event(fact(1, 42, 900, ProcessKind::Started));
        processes.link(at(8));
        assert!(processes.resolve(42, at(6)).is_none());
        assert_eq!(processes.resolve(42, at(2)).is_some(), ended == 3);
        processes.event(fact(5, 42, 900, ProcessKind::Started));
        processes.link(at(8));
        assert!(processes.resolve(42, at(6)).is_some());
    }
}

#[test]
fn birth_during_census_binds_to_its_published_sequence() {
    let mut processes = Processes::default();
    processes.observe(&census(1, 3, &[(42, 100)]));
    let original = processes.sequence(42, 100).unwrap();
    processes.event(fact(2, 42, 900, ProcessKind::Started));
    processes.observe(&census(4, 5, &[(42, 100)]));
    processes.link(at(6));
    assert_eq!(
        processes.resolve(42, Duration::from_millis(2500)),
        Some(original)
    );
    assert_eq!(processes.sequence(42, 100), Some(original));
}

#[test]
fn a_census_identifies_this_process_also_without_windows_newest_list() {
    use windows::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentProcess, GetProcessTimes},
    };
    let [mut created, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: The pseudo handle needs no closing, and all four outputs are live.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    }
    .unwrap();
    let created = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);

    let clock = Clock::new().unwrap();
    let own = std::process::id();
    let older = Census::read_list::<FullProcess>(SystemProcessInformation, clock).unwrap();
    assert_eq!(older.sequences.get(&own), Some(&created));
    assert!(Census::read(clock).unwrap().sequences.contains_key(&own));
}
