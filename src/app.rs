use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{E_FAIL, E_INVALIDARG, HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer, WM_APP},
    },
    core::{Error, Result},
};

use crate::{
    connections::{Coverage, Highlight, Publication},
    geolocation::{
        Availability, Report,
        dataset::{self, Error as DatasetError, Phase},
    },
    host,
    map::{Frame, Map, SpeedCorner, Update, model::DestinationKey},
};

mod desktop;
mod installation;
mod launch;
#[cfg(test)]
pub(crate) mod native_checks;
mod origin;
pub(crate) mod placement;
pub(crate) mod settings;
mod status;
mod storage;
pub(crate) mod work;
pub(crate) use launch::unattended;
use launch::{Launch, Mode};

pub const REFRESH_MESSAGE: u32 = WM_APP + 2;
/// The command that gets the newest city data.
pub const UPDATE_CITIES: &str = "Update city data";
/// The command that starts the measurement with administrator rights. Setup's
/// checkbox has the same words.
pub const MEASURE_CONNECTIONS: &str = "Show traffic for each connection";

type DesktopResult =
    std::result::Result<(host::desktop::Attachment, Vec<host::desktop::Monitor>), String>;

pub struct Application {
    pub map: Map,
    assets: RefCell<Option<PathBuf>>,
    collection_allowed: Cell<bool>,
    desktop_discovery: RefCell<desktop::Discovery>,
    desktop_result: RefCell<Option<DesktopResult>>,
    capture: Cell<CaptureRequest>,
    /// The identity of the last request, which its replies carry.
    capture_generation: Cell<u64>,
    palettes: Cell<work::Palettes>,
    connection_generation: Cell<u64>,
    work: RefCell<work::Work>,
    world_failed: Cell<bool>,
    /// Why the connections can't be read, until they are read again.
    collection_error: RefCell<Option<String>>,
    /// Why the map can't be updated, until it can be again.
    scene_error: RefCell<Option<String>>,
    wake: Cell<HWND>,
    presentation: Cell<Option<HWND>>,
    locations: RefCell<Option<Report>>,
    city: RefCell<City>,
    /// Whether NetMap gets missing city data by itself.
    completes_cities: Cell<bool>,
    /// The month of the city data that the server has newer data for.
    outdated_cities: RefCell<Option<Box<str>>>,
    cities_checked: Cell<Option<Instant>>,
    usage: Cell<Option<crate::map::Usage>>,
    settings: RefCell<settings::Settings>,
    /// What went wrong and the person has not heard of yet.
    problems: RefCell<Vec<Problem>>,
    origin: RefCell<origin::Origin>,
    origin_timer: Cell<Option<Instant>>,
    /// The accepted facts and the source that measured them.
    connections: RefCell<Option<(work::Source, Publication)>>,
    scene: Cell<Option<SceneKey>>,
    scene_generation: Cell<u64>,
    presented_scene: Cell<Option<u64>>,
    /// The place that the pointer or the keys chose.
    pointed: RefCell<Option<DestinationKey>>,
    placement: RefCell<placement::Restore>,
}

#[derive(Clone, Copy, PartialEq)]
struct SceneKey {
    snapshot: usize,
    world: usize,
    version: u64,
    cities: bool,
    meridian: f32,
    scale: f32,
    shown: windows_numerics::Vector2,
}

enum City {
    Idle,
    Running(Phase),
    Failed,
}

impl City {
    /// Lets a download that failed start again.
    fn retry(&mut self) {
        if matches!(self, Self::Failed) {
            *self = Self::Idle;
        }
    }
}

/// A request to start the capture. `ask` says that the person made it, and so
/// hears when it fails.
#[derive(Clone, Copy, Debug, PartialEq)]
enum CaptureRequest {
    Idle,
    Requesting { id: u64, ask: bool },
    Connecting { id: u64, ask: bool },
}

/// What went wrong, and below it why and what the person can do.
#[derive(Debug, PartialEq)]
pub struct Problem {
    pub title: &'static str,
    pub text: String,
}

pub fn run() -> Result<()> {
    let program = std::env::current_exe().map_err(failed)?;
    let launch = Launch::parse(&program, std::env::args_os().skip(1))
        .map_err(|error| Error::new(E_INVALIDARG, error.to_string()))?;
    let assets = launch.assets;
    match launch.mode {
        Mode::Window => run_window(assets, true),
        Mode::SignIn => run_window(assets, false),
        Mode::ScreenSaver => run_map(assets, |app| {
            host::screensaver::run(app, host::screensaver::Mode::FullScreen)
        }),
        Mode::Preview(parent) => run_map(assets, |app| {
            let parent = HWND(parent as *mut _);
            host::screensaver::run(app, host::screensaver::Mode::Preview(parent))
        }),
        Mode::Configure(owner) => {
            host::screensaver::configure(owner);
            Ok(())
        }
        Mode::Collector => data_directory()
            .and_then(work::Work::run_collector)
            .map_err(failed),
        // Setup tells these codes from those of a program that failed.
        Mode::ReadDesktop => {
            let desktop = data_directory()
                .and_then(|data| settings::storage::load(&data))
                .unwrap_or_default()
                .desktop;
            std::process::exit(if desktop { 10 } else { 11 })
        }
        Mode::SaveDesktop(desktop) => data_directory()
            .and_then(|data| work::change_preferences(&data, &[settings::Change::Desktop(desktop)]))
            .map(|_| ())
            .map_err(failed),
    }
}

/// `opens` shows the window at once, also that of a NetMap that already runs.
fn run_window(assets: PathBuf, opens: bool) -> Result<()> {
    // The claim ends after the work does, so two never run at the same time.
    let Some(_instance) = host::instance::claim(opens)? else {
        return Ok(());
    };
    run_map(assets, |app| host::run(app, opens))
}

/// Runs the map in the windows that `show` makes, then ends its work.
fn run_map(assets: PathBuf, show: impl FnOnce(Rc<Application>) -> Result<()>) -> Result<()> {
    let app = Rc::new(Application::new());
    app.work.borrow_mut().start_retirement().map_err(failed)?;
    app.assets.replace(Some(assets));
    let endpoint = work::Endpoint::new(&app)?;
    app.wake.set(endpoint.window());
    let result = show(Rc::clone(&app));
    app.finish();
    drop(endpoint);
    result
}

fn failed(error: std::io::Error) -> Error {
    Error::new(E_FAIL, error.to_string())
}

impl Application {
    #[cfg(test)]
    pub(crate) fn native_broker_publication(&self) -> Option<(work::Source, Publication)> {
        self.connections.borrow().clone()
    }

    #[cfg(test)]
    pub(crate) fn native_broker_resume(&self) -> std::io::Result<()> {
        self.collection_allowed.set(true);
        let settings = self.settings.borrow();
        self.work.borrow_mut().start_connections(
            Highlight {
                bright: Duration::from_secs(settings.committed.bright_seconds),
                fade: Duration::from_secs(settings.committed.fade_seconds),
            },
            self.wake.get(),
        )
    }

    #[cfg(test)]
    pub(crate) fn native_broker_pause(&self) {
        // The native check calls this outside callbacks and retains the same
        // accepted facts, selection and Endpoint across source replacement.
        self.collection_allowed.set(false);
        self.work.borrow_mut().native_broker_restart()
    }

    #[cfg(test)]
    pub(crate) fn native_broker_traffic(
        &self,
        body: impl FnOnce(Arc<std::sync::atomic::AtomicBool>) + Send + 'static,
    ) -> std::io::Result<()> {
        self.work.borrow_mut().native_broker_traffic(body)
    }

    pub fn finish(&self) {
        if let Some((_, publication)) = self.connections.take() {
            self.work.borrow().retire_publication(publication);
        }
        self.present_model(Arc::default(), Duration::ZERO, Instant::now());
        if let Some(world) = self.map.take_world() {
            self.work.borrow().retire_world(world);
        }
        self.work.borrow_mut().finish(Duration::from_secs(5));
    }

    pub fn refresh_appearance(&self) {
        self.work.borrow().refresh_appearance();
    }

    fn new() -> Self {
        Self {
            map: Map::default(),
            assets: RefCell::new(None),
            collection_allowed: Cell::new(true),
            desktop_discovery: RefCell::new(desktop::Discovery::default()),
            desktop_result: RefCell::new(None),
            capture: Cell::new(CaptureRequest::Idle),
            capture_generation: Cell::new(0),
            palettes: Cell::new(work::Palettes::default()),
            connection_generation: Cell::new(0),
            work: RefCell::new(work::Work::new()),
            world_failed: Cell::new(false),
            collection_error: RefCell::new(None),
            scene_error: RefCell::new(None),
            wake: Cell::new(HWND::default()),
            presentation: Cell::new(None),
            locations: RefCell::new(None),
            city: RefCell::new(City::Idle),
            completes_cities: Cell::new(false),
            outdated_cities: RefCell::new(None),
            cities_checked: Cell::new(None),
            usage: Cell::new(None),
            settings: RefCell::new(settings::Settings::default()),
            problems: RefCell::default(),
            origin: RefCell::new(origin::Origin::default()),
            origin_timer: Cell::new(None),
            connections: RefCell::new(None),
            scene: Cell::new(None),
            scene_generation: Cell::new(0),
            presented_scene: Cell::new(None),
            pointed: RefCell::new(None),
            placement: RefCell::new(placement::Restore::Pending),
        }
    }

    pub fn load_world(&self) -> std::io::Result<()> {
        let directory = self
            .assets
            .borrow()
            .clone()
            .unwrap_or(std::env::current_exe()?.parent().unwrap().join("assets"));
        self.work
            .borrow_mut()
            .load_world(directory, data_directory()?, self.wake.get())?;
        self.origin.borrow_mut().discover(Instant::now());
        Ok(())
    }

    fn receive_work(&self) {
        if self.work.borrow().retired() {
            return;
        }
        let now = Instant::now();
        let network_changed = self.work.borrow().network_changed();
        if network_changed {
            self.origin.borrow_mut().network_changed(now);
            self.city.borrow_mut().retry();
            self.complete_cities();
        }
        let reply = self.work.borrow_mut().reply();
        let Some(reply) = reply else {
            if network_changed {
                let redraw = self.reconcile_origin(now);
                self.refresh_presentation(redraw);
            }
            return;
        };
        self.accept_reply(reply, now);
    }

    fn accept_reply(&self, reply: work::Reply, now: Instant) {
        let mut redraw = false;
        match reply {
            work::Reply::Capture { id, result } => self.accept_capture(id, result),
            work::Reply::Desktop { id, result } => self.receive_desktop(id, result),
            work::Reply::Placement(result) => {
                let value = match result {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("Window placement could not be read: {error}");
                        None
                    }
                };
                *self.placement.borrow_mut() = placement::Restore::Ready(value);
            }
            work::Reply::Palette(palette) => {
                self.palettes.set(palette);
                redraw |= self.apply_theme();
            }
            work::Reply::Connections(Ok(update)) => {
                let work::ConnectionUpdate {
                    publication,
                    source,
                    usage,
                } = update;
                let source_changed = self
                    .connections
                    .borrow()
                    .as_ref()
                    .is_none_or(|(current, _)| *current != source);
                if source_changed {
                    self.connection_generation
                        .set(self.connection_generation.get() + 1);
                    self.scene.set(None);
                    self.presented_scene.set(None);
                    self.pointed.take();
                    redraw |= self.present_model(
                        Arc::default(),
                        publication.snapshot.interval.end,
                        publication.sampled,
                    );
                    redraw |= self.map.set_traffic(None);
                }
                self.usage.set(usage.or(self.usage.get()));
                if let Some((_, previous)) = self.connections.replace(Some((source, publication))) {
                    self.work.borrow().retire_publication(previous);
                }
                self.collection_error.take();
                if self.capturing() {
                    self.capture.set(CaptureRequest::Idle);
                }
            }
            work::Reply::Connections(Err(error)) => {
                self.collection_error.replace(Some(error));
            }
            work::Reply::Scene {
                id,
                model,
                traffic,
                at,
                sampled,
            } => {
                let current = id == self.scene_generation.get();
                #[cfg(test)]
                native_checks::observed_scene(id, current, Arc::as_ptr(&model) as usize);
                if current {
                    redraw |= self.present_model(model, at, sampled);
                    redraw |= self.map.set_traffic(Some(traffic));
                    self.presented_scene.set(Some(id));
                    self.reconcile_pointed();
                } else {
                    self.work.borrow().retire_model(model);
                }
            }
            work::Reply::Preferences(result) => {
                self.scene.set(None);
                let loaded = self.settings.borrow_mut().loaded(result);
                if let Err(problem) = loaded {
                    self.report(problem);
                }
                self.save_changes();
            }
            work::Reply::PreferencesSaved(result) => self.preferences_saved(result),
            work::Reply::OriginAddress { id, result } => {
                self.origin.borrow_mut().discovered(id, result, now)
            }
            work::Reply::OriginLocation {
                id,
                version,
                result,
            } => self.origin.borrow_mut().located(id, version, result, now),
            work::Reply::NetworkWatch(result) => self.origin.borrow_mut().watch_result(result),
            work::Reply::World(Ok(world)) => {
                self.map.set_world(world);
                redraw = true;
            }
            work::Reply::World(Err(error)) => {
                self.world_failed.set(true);
                self.report(Problem {
                    title: "The map couldn't be loaded",
                    text: format!("{error}\nTo repair NetMap, install it again."),
                });
            }
            work::Reply::Locations(report) => {
                if self
                    .locations
                    .borrow()
                    .as_ref()
                    .is_none_or(|current| report.version >= current.version)
                {
                    self.origin.borrow_mut().dataset_changed(report.version);
                    self.locations.replace(Some(report));
                }
            }
            work::Reply::CityOutdated(month) => {
                self.outdated_cities.replace(Some(month));
            }
            work::Reply::CityProgress(phase) => {
                self.city.replace(City::Running(phase));
            }
            work::Reply::CityFinished(result) => {
                self.city.replace(match result {
                    Ok(()) | Err(DatasetError::Cancelled) => City::Idle,
                    Err(error) => {
                        self.city_failed(&error.to_string());
                        City::Failed
                    }
                });
            }
        }
        redraw |= self.reconcile_origin(now);
        redraw |= self.apply_theme();
        {
            let settings = self.settings.borrow();
            let highlight = Highlight {
                bright: Duration::from_secs(settings.committed.bright_seconds),
                fade: Duration::from_secs(settings.committed.fade_seconds),
            };
            let choices = &settings.committed;
            redraw |= self.map.set_dots(choices.dots, choices.dot_speed);
            let usage = self.usage.get().filter(|_| choices.stats);
            redraw |= self.map.set_usage(usage);
            if self.map.set_highlight(highlight) {
                self.work.borrow_mut().configure_connections(highlight);
                redraw = true;
            }
            let rates = self
                .connections
                .borrow()
                .as_ref()
                .and_then(|(_, publication)| {
                    let snapshot = &publication.snapshot;
                    // A measurement that takes over has no speeds at first. The ones
                    // from before stay, so the numbers don't jump.
                    let starts = snapshot.coverage == Coverage::WarmingUp;
                    snapshot
                        .rates
                        .or_else(|| self.map.rates().filter(|_| starts))
                });
            redraw |= self.map.set_rates(rates);
            if self.collection_allowed.get()
                && !self.wake.get().is_invalid()
                && let Err(error) = self
                    .work
                    .borrow_mut()
                    .start_connections(highlight, self.wake.get())
            {
                self.collection_error.replace(Some(error.to_string()));
            }
        }
        self.complete_cities();
        self.check_cities(now);
        redraw |= self.map.set_note(&self.city_status().unwrap_or_default());
        self.prepare_scene();
        self.refresh_presentation(redraw);
    }

    fn refresh_presentation(&self, redraw: bool) {
        if let Some(window) = self.presentation.get() {
            // SAFETY: Host attaches/retires this borrowed HWND on this thread.
            // Posting dispatches after accepted state has been fully applied.
            unsafe {
                let _ = PostMessageW(
                    Some(window),
                    REFRESH_MESSAGE,
                    WPARAM(usize::from(redraw)),
                    LPARAM(0),
                );
            }
        }
    }

    pub fn set_presentation(&self, window: Option<HWND>) {
        self.presentation.set(window);
    }

    pub fn prepare_scene(&self) {
        let Some(world) = self.map.world() else {
            return;
        };
        let Some((snapshot, sampled)) = self
            .connections
            .borrow()
            .as_ref()
            .map(|(_, publication)| (Arc::clone(&publication.snapshot), publication.sampled))
        else {
            return;
        };
        let Some(version) = self
            .locations
            .borrow()
            .as_ref()
            .map(|report| report.version)
        else {
            return;
        };
        self.map.settle();
        let shown = self.map.shown();
        let scale = self.map.fitted_scale();
        let meridian = self.map.viewport().meridian;
        let cities = self.settings.borrow().committed.detail == settings::Detail::Cities;
        let key = SceneKey {
            snapshot: Arc::as_ptr(&snapshot) as usize,
            world: Arc::as_ptr(&world) as usize,
            version,
            cities,
            meridian,
            scale,
            shown,
        };
        if self.scene.get() == Some(key) {
            return;
        }
        let id = self.scene_generation.get() + 1;
        let result = self.work.borrow_mut().prepare_scene(
            work::scene::Request {
                id,
                source: self.connection_generation.get(),
                world,
                snapshot,
                sampled,
                cities,
                meridian,
                scale,
                shown,
                version,
            },
            self.wake.get(),
        );
        match result {
            Ok(()) => {
                self.scene.set(Some(key));
                self.scene_generation.set(id);
                self.scene_error.take();
            }
            Err(error) => {
                self.scene_error.replace(Some(error.to_string()));
            }
        }
    }

    pub fn paint_map(&self, width: u32, height: u32, dpi: u32) -> Result<Frame> {
        self.settle_map();
        let pointed = self.pointed.borrow().clone();
        self.map.paint(width, height, dpi, pointed)
    }

    /// Draws the map on its desktop window. The speeds go to the top there,
    /// because notifications and the icon's menu use the bottom of the screen.
    pub fn paint_desktop(&self, window: HWND, width: u32, height: u32, dpi: u32) -> Result<Frame> {
        self.settle_map();
        self.map
            .paint_surface(window, width, height, dpi, SpeedCorner::Top)
    }

    fn settle_map(&self) {
        if self.map.settle() {
            self.prepare_scene();
        }
    }

    /// The facts of the pointed place, and where it is on the map in DIPs.
    pub fn pointed(&self) -> Option<(crate::map::model::Facts, windows_numerics::Vector2)> {
        self.map.pointed(self.pointed.borrow().as_ref()?)
    }

    /// Whether the elevated collector measures the whole PC.
    pub fn capturing(&self) -> bool {
        self.connections
            .borrow()
            .as_ref()
            .is_some_and(|(source, publication)| {
                matches!(source, work::Source::Broker(_))
                    || publication.snapshot.coverage == Coverage::Complete
            })
    }

    /// Whether the capture neither runs nor starts now.
    pub fn can_capture(&self) -> bool {
        self.capture.get() == CaptureRequest::Idle && !self.capturing()
    }

    /// Whether Windows keeps the traffic of each connection from NetMap until an
    /// administrator allows the capture.
    pub fn restricted(&self) -> bool {
        self.connections
            .borrow()
            .as_ref()
            .is_some_and(|(_, publication)| publication.snapshot.coverage == Coverage::Restricted)
    }

    /// What went wrong since the last call, oldest first.
    pub fn take_problems(&self) -> Vec<Problem> {
        self.problems.take()
    }

    fn report(&self, problem: Problem) {
        self.problems.borrow_mut().push(problem);
        self.refresh_presentation(false);
    }

    fn capture_failed(&self, error: &str) {
        self.report(Problem {
            title: "The traffic of each connection isn't shown",
            text: format!("{error}\nTo try again, open the menu and select {MEASURE_CONNECTIONS}."),
        });
    }

    fn city_failed(&self, error: &str) {
        self.report(Problem {
            title: "City data couldn't be downloaded",
            text: format!("{error}\nTo try again, open the menu and select {UPDATE_CITIES}."),
        });
    }

    pub fn pointed_description(&self) -> Option<String> {
        self.map.describe(self.pointed.borrow().as_ref()?)
    }

    fn reconcile_pointed(&self) {
        self.pointed
            .borrow_mut()
            .take_if(|key| !self.map.holds(key));
    }

    pub fn hover_map(&self, position: Option<windows_numerics::Vector2>) {
        self.set_pointed(position.and_then(|point| self.map.hit(point)));
    }

    fn set_pointed(&self, pointed: Option<DestinationKey>) {
        if *self.pointed.borrow() == pointed {
            return;
        }
        self.pointed.replace(pointed);
        self.refresh_presentation(true);
    }

    fn present_model(
        &self,
        model: Arc<crate::map::model::Model>,
        at: Duration,
        sampled: Instant,
    ) -> bool {
        let (changed, previous) = self.map.set_model(model, at, sampled);
        self.work.borrow().retire_model(previous);
        changed
    }

    pub fn discover_desktop(&self) {
        // A ready answer may still be awaiting Host's posted refresh. Retire it
        // before accepting a new topology request, not just while Work is busy.
        self.desktop_result.take();
        let next = self.desktop_discovery.borrow_mut().request();
        if let Some(id) = next {
            self.start_desktop_discovery(id);
        }
    }

    fn start_desktop_discovery(&self, id: u64) {
        let result = self.work.borrow_mut().discover_desktop(id, self.wake.get());
        if let Err(error) = result {
            self.receive_desktop(id, Err(error.to_string()));
            self.refresh_presentation(false);
        }
    }

    fn receive_desktop(&self, id: u64, result: DesktopResult) {
        let completion = self.desktop_discovery.borrow_mut().complete(id);
        match completion {
            desktop::Completion::Ignore => {}
            desktop::Completion::Refresh(next) => self.start_desktop_discovery(next),
            desktop::Completion::Publish => {
                self.desktop_result.replace(Some(result));
            }
        }
    }

    pub fn take_desktop_result(
        &self,
    ) -> Option<std::result::Result<(host::desktop::Attachment, Vec<host::desktop::Monitor>), String>>
    {
        self.desktop_result.take()
    }

    pub fn point_next(&self, backwards: bool) -> Update {
        let next = self.map.cycle(self.pointed.borrow().as_ref(), backwards);
        let Some(next) = next else {
            return Update {
                changed: false,
                capture: crate::map::Capture::Keep,
            };
        };
        self.set_pointed(Some(next.clone()));
        self.map.reveal(&next)
    }

    pub fn zoom_pointed(&self, steps: f64) -> Update {
        self.map.zoom_pointed(self.pointed.borrow().as_ref(), steps)
    }

    /// Starts to measure speeds. `ask` lets Windows show its administrator prompt.
    pub fn start_capture(&self, ask: bool) {
        if !self.can_capture() {
            return;
        }
        let id = self.capture_generation.get() + 1;
        self.capture_generation.set(id);
        let owner = self.presentation.get().unwrap_or(self.wake.get());
        let result = self
            .work
            .borrow_mut()
            .start_capture(id, self.wake.get(), owner, ask);
        match result {
            Ok(()) => self.capture.set(CaptureRequest::Requesting { id, ask }),
            Err(error) => self.capture_failed(&error.to_string()),
        }
        self.refresh_presentation(false);
    }

    /// Only the request that still runs takes a reply. The worker also reports
    /// the end of a collector that NetMap already reached.
    fn accept_capture(&self, id: u64, result: std::result::Result<(), String>) {
        let (CaptureRequest::Requesting { id: current, ask }
        | CaptureRequest::Connecting { id: current, ask }) = self.capture.get()
        else {
            return;
        };
        if id != current {
            return;
        }
        match result {
            Ok(()) => self.capture.set(CaptureRequest::Connecting { id, ask }),
            Err(error) => {
                self.capture.set(CaptureRequest::Idle);
                if ask {
                    self.capture_failed(&error);
                }
            }
        }
    }

    /// What the map says about the city data; nothing while it is there.
    pub fn city_status(&self) -> Option<String> {
        match &*self.city.borrow() {
            City::Running(Phase::Downloading {
                bytes,
                total: Some(total),
            }) => Some(format!(
                "Getting city data · {}%",
                bytes * 100 / (*total).max(1)
            )),
            City::Running(Phase::Downloading { total: None, .. }) => {
                Some("Getting city data".into())
            }
            City::Running(_) => Some("Preparing city data".into()),
            City::Idle | City::Failed => None,
        }
    }

    /// The month of the city data in use.
    fn city_month(&self) -> Option<Box<str>> {
        match &self.locations.borrow().as_ref()?.cities {
            Availability::Ready { month } => Some(month.clone()),
            _ => None,
        }
    }

    fn has_cities(&self) -> bool {
        self.city_month().is_some()
    }

    pub fn can_download_city(&self) -> bool {
        self.locations.borrow().is_some() && !matches!(*self.city.borrow(), City::Running(_))
    }

    /// Whether there is city data to get: any while there is none, and then only
    /// newer data.
    pub fn can_update_city(&self) -> bool {
        let month = self.city_month();
        self.can_download_city() && (month.is_none() || *self.outdated_cities.borrow() == month)
    }

    /// Asks the server for newer city data, once an hour while the calendar
    /// allows some and none is known.
    fn check_cities(&self, now: Instant) {
        const PAUSE: Duration = Duration::from_hours(1);
        let Some(month) = self.city_month() else {
            return;
        };
        let recent = |checked| now.saturating_duration_since(checked) < PAUSE;
        if !self.completes_cities.get()
            || self.outdated_cities.borrow().as_ref() == Some(&month)
            || self.cities_checked.get().is_some_and(recent)
            || !dataset::may_be_newer(&month)
        {
            return;
        }
        self.cities_checked.set(Some(now));
        // Without a free worker, it asks an hour later.
        let _ = self.work.borrow_mut().check_city(month, self.wake.get());
    }

    /// Lets NetMap get missing city data by itself, now and after a failure
    /// when the network changes.
    pub fn allow_city_download(&self) {
        self.completes_cities.set(true);
    }

    fn complete_cities(&self) {
        if self.completes_cities.get()
            && self.can_download_city()
            && !self.has_cities()
            && matches!(*self.city.borrow(), City::Idle)
        {
            self.download_city();
        }
    }

    pub fn download_city(&self) {
        if !self.can_download_city() {
            return;
        }
        let result = data_directory().and_then(|directory| {
            self.work
                .borrow_mut()
                .download_city(directory, self.wake.get())
        });
        self.city.replace(match result {
            Ok(()) => City::Running(Phase::Downloading {
                bytes: 0,
                total: None,
            }),
            Err(error) => {
                self.city_failed(&error.to_string());
                City::Failed
            }
        });
        let redraw = self.map.set_note(&self.city_status().unwrap_or_default());
        self.refresh_presentation(redraw);
    }

    pub fn cancel_work(&self) {
        self.work.borrow().cancel();
        self.arm_origin(None);
    }

    pub fn origin_status(&self) -> String {
        self.origin.borrow().status()
    }

    fn reconcile_origin(&self, now: Instant) -> bool {
        let request = self.origin.borrow().request();
        let result = self
            .work
            .borrow_mut()
            .ensure_origin(request, self.wake.get());
        if let Err(error) = result
            && let Some(request) = request
        {
            self.origin
                .borrow_mut()
                .submission_failed(request, error.to_string(), now);
        }
        let world = self.map.world();
        let point = self.origin.borrow().point(world.as_deref());
        let update = self.map.set_origin(point);
        if update.changed {
            self.pointed.take();
        }
        let deadline = self.origin.borrow().deadline();
        self.arm_origin(deadline);
        update.changed
    }

    fn arm_origin(&self, deadline: Option<Instant>) {
        if self.origin_timer.get() == deadline {
            return;
        }
        let window = self.wake.get();
        // SAFETY: One application-lived endpoint timer represents the absolute
        // debounce/retry deadline. It does not drive presentation or poll idle.
        unsafe {
            if self.origin_timer.take().is_some() {
                let _ = KillTimer(Some(window), work::ORIGIN_TIMER);
            }
            if let Some(deadline) = deadline {
                let milliseconds = deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis()
                    .clamp(1, u32::MAX as u128) as u32;
                if SetTimer(Some(window), work::ORIGIN_TIMER, milliseconds, None) == 0 {
                    self.origin.borrow_mut().timer_failed();
                } else {
                    self.origin_timer.set(Some(deadline));
                }
            }
        }
    }

    fn origin_tick(&self) {
        if self.work.borrow().retired() {
            return;
        }
        self.arm_origin(None);
        let now = Instant::now();
        self.origin.borrow_mut().tick(now);
        let redraw = self.reconcile_origin(now);
        self.refresh_presentation(redraw);
    }

    pub fn preferences(&self) -> settings::Settings {
        self.settings.borrow().clone()
    }

    pub fn take_window_placement(&self) -> Option<Option<placement::Placement>> {
        let mut state = self.placement.borrow_mut();
        if !matches!(*state, placement::Restore::Ready(_)) {
            return None;
        }
        match std::mem::replace(&mut *state, placement::Restore::Applied) {
            placement::Restore::Ready(value) => Some(value),
            _ => unreachable!(),
        }
    }

    pub fn save_window_placement(&self, value: placement::Placement) {
        if !matches!(*self.placement.borrow(), placement::Restore::Applied) {
            return;
        }
        let result = data_directory().and_then(|directory| {
            self.work
                .borrow_mut()
                .save_window_placement(directory, value)
        });
        if let Err(error) = result {
            eprintln!("Window placement could not be saved: {error}");
        }
    }

    /// Saves the changes, after a save that already runs.
    pub fn change_preferences(&self, changes: impl IntoIterator<Item = settings::Change>) {
        self.settings.borrow_mut().change(changes);
        self.save_changes();
    }

    fn save_changes(&self) {
        let changes = self.settings.borrow_mut().begin_save();
        let Some(changes) = changes else {
            return;
        };
        let result = data_directory().and_then(|directory| {
            self.work
                .borrow_mut()
                .change_preferences(directory, changes, self.wake.get())
        });
        if let Err(error) = result {
            self.preferences_saved(Err(error));
        }
    }

    fn preferences_saved(&self, result: std::io::Result<settings::Preferences>) {
        let saved = self.settings.borrow_mut().saved(result);
        if let Err(problem) = saved {
            self.report(problem);
        }
        self.save_changes();
    }
}

fn data_directory() -> std::io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|path| PathBuf::from(path).join("NetMap"))
        .ok_or_else(|| std::io::Error::other("LOCALAPPDATA is unavailable"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        connections::{Bytes, Rates, Snapshot, Window},
        geography::World,
    };

    fn connections(source: work::Source) -> work::Reply {
        work::Reply::Connections(Ok(work::ConnectionUpdate {
            publication: Publication {
                snapshot: Arc::new(Snapshot {
                    observations: Arc::default(),
                    interval: Window {
                        begin: Duration::ZERO,
                        end: Duration::from_secs(2),
                    },
                    coverage: Coverage::Restricted,
                    bytes: Bytes::default(),
                    rates: Some(Rates {
                        received: 1024.0,
                        sent: 0.0,
                    }),
                    transferring: 0,
                }),
                sampled: Instant::now(),
            },
            source,
            usage: None,
        }))
    }

    #[test]
    fn the_status_says_what_is_known_now() {
        const RATES: &str = "Receiving 1 KiB/s, sending 0 B/s.";
        let app = Application::new();
        let accept = |reply| app.accept_reply(reply, Instant::now());
        assert!(app.status().starts_with("Loading the map…"));
        accept(connections(work::Source::Local(1)));
        assert!(app.status().starts_with(RATES));
        let world = World::decode(&[0; 8]).unwrap();
        accept(work::Reply::World(Ok(Arc::new(world))));
        assert!(app.status().starts_with(RATES));

        accept(work::Reply::Connections(Err("Access is denied.".into())));
        assert!(
            app.status()
                .starts_with("The connections couldn't be read: Access is denied.")
        );
        accept(connections(work::Source::Local(1)));
        assert!(app.status().starts_with(RATES));
    }

    #[test]
    fn a_late_capture_reply_leaves_the_present_request_alone() {
        let app = Application::new();
        let accept = |reply| app.accept_reply(reply, Instant::now());
        let started = |id| accept(work::Reply::Capture { id, result: Ok(()) });
        let stopped = |id| {
            accept(work::Reply::Capture {
                id,
                result: Err("The measurement stopped.".into()),
            })
        };
        app.capture
            .set(CaptureRequest::Requesting { id: 2, ask: true });
        stopped(1);
        assert_eq!(
            app.capture.get(),
            CaptureRequest::Requesting { id: 2, ask: true }
        );
        started(2);
        assert_eq!(
            app.capture.get(),
            CaptureRequest::Connecting { id: 2, ask: true }
        );
        assert!(app.take_problems().is_empty());
        stopped(2);
        assert!(app.can_capture());
        assert_eq!(app.take_problems().len(), 1);

        // The collector that NetMap reached ends the request.
        app.capture
            .set(CaptureRequest::Requesting { id: 3, ask: true });
        accept(connections(work::Source::Broker(
            windows::core::GUID::zeroed(),
        )));
        started(3);
        stopped(3);
        assert_eq!(app.capture.get(), CaptureRequest::Idle);
        assert!(app.take_problems().is_empty());

        // Nobody asked for this one, so nobody hears that it failed.
        app.capture
            .set(CaptureRequest::Requesting { id: 4, ask: false });
        stopped(4);
        assert_eq!(app.capture.get(), CaptureRequest::Idle);
        assert!(app.take_problems().is_empty());
    }

    #[test]
    fn origin_transitions_clear_the_pointed_place() {
        use crate::{
            connections::*,
            geography::Point,
            geolocation::Location,
            map::model::{Located, Model},
        };
        let app = Application::new();
        let world = World::decode(&[0; 8]).unwrap();
        let location = Location {
            code: "US".into(),
            country: "United States".into(),
            city: None,
            point: Some(Point {
                latitude: 40.0,
                longitude: -100.0,
            }),
        };
        let observation = Observation {
            id: ObservationId(1),
            tuple: Tuple {
                process: Some(ProcessId {
                    pid: 1,
                    generation: 1,
                }),
                local: Endpoint::new("127.0.0.1:1".parse().unwrap()),
                remote: Endpoint::new("8.8.8.8:443".parse().unwrap()),
            },
            life: Life::Tcp(TcpState::Established),
            introduced: Duration::ZERO,
            bytes: Bytes::default(),
            rates: None,
        };
        let model = Model::arrange(
            &world,
            [Located {
                observation: &observation,
                location: Some(&location),
            }],
            true,
            0.0,
            1.0,
        );
        for longitude in [20.0, -40.0] {
            app.pointed
                .replace(Some(model.destinations[0].landing.key.clone()));
            app.origin.borrow_mut().fixed = Some(Point {
                latitude: 50.0,
                longitude,
            });
            assert!(app.reconcile_origin(Instant::now()));
            assert!(app.pointed.borrow().is_none());
        }
        app.cancel_work();
    }

    #[test]
    fn the_map_and_the_menu_say_what_the_city_data_needs() {
        let app = Application::new();
        assert!(!app.can_update_city());
        let report = |cities| {
            app.locations.replace(Some(Report { version: 1, cities }));
        };
        report(Availability::Missing);
        assert!(app.can_update_city());
        app.city.replace(City::Running(Phase::Downloading {
            bytes: 45,
            total: Some(100),
        }));
        assert!(!app.can_update_city());
        assert_eq!(app.city_status().unwrap(), "Getting city data · 45%");
        app.accept_reply(
            work::Reply::CityFinished(Err(DatasetError::File(std::io::Error::other(
                "Disk is full",
            )))),
            Instant::now(),
        );
        assert!(app.can_update_city());
        assert_eq!(app.city_status(), None);
        // The person hears of each problem once, also when another follows it.
        app.accept_reply(
            work::Reply::World(Err(std::io::Error::other("It is damaged."))),
            Instant::now(),
        );
        let problems = app.take_problems();
        assert_eq!(
            problems[0].text,
            "Disk is full\nTo try again, open the menu and select Update city data."
        );
        assert_eq!(problems[1].title, "The map couldn't be loaded");
        assert!(app.take_problems().is_empty());

        // An update that fails leaves the old data in use.
        report(Availability::Ready {
            month: "2024-10".into(),
        });
        assert!(!app.can_update_city());
        app.accept_reply(work::Reply::CityOutdated("2024-10".into()), Instant::now());
        assert!(app.can_update_city());
        assert_eq!(app.city_status(), None);
        // An update that arrived answers what the server said about the old data.
        report(Availability::Ready {
            month: "2026-12".into(),
        });
        assert!(!app.can_update_city());
    }
}
