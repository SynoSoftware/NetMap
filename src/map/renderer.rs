// Ported from TinyTorrent2 MapRenderer.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use super::{
    Frame, Prepared,
    model::{Destination, DestinationKey},
    viewport::Viewport,
};
use extent::Extent;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::D2DERR_RECREATE_TARGET,
    Graphics::{
        Direct2D::{Common::D2D_RECT_F, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE},
        Dxgi::{DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET},
        Gdi::InvalidateRect,
    },
};
use windows::{Win32::Foundation::HWND, core::Result};
use windows_numerics::Vector2;

mod activity;
mod device;
mod extent;
mod guides;
mod marks;
mod outlines;
mod picture;
mod routes;
mod speeds;
mod traffic;

#[derive(Default)]
pub struct Renderer {
    #[cfg(test)]
    window: HWND,
    device: Option<device::Device>,
    targets: HashMap<isize, Target>,
    outlines: Option<outlines::Paths>,
    guides: guides::Guides,
    activity: activity::Activity,
}

#[derive(Default)]
struct Target {
    picture: Option<picture::Picture>,
    outlines: Option<outlines::Outlines>,
    routes: routes::Routes,
    speeds: Option<speeds::Speeds>,
}

// Identities are observed only while these resources remain owned by a live
// renderer. They establish reuse, not lifetime-wide allocation counts.
#[cfg(test)]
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
    pub dots: usize,
}

impl Renderer {
    #[cfg(test)]
    pub(super) fn native_rendering(&self) -> Option<NativeRendering> {
        let target = self.targets.values().next()?;
        let mut value = NativeRendering {
            targets: self.targets.len(),
            shapes: Vec::new(),
            fills: Vec::new(),
            strokes: Vec::new(),
            fill_window: [0.0; 4],
            detail: 0.0,
            guides: Vec::new(),
            route_strokes: Vec::new(),
            glow: 0,
            dots: 0,
        };
        if let Some(outlines) = &target.outlines {
            outlines.native_rendering(&mut value);
        }
        target.routes.native_rendering(&mut value);
        Some(value)
    }

    #[cfg(test)]
    pub(super) fn native_image(&self, path: &std::path::Path) -> Result<()> {
        let observations = self
            .device
            .as_ref()
            .and_then(|device| device.observations.as_ref())
            .ok_or_else(|| {
                windows::core::Error::new(
                    windows::Win32::Foundation::E_FAIL,
                    "Native image requires an observed live map target",
                )
            })?;
        let mut capture = observations.capture.borrow_mut();
        if capture.is_some() {
            return Err(windows::core::Error::new(
                windows::Win32::Foundation::E_FAIL,
                "Native image request is already armed",
            ));
        }
        observations.captured.set(None);
        *capture = Some(path.to_path_buf());
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn observe_presentations(
        &mut self,
        observations: std::rc::Rc<super::Presentations>,
    ) -> Result<()> {
        let device = self.device.as_mut().ok_or_else(|| {
            windows::core::Error::new(
                windows::Win32::Foundation::E_FAIL,
                "Native check requires an attached map device",
            )
        })?;
        device.observations = Some(observations);
        Ok(())
    }

    #[cfg(test)]
    pub fn hit(&self, view: &Viewport, position: Vector2) -> Option<DestinationKey> {
        self.hit_target(self.window, view, position)
    }

    pub fn hit_target(
        &self,
        window: HWND,
        view: &Viewport,
        position: Vector2,
    ) -> Option<DestinationKey> {
        self.targets
            .get(&(window.0 as isize))?
            .routes
            .hit(view, position)
    }

    pub fn graphics_mode(&self) -> &'static str {
        self.device
            .as_ref()
            .map_or("Graphics recovering", |device| device.mode)
    }

    #[cfg(test)]
    pub fn new(window: HWND) -> Result<Self> {
        let mut renderer = Self {
            window,
            ..Self::default()
        };
        renderer.attach(window)?;
        Ok(renderer)
    }

    pub fn attach(&mut self, window: HWND) -> Result<()> {
        if self.device.is_none() {
            self.device = Some(device::Device::new()?);
        }
        self.device.as_mut().unwrap().attach(window)?;
        self.targets.entry(window.0 as isize).or_default();
        Ok(())
    }

    pub fn retain_targets(&mut self, mut keep: impl FnMut(HWND) -> bool) -> bool {
        let count = self.targets.len();
        self.targets.retain(|&key, _| keep(HWND(key as _)));
        let removed = count != self.targets.len();
        if removed && let Some(device) = &mut self.device {
            device.retain_targets(|window| self.targets.contains_key(&(window.0 as isize)));
        }
        if self.targets.is_empty() {
            self.outlines = None;
            self.guides = guides::Guides::default();
            self.device = None;
        }
        removed
    }

    pub fn trim(&self) {
        if let Some(device) = &self.device {
            device.trim();
        }
    }

    #[cfg(test)]
    pub fn paint(
        &mut self,
        prepared: &Prepared,
        width: u32,
        height: u32,
        dpi: u32,
    ) -> Result<Frame> {
        self.paint_target(self.window, prepared, width, height, dpi)
    }

    pub fn paint_target(
        &mut self,
        window: HWND,
        prepared: &Prepared,
        width: u32,
        height: u32,
        dpi: u32,
    ) -> Result<Frame> {
        if width == 0 || height == 0 {
            return Ok(Frame::Idle);
        }
        let established = self.device.is_some();
        let result = self.draw(window, prepared, width, height, dpi);
        if let Err(error) = &result
            && established
            && [
                D2DERR_RECREATE_TARGET,
                DXGI_ERROR_DEVICE_REMOVED,
                DXGI_ERROR_DEVICE_RESET,
                DXGI_ERROR_DEVICE_HUNG,
            ]
            .contains(&error.code())
        {
            let windows: Vec<_> = self.targets.keys().copied().collect();
            // Every target and retained realization depends on this device.
            // Release all old chains before recreating any on these HWNDs.
            self.outlines = None;
            self.guides = guides::Guides::default();
            self.targets.clear();
            self.device = None;
            for window in windows {
                // SAFETY: Invalidating is asynchronous; retired HWNDs are harmless.
                // Idle targets also need a frame on the replacement shared device.
                unsafe {
                    let _ = InvalidateRect(Some(HWND(window as _)), None, false);
                }
            }
            return Ok(Frame::Again);
        }
        result
    }

    fn draw(
        &mut self,
        window: HWND,
        prepared: &Prepared,
        width: u32,
        height: u32,
        dpi: u32,
    ) -> Result<Frame> {
        self.attach(window)?;
        let target = self.targets.get_mut(&(window.0 as isize)).unwrap();
        let device = self.device.as_mut().unwrap();
        #[cfg(test)]
        let capture = device
            .observations
            .as_ref()
            .is_some_and(|observations| observations.capture.borrow().is_some());
        #[cfg(test)]
        if let Some(observations) = &device.observations {
            observations.pulses.borrow_mut().clear();
        }
        device.apply_appearance(prepared.appearance);
        if device.select(window, width, height, dpi)? {
            // Borders are widened for one pixel size. The first drawing of new
            // outlines makes all that show, so no border goes missing.
            target.outlines = None;
            target.routes.invalidate_dpi();
        }
        if let Some(world) = &prepared.world
            && self
                .outlines
                .as_ref()
                .is_none_or(|outlines| !outlines.matches(world, prepared.viewport.meridian))
        {
            self.outlines = Some(outlines::Paths::new(
                world.clone(),
                prepared.viewport.meridian,
            ));
            for target in self.targets.values_mut() {
                target.outlines = None;
                target.picture = None;
            }
        }
        let target = self.targets.get_mut(&(window.0 as isize)).unwrap();
        let now = Instant::now();
        // The dots and the highlights follow the capture clock, also when a
        // presentation is delayed or resumed.
        let clock = prepared.model.traffic.map_or(now, |sample| {
            sample.sampled + prepared.now.saturating_sub(sample.window.end)
        });
        let mut budget = Budget::new(Duration::from_millis(6));
        let view = prepared.viewport;
        let drawable = view.view_scale() > 0.0;
        let mut next = prepared.rest;
        let mut redraw = None;
        if drawable {
            let size = (width, height, dpi);
            if target
                .picture
                .as_ref()
                .is_none_or(|picture| picture.size != size)
            {
                target.picture = Some(picture::Picture::new(device, size)?);
            }
            let picture = target.picture.as_mut().unwrap();
            let raster = picture.raster(&view);
            let static_marks = prepared.appearance.static_marks();
            let visibility = Visibility::new(prepared);
            self.guides.update(prepared.origin, view.meridian);
            self.activity.accept(&prepared.model, static_marks, now);
            target.routes.prepare_marks(device)?;
            target.routes.arrange(
                device,
                &self.activity,
                prepared,
                &visibility,
                &mut self.guides,
                clock,
            )?;
            next = [
                next,
                visibility.next,
                self.activity.next(now),
                target.routes.next(&view, clock),
            ]
            .into_iter()
            .flatten()
            .min();
            let facts = picture::Facts {
                appearance: prepared.appearance,
                activity: self.activity.revision,
                selected: prepared.inspection.selected.clone(),
                countries: self
                    .activity
                    .countries
                    .iter()
                    .map(|country| visibility.groups[country.group])
                    .collect(),
                routes: target.routes.routes.clone(),
            };
            let moving = prepared.rest.is_some();
            let outlines = target.outlines.get_or_insert_with(outlines::Outlines::new);
            let mut kept = picture.shows(&view, &facts, moving);
            if kept && (outlines.stale() || target.routes.stale()) {
                outlines.restroke(device, &view, &mut budget)?;
                target.routes.restyle(device, &view, &mut budget)?;
                kept = outlines.stale() || target.routes.stale();
            }
            if !kept {
                if let Some(paths) = &mut self.outlines {
                    outlines.prepare(device, paths, &raster, moving, &mut budget)?;
                }
                target.routes.prepare(
                    device,
                    &self.activity,
                    prepared,
                    &raster,
                    &mut self.guides,
                    &mut budget,
                )?;
                redraw = Some(picture::Drawn {
                    view,
                    facts,
                    unfinished: budget.pending,
                    waits: budget.waits,
                });
            }
            budget.pending |= outlines.stale() || target.routes.stale();
        }
        if target.speeds.is_none() {
            target.speeds = Some(speeds::Speeds::new(device)?);
        }
        target.speeds.as_mut().unwrap().prepare(prepared)?;
        device.begin(prepared.appearance);
        let drawing = (|| -> Result<()> {
            if drawable {
                let paths = self.outlines.as_ref();
                target.draw_map(device, paths, &self.activity, prepared, redraw, clock)?;
            }
            target.speeds.as_ref().unwrap().draw(device, prepared);
            Ok(())
        })();
        let ended = device.end();
        #[cfg(test)]
        if drawing.is_ok()
            && ended.is_ok()
            && let Some(observations) = &device.observations
        {
            let frame = super::PresentedFrame {
                target: window,
                revision: prepared.revision,
                at: prepared.now,
                model: std::sync::Arc::as_ptr(&prepared.model) as usize,
            };
            observations.latest.set(Some(frame));
            if capture {
                observations.captured.set(Some(frame));
            }
        }
        drawing.and(ended)?;
        Ok(if budget.pending {
            Frame::Again
        } else {
            next.map_or(Frame::Idle, Frame::After)
        })
    }
}

impl Target {
    fn draw_map(
        &mut self,
        device: &device::Device,
        paths: Option<&outlines::Paths>,
        activity: &activity::Activity,
        prepared: &Prepared,
        redraw: Option<picture::Drawn>,
        clock: Instant,
    ) -> Result<()> {
        let view = &prepared.viewport;
        let picture = self.picture.as_mut().unwrap();
        if let Some(drawn) = redraw {
            let raster = picture.raster(view);
            let colors = prepared.appearance.colors();
            let mut tints = HashMap::new();
            if !device.contrast {
                for (country, opacity) in activity.countries.iter().zip(&drawn.facts.countries) {
                    let amount = if country.active {
                        0.1 + 0.35 * country.strength.shown
                    } else {
                        0.08
                    };
                    let tint = outlines::blend(colors.land, colors.download, amount * opacity);
                    tints.insert(country.code.as_ref(), tint);
                }
            }
            device.draw_into(&picture.land, || {
                if let (Some(paths), Some(outlines)) = (paths, &self.outlines) {
                    outlines.draw(device, &paths.world, &raster, colors.land, &tints);
                }
                Ok(())
            })?;
            device.draw_into(&picture.arcs, || {
                self.routes.draw_arcs(device, activity, prepared, &raster)
            })?;
            picture.finish(drawn);
        }
        // The picture repeats the map beyond one turn of longitude for a moving
        // view. The window shows one turn around its center.
        let turn = 180.0 * view.axis_scale().X;
        // SAFETY: BeginDraw is live, and the clip is popped before returning.
        unsafe {
            device.context.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: view.offset.X - turn,
                    top: 0.0,
                    right: view.offset.X + turn,
                    bottom: view.size.Y,
                },
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
        picture.draw(device, &picture.land, view);
        let lights = self.routes.draw_lights(device, prepared);
        picture.draw(device, &picture.arcs, view);
        // SAFETY: This pops the clip pushed above.
        unsafe {
            device.context.PopAxisAlignedClip();
        }
        lights?;
        self.routes.draw_dots(device, prepared, clock)
    }
}

/// How clearly each group shows: fully while it has traffic, and otherwise as
/// its establishment highlight fades.
struct Visibility {
    groups: Vec<f32>,
    /// The time until one of them changes.
    next: Option<Duration>,
}

impl Visibility {
    fn new(prepared: &Prepared) -> Self {
        let now = prepared.now;
        let static_marks = prepared.appearance.static_marks();
        let mut next: Option<Duration> = None;
        let groups = prepared
            .model
            .groups
            .iter()
            .map(|group| {
                if group.active > 0 {
                    return 1.0;
                }
                let Some(highlight) = prepared.highlight else {
                    return 0.0;
                };
                let deadline = highlight.deadline(group.introduced, now, static_marks);
                let Some(deadline) = deadline else {
                    return 0.0;
                };
                let mut wait = deadline.saturating_sub(now);
                let mut seen = now;
                if !static_marks {
                    // Each step redraws the picture, so all groups fade at the
                    // same steps.
                    let step = (highlight.fade / 32).max(Duration::from_millis(33));
                    let into = (now.as_nanos() % step.as_nanos()) as u64;
                    let into = Duration::from_nanos(into);
                    seen = now - into;
                    if now >= group.introduced.saturating_add(highlight.bright) {
                        wait = wait.min(step - into);
                    }
                }
                next = Some(next.map_or(wait, |next| next.min(wait)));
                highlight.opacity(group.introduced, seen, static_marks)
            })
            .collect();
        Self { groups, next }
    }

    fn of(&self, destination: &Destination) -> f32 {
        destination
            .members()
            .map(|member| self.groups[member.group])
            .fold(0.0, f32::max)
    }
}

/// The part of the map that a view shows, with room for a border's width.
fn visible(view: &Viewport) -> Extent {
    Extent {
        low: view.to_map(Vector2::zero()),
        high: view.to_map(view.size),
    }
    .grown(Vector2::new(2.0, 2.0) / view.axis_scale())
}

/// The time one frame may spend on rebuilding what it can already draw.
struct Budget {
    until: Option<Instant>,
    /// Whether it refused work, so another frame must continue.
    pending: bool,
    /// Whether work waits for the view to rest.
    waits: bool,
}

fn strength(rate: f64) -> f32 {
    ((1.0 + rate / 1024.0).ln() / (1.0_f64 + 5.0 * 1024.0).ln()).clamp(0.0, 1.0) as f32
}

impl Budget {
    fn new(time: Duration) -> Self {
        Self {
            until: Instant::now().checked_add(time),
            pending: false,
            waits: false,
        }
    }

    fn lasts(&self) -> bool {
        self.until.is_none_or(|until| Instant::now() < until)
    }

    fn allows(&mut self) -> bool {
        self.pending |= !self.lasts();
        !self.pending
    }
}

#[cfg(test)]
mod resource_checks;
#[cfg(test)]
mod tests;
