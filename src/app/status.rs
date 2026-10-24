use super::{Application, CaptureRequest, City, Phase, settings};
use crate::connections::Rates;

pub(crate) enum Capture {
    Starting,
    RequestingPermission,
    Connecting,
    Complete,
    WarmingUp,
    Restricted,
    Lost,
}

pub(crate) enum Progress {
    Indeterminate,
    Percent(u8),
}

pub(crate) struct Operation {
    pub text: String,
    pub progress: Option<Progress>,
    pub cancellable: bool,
}

pub(crate) struct Summary {
    pub capture: Capture,
    pub rates: Option<Rates>,
    pub observations: usize,
    pub active: usize,
    pub located: Option<(usize, usize)>,
    pub resources: Option<String>,
    pub operation: Option<Operation>,
    pub detail: String,
}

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
        let count = self.exploration_rows.borrow().as_ref()?.len();
        let unmapped = self.map.unlocated();
        Some((count.saturating_sub(unmapped), unmapped))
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

    pub(crate) fn status_bar(&self) -> Summary {
        let settings = self.settings.borrow();
        let usage = self.usage.get();
        let mut resources = Vec::with_capacity(2);
        if settings.committed.show_memory {
            resources.push(usage.memory.map_or_else(
                || "Mem —".into(),
                |bytes| format!("Mem {:.1} MiB", bytes as f64 / 1_048_576.0),
            ));
        }
        if settings.committed.show_cpu {
            resources.push(
                usage
                    .cpu
                    .map_or_else(|| "CPU —".into(), |cpu| format!("CPU {cpu:.1}%")),
            );
        }
        drop(settings);
        let resources = (!resources.is_empty()).then(|| resources.join(" · "));
        let publication = self.connections.borrow();
        let snapshot = publication.as_ref().map(|value| &*value.snapshot);
        let capture = match &*self.capture.borrow() {
            CaptureRequest::Requesting => Capture::RequestingPermission,
            CaptureRequest::Connecting => Capture::Connecting,
            _ => match snapshot.map(|snapshot| snapshot.coverage) {
                None => Capture::Starting,
                Some(crate::connections::Coverage::Complete) => Capture::Complete,
                Some(crate::connections::Coverage::WarmingUp) => Capture::WarmingUp,
                Some(crate::connections::Coverage::Restricted) => Capture::Restricted,
                Some(crate::connections::Coverage::Lost { .. }) => Capture::Lost,
            },
        };
        let located = self.location_counts();
        let operation = match &*self.city.borrow() {
            City::Running { phase, .. } => Some(Operation {
                text: self.city_status().unwrap_or_default(),
                progress: Some(match phase {
                    Phase::Downloading {
                        bytes,
                        total: Some(total),
                    } if *total > 0 => Progress::Percent(
                        (u128::from(*bytes) * 100 / u128::from(*total)).min(100) as u8,
                    ),
                    _ => Progress::Indeterminate,
                }),
                cancellable: self.can_cancel_city(),
            }),
            City::Cancelling { .. } => Some(Operation {
                text: "Cancelling city download…".into(),
                progress: Some(Progress::Indeterminate),
                cancellable: false,
            }),
            City::Failed(error) => Some(Operation {
                text: format!("City data: {error}"),
                progress: None,
                cancellable: false,
            }),
            City::Idle => match &*self.capture.borrow() {
                CaptureRequest::Failed(error) => Some(Operation {
                    text: error.clone(),
                    progress: None,
                    cancellable: false,
                }),
                _ => self
                    .process_action
                    .borrow()
                    .as_ref()
                    .map(|message| Operation {
                        text: message.clone(),
                        progress: None,
                        cancellable: false,
                    }),
            },
        };
        let mut detail = self.status();
        if let Some(resources) = &resources {
            detail.push_str(&format!(" NetMap: {resources}. Memory is private committed memory; CPU is this process's share of all logical processors. Separate collector usage is not included."));
        }
        Summary {
            capture,
            rates: snapshot.and_then(|snapshot| snapshot.rates),
            observations: snapshot.map_or(0, |snapshot| snapshot.observations.len()),
            active: snapshot.map_or(0, |snapshot| snapshot.counts.transferring),
            located,
            resources,
            operation,
            detail,
        }
    }
}
