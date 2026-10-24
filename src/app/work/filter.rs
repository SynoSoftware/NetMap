use std::{borrow::Cow, collections::HashMap};

use crate::{
    app::settings,
    connections::{Process, ProcessId, Snapshot},
};

/// A presentation view only: collection, identity and cumulative traffic stay
/// in the original snapshot. Unknown executables are never guessed or hidden.
pub(super) fn visible<'a>(
    snapshot: &'a Snapshot,
    processes: &HashMap<ProcessId, Process>,
    excluded: &[String],
) -> Cow<'a, Snapshot> {
    if excluded.is_empty() {
        return Cow::Borrowed(snapshot);
    }
    let observations = snapshot
        .observations
        .iter()
        .filter(|observation| {
            !observation
                .tuple
                .process
                .and_then(|process| processes.get(&process))
                .and_then(|process| process.path.as_deref())
                .is_some_and(|path| settings::excludes(excluded, path))
        })
        .cloned()
        .collect::<Vec<_>>();
    Cow::Owned(Snapshot {
        observations: observations.into(),
        ..snapshot.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::{Bytes, Counts, Coverage, Window};

    #[test]
    fn exclusions_hide_only_reported_executables_and_leave_capture_totals_intact() {
        let observations = crate::app::native_checks::observations();
        let first = observations[0].tuple.process.unwrap();
        let other = observations
            .iter()
            .find(|observation| observation.tuple.process != Some(first))
            .unwrap()
            .tuple
            .process
            .unwrap();
        let processes = HashMap::from([
            (
                first,
                Process {
                    path: Some(r"C:\Apps\torrent.exe".into()),
                    ..Default::default()
                },
            ),
            (
                other,
                Process {
                    path: Some(r"D:\Other\torrent.exe".into()),
                    ..Default::default()
                },
            ),
        ]);
        let snapshot = Snapshot {
            observations: observations.into(),
            counts: Counts::default(),
            interval: Window {
                begin: std::time::Duration::ZERO,
                end: std::time::Duration::from_secs(2),
            },
            coverage: Coverage::Restricted,
            bytes: Bytes::default(),
            unattributed: Bytes::default(),
            total_bytes: Bytes {
                received: 123,
                sent: 456,
            },
            rates: None,
            ambiguous_events: 0,
        };
        let visible = visible(&snapshot, &processes, &[r"c:\apps\TORRENT.exe".into()]);
        assert!(
            visible
                .observations
                .iter()
                .all(|observation| observation.tuple.process != Some(first))
        );
        assert!(
            visible
                .observations
                .iter()
                .any(|observation| observation.tuple.process == Some(other))
        );
        assert_eq!(visible.total_bytes, snapshot.total_bytes);
        assert_eq!(
            visible.observations.len(),
            snapshot
                .observations
                .iter()
                .filter(|observation| observation.tuple.process != Some(first))
                .count()
        );
        assert_eq!(
            super::visible(&snapshot, &processes, &[]).observations,
            snapshot.observations
        );
    }
}
