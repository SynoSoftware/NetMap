//! What the native checks read from a live map and ask of it.

use super::{Map, NativeRendering};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};
use windows::{
    Win32::Foundation::{E_FAIL, HWND},
    core::{Error, Result},
};

#[derive(Default)]
pub(crate) struct Presentations {
    pub returned: Cell<Option<Instant>>,
    pub attempts: Cell<u64>,
    pub latest: Cell<Option<PresentedFrame>>,
    pub capture: RefCell<Option<PathBuf>>,
    pub captured: Cell<Option<PresentedFrame>>,
}

#[derive(Clone, Copy)]
pub(crate) struct PresentedFrame {
    pub target: HWND,
    pub revision: u64,
    pub at: Duration,
    pub model: usize,
}

fn unattached() -> Error {
    Error::new(E_FAIL, "Native check requires an attached map renderer")
}

impl Map {
    pub(crate) fn native_revision(&self) -> u64 {
        self.state.borrow().revision
    }

    pub(crate) fn native_rendering(&self) -> Option<NativeRendering> {
        self.renderer.borrow().as_ref()?.native_rendering()
    }

    pub(crate) fn native_image(&self, path: &Path) -> Result<()> {
        let renderer = self.renderer.borrow();
        renderer.as_ref().ok_or_else(unattached)?.native_image(path)
    }

    pub(crate) fn observe_presentations(&self) -> Result<Rc<Presentations>> {
        let target = self.target.get().ok_or_else(unattached)?;
        let observations = Rc::new(Presentations::default());
        self.with_renderer(|renderer| {
            renderer.attach(target)?;
            renderer.observe_presentations(Rc::clone(&observations))
        })?
        .ok_or_else(unattached)?;
        Ok(observations)
    }

    pub fn attached(&self) -> bool {
        self.target.get().is_some() && self.renderer.borrow().is_some()
    }
}
