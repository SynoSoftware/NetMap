use super::Problem;
use crate::{
    connections::Highlight,
    map::{DotSpeed, Dots},
};
use std::time::Duration;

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

#[derive(Clone, Debug, PartialEq)]
pub struct Preferences {
    pub detail: Detail,
    pub theme: Theme,
    pub bright_seconds: u64,
    pub fade_seconds: u64,
    pub desktop: bool,
    // The displays that show the map. Empty follows the current primary one.
    pub monitors: Vec<String>,
    pub move_key: Shortcut,
    pub dots: Dots,
    pub dot_speed: DotSpeed,
    /// Whether the corner of the map shows how busy the processor is.
    pub stats: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            detail: Detail::Cities,
            theme: Theme::System,
            bright_seconds: 10,
            fade_seconds: 20,
            desktop: false,
            monitors: Vec::new(),
            move_key: Shortcut::default(),
            dots: Dots::default(),
            dot_speed: DotSpeed::default(),
            stats: false,
        }
    }
}

/// One choice that a person made in the menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Desktop(bool),
    Displays(Vec<String>),
    MoveKey(Shortcut),
    Dots(Dots),
    DotSpeed(DotSpeed),
    Stats(bool),
    Theme(Theme),
}

impl Preferences {
    pub fn highlight(&self) -> Highlight {
        Highlight {
            bright: Duration::from_secs(self.bright_seconds),
            fade: Duration::from_secs(self.fade_seconds),
        }
    }

    pub fn apply(&mut self, changes: &[Change]) {
        for change in changes.iter().cloned() {
            match change {
                Change::Desktop(desktop) => self.desktop = desktop,
                Change::Displays(monitors) => self.monitors = monitors,
                Change::MoveKey(key) => self.move_key = key,
                Change::Dots(dots) => self.dots = dots,
                Change::DotSpeed(speed) => self.dot_speed = speed,
                Change::Stats(stats) => self.stats = stats,
                Change::Theme(theme) => self.theme = theme,
            }
        }
    }
}

/// The saved choices, and the changes on their way to them. One save runs at a
/// time; changes made meanwhile go together into the next one.
#[derive(Clone, Default)]
pub struct Settings {
    pub committed: Preferences,
    loaded: bool,
    saving: Vec<Change>,
    waiting: Vec<Change>,
}

impl Settings {
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// The choices with every change that is still on its way.
    pub fn chosen(&self) -> Preferences {
        let mut chosen = self.committed.clone();
        chosen.apply(&self.saving);
        chosen.apply(&self.waiting);
        chosen
    }

    pub fn loaded(&mut self, result: std::io::Result<Preferences>) -> Result<(), Problem> {
        self.loaded = true;
        self.committed = result.map_err(|error| Problem {
            title: "Your settings couldn't be read",
            text: error.to_string(),
        })?;
        Ok(())
    }

    pub fn change(&mut self, changes: impl IntoIterator<Item = Change>) {
        self.waiting.extend(changes);
    }

    /// The changes to save now, if there are any and no save runs.
    pub fn begin_save(&mut self) -> Option<Vec<Change>> {
        if !self.loaded || !self.saving.is_empty() || self.waiting.is_empty() {
            return None;
        }
        self.saving = std::mem::take(&mut self.waiting);
        Some(self.saving.clone())
    }

    /// Ends the save. `result` holds the choices as the file has them now.
    pub fn saved(&mut self, result: std::io::Result<Preferences>) -> Result<(), Problem> {
        self.saving.clear();
        self.committed = result.map_err(|error| Problem {
            title: "Your settings couldn't be saved",
            text: error.to_string(),
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_made_during_a_save_goes_into_the_next_one() {
        let mut settings = Settings::default();
        settings.change([Change::Desktop(true)]);
        assert_eq!(settings.begin_save(), None);
        settings.loaded(Ok(Preferences::default())).unwrap();
        let first = settings.begin_save().unwrap();
        assert_eq!(first, [Change::Desktop(true)]);
        let displays = vec!["Second".to_owned()];
        settings.change([Change::Displays(displays.clone())]);
        assert_eq!(settings.begin_save(), None);
        assert!(!settings.committed.desktop);
        let chosen = settings.chosen();
        assert!(chosen.desktop && chosen.monitors == displays);

        let mut file = Preferences::default();
        file.apply(&first);
        settings.saved(Ok(file)).unwrap();
        assert!(settings.committed.desktop);
        assert_eq!(
            settings.begin_save(),
            Some(vec![Change::Displays(displays)])
        );
    }

    #[test]
    fn a_failed_save_keeps_the_saved_choices() {
        let mut settings = Settings::default();
        settings.loaded(Ok(Preferences::default())).unwrap();
        settings.change([Change::Desktop(true)]);
        settings.begin_save().unwrap();
        assert!(
            settings
                .saved(Err(std::io::Error::other("write failed")))
                .is_err()
        );
        assert_eq!(settings.chosen(), Preferences::default());
        assert_eq!(settings.begin_save(), None);
    }
}
