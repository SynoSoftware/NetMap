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
mod texts;
#[cfg(test)]
pub(crate) use native_checks::NativeRendering;

/// How long the map takes to show a new sample while it glides.
const GLIDE: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct Renderer {
    #[cfg(test)]
    window: HWND,
    live: Option<Live>,
    /// Every window shows it. It starts again when no device is left.
    activity: activity::Activity,
}

/// The device and everything that was made from it.
struct Live {
    targets: HashMap<isize, Target>,
    outlines: Option<outlines::Paths>,
    guides: guides::Guides,
    /// The origin and meridian that the paths, guides and arcs are made for.
    origin: Option<Point>,
    meridian: f32,
    // The last field, because it must go after everything made from it. New
    // chains can then be made for the same windows.
    device: device::Device,
}

/// What one window draws with.
struct Target {
    picture: Option<picture::Picture>,
    outlines: outlines::Outlines,
    routes: routes::Routes,
    /// Draws the origin, the pointed arcs and the High Contrast arcs.
    ink: ID2D1SolidColorBrush,
    texts: texts::Texts,
}

impl Renderer {
    pub fn hit_target(
        &self,
        window: HWND,
        view: &Viewport,
        position: Vector2,
    ) -> Option<DestinationKey> {
        self.live
            .as_ref()?
            .targets
            .get(&(window.0 as isize))?
            .routes
            .hit(view, position)
    }

    pub fn retain_targets(&mut self, keep: impl FnMut(HWND) -> bool) -> bool {
        let live = self.live.as_mut();
        let removed = live.is_some_and(|live| live.retain_targets(keep));
        // A first window that failed to attach also leaves a device without targets.
        let live = self.live.as_ref();
        if live.is_none_or(|live| live.targets.is_empty()) {
            self.live = None;
            self.activity = activity::Activity::default();
        }
        removed
    }

    pub fn trim(&self) {
        if let Some(live) = &self.live {
            live.device.trim();
        }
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
        let established = self.live.is_some();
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
            && let Some(lost) = self.live.take()
        {
            let windows: Vec<_> = lost.targets.keys().copied().collect();
            drop(lost);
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
        let live = Live::attach(&mut self.live, window)?;
        live.draw(&mut self.activity, window, prepared, size)
    }
}

impl Live {
    fn new() -> Result<Self> {
        Ok(Self {
            targets: HashMap::new(),
            outlines: None,
            guides: guides::Guides::default(),
            origin: None,
            meridian: 0.0,
            device: device::Device::new()?,
        })
    }

    /// Makes the device and the window's target, unless they exist.
    fn attach(slot: &mut Option<Self>, window: HWND) -> Result<&mut Self> {
        if slot.is_none() {
            *slot = Some(Self::new()?);
        }
        let live = slot.as_mut().unwrap();
        if let Entry::Vacant(place) = live.targets.entry(window.0 as isize) {
            let target = Target::new(&live.device)?;
            live.device.attach(window)?;
            place.insert(target);
        }
        Ok(live)
    }

    fn retain_targets(&mut self, mut keep: impl FnMut(HWND) -> bool) -> bool {
        let count = self.targets.len();
        self.targets.retain(|&key, _| keep(HWND(key as _)));
        let removed = count != self.targets.len();
        if removed {
            self.device
                .retain_targets(|window| self.targets.contains_key(&(window.0 as isize)));
        }
        removed
    }

    fn draw(
        &mut self,
        activity: &mut activity::Activity,
        window: HWND,
        prepared: &Prepared,
        size: PixelSize,
    ) -> Result<Frame> {
        let key = window.0 as isize;
        let target = self.targets.get_mut(&key).unwrap();
        let device = &mut self.device;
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
            let (sprites, lights_glide) = self.advance(activity, window, prepared, &visibility)?;
            dots = sprites;
            redraw =
                self.prepare_picture(activity, window, prepared, &visibility, size, &mut budget)?;
            let target = &self.targets[&key];
            budget.pending |= target.stale();
            let picture = target.picture.as_ref().unwrap();
            let glides = lights_glide || picture.gliding(prepared.now).is_some();
            let moves = (dots.is_some() || glides).then_some(dots::FRAME);
            next = [next, visibility.next, moves].into_iter().flatten().min();
        }

        let target = self.targets.get_mut(&key).unwrap();
        let device = &self.device;
        device.begin(prepared.appearance);
        let drawing = (|| -> Result<()> {
            if drawable {
                let paths = self.outlines.as_ref();
                let dots = dots.unwrap_or_default();
                target.draw_map(device, paths, activity, prepared, redraw, &dots)?;
            }
            target.texts.draw(device, prepared)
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
        activity: &mut activity::Activity,
        window: HWND,
        prepared: &Prepared,
        visibility: &Visibility,
    ) -> Result<(Option<Vec<marks::Sprite>>, bool)> {
        let device = &self.device;
        let routes = &mut self.targets.get_mut(&(window.0 as isize)).unwrap().routes;
        self.guides.sweep();
        activity.accept(&prepared.model);
        routes.prepare_marks(device)?;
        routes.arrange(device, activity, prepared, visibility, &mut self.guides)?;
        let passed = routes.advance(prepared.now);
        // How much of a whole change this frame may show.
        let step = if prepared.glides() {
            passed.div_duration_f32(GLIDE)
        } else {
            1.0
        };
        let lights_glide = routes.glide_lights(step);
        let dots = match prepared.dots {
            Some(speed) => routes.dots(activity, prepared, speed, passed, step),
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
        activity: &activity::Activity,
        window: HWND,
        prepared: &Prepared,
        visibility: &Visibility,
        size: PixelSize,
        budget: &mut Budget,
    ) -> Result<Option<picture::Drawn>> {
        let device = &self.device;
        let target = self.targets.get_mut(&(window.0 as isize)).unwrap();
        let view = prepared.viewport;
        let moving = prepared.rest.is_some();
        let facts = picture::Facts {
            appearance: prepared.appearance,
            arrangement: activity.arrangement,
            countries: activity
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
            target
                .routes
                .restyle(device, activity, &view, moving, budget)?;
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
            activity,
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
            texts: texts::Texts::new(device)?,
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
        let next_step = if late { step - into } else { 4 * step - since };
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
                } else {
                    // The steps before a group starts to fade change nothing.
                    let fades = group.introduced.saturating_add(highlight.bright);
                    next_step.max(fades.saturating_sub(now))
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
mod native_checks;
#[cfg(test)]
mod resource_checks;
#[cfg(test)]
mod tests;
