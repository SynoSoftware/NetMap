use crate::host::desktop::{Attachment, Monitor};

/// Where Explorer lets the map go and every display, or why they can't be read.
pub(super) type DesktopResult = Result<(Attachment, Vec<Monitor>), String>;

/// The search for the desktop and its displays. One worker runs at a time, so
/// its answer needs no identity.
#[derive(Default)]
pub(super) enum Discovery {
    #[default]
    Idle,
    /// `again` says that a newer request makes the answer of this worker old.
    Running { again: bool },
    /// The answer waits for Host.
    Ready(DesktopResult),
}

impl Discovery {
    /// Asks for the desktop as it is now, and drops an answer that still waits.
    /// Returns whether the caller must start a worker.
    #[must_use]
    pub fn request(&mut self) -> bool {
        let starts = !matches!(self, Self::Running { .. });
        *self = Self::Running { again: !starts };
        starts
    }

    /// Takes the answer of the worker, unless a newer request made it old.
    /// Returns whether the caller must start another worker.
    #[must_use]
    pub fn complete(&mut self, result: DesktopResult) -> bool {
        let again = matches!(self, Self::Running { again: true });
        *self = if again {
            Self::Running { again: false }
        } else {
            Self::Ready(result)
        };
        again
    }

    /// The answer, once.
    pub fn take(&mut self) -> Option<DesktopResult> {
        match std::mem::take(self) {
            Self::Ready(result) => Some(result),
            state => {
                *self = state;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_changes_during_discovery_publish_only_the_latest_topology() {
        let answer = |name: &str| DesktopResult::Err(name.into());
        let taken = |discovery: &mut Discovery| discovery.take().and_then(Result::err);
        let mut discovery = Discovery::default();
        assert!(discovery.request());
        assert!(!discovery.request());
        assert!(!discovery.request());
        // Both changes together start one more worker.
        assert!(discovery.complete(answer("old")));
        assert_eq!(taken(&mut discovery), None);
        assert!(!discovery.complete(answer("latest")));
        assert_eq!(taken(&mut discovery).as_deref(), Some("latest"));
        assert_eq!(taken(&mut discovery), None);

        // A change also makes an answer old that Host has not taken yet.
        assert!(discovery.request());
        assert!(!discovery.complete(answer("waiting")));
        assert!(discovery.request());
        assert_eq!(taken(&mut discovery), None);
        assert!(!discovery.complete(answer("next")));
        assert_eq!(taken(&mut discovery).as_deref(), Some("next"));
    }
}
