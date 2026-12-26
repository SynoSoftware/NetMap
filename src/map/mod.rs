use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct2D::Common::D2D1_COLOR_F,
            DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory},
        },
    },
    core::{BOOL, PCWSTR, Result, w},
};

use crate::connections::{Highlight, Rates};
use crate::geography::{Point, World};
use navigation::Navigation;
use viewport::Viewport;
use windows_numerics::Vector2;

pub(crate) mod model;
mod navigation;
pub(crate) mod palette;
mod renderer;
pub mod viewport;
pub use navigation::{Capture, Command, Direction, Input};
pub use palette::Palette;
#[cfg(test)]
pub(crate) use renderer::NativeRendering;

#[cfg(test)]
#[derive(Default)]
pub(crate) struct Presentations {
    pub returned: Cell<Option<Instant>>,
    pub attempts: Cell<u64>,
    pub latest: Cell<Option<PresentedFrame>>,
    pub capture: RefCell<Option<std::path::PathBuf>>,
    pub captured: Cell<Option<PresentedFrame>>,
}

#[cfg(test)]
#[derive(Clone, Copy)]
pub(crate) struct PresentedFrame {
    pub target: HWND,
    pub revision: u64,
    pub at: Duration,
    pub model: usize,
}

pub struct Map {
    state: RefCell<State>,
    renderer: RefCell<Option<renderer::Renderer>>,
    target: Cell<Option<HWND>>,
    surfaces: RefCell<HashSet<isize>>,
}

impl Default for Map {
    fn default() -> Self {
        Self {
            state: RefCell::default(),
            renderer: RefCell::new(Some(renderer::Renderer::default())),
            target: Cell::default(),
            surfaces: RefCell::default(),
        }
    }
}

#[derive(Default)]
struct State {
    viewport: Viewport,
    /// The size in DIPs of the desktop that shows the map.
    desktop: Option<Vector2>,
    // When the view last moved, and the scale it last rested at.
    moved: Option<Instant>,
    shown: Vector2,
    navigation: Navigation,
    world: Option<Arc<World>>,
    origin: Option<Point>,
    model: Arc<model::Model>,
    sampled: Option<(Duration, Instant)>,
    highlight: Option<Highlight>,
    appearance: Appearance,
    speeds: Speeds,
    traffic: Option<Traffic>,
    note: Arc<str>,
    usage: Option<Usage>,
    help: Option<Help>,
    hint: Arc<str>,
    dots: Dots,
    dot_speed: DotSpeed,
    revision: u64,
}

// Rebuilding detail or merging places at every step of a zoom or pan would be
// thrown away by the next step, so both wait until the view has stayed this long.
const REST: Duration = Duration::from_millis(250);

impl State {
    /// The time on the collection clock.
    fn now(&self) -> Duration {
        self.sampled.map_or(Duration::ZERO, |(at, sampled)| {
            at.saturating_add(sampled.elapsed())
        })
    }

    /// The view whose scale groups the places. The window and the desktop show
    /// the same places, and opening the window changes none on the desktop.
    fn grouping(&self) -> Viewport {
        let mut view = self.viewport;
        if let Some(size) = self.desktop {
            view.resize(f64::from(size.X), f64::from(size.Y));
        }
        view
    }

    /// The time left until a moving view rests.
    fn rest(&self) -> Option<Duration> {
        REST.checked_sub(self.moved?.elapsed())
            .filter(|left| !left.is_zero())
    }
}

pub struct Prepared {
    pub viewport: Viewport,
    /// The time left until the view rests; none while it does.
    pub rest: Option<Duration>,
    pub world: Option<Arc<World>>,
    pub model: Arc<model::Model>,
    pub origin: Option<Point>,
    pub now: Duration,
    pub highlight: Option<Highlight>,
    /// The place that the pointer or the keys chose.
    pub pointed: Option<model::DestinationKey>,
    pub appearance: Appearance,
    pub speeds: Speeds,
    pub traffic: Option<Traffic>,
    /// Takes the place of the traffic, unless it is empty.
    pub note: Arc<str>,
    /// How busy the processor is; none unless the person asked for it.
    pub usage: Option<Usage>,
    pub help: Option<Help>,
    /// What the map asks or answers; empty for nothing to say.
    pub hint: Arc<str>,
    /// How fast dots move along the lines; none while no dots do.
    pub dots: Option<DotSpeed>,
    revision: u64,
}

impl Prepared {
    /// Whether the map glides from one sample to the next. Only the dots already
    /// draw every frame, and a still map changes once with each sample.
    fn glides(&self) -> bool {
        self.dots.is_some() && !self.appearance.static_marks()
    }
}

pub struct Update {
    pub changed: bool,
    pub capture: Capture,
}

/// The part of the world that the map shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub center: Point,
    pub zoom: f32,
}

/// A window's size in pixels, and its DPI.
#[derive(Clone, Copy, PartialEq)]
struct PixelSize {
    width: u32,
    height: u32,
    dpi: u32,
}

impl PixelSize {
    fn dips(self) -> Vector2 {
        let scale = 96.0 / f64::from(self.dpi.max(1));
        Vector2::new(
            (f64::from(self.width) * scale) as f32,
            (f64::from(self.height) * scale) as f32,
        )
    }
}

pub enum Frame {
    Idle,
    Again,
    After(Duration),
}

/// Where dots move along the lines, the way that their traffic goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dots {
    #[default]
    Off,
    Window,
    Everywhere,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DotSpeed {
    Slow,
    #[default]
    Medium,
    Fast,
}

/// The corner of the map's right side that shows the speeds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpeedCorner {
    Top,
    #[default]
    Bottom,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Speeds {
    pub corner: SpeedCorner,
    pub rates: Option<Rates>,
}

/// The PC's connections, and the countries that they reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Traffic {
    pub connections: usize,
    /// 0 while no location is known.
    pub countries: usize,
}

impl Traffic {
    /// The words that follow the two numbers.
    fn words(self) -> (&'static str, &'static str) {
        let word = |count, one, more| if count == 1 { one } else { more };
        (
            word(self.connections, "connection", "connections"),
            word(self.countries, "country", "countries"),
        )
    }
}

impl std::fmt::Display for Traffic {
    fn fmt(&self, text: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (connections, countries) = self.words();
        write!(text, "{} {connections}", self.connections)?;
        if self.countries > 0 {
            write!(text, " · {} {countries}", self.countries)?;
        }
        Ok(())
    }
}

/// Parts of the time of all logical processors, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Usage {
    pub pc: f64,
    pub netmap: f64,
}

impl std::fmt::Display for Usage {
    fn fmt(&self, text: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (pc, netmap) = (100.0 * self.pc, 100.0 * self.netmap);
        write!(text, "CPU {pc:.0}% · NetMap {netmap:.1}%")
    }
}

/// What the person does now. The help on the map is about that alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Help {
    /// Zooms with the mouse.
    Scroll,
    /// Zooms with the keyboard.
    Keys,
    Drag,
    /// Has the map on the desktop in front, to move it.
    Moving,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Appearance {
    pub palette: Palette,
    pub contrast: Option<(D2D1_COLOR_F, D2D1_COLOR_F)>,
    pub animations: bool,
    /// Whether the window behind the map shows a blur of what lies under it.
    pub translucent: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            palette: Palette::default(),
            contrast: None,
            animations: true,
            translucent: false,
        }
    }
}

impl Appearance {
    pub fn colors(self) -> Palette {
        match self.contrast {
            Some((background, ink)) => Palette {
                background,
                ink,
                land: background,
                edge: ink,
                download: ink,
                upload: ink,
            },
            None if self.translucent => self.palette.translucent(),
            None => self.palette,
        }
    }
    pub fn static_marks(self) -> bool {
        self.contrast.is_some() || !self.animations
    }
}

/// The icon font of Windows 11, or of Windows 10. An icon that NetMap draws must be
/// in both, under the same code.
pub(crate) fn icon_font() -> Result<PCWSTR> {
    let newest = w!("Segoe Fluent Icons");
    let mut fonts = None;
    let mut index = 0;
    let mut installed = BOOL(0);
    // SAFETY: DirectWrite fills the local values, and the collection it returns
    // lives through the search.
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        factory.GetSystemFontCollection(&mut fonts, false)?;
        if let Some(fonts) = fonts {
            fonts.FindFamilyName(newest, &mut index, &mut installed)?;
        }
    }
    Ok(if installed.as_bool() {
        newest
    } else {
        w!("Segoe MDL2 Assets")
    })
}

impl Map {
    #[cfg(test)]
    pub(crate) fn native_revision(&self) -> u64 {
        self.state.borrow().revision
    }

    #[cfg(test)]
    pub(crate) fn native_rendering(&self) -> Option<NativeRendering> {
        self.renderer.borrow().as_ref()?.native_rendering()
    }

    #[cfg(test)]
    pub(crate) fn native_image(&self, path: &std::path::Path) -> Result<()> {
        let renderer = self.renderer.borrow();
        let renderer = renderer.as_ref().ok_or_else(|| {
            windows::core::Error::new(
                windows::Win32::Foundation::E_FAIL,
                "Native check requires an attached map renderer",
            )
        })?;
        renderer.native_image(path)
    }

    #[cfg(test)]
    pub(crate) fn observe_presentations(&self) -> Result<std::rc::Rc<Presentations>> {
        let unattached = || {
            windows::core::Error::new(
                windows::Win32::Foundation::E_FAIL,
                "Native check requires an attached map renderer",
            )
        };
        let target = self.target.get().ok_or_else(unattached)?;
        let observations = std::rc::Rc::new(Presentations::default());
        self.with_renderer(|renderer| {
            renderer.attach(target)?;
            renderer.observe_presentations(std::rc::Rc::clone(&observations))
        })?
        .ok_or_else(unattached)?;
        Ok(observations)
    }

    /// Shows a note in place of the counts under the speeds; empty for the
    /// counts.
    pub fn set_note(&self, note: &str) -> bool {
        let mut state = self.state.borrow_mut();
        if *state.note == *note {
            return false;
        }
        state.note = note.into();
        state.revision += 1;
        true
    }

    pub fn set_help(&self, help: Option<Help>) -> bool {
        let mut state = self.state.borrow_mut();
        if state.help == help {
            return false;
        }
        state.help = help;
        state.revision += 1;
        true
    }

    pub fn set_hint(&self, hint: &str) -> bool {
        let mut state = self.state.borrow_mut();
        if *state.hint == *hint {
            return false;
        }
        state.hint = hint.into();
        state.revision += 1;
        true
    }

    pub fn set_dots(&self, dots: Dots, speed: DotSpeed) -> bool {
        let mut state = self.state.borrow_mut();
        if (state.dots, state.dot_speed) == (dots, speed) {
            return false;
        }
        state.dots = dots;
        state.dot_speed = speed;
        state.revision += 1;
        true
    }

    /// What the map shows; nothing while that is the whole world.
    pub fn view(&self) -> Option<View> {
        let view = self.state.borrow().viewport;
        (!view.fitted()).then(|| View {
            center: view.geographic_center(),
            zoom: view.zoom,
        })
    }

    pub fn show(&self, view: View) -> Update {
        let mut state = self.state.borrow_mut();
        let State {
            navigation,
            viewport,
            ..
        } = &mut *state;
        let capture = navigation.input(viewport, Input::Cancel);
        viewport.show(view.center, view.zoom);
        state.shown = state.grouping().axis_scale();
        state.revision += 1;
        Update {
            changed: true,
            capture,
        }
    }

    pub fn set_corner(&self, corner: SpeedCorner) {
        let mut state = self.state.borrow_mut();
        if state.speeds.corner != corner {
            state.speeds.corner = corner;
            state.revision += 1;
        }
    }
    pub fn set_rates(&self, rates: Option<Rates>) -> bool {
        let mut state = self.state.borrow_mut();
        let speeds = Speeds {
            corner: state.speeds.corner,
            rates,
        };
        if state.speeds == speeds {
            return false;
        }
        state.speeds = speeds;
        state.revision += 1;
        true
    }
    pub fn rates(&self) -> Option<Rates> {
        self.state.borrow().speeds.rates
    }
    pub fn set_traffic(&self, traffic: Option<Traffic>) -> bool {
        let mut state = self.state.borrow_mut();
        if state.traffic == traffic {
            return false;
        }
        state.traffic = traffic;
        state.revision += 1;
        true
    }
    pub fn set_usage(&self, usage: Option<Usage>) -> bool {
        let mut state = self.state.borrow_mut();
        if state.usage == usage {
            return false;
        }
        state.usage = usage;
        state.revision += 1;
        true
    }
    pub fn usage(&self) -> Option<Usage> {
        self.state.borrow().usage
    }
    pub fn traffic(&self) -> Option<Traffic> {
        self.state.borrow().traffic
    }

    pub fn appearance(&self) -> Appearance {
        self.state.borrow().appearance
    }

    pub fn set_appearance(&self, appearance: Appearance) -> bool {
        let mut state = self.state.borrow_mut();
        if state.appearance == appearance {
            return false;
        }
        state.appearance = appearance;
        state.revision += 1;
        true
    }
    /// Draws on `target` from its next paint on, which can also recover a lost
    /// device.
    pub fn attach(&self, target: HWND) {
        self.target.set(Some(target));
    }

    #[cfg(test)]
    pub fn attached(&self) -> bool {
        self.target.get().is_some() && self.renderer.borrow().is_some()
    }

    pub fn detach(&self) {
        self.target.set(None);
        let _ = self.with_renderer(|_| Ok(()));
    }

    /// Release expendable driver storage before display/session idle.
    pub fn trim(&self) {
        let _ = self.with_renderer(|renderer| {
            renderer.trim();
            Ok(())
        });
    }

    pub fn attach_surface(&self, target: HWND) {
        self.surfaces.borrow_mut().insert(target.0 as isize);
    }

    pub fn detach_surface(&self, target: HWND) {
        self.surfaces.borrow_mut().remove(&(target.0 as isize));
        let _ = self.with_renderer(|_| Ok(()));
    }

    /// Draws the same view on another window, without what belongs to the
    /// window that takes the person's input.
    pub fn paint_surface(
        &self,
        target: HWND,
        width: u32,
        height: u32,
        dpi: u32,
        corner: SpeedCorner,
    ) -> Result<Frame> {
        let mut prepared = self.prepared(None);
        prepared.speeds.corner = corner;
        if self.state.borrow().dots != Dots::Everywhere {
            prepared.dots = None;
        }
        prepared.appearance.translucent = false;
        prepared.help = None;
        prepared.hint = Arc::default();
        let size = PixelSize { width, height, dpi };
        let dips = size.dips();
        prepared
            .viewport
            .resize(f64::from(dips.X), f64::from(dips.Y));
        if !self.surfaces.borrow().contains(&(target.0 as isize)) {
            return Ok(Frame::Idle);
        }
        self.with_renderer(|renderer| renderer.paint_target(target, &prepared, size))
            .map(|frame| {
                if self.state.borrow().revision != prepared.revision {
                    Frame::Again
                } else {
                    frame.unwrap_or(Frame::Idle)
                }
            })
    }

    pub fn set_world(&self, world: Arc<World>) {
        let mut state = self.state.borrow_mut();
        state.world = Some(world);
        state.revision += 1;
    }

    pub fn viewport(&self) -> Viewport {
        self.state.borrow().viewport
    }

    pub fn world(&self) -> Option<Arc<World>> {
        self.state.borrow().world.clone()
    }

    pub fn take_world(&self) -> Option<Arc<World>> {
        self.state.borrow_mut().world.take()
    }

    pub fn unlocated(&self) -> usize {
        self.state.borrow().model.unlocated
    }

    pub fn set_model(
        &self,
        model: Arc<model::Model>,
        at: Duration,
        sampled: Instant,
    ) -> (bool, Arc<model::Model>) {
        let mut state = self.state.borrow_mut();
        let changed = !Arc::ptr_eq(&state.model, &model);
        let previous = std::mem::replace(&mut state.model, model);
        // Keep the collection clock anchor through lookup and UI delivery.
        // Accepting a delayed prepared scene must not replay its highlight.
        state.sampled = Some((at, sampled));
        if changed {
            state.revision += 1;
        }
        (changed, previous)
    }

    pub fn set_highlight(&self, highlight: Highlight) -> bool {
        let mut state = self.state.borrow_mut();
        if state
            .highlight
            .is_some_and(|old| old.bright == highlight.bright && old.fade == highlight.fade)
        {
            return false;
        }
        state.highlight = Some(highlight);
        state.revision += 1;
        true
    }

    pub fn set_origin(&self, origin: Option<Point>) -> Update {
        let mut state = self.state.borrow_mut();
        if state.origin == origin {
            return Update {
                changed: false,
                capture: Capture::Keep,
            };
        }
        state.origin = origin;
        let State {
            navigation,
            viewport,
            ..
        } = &mut *state;
        let capture = navigation.input(
            viewport,
            Input::Rebase(origin.map_or(0.0, |point| point.longitude as f32)),
        );
        state.revision += 1;
        Update {
            changed: true,
            capture,
        }
    }

    pub fn panning(&self) -> bool {
        self.state.borrow().navigation.panning()
    }

    pub fn pressed(&self) -> bool {
        self.state.borrow().navigation.pressed()
    }

    pub fn hit(&self, position: Vector2) -> Option<model::DestinationKey> {
        self.renderer.borrow().as_ref()?.hit_target(
            self.target.get()?,
            &self.state.borrow().viewport,
            position,
        )
    }

    /// Whether the map still shows a place.
    pub fn holds(&self, key: &model::DestinationKey) -> bool {
        self.state.borrow().model.destination(key).is_some()
    }

    /// The scale that places are merged for, in DIPs per degree of longitude
    /// and latitude.
    pub fn shown(&self) -> Vector2 {
        self.state.borrow().shown
    }

    /// The scale of the whole world, which groups the parts of a country.
    pub fn fitted_scale(&self) -> f32 {
        self.state.borrow().grouping().scale
    }

    /// Takes the size of the desktop that shows the map; none while none does.
    pub fn set_desktop(&self, size: Option<(u32, u32, u32)>) {
        self.state.borrow_mut().desktop =
            size.map(|(width, height, dpi)| PixelSize { width, height, dpi }.dips());
    }

    /// Takes the scale of a view that has come to rest. Returns whether it
    /// changed, so the places must be merged again.
    pub fn settle(&self) -> bool {
        let mut state = self.state.borrow_mut();
        let shown = state.grouping().axis_scale();
        if state.shown == shown || state.navigation.panning() || state.rest().is_some() {
            return false;
        }
        state.shown = shown;
        true
    }

    pub fn describe(&self, key: &model::DestinationKey) -> Option<String> {
        let state = self.state.borrow();
        Some(state.model.describe(state.model.destination(key)?))
    }

    /// The facts of a place, and where it is in the window in DIPs.
    pub fn pointed(&self, key: &model::DestinationKey) -> Option<(model::Facts, Vector2)> {
        let state = self.state.borrow();
        let destination = state.model.destination(key)?;
        Some((
            state.model.facts(destination),
            state.viewport.screen(destination.landing.point),
        ))
    }

    pub fn cycle(
        &self,
        pointed: Option<&model::DestinationKey>,
        backwards: bool,
    ) -> Option<model::DestinationKey> {
        let prepared = self.prepared(None);
        if prepared.viewport.scale <= 0.0 {
            return None;
        }
        let visibility = renderer::Visibility::new(&prepared);
        let destinations: Vec<_> = prepared
            .model
            .destinations
            .iter()
            .filter(|destination| visibility.of(destination) > 0.0)
            .collect();
        if destinations.is_empty() {
            return None;
        }
        let current = destinations
            .iter()
            .position(|destination| pointed == Some(&destination.landing.key));
        let index = match current {
            Some(index) if backwards => (index + destinations.len() - 1) % destinations.len(),
            Some(index) => (index + 1) % destinations.len(),
            None if backwards => destinations.len() - 1,
            None => 0,
        };
        Some(destinations[index].landing.key.clone())
    }

    pub fn reveal(&self, key: &model::DestinationKey) -> Update {
        let point = {
            let state = self.state.borrow();
            let destination = state.model.destination(key);
            destination.map(|destination| destination.landing.point)
        };
        point.map_or(
            Update {
                changed: false,
                capture: Capture::Keep,
            },
            |point| self.input(Input::Reveal(point)),
        )
    }

    pub fn zoom_pointed(&self, pointed: Option<&model::DestinationKey>, steps: f64) -> Update {
        if let Some(key) = pointed {
            self.reveal(key);
        }
        let anchor = {
            let state = self.state.borrow();
            pointed
                .and_then(|key| state.model.destination(key))
                .map_or(state.viewport.offset, |destination| {
                    state.viewport.screen(destination.landing.point)
                })
        };
        self.input(Input::Zoom { steps, anchor })
    }

    pub fn capture(&self) -> Capture {
        self.state.borrow().navigation.capture()
    }

    pub fn available(&self, command: Command) -> bool {
        Navigation::available(&self.state.borrow().viewport, command)
    }

    pub fn input(&self, input: Input) -> Update {
        let mut state = self.state.borrow_mut();
        let before = state.viewport;
        let State {
            viewport,
            navigation,
            ..
        } = &mut *state;
        let capture = navigation.input(viewport, input);
        let changed = state.viewport != before;
        if changed {
            state.moved = Some(Instant::now());
            state.revision += 1;
        }
        Update { changed, capture }
    }

    pub fn resize(&self, width: u32, height: u32, dpi: u32) -> Update {
        let mut state = self.state.borrow_mut();
        let size = PixelSize { width, height, dpi }.dips();
        if state.viewport.size == size {
            return Update {
                changed: false,
                capture: Capture::Keep,
            };
        }
        let State {
            viewport,
            navigation,
            ..
        } = &mut *state;
        let capture = navigation.input(viewport, Input::Cancel);
        state.viewport.resize(f64::from(size.X), f64::from(size.Y));
        state.shown = state.grouping().axis_scale();
        state.revision += 1;
        Update {
            changed: true,
            capture,
        }
    }

    pub fn paint(
        &self,
        width: u32,
        height: u32,
        dpi: u32,
        pointed: Option<model::DestinationKey>,
    ) -> Result<Frame> {
        let prepared = self.prepared(pointed);
        let target = self.target.get();
        let Some(target) = target else {
            return Ok(Frame::Idle);
        };
        let size = PixelSize { width, height, dpi };
        self.with_renderer(|renderer| renderer.paint_target(target, &prepared, size))
            .map(|frame| {
                if self.state.borrow().revision != prepared.revision {
                    Frame::Again
                } else {
                    frame.unwrap_or(Frame::Idle)
                }
            })
    }

    fn with_renderer<T>(
        &self,
        action: impl FnOnce(&mut renderer::Renderer) -> Result<T>,
    ) -> Result<Option<T>> {
        // Lease the single renderer across native calls. Nested messages can
        // change attachment intent, but cannot create or draw another device.
        let Some(mut renderer) = self.renderer.take() else {
            return Ok(None);
        };
        let result = action(&mut renderer);
        // Destruction may reenter and retire another target already examined.
        // Repeat only while resources were removed; no new targets are created here.
        while renderer.retain_targets(|window| {
            self.target.get() == Some(window)
                || self.surfaces.borrow().contains(&(window.0 as isize))
        }) {}
        self.renderer.replace(Some(renderer));
        result.map(Some)
    }

    fn prepared(&self, pointed: Option<model::DestinationKey>) -> Prepared {
        let state = self.state.borrow();
        Prepared {
            viewport: state.viewport,
            rest: state.rest(),
            world: state.world.clone(),
            model: Arc::clone(&state.model),
            origin: state.origin,
            now: state.now(),
            highlight: state.highlight,
            pointed,
            appearance: state.appearance,
            speeds: state.speeds,
            traffic: state.traffic,
            note: Arc::clone(&state.note),
            usage: state.usage,
            help: state.help,
            hint: Arc::clone(&state.hint),
            dots: (state.dots != Dots::Off).then_some(state.dot_speed),
            revision: state.revision,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geolocation::Location;

    /// A sized map that shows one place, whose only connection came at 100
    /// seconds.
    fn map(rates: Option<Rates>, at: Duration, sampled: Instant) -> Map {
        let mut observation = crate::app::native_checks::observations().remove(0);
        observation.rates = rates;
        let location = Location {
            code: "US".into(),
            country: "United States".into(),
            city: None,
            point: Some(Point {
                longitude: 10.0,
                latitude: 0.0,
            }),
        };
        let world = World {
            sections: Box::new([]),
            countries: Box::new([]),
        };
        let mut model = model::Model::arrange(
            &world,
            [model::Located {
                observation: &observation,
                location: Some(&location),
            }],
            true,
            0.0,
            1.0,
        );
        model.sampled = at;
        let map = Map::default();
        map.resize(1280, 720, 96);
        map.set_model(Arc::new(model), at, sampled);
        map
    }

    #[test]
    fn the_keys_reach_a_light_that_the_picture_still_shows() {
        // The highlight ends at 130 seconds. The picture fades in steps, so at
        // 131 seconds it still shows the light as it was in the sample.
        let sampled = Instant::now().checked_sub(Duration::from_secs(2)).unwrap();
        let map = map(None, Duration::from_secs(129), sampled);
        map.set_highlight(Highlight {
            bright: Duration::from_secs(10),
            fade: Duration::from_secs(20),
        });
        assert!(map.cycle(None, false).is_some());
        // Without the fade, the light goes on time.
        map.set_appearance(Appearance {
            animations: false,
            ..Appearance::default()
        });
        assert!(map.cycle(None, false).is_none());
    }

    #[test]
    fn the_keys_reach_a_busy_place_without_a_highlight() {
        let busy = Rates {
            received: 1.0,
            sent: 0.0,
        };
        let now = Instant::now();
        let at = Duration::from_secs(1000);
        assert!(map(Some(busy), at, now).cycle(None, false).is_some());
        assert!(map(None, at, now).cycle(None, false).is_none());
    }
}
