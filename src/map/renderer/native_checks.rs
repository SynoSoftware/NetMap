//! What the native checks read from a live renderer, and how they draw with one
//! of their own.

use super::*;
use crate::map::Presentations;
use std::{path::Path, rc::Rc};
use windows::{Win32::Foundation::E_FAIL, core::Error};

// Identities are observed only while these resources remain owned by a live
// renderer. They establish reuse, not lifetime-wide allocation counts.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NativeRendering {
    pub targets: usize,
    pub shapes: Vec<usize>,
    pub fills: Vec<usize>,
    pub strokes: Vec<usize>,
    pub fill_window: [f32; 4],
    pub detail: f32,
    pub guides: Vec<(DestinationKey, usize)>,
    pub route_strokes: Vec<usize>,
    pub glow: usize,
    pub lights: usize,
}

impl Renderer {
    pub(crate) fn native_rendering(&self) -> Option<NativeRendering> {
        let targets = &self.live.as_ref()?.targets;
        let target = targets.values().next()?;
        let mut value = NativeRendering {
            targets: targets.len(),
            shapes: Vec::new(),
            fills: Vec::new(),
            strokes: Vec::new(),
            fill_window: [0.0; 4],
            detail: 0.0,
            guides: Vec::new(),
            route_strokes: Vec::new(),
            glow: 0,
            lights: 0,
        };
        target.outlines.native_rendering(&mut value);
        target.routes.native_rendering(&mut value);
        Some(value)
    }

    pub(crate) fn native_image(&self, path: &Path) -> Result<()> {
        let observations = self
            .live
            .as_ref()
            .and_then(|live| live.device.observations.as_ref())
            .ok_or_else(|| {
                Error::new(E_FAIL, "Native image requires an observed live map target")
            })?;
        let mut capture = observations.capture.borrow_mut();
        if capture.is_some() {
            return Err(Error::new(E_FAIL, "Native image request is already armed"));
        }
        observations.captured.set(None);
        *capture = Some(path.to_path_buf());
        Ok(())
    }

    pub(crate) fn observe_presentations(&mut self, observations: Rc<Presentations>) -> Result<()> {
        let live = self
            .live
            .as_mut()
            .ok_or_else(|| Error::new(E_FAIL, "Native check requires an attached map device"))?;
        live.device.observations = Some(observations);
        Ok(())
    }

    pub fn new(window: HWND) -> Result<Self> {
        let mut renderer = Self {
            window,
            ..Self::default()
        };
        renderer.attach(window)?;
        Ok(renderer)
    }

    pub fn attach(&mut self, window: HWND) -> Result<()> {
        Live::attach(&mut self.live, window)?;
        Ok(())
    }

    pub fn paint(
        &mut self,
        prepared: &Prepared,
        width: u32,
        height: u32,
        dpi: u32,
    ) -> Result<Frame> {
        self.paint_target(self.window, prepared, PixelSize { width, height, dpi })
    }

    pub fn hit(&self, view: &Viewport, position: Vector2) -> Option<DestinationKey> {
        self.hit_target(self.window, view, position)
    }
}
