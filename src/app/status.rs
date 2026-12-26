use super::{Application, CaptureRequest, settings};
use crate::{
    connections::{Coverage, Snapshot},
    geolocation::Availability,
    units,
};

impl Application {
    /// What a screen reader says about the map.
    pub fn status(&self) -> String {
        let mut status = self.connection_status();
        match self.capture.get() {
            CaptureRequest::Requesting { .. } => {
                status.push_str(" Waiting for administrator permission…")
            }
            CaptureRequest::Connecting { .. } => status.push_str(" Starting to measure speeds…"),
            CaptureRequest::Idle => {}
        }
        if self.connections.borrow().is_some() {
            if let Some((located, unlocated)) = self.location_counts() {
                status.push_str(&format!(
                    " {located} on the map, {unlocated} without a location."
                ));
                if let Some(traffic) = self.map.traffic() {
                    status.push_str(&format!(" {traffic}."));
                }
            } else {
                status.push_str(" Finding locations…");
            }
        }
        if let Some(usage) = self.map.usage() {
            status.push_str(&format!(" {usage}."));
        }
        status.push(' ');
        status.push_str(&self.origin_status());
        if let Some(report) = &*self.locations.borrow() {
            match &report.cities {
                Availability::Ready { month, .. } => {
                    status.push_str(&format!(" City data is from {month}."))
                }
                Availability::Failed(error) => {
                    status.push_str(&format!(" City data couldn't be read: {error}"))
                }
                Availability::Missing => {
                    status.push_str(" The map shows countries until city data arrives.")
                }
            }
        }
        if let Some(description) = self.pointed_description() {
            status = format!("{description}. {status}");
        }
        self.cities
            .borrow()
            .status()
            .map(|city| format!("{city}. {status}"))
            .unwrap_or(status)
    }

    /// A failure to read the connections comes before the last numbers, which
    /// no longer change.
    fn connection_status(&self) -> String {
        if let Some(error) = &*self.collection_error.borrow() {
            return format!("The connections couldn't be read: {error}");
        }
        if let Some(error) = &*self.scene_error.borrow() {
            return format!("The map couldn't be updated: {error}");
        }
        if let Some((_, publication)) = &*self.connections.borrow() {
            return measurement(&publication.snapshot);
        }
        if self.world_failed.get() {
            "The map couldn't be loaded.".into()
        } else if self.map.world().is_some() {
            "Looking for connections…".into()
        } else {
            "Loading the map…".into()
        }
    }

    /// The connections on the map and those without a location, while the map
    /// shows the accepted facts.
    fn location_counts(&self) -> Option<(usize, usize)> {
        let connections = self.connections.borrow();
        let (_, publication) = connections.as_ref()?;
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

fn measurement(snapshot: &Snapshot) -> String {
    let mut status = match snapshot.rates {
        Some(rates) => format!(
            "Receiving {}, sending {}.",
            units::rate(rates.received),
            units::rate(rates.sent)
        ),
        None => "Measuring speeds…".into(),
    };
    match snapshot.coverage {
        Coverage::Lost => status += " Some traffic isn't measured.",
        Coverage::Restricted => status += " The traffic of each connection isn't measured.",
        Coverage::WarmingUp | Coverage::Complete => {}
    }
    status += &format!(" {} active.", snapshot.transferring);
    status
}
