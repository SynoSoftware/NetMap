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
        parents: HashMap::new(),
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

fn observed(process: ProcessId) -> Observation {
    use crate::connections::{Bytes, Endpoint, Life, ObservationId, Tuple};
    Observation {
        id: ObservationId(1),
        tuple: Tuple {
            process: Some(process),
            local: Endpoint::new("127.0.0.1:50000".parse().unwrap()),
            remote: Endpoint::new("127.0.0.1:443".parse().unwrap()),
        },
        life: Life::EndedTcp,
        introduced: at(5),
        bytes: Bytes::default(),
        total_bytes: Bytes::default(),
        process_bytes: Bytes::default(),
        rates: None,
    }
}

fn created(time: Option<u64>) -> Process {
    Process {
        created: time,
        ..Default::default()
    }
}

#[test]
fn verified_ancestors_publish_without_connections_and_keep_their_identity_after_exit() {
    let mut processes = Processes::default();
    let mut first = census(1, 2, &[(10, 100), (20, 200), (30, 300)]);
    first.parents.insert(20, 10);
    processes.observe(&first);
    let parent = processes.sequence(10, 100).unwrap();
    let child = processes.sequence(20, 200).unwrap();
    let unrelated = processes.sequence(30, 300).unwrap();
    processes.accept_metadata(&first, &first, vec![(child, 200, created(Some(2000)))]);
    assert_eq!(processes.metadata[&child].parent, None);
    assert!(
        processes
            .interests(&HashSet::from([child]), Some(&first))
            .contains(&parent)
    );

    // A cached child is resolved when the parent's metadata arrives later.
    processes.accept_metadata(
        &first,
        &first,
        vec![
            (parent, 100, created(Some(1000))),
            (unrelated, 300, created(Some(500))),
        ],
    );
    assert_eq!(processes.metadata[&child].parent, Some(parent));
    let clock = Clock::new().unwrap();
    let published = processes.metadata(&[observed(child)], None, clock);
    assert_eq!(published.len(), 2);
    assert_eq!(published[&parent].created, Some(1000));
    assert!(!published.contains_key(&unrelated));

    processes.observe(&census(3, 4, &[(20, 200)]));
    let published = processes.metadata(&[observed(child)], None, clock);
    assert_eq!(published[&child].parent, Some(parent));
    assert!(published.contains_key(&parent));
    let mut reused = census(5, 6, &[(10, 101), (20, 200)]);
    reused.parents.insert(20, 10);
    processes.observe(&reused);
    let successor = processes.sequence(10, 101).unwrap();
    processes.accept_metadata(
        &reused,
        &reused,
        vec![(successor, 101, created(Some(3000)))],
    );
    let published = processes.metadata(&[observed(child)], None, clock);
    assert_eq!(published[&child].parent, Some(parent));
    assert!(published.contains_key(&parent));
    assert!(!published.contains_key(&successor));
    assert!(processes.metadata(&[], None, clock).is_empty());
    assert!(processes.metadata.is_empty());
}

#[test]
fn ancestor_walks_are_bounded_by_known_instances_even_with_cyclic_native_candidates() {
    let mut processes = Processes::default();
    let mut first = census(1, 2, &[(10, 100), (20, 200), (30, 300)]);
    first.parents = HashMap::from([(30, 20), (20, 10), (10, 30)]);
    processes.observe(&first);
    let root = processes.sequence(10, 100).unwrap();
    let parent = processes.sequence(20, 200).unwrap();
    let child = processes.sequence(30, 300).unwrap();
    assert_eq!(
        processes
            .interests(&HashSet::from([child]), Some(&first))
            .len(),
        3
    );
    processes.accept_metadata(
        &first,
        &first,
        vec![
            (root, 100, created(Some(1000))),
            (parent, 200, created(Some(2000))),
            (child, 300, created(Some(3000))),
        ],
    );
    let published = processes.metadata(&[observed(child)], None, Clock::new().unwrap());
    assert_eq!(published.len(), 3);
    assert_eq!(published[&child].parent, Some(parent));
    assert_eq!(published[&parent].parent, Some(root));
    assert_eq!(published[&root].parent, None);
}

#[test]
fn parent_requires_stable_censuses_and_earlier_creation_facts() {
    for (parent_created, child_created) in [
        (None, Some(2000)),
        (Some(1000), None),
        (Some(2000), Some(2000)),
        (Some(3000), Some(2000)),
    ] {
        let mut processes = Processes::default();
        let mut first = census(1, 2, &[(10, 100), (20, 200)]);
        first.parents.insert(20, 10);
        processes.observe(&first);
        let parent = processes.sequence(10, 100).unwrap();
        let child = processes.sequence(20, 200).unwrap();
        processes.accept_metadata(
            &first,
            &first,
            vec![
                (child, 200, created(child_created)),
                (parent, 100, created(parent_created)),
            ],
        );
        assert_eq!(processes.metadata[&child].parent, None);
        assert_eq!(
            processes
                .metadata(&[observed(child)], None, Clock::new().unwrap())
                .len(),
            1
        );
    }

    let mut processes = Processes::default();
    let mut first = census(1, 2, &[(10, 100), (20, 200)]);
    first.parents.insert(20, 10);
    processes.observe(&first);
    let parent = processes.sequence(10, 100).unwrap();
    let child = processes.sequence(20, 200).unwrap();
    let mut replaced = census(3, 4, &[(10, 101), (20, 200)]);
    replaced.parents.insert(20, 10);
    processes.accept_metadata(
        &first,
        &replaced,
        vec![
            (child, 200, created(Some(2000))),
            (parent, 100, created(Some(1000))),
        ],
    );
    assert_eq!(processes.metadata[&child].parent, None);
    assert!(!processes.metadata.contains_key(&parent));
    processes.observe(&replaced);
    let successor = processes.sequence(10, 101).unwrap();
    processes.accept_metadata(
        &replaced,
        &replaced,
        vec![(successor, 101, created(Some(3000)))],
    );
    assert_eq!(processes.metadata[&child].parent, None);
}

#[test]
fn missing_parent_disagreement_and_idle_pid_do_not_create_ancestry() {
    let mut processes = Processes::default();
    let mut first = census(1, 2, &[(0, 1), (10, 100), (20, 200)]);
    first.parents.insert(20, 10);
    processes.observe(&first);
    processes.event(fact(1, 0, 1, ProcessKind::Started));
    assert!(processes.sequence(0, 1).is_none());
    assert!(processes.resolve(0, at(2)).is_none());
    let parent = processes.sequence(10, 100).unwrap();
    let child = processes.sequence(20, 200).unwrap();
    let after = census(3, 4, &[(10, 100), (20, 200)]);
    processes.accept_metadata(
        &first,
        &after,
        vec![
            (child, 200, created(Some(2000))),
            (parent, 100, created(Some(1000))),
        ],
    );
    assert_eq!(processes.metadata[&child].parent, None);
    let mut missing = census(5, 6, &[(20, 200)]);
    missing.parents.insert(20, 10);
    processes.observe(&missing);
    processes.accept_metadata(&missing, &missing, vec![]);
    assert_eq!(processes.metadata[&child].parent, None);
}

#[test]
fn metadata_requires_unchanged_instance_evidence_and_retires_with_observation_interest() {
    use crate::connections::{Bytes, Endpoint, Life, ObservationId, Tuple};

    let mut processes = Processes::default();
    let first = census(1, 2, &[(42, 100), (43, 200)]);
    processes.observe(&first);
    let original = processes.sequence(42, 100).unwrap();
    let inaccessible = processes.sequence(43, 200).unwrap();
    let replaced = census(3, 4, &[(42, 101), (43, 200)]);
    processes.accept_metadata(
        &first,
        &replaced,
        vec![(
            original,
            100,
            Process {
                name: Some("wrong-owner.exe".into()),
                path: Some(r"C:\Apps\wrong-owner.exe".into()),
                created: Some(999),
                parent: None,
            },
        )],
    );
    assert!(!processes.metadata.contains_key(&original));
    processes.accept_metadata(
        &first,
        &first,
        vec![
            (
                original,
                100,
                Process {
                    name: Some("original.exe".into()),
                    path: Some(r"C:\Apps\original.exe".into()),
                    created: Some(1234),
                    parent: None,
                },
            ),
            (inaccessible, 200, Process::default()),
        ],
    );
    processes.observe(&replaced);
    let successor = processes.sequence(42, 101).unwrap();
    assert_ne!(original, successor);
    processes.accept_metadata(
        &replaced,
        &replaced,
        vec![(
            successor,
            101,
            Process {
                name: Some("successor.exe".into()),
                path: Some(r"C:\Apps\successor.exe".into()),
                created: Some(5678),
                parent: None,
            },
        )],
    );
    let row = |id, process| Observation {
        id: ObservationId(id),
        tuple: Tuple {
            process: Some(process),
            local: Endpoint::new("127.0.0.1:50000".parse().unwrap()),
            remote: Endpoint::new("127.0.0.1:443".parse().unwrap()),
        },
        life: Life::EndedTcp,
        introduced: at(5),
        bytes: Bytes::default(),
        total_bytes: Bytes::default(),
        process_bytes: Bytes::default(),
        rates: None,
    };
    let clock = Clock::new().unwrap();
    let known = processes.metadata(
        &[row(1, original), row(2, successor), row(3, inaccessible)],
        None,
        clock,
    );
    assert_eq!(known[&original].name.as_deref(), Some("original.exe"));
    assert_eq!(known[&original].created, Some(1234));
    assert_eq!(
        known[&original].path.as_deref(),
        Some(r"C:\Apps\original.exe")
    );
    assert_eq!(known[&successor].name.as_deref(), Some("successor.exe"));
    assert_eq!(known[&successor].created, Some(5678));
    assert_eq!(
        known[&successor].path.as_deref(),
        Some(r"C:\Apps\successor.exe")
    );
    assert_eq!(known[&inaccessible], Process::default());
    let retired = processes.metadata(&[row(2, successor)], None, clock);
    assert_eq!(retired.len(), 1);
    assert!(!retired.contains_key(&original));
    assert!(!processes.metadata.contains_key(&original));
    assert!(!processes.metadata.contains_key(&inaccessible));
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
