use super::{Application, settings};

impl Application {
    pub(super) fn location_counts(&self) -> Option<(usize, usize)> {
        let publication = self.connections.borrow();
        let publication = publication.as_ref()?;
        let key = self.scene.get()?;
        if key.snapshot != std::sync::Arc::as_ptr(&publication.snapshot) as usize
            || self.presented_scene.get() != Some(self.scene_generation.get())
            || !self
                .locations
                .borrow()
                .as_ref()
                .is_some_and(|report| report.version == key.version)
        {
            return None;
        }
        let count = publication.snapshot.observations.len();
        let unmapped = self.map.unlocated();
        Some((count.saturating_sub(unmapped), unmapped))
    }

    /// Whether the person lets Windows show transparency.
    pub fn transparency(&self) -> bool {
        self.palettes.get().transparency
    }

    pub(super) fn apply_theme(&self) -> bool {
        let palettes = self.palettes.get();
        let palette = match self.settings.borrow().committed.theme {
            settings::Theme::System => palettes.system,
            settings::Theme::Light => palettes.light,
            settings::Theme::Dark => palettes.dark,
        };
        let mut appearance = self.map.appearance();
        appearance.palette = palette;
        self.map.set_appearance(appearance)
    }
}
