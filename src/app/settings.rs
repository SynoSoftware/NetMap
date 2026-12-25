use super::Problem;
use crate::geography::Point;

mod shortcut;
pub(super) mod storage;

pub use shortcut::Shortcut;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Countries,
    Cities,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Origin {
    Automatic,
    Manual(Point),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Preferences {
    pub detail: Detail,
    pub theme: Theme,
    pub bright_seconds: u64,
    pub fade_seconds: u64,
    pub origin: Origin,
    pub desktop: bool,
    // The displays that show the map. Empty follows the current primary one.
    pub monitors: Vec<String>,
    pub move_key: Shortcut,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            detail: Detail::Cities,
            theme: Theme::System,
            bright_seconds: 10,
            fade_seconds: 20,
            origin: Origin::Automatic,
            desktop: false,
            monitors: Vec::new(),
            move_key: Shortcut::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Phase {
    Loading,
    Ready,
    Saving { id: u64, preferences: Preferences },
}

#[derive(Clone)]
pub struct Settings {
    pub committed: Preferences,
    pub phase: Phase,
    pub error: Option<Problem>,
    generation: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            committed: Preferences::default(),
            phase: Phase::Loading,
            error: None,
            generation: 0,
        }
    }
}

impl Settings {
    pub fn loaded(&mut self, result: std::io::Result<Preferences>) {
        if !matches!(self.phase, Phase::Loading) {
            return;
        }
        match result {
            Ok(preferences) => self.committed = preferences,
            Err(error) => {
                self.error = Some(Problem {
                    title: "Your settings couldn't be read",
                    text: error.to_string(),
                })
            }
        }
        self.phase = Phase::Ready;
    }

    pub fn begin_save(&mut self, preferences: Preferences) -> Option<u64> {
        if !matches!(self.phase, Phase::Ready) {
            return None;
        }
        self.generation += 1;
        let id = self.generation;
        self.phase = Phase::Saving { id, preferences };
        self.error = None;
        Some(id)
    }

    pub fn saved(&mut self, id: u64, result: std::io::Result<()>) -> bool {
        if !matches!(self.phase, Phase::Saving { id: current, .. } if current == id) {
            return false;
        }
        let Phase::Saving { preferences, .. } = std::mem::replace(&mut self.phase, Phase::Ready)
        else {
            unreachable!()
        };
        match result {
            Ok(()) => {
                self.committed = preferences;
                self.error = None;
            }
            Err(error) => {
                self.error = Some(Problem {
                    title: "Your settings couldn't be saved",
                    text: error.to_string(),
                })
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_or_stale_save_cannot_publish_a_snapshot() {
        let mut settings = Settings::default();
        settings.loaded(Ok(Preferences::default()));
        let desired = Preferences {
            bright_seconds: 30,
            ..Preferences::default()
        };
        let id = settings.begin_save(desired.clone()).unwrap();
        assert!(settings.begin_save(desired.clone()).is_none());
        assert!(!settings.saved(id + 1, Ok(())));
        settings.saved(id, Err(std::io::Error::other("write failed")));
        assert_eq!(settings.committed, Preferences::default());
        let id = settings.begin_save(desired.clone()).unwrap();
        settings.saved(id, Ok(()));
        assert_eq!(settings.committed, desired);
    }
}
