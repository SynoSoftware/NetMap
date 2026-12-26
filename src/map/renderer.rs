// Ported from TinyTorrent2 MapRenderer.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use super::{
    Frame, PixelSize, Prepared,
    model::{Destination, DestinationKey},
    viewport::Viewport,
};
use crate::geography::Point;
use extent::Extent;
use std::{
    collections::{HashMap, hash_map::Entry},
    sync::Arc,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::D2DERR_RECREATE_TARGET,
    Graphics::{
        Direct2D::ID2D1SolidColorBrush,
        Dxgi::{DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET},
        Gdi::InvalidateRect,
    },
};
use windows::{Win32::Foundation::HWND, core::Result};
use windows_numerics::Vector2;

mod activity;
mod device;
mod dots;
mod extent;
mod guides;
mod marks;
mod outlines;
mod picture;
mod routes;
mod speeds;

/// How long the map takes to show a new sample while it glides.
const GLIDE: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct Renderer {
    #[cfg(test)]
    window: HWND,
    device: Option<device::Device>,
    targets: HashMap<isize, Target>,
    outlines: Option<outlines::Paths>,
    guides: guides::Guides,
    activity: activity::Activity,
    /// The origin and meridian that the paths, guides and arcs are made for.
    origin: Option<Point>,
    meridian: f32,
}

/// What one window draws with.
struct Target {
    picture: Option<picture::Picture>,
    outlines: outlines::Outlines,
    routes: routes::Routes,
    /// Draws the origin, the pointed arcs and the High Contrast arcs.
    ink: ID2D1SolidColorBrush,
    speeds: speeds::Speeds,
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
    pub lights: usize,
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
            lights: 0,
        };
        target.outlines.native_rendering(&mut value);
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
        if let Entry::Vacant(place) = self.targets.entry(window.0 as isize) {
            let device = self.device.as_mut().unwrap();
            let target = Target::new(device)?;
            device.attach(window)?;
            place.insert(target);
        }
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
            self.release_device();
            self.activity = activity::Activity::default();
        }
        removed
    }

    /// Releases the device after everything that was made from it, so new chains
    /// can be made for the same windows.
    fn release_device(&mut self) {
        self.outlines = None;
        self.guides = guides::Guides::default();
        self.targets.clear();
        self.device = None;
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
        self.paint_target(self.window, prepared, PixelSize { width, height, dpi })
    }

    pub fn paint_target(
        &mut self,
        window: HWND,
        prepared: &Prepared,
        size: PixelSize,
    ) -> Result<Frame> {
        if size.width == 0 || size.height == 0 {
            return Ok(Frame::Idle);
        }
        let established = self.device.is_some();
        let result = self.draw(window, prepared, size);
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
            self.release_device();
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

    fn draw(&mut self, window: HWND, prepared: &Prepared, size: PixelSize) -> Result<Frame> {
        self.attach(window)?;
        let key = window.0 as isize;
        let target = self.targets.get_mut(&key).unwrap();
        let device = self.device.as_mut().unwrap();
        #[cfg(test)]
        let capture = device
            .observations
            .as_ref()
            .is_some_and(|observations| observations.capture.borrow().is_some());
        if device.select(window, size)? {
            // Borders are widened for one pixel size. The first drawing of new
            // outlines makes all that show, so no border goes missing.
            target.outlines.clear();
            target.routes.invalidate_dpi();
        }
        self.drop_outdated(prepared);

        let mut budget = Budget::new(Duration::from_millis(6));
        let drawable = prepared.viewport.view_scale() > 0.0;
        let mut next = prepared.rest;
        let mut redraw = None;
        let mut dots = None;
        if drawable {
            let visibility = Visibility::new(prepared);
            let (sprites, lights_glide) = self.advance(window, prepared, &visibility)?;
            dots = sprites;
            redraw = self.prepare_picture(window, prepared, &visibility, size, &mut budget)?;
            let target = &self.targets[&key];
            budget.pending |= target.stale();
            let picture = target.picture.as_ref().unwrap();
            let glides = lights_glide || picture.gliding(prepared.now).is_some();
            let moves = (dots.is_some() || glides).then_some(dots::FRAME);
            next = [next, visibility.next, moves].into_iter().flatten().min();
        }

        let target = self.targets.get_mut(&key).unwrap();
        let device = self.device.as_ref().unwrap();
        device.begin(prepared.appearance);
        let drawing = (|| -> Result<()> {
            if drawable {
                let paths = self.outlines.as_ref();
                let dots = dots.unwrap_or_default();
                target.draw_map(device, paths, &self.activity, prepared, redraw, &dots)?;
            }
            target.speeds.draw(device, prepared)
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
                model: Arc::as_ptr(&prepared.model) as usize,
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

    /// Drops what every window made for another world, origin or meridian.
    fn drop_outdated(&mut self, prepared: &Prepared) {
        let meridian = prepared.viewport.meridian;
        if self.meridian != meridian {
            self.outlines = None;
        }
        if self.origin != prepared.origin || self.meridian != meridian {
            self.origin = prepared.origin;
            self.meridian = meridian;
            self.guides = guides::Guides::default();
            for target in self.targets.values_mut() {
                target.routes.clear_paints();
                target.picture = None;
            }
        }
        if let Some(world) = &prepared.world
            && self
                .outlines
                .as_ref()
                .is_none_or(|paths| !Arc::ptr_eq(&paths.world, world))
        {
            self.outlines = Some(outlines::Paths::new(Arc::clone(world), meridian));
            for target in self.targets.values_mut() {
                target.outlines.clear();
                target.picture = None;
            }
        }
    }

    /// Takes the current places and traffic, and moves the window's lights and
    /// dots on. Returns the dots, and whether some lights still change.
    fn advance(
        &mut self,
        window: HWND,
        prepared: &Prepared,
        visibility: &Visibility,
    ) -> Result<(Option<Vec<marks::Sprite>>, bool)> {
        let device = self.device.as_ref().unwrap();
        let routes = &mut self.targets.get_mut(&(window.0 as isize)).unwrap().routes;
        self.guides.sweep();
        self.activity.accept(&prepared.model);
        routes.prepare_marks(device)?;
        routes.arrange(
            device,
            &self.activity,
            prepared,
            visibility,
            &mut self.guides,
        )?;
        let passed = routes.advance(prepared.now);
        // How much of a whole change this frame may show.
        let step = if prepared.glides() {
            passed.div_duration_f32(GLIDE)
        } else {
            1.0
        };
        let lights_glide = routes.glide_lights(step);
        let dots = match prepared.dots {
            Some(speed) => routes.dots(&self.activity, prepared, speed, passed, step),
            None => {
                routes.stop_dots();
                None
            }
        };
        Ok((dots, lights_glide))
    }

    /// Makes what a new drawing of the window's picture needs. Returns none
    /// while the kept picture still shows.
    fn prepare_picture(
        &mut self,
        window: HWND,
        prepared: &Prepared,
        visibility: &Visibility,
        size: PixelSize,
        budget: &mut Budget,
    ) -> Result<Option<picture::Drawn>> {
        let device = self.device.as_ref().unwrap();
        let target = self.targets.get_mut(&(window.0 as isize)).unwrap();
        let view = prepared.viewport;
        let moving = prepared.rest.is_some();
        let facts = picture::Facts {
            appearance: prepared.appearance,
            arrangement: self.activity.arrangement,
            countries: self
                .activity
                .countries
                .iter()
                .map(|country| {
                    let amount = if country.active {
                        0.1 + 0.35 * country.strength
                    } else {
                        0.08
                    };
                    amount * visibility.groups[country.group]
                })
                .collect(),
            arcs: target.routes.arcs.clone(),
        };
        if target
            .picture
            .as_ref()
            .is_none_or(|picture| picture.size != size)
        {
            target.picture = Some(picture::Picture::new(device, size)?);
        }
        if target
            .picture
            .as_ref()
            .is_some_and(|picture| picture.shows(&view, &facts, moving))
        {
            if !target.stale() {
                return Ok(None);
            }
            // The picture is drawn again once, when no stroke is stale.
            target.outlines.restroke(device, &view, budget)?;
            target.routes.restyle(device, &view, moving, budget)?;
            if target.stale() {
                return Ok(None);
            }
        }
        let picture = target.picture.as_mut().unwrap();
        let raster = picture.raster(&view);
        if let Some(paths) = &mut self.outlines {
            target
                .outlines
                .prepare(device, paths, &raster, moving, budget)?;
        }
        target.routes.prepare(
            device,
            &self.activity,
            prepared,
            &raster,
            &mut self.guides,
            budget,
        )?;
        if prepared.glides() {
            picture.keep_earlier(device, &view, &facts, prepared.now)?;
        } else {
            picture.drop_earlier();
        }
        Ok(Some(picture::Drawn {
            view,
            facts,
            unfinished: budget.pending,
            waits: budget.waits,
        }))
    }
}

impl Target {
    fn new(device: &device::Device) -> Result<Self> {
        let color = super::Palette::default().ink;
        Ok(Self {
            picture: None,
            outlines: outlines::Outlines::new(device)?,
            routes: routes::Routes::default(),
            // SAFETY: The brush stays on this render thread, with its device.
            ink: unsafe { device.context.CreateSolidColorBrush(&color, None)? },
            speeds: speeds::Speeds::new(device)?,
        })
    }

    /// Whether some drawn strokes were made for another scale or width.
    fn stale(&self) -> bool {
        self.outlines.stale() || self.routes.stale()
    }

    fn draw_map(
        &mut self,
        device: &device::Device,
        paths: Option<&outlines::Paths>,
        activity: &activity::Activity,
        prepared: &Prepared,
        redraw: Option<picture::Drawn>,
        dots: &[marks::Sprite],
    ) -> Result<()> {
        let view = &prepared.viewport;
        let colors = prepared.appearance.colors();
        let ink = &self.ink;
        // SAFETY: The brush belongs to this render thread's device.
        unsafe { ink.SetColor(&colors.ink) };
        let picture = self.picture.as_mut().unwrap();
        if let Some(drawn) = redraw {
            let raster = picture.raster(view);
            let mut tints = HashMap::new();
            if prepared.appearance.contrast.is_none() {
                for (country, &amount) in activity.countries.iter().zip(&drawn.facts.countries) {
                    let tint = outlines::blend(colors.land, colors.download, amount);
                    tints.insert(country.code.as_ref(), tint);
                }
            }
            device.draw_into(&picture.land, || {
                if let Some(paths) = paths {
                    self.outlines
                        .draw(device, &paths.world, &raster, prepared.appearance, &tints);
                }
                Ok(())
            })?;
            device.draw_into(&picture.arcs, || {
                self.routes
                    .draw_arcs(device, activity, prepared, &raster, ink)
            })?;
            picture.finish(drawn);
        }
        picture.draw_land(device, view);
        self.routes.draw_lights(device, prepared, ink)?;
        picture.draw_arcs(device, view, prepared.now);
        self.routes.draw_dots(device, dots)?;
        self.routes.draw_pointed(device, prepared, ink);
        Ok(())
    }
}

/// How clearly each group shows: fully while it has traffic, and otherwise as
/// its establishment highlight fades. It decides which places a person can see,
/// point at and step through.
pub(super) struct Visibility {
    groups: Vec<f32>,
    /// The time until one of them changes.
    next: Option<Duration>,
}

impl Visibility {
    pub fn new(prepared: &Prepared) -> Self {
        let now = prepared.now;
        let static_marks = prepared.appearance.static_marks();
        // Each step redraws the picture, so all groups fade at the same steps.
        // It moves with each sample, so one drawing shows both. Samples are at
        // most about three steps apart, and it moves by itself when they stop.
        let step = prepared
            .highlight
            .map_or(Duration::ZERO, |highlight| highlight.fade / 10)
            .max(Duration::from_millis(33));
        let sampled = prepared.model.sampled.min(now);
        let since = now - sampled;
        let late = since >= 4 * step;
        let into = Duration::from_nanos((since.as_nanos() % step.as_nanos()) as u64);
        let seen = if late { now - into } else { sampled };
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
                let shown = if static_marks { now } else { seen };
                let Some(deadline) = highlight.deadline(group.introduced, shown, static_marks)
                else {
                    return 0.0;
                };
                let wait = if static_marks {
                    deadline - now
                } else if late {
                    step - into
                } else {
                    4 * step - since
                };
                next = Some(next.map_or(wait, |next| next.min(wait)));
                highlight.opacity(group.introduced, shown, static_marks)
            })
            .collect();
        Self { groups, next }
    }

    pub fn of(&self, destination: &Destination) -> f32 {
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
