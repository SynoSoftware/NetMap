use super::{
    desktop::{Found, Monitor},
    menu::{Menu, Tick},
    *,
};
use crate::{
    app::{
        MEASURE_CONNECTIONS, UPDATE_CITIES,
        settings::{Change, Preferences, Theme},
    },
    map::{DotSpeed, Dots, Input},
};
use std::rc::Weak;
use windows::Win32::{
    Foundation::POINT,
    UI::Shell::{NIN_SELECT, NINF_KEY},
};

const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
static DOTS: [(u16, &str, Dots); 3] = [
    (ids::IDM_DOTS_OFF, "Off", Dots::Off),
    (ids::IDM_DOTS_WINDOW, "Window only", Dots::Window),
    (
        ids::IDM_DOTS_EVERYWHERE,
        "Window and desktop",
        Dots::Everywhere,
    ),
];
static DOT_SPEEDS: [(u16, &str, DotSpeed); 3] = [
    (ids::IDM_DOTS_SLOW, "Slow", DotSpeed::Slow),
    (ids::IDM_DOTS_MEDIUM, "Medium", DotSpeed::Medium),
    (ids::IDM_DOTS_FAST, "Fast", DotSpeed::Fast),
];
static THEMES: [(u16, &str, Theme); 3] = [
    (ids::IDM_THEME_SYSTEM, "Use system setting", Theme::System),
    (ids::IDM_THEME_LIGHT, "Light", Theme::Light),
    (ids::IDM_THEME_DARK, "Dark", Theme::Dark),
];
/// How long NetMap waits for Explorer to accept its icon and its map.
const EXPLORER_WAIT: Duration = Duration::from_secs(15);
/// How long a map stays on the desktop before an error there is a new one.
const STEADY: Duration = Duration::from_secs(5);

/// The menu that opened last.
pub(super) struct OpenedMenu {
    /// Gone when the menu is closed.
    menu: Weak<Menu>,
    /// Whether the map opened it, and not the icon.
    on_map: bool,
    /// The displays that it lists.
    displays: Vec<Monitor>,
}

impl Host {
    pub(super) fn background_enabled(&self) -> bool {
        self.app.preferences().committed.desktop
    }

    pub(super) fn preferences_loaded(&self) -> bool {
        self.app.preferences().is_loaded()
    }

    /// Closes the window. A map on the desktop stays there.
    pub(super) fn close_map(&self) {
        self.app.hover_map(None);
        if self.moving() {
            self.end_moving();
            return;
        }
        if self.tray().is_none() {
            // Nothing could open a hidden window again.
            self.end();
            return;
        }
        self.stop_choosing();
        self.apply_map_update(self.app.map.input(Input::Cancel));
        self.save_window_placement();
        // SAFETY: Hides only our own window. Its icon opens it again.
        unsafe {
            let _ = ShowWindow(self.window.get(), SW_HIDE);
        }
        if let Err(error) = self.layout() {
            self.fail(error);
            return;
        }
        self.refresh_activity();
    }

    /// Ends NetMap.
    pub(super) fn end(&self) {
        self.ending.set(true);
        self.leave_desktop();
        self.save_window_placement();
        // SAFETY: Destroys only our own window, with no borrow held. WM_DESTROY
        // releases what belongs to it.
        unsafe {
            let _ = DestroyWindow(self.window.get());
        }
    }

    /// The icon, without a borrow that a call to the shell could meet again.
    fn tray(&self) -> Option<Rc<tray::Tray>> {
        self.tray.borrow().clone()
    }

    /// Makes sure that NetMap has the icon that opens the map and its menu.
    pub(super) fn show_tray(&self) -> Result<()> {
        if self.tray().is_none() {
            let tray = tray::Tray::new(self.window.get(), TRAY_MESSAGE)?;
            self.tray.replace(Some(Rc::new(tray)));
        }
        Ok(())
    }

    /// Shows the icon again after Explorer lost it. An icon that Windows refuses
    /// goes, and `use_desktop` then makes another one.
    pub(super) fn restore_tray(&self) {
        if self.tray().is_some_and(|tray| tray.readd().is_err()) {
            self.tray.take();
        }
    }

    pub(super) fn apply_hosting_preferences(&self) {
        if !self.preferences_loaded() {
            return;
        }
        let preferences = self.app.preferences().committed;
        let choice = (preferences.desktop, preferences.monitors);
        if self.hosting_preferences.borrow().as_ref() == Some(&choice) {
            return;
        }
        self.hosting_preferences.replace(Some(choice.clone()));
        self.end_moving();
        if choice.0 {
            self.desktop_since.set(Instant::now());
            self.use_desktop();
        } else {
            self.leave_desktop();
        }
    }

    pub(super) fn on_desktop(&self) -> bool {
        !self.desktops.borrow().is_empty()
    }

    /// The map's own windows behind the icons.
    pub(super) fn desktop_windows(&self) -> Vec<HWND> {
        self.desktops
            .borrow()
            .iter()
            .map(desktop::Attached::window)
            .collect()
    }

    pub(super) fn hosting_command(&self, id: u16) -> bool {
        match id {
            ids::IDM_OPEN_MAP => self.open_map(),
            ids::IDM_CLOSE_MAP => self.close_map(),
            ids::IDM_MOVE_MAP => self.move_map(),
            ids::IDM_MOVE_KEY => self.change_key(),
            ids::IDM_CAPTURE => self.app.start_capture(true),
            ids::IDM_GET_CITY => self.app.download_city(),
            ids::IDM_DISPLAY_FIRST..=ids::IDM_DISPLAY_LAST => {
                // The menu can close before its last command arrives here.
                let displays = self
                    .menu
                    .borrow()
                    .as_ref()
                    .map_or_else(Vec::new, |opened| opened.displays.clone());
                let index = usize::from(id - ids::IDM_DISPLAY_FIRST);
                let Some(display) = displays.get(index) else {
                    return true;
                };
                let chosen = self.app.preferences().chosen();
                let next = toggled(&chosen, &displays, display);
                let desktop = Change::Desktop(next.is_some());
                let displays = next.map(Change::Displays);
                self.app
                    .change_preferences([desktop].into_iter().chain(displays));
            }
            ids::IDM_DESKTOP => {
                let desktop = !self.app.preferences().chosen().desktop;
                self.app.change_preferences([Change::Desktop(desktop)]);
            }
            ids::IDM_STATS => {
                let stats = !self.app.preferences().chosen().stats;
                self.app.change_preferences([Change::Stats(stats)]);
            }
            _ => {
                let change = choice(&DOTS, id)
                    .map(Change::Dots)
                    .or_else(|| choice(&DOT_SPEEDS, id).map(Change::DotSpeed))
                    .or_else(|| choice(&THEMES, id).map(Change::Theme));
                let Some(change) = change else {
                    return false;
                };
                self.app.change_preferences([change]);
            }
        }
        true
    }

    /// Makes sure of the icon, and while the map is the background, puts it on
    /// each chosen display that does not show it yet.
    pub(super) fn use_desktop(&self) {
        // Without its icon, a closed window or a map on the desktop could not be
        // opened or ended.
        if let Err(error) = self.show_tray() {
            self.desktop_failed(&error.to_string(), refusal(&[]));
        } else if self.background_enabled() {
            self.app.discover_desktop();
        }
    }

    pub(super) fn accept_desktop(&self) {
        let Some(result) = self.app.take_desktop_result() else {
            return;
        };
        if !self.background_enabled() {
            return;
        }
        let found = match result {
            Ok(found) => found,
            Err(error) => return self.desktop_failed(&error, refusal(&[])),
        };
        let refused = self.attach_desktops(&found);
        if self.on_desktop() {
            if let Err(error) = self.layout() {
                return self.desktop_failed(&error.to_string(), refusal(&[]));
            }
            self.show_saved_view();
            self.refresh_activity();
        } else {
            self.leave_desktop();
        }
        if !refused.is_empty() {
            let errors: Vec<_> = refused
                .iter()
                .map(|(device, error)| format!("{device}: {error}"))
                .collect();
            let devices: Vec<_> = refused.iter().map(|(device, _)| device.as_str()).collect();
            let screens = screen_numbers(&found.displays, &devices);
            self.desktop_failed(&errors.join("; "), refusal(&screens));
        } else if let Some(missing) = &found.missing {
            // Without a choice, the main display alone has the map.
            let chosen = self.app.preferences().committed.monitors.len().max(1);
            if self.desktops.borrow().len() < chosen {
                self.desktop_failed(missing, self.screen_missing());
            }
        }
    }

    /// Gives each chosen display its map, and takes it off the others. A display
    /// that shows it already keeps its window, so its map does not blink. Returns
    /// each other display that refused it, and why.
    fn attach_desktops(&self, found: &Found) -> Vec<(String, Error)> {
        let preferences = self.app.preferences().committed;
        let mut earlier = self.desktops.take();
        let mut refused = Vec::new();
        for monitor in targets(&preferences, &found.displays, found.missing.is_none()) {
            let kept = earlier
                .iter()
                .position(|desktop| desktop.monitor == *monitor && desktop.valid());
            let attached = match kept {
                Some(index) => Ok(earlier.swap_remove(index)),
                None => self
                    .create_desktop_window()
                    .and_then(|window| desktop::attach(window, &found.attachment, monitor)),
            };
            match attached {
                Ok(desktop) => self.desktops.borrow_mut().push(desktop),
                Err(error) => refused.push((monitor.device.clone(), error)),
            }
        }
        if found.missing.is_some() {
            // A display that Windows can't describe now keeps the map that it has.
            earlier.retain(|desktop| {
                let device = &desktop.monitor.device;
                chosen(&preferences, &desktop.monitor)
                    && desktop.valid()
                    && found.displays.iter().all(|other| other.device != *device)
            });
            let mut desktops = self.desktops.borrow_mut();
            desktops.append(&mut earlier);
            desktops.sort_by_key(|desktop| !desktop.monitor.primary);
        }
        refused
    }

    /// The hidden window that `desktop::attach` puts behind the icons.
    fn create_desktop_window(&self) -> Result<HWND> {
        // SAFETY: The window has our class and lives as long as this Host, which
        // its procedure uses. All its styles keep it from taking any input.
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let window = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW,
                w!("NetMap.Desktop"),
                w!("Network map"),
                WS_CHILD | WS_DISABLED | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                Some(self.window.get()),
                None,
                Some(instance),
                Some((self as *const Host).cast()),
            )?;
            self.app.map.attach_surface(window);
            Ok(window)
        }
    }

    pub(super) fn window_open(&self) -> bool {
        // SAFETY: Reads our own live window.
        unsafe { IsWindowVisible(self.window.get()).as_bool() }
    }

    /// Explorer can be busy while Windows signs a person in or while it starts
    /// again. So the person hears of it only after some tries, from `title` and
    /// `text`.
    fn desktop_failed(&self, error: &str, (title, text): (String, String)) {
        if self.desktop_since.get().elapsed() < EXPLORER_WAIT {
            // SAFETY: The timer belongs to our live window.
            unsafe {
                SetTimer(Some(self.window.get()), DESKTOP_TIMER, 1000, None);
            }
            return;
        }
        if !self.on_desktop() && !self.window_open() {
            self.open_map();
        }
        eprintln!("The map could not go on the desktop: {error}");
        self.hosting_error(&title, &text);
    }

    /// Takes the `lost` maps, which can't be drawn, off the desktop and tries
    /// again. An error that comes back soon belongs to the same tries, so these
    /// end.
    pub(super) fn desktop_lost(&self, lost: impl Fn(&desktop::Attached) -> bool, error: &str) {
        // No borrow is held when a lost window goes, because that sends messages.
        let (lost, kept): (Vec<_>, _) = self.desktops.take().into_iter().partition(lost);
        self.desktops.replace(kept);
        if lost.is_empty() {
            return;
        }
        if lost.iter().any(|desktop| desktop.since.elapsed() > STEADY) {
            self.desktop_since.set(Instant::now());
        }
        let devices: Vec<_> = lost
            .iter()
            .map(|desktop| desktop.monitor.device.as_str())
            .collect();
        let screens = screen_numbers(&desktop::monitors().0, &devices);
        drop(lost);
        if !self.on_desktop() {
            self.leave_desktop();
        } else if let Err(error) = self.layout() {
            self.fail(error);
            return;
        } else {
            self.refresh_activity();
        }
        self.refresh_key();
        let notice = if screens.is_empty() {
            self.screen_missing()
        } else {
            refusal(&screens)
        };
        self.desktop_failed(error, notice);
    }

    /// The title and the text about a display that Windows doesn't describe.
    fn screen_missing(&self) -> (String, String) {
        if !self.on_desktop() {
            return refusal(&[]);
        }
        (
            "The map isn't on every screen".into(),
            "Windows didn't describe one of your screens.\nTo try again, disconnect that screen and connect it again.".into(),
        )
    }

    pub(super) fn retry_desktop(&self) {
        // SAFETY: Ends only our own window's timer.
        unsafe {
            let _ = KillTimer(Some(self.window.get()), DESKTOP_TIMER);
        }
        self.use_desktop();
    }

    /// The width, height and DPI of the first desktop that shows the map.
    pub(super) fn desktop_size(&self) -> Option<(u32, u32, u32)> {
        let desktops = self.desktops.borrow();
        let first = desktops.first()?;
        let screen = first.monitor.rect;
        // SAFETY: Reads our own live window. Its attachment already placed it.
        let dpi = unsafe { GetDpiForWindow(first.window()) }.max(96);
        Some((
            (screen.right - screen.left).max(0) as u32,
            (screen.bottom - screen.top).max(0) as u32,
            dpi,
        ))
    }

    /// Gives the map the size of its first desktop, and lets go of what only the
    /// closed window needs for drawing.
    pub(super) fn layout_desktop(&self) {
        if let Some((width, height, dpi)) = self.desktop_size() {
            self.app.map.detach();
            self.apply_map_update(self.app.map.resize(width, height, dpi));
        }
    }

    pub(super) fn leave_desktop(&self) {
        self.desktops.take();
        self.app.map.set_desktop(None);
        self.watch_sight();
        self.refresh_activity();
    }

    /// Puts the window in front of the others and gives it the focus. Windows can
    /// refuse that to a program that the person did not use last. A window that is
    /// topmost for a moment then still comes in front, without the focus.
    pub(super) fn bring_to_front(&self) {
        let window = self.window.get();
        // SAFETY: Activates and reorders only our own live window.
        unsafe {
            let _ = SetForegroundWindow(window);
            if GetForegroundWindow() == window {
                return;
            }
            for place in [HWND_TOPMOST, HWND_NOTOPMOST] {
                let _ = SetWindowPos(
                    window,
                    Some(place),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }

    pub(super) fn open_map(&self) {
        self.end_moving();
        self.refresh_native_appearance();
        let window = self.window.get();
        // SAFETY: Open map is an explicit user command to activate our window.
        unsafe {
            if !self.window_open() {
                let _ = ShowWindow(window, SW_SHOWNORMAL);
            } else if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
        }
        self.bring_to_front();
        if let Err(error) = self.layout() {
            self.fail(error);
            return;
        }
        self.show_saved_view();
        self.refresh_sight();
        self.refresh_activity();
    }

    /// Puts the map on the desktop as Explorer or the displays are now, also after
    /// NetMap gave up.
    pub(super) fn recover_desktop(&self) {
        self.leave_desktop();
        self.desktop_since.set(Instant::now());
        self.use_desktop();
    }

    /// Version 4 of the icon's messages puts the event in the low word of
    /// `lparam` and the icon's screen point in `wparam`.
    pub(super) fn tray_message(&self, wparam: WPARAM, lparam: LPARAM) {
        match (lparam.0 & 0xffff) as u32 {
            // A single click does nothing. A window that it opened would close
            // the hidden icons, and the second click would hit what is below.
            WM_LBUTTONDBLCLK | NIN_KEYSELECT => self.open_map(),
            WM_CONTEXTMENU => self.open_menu(point(wparam.0 as isize), false),
            _ => {}
        }
    }

    /// Opens NetMap's menu at a screen point: from the opened map, or from the
    /// notification area.
    pub(super) fn open_menu(&self, at: POINT, on_map: bool) {
        self.app.hover_map(None);
        self.refresh_card();
        // Read once, because each row stands for a place in this list.
        let (displays, _) = desktop::monitors();
        let opened = menu::open(
            self.window.get(),
            Rc::clone(&self.accessibility),
            self.surface(),
            self.menu_items(on_map, &displays),
            at,
        );
        match opened {
            Ok(menu) => {
                self.menu.replace(Some(OpenedMenu {
                    menu,
                    on_map,
                    displays,
                }));
            }
            Err(error) => self.hosting_error("The menu couldn't open", &error.to_string()),
        }
    }

    /// Shows the person's choices, and what they can do now, in a menu that is
    /// still open.
    pub(super) fn refresh_menu(&self) {
        // The borrow ends before the menu changes, which can send messages here.
        let (menu, items) = {
            let opened = self.menu.borrow();
            let Some(opened) = opened.as_ref() else {
                return;
            };
            let Some(menu) = opened.menu.upgrade() else {
                return;
            };
            (menu, self.menu_items(opened.on_map, &opened.displays))
        };
        menu.refresh(self.surface(), items);
    }

    /// The menu's rows. The map's own menu has what changes the map in sight, and
    /// the icon's has all of NetMap. In each, the rows stay the same, and what has
    /// nothing to do now is disabled.
    fn menu_items(&self, on_map: bool, displays: &[Monitor]) -> Vec<menu::Item> {
        let chosen = self.app.preferences().chosen();
        let item = |id, label: &str, shortcut: &str, tick, enabled| menu::Item::Command {
            id,
            label: label.into(),
            shortcut: shortcut.into(),
            tick,
            enabled,
        };
        let command = |id, label: &str, enabled| item(id, label, "", Tick::None, enabled);

        let background = if numbers_screens(displays) {
            let shown = shown(&chosen, displays);
            let ids = ids::IDM_DISPLAY_FIRST..=ids::IDM_DISPLAY_LAST;
            let screens = ids.zip(displays).enumerate().map(|(index, (id, display))| {
                let tick = Tick::Check(shown.contains(&display));
                item(id, &display.label(index + 1), "", tick, true)
            });
            menu::Item::Submenu {
                label: "Desktop background",
                items: screens.collect(),
            }
        } else {
            let tick = Tick::Check(chosen.desktop);
            item(ids::IDM_DESKTOP, "Desktop background", "", tick, true)
        };

        let dots = rows(&DOTS, chosen.dots, true)
            .chain([menu::Item::Separator])
            .chain(rows(
                &DOT_SPEEDS,
                chosen.dot_speed,
                chosen.dots != Dots::Off,
            ));

        let mut view = vec![
            menu::Item::Submenu {
                label: "Moving dots",
                items: dots.collect(),
            },
            menu::Item::Submenu {
                label: "Theme",
                items: rows(&THEMES, chosen.theme, true).collect(),
            },
            item(
                ids::IDM_STATS,
                "Show stats",
                "",
                Tick::Check(chosen.stats),
                true,
            ),
            menu::Item::Separator,
        ];
        let close = |label| item(ids::IDM_CLOSE_MAP, label, "Esc", Tick::None, true);
        // Explorer can refuse the map that the person chose to have there.
        let on_desktop = chosen.desktop && self.on_desktop();
        let exit = command(ids::IDM_EXIT, "Exit", true);
        let shortcut = command(ids::IDM_MOVE_KEY, "Change shortcut…", on_desktop);
        if on_map && self.moving() {
            view.extend([shortcut, menu::Item::Separator, close("Back to desktop")]);
            return view;
        }
        view.extend([
            // NetMap has no way to end the capture except to end itself.
            command(
                ids::IDM_CAPTURE,
                MEASURE_CONNECTIONS,
                self.app.can_capture(),
            ),
            command(ids::IDM_GET_CITY, UPDATE_CITIES, self.app.can_update_city()),
            menu::Item::Separator,
        ]);
        if on_map {
            let mut items = vec![background, menu::Item::Separator];
            items.append(&mut view);
            items.extend([close("Close map"), exit]);
            return items;
        }
        let key = chosen.move_key.to_string();
        let moves = on_desktop && !self.moving();
        let mut items = vec![
            command(ids::IDM_OPEN_MAP, "Open map", true),
            menu::Item::Separator,
            background,
            item(ids::IDM_MOVE_MAP, "Move map", &key, Tick::None, moves),
            shortcut,
            menu::Item::Separator,
        ];
        items.append(&mut view);
        items.push(exit);
        items
    }

    /// The surface of the menu and the hover card. Both blur what lies behind
    /// them, also while the map itself is on the desktop.
    pub(super) fn surface(&self) -> acrylic::Surface {
        let mut appearance = self.app.map.appearance();
        appearance.translucent = self.app.transparency();
        acrylic::Surface::new(appearance)
    }

    /// Starts to measure speeds once if the person allowed it in Setup. NetMap
    /// never shows the administrator prompt by itself: people who left it off
    /// would see the prompt at each start.
    pub(super) fn measure_speeds(&self) {
        if self.may_measure.get() && self.app.traced() == Some(false) {
            self.may_measure.set(false);
            self.app.start_capture(false);
        }
    }

    /// Tells the person once about each thing that went wrong.
    pub(super) fn report_problems(&self) {
        if let Some(tray) = self.tray() {
            for problem in self.app.take_problems() {
                let _ = tray.error(problem.title, &problem.text);
            }
        }
    }

    pub(super) fn hosting_error(&self, title: &str, message: &str) {
        if let Some(tray) = self.tray() {
            let _ = tray.error(title, message);
        }
    }
}

/// What the command `id` stands for in a list of choices.
fn choice<T: Copy>(choices: &[(u16, &str, T)], id: u16) -> Option<T> {
    let found = choices.iter().find(|(command, ..)| *command == id);
    found.map(|(.., value)| *value)
}

/// The rows of a list of choices, of which `chosen` is the one in use.
fn rows<T: Copy + PartialEq>(
    choices: &[(u16, &str, T)],
    chosen: T,
    enabled: bool,
) -> impl Iterator<Item = menu::Item> {
    choices
        .iter()
        .map(move |&(id, label, value)| menu::Item::Command {
            id,
            label: label.into(),
            shortcut: String::new(),
            tick: Tick::Bullet(value == chosen),
            enabled,
        })
}

/// Whether the menu lists the screens by number, which it does for several.
/// A message names a screen by that number only then.
fn numbers_screens(displays: &[Monitor]) -> bool {
    displays.len() > 1
}

/// The numbers in the menu of the displays with these `devices`.
fn screen_numbers(displays: &[Monitor], devices: &[&str]) -> Vec<usize> {
    if !numbers_screens(displays) {
        return Vec::new();
    }
    let named = |display: &Monitor| devices.contains(&display.device.as_str());
    let numbered = (1..).zip(displays);
    numbered
        .filter(|(_, display)| named(display))
        .map(|(number, _)| number)
        .collect()
}

/// Which of `displays` show the map, with the main one first: the person's
/// choices that are connected, and without any the main display.
fn shown<'a>(preferences: &Preferences, displays: &'a [Monitor]) -> Vec<&'a Monitor> {
    if !preferences.desktop {
        return Vec::new();
    }
    let mut shown: Vec<_> = displays
        .iter()
        .filter(|display| preferences.monitors.contains(&display.device))
        .collect();
    if shown.is_empty() {
        let main = displays.iter().find(|display| display.primary);
        shown.extend(main.or(displays.first()));
    }
    shown.sort_by_key(|display| !display.primary);
    shown
}

/// Whether the person wants the map on this display, which without a choice is
/// the main one.
fn chosen(preferences: &Preferences, display: &Monitor) -> bool {
    if preferences.monitors.is_empty() {
        display.primary
    } else {
        preferences.monitors.contains(&display.device)
    }
}

/// Which of `displays` get the map. While these are not `all` of them, the one
/// that Windows can't describe can be the chosen or the main one, and then no
/// other display takes its place.
fn targets<'a>(preferences: &Preferences, displays: &'a [Monitor], all: bool) -> Vec<&'a Monitor> {
    let mut targets = shown(preferences, displays);
    targets.retain(|display| all || chosen(preferences, display));
    targets
}

/// The choices after the person selects `display`. Nothing when that takes the
/// map off the last one.
fn toggled(
    preferences: &Preferences,
    displays: &[Monitor],
    display: &Monitor,
) -> Option<Vec<String>> {
    let shown = shown(preferences, displays);
    // A choice that is not connected now stays, for when it is again.
    let mut next = if shown.is_empty() {
        Vec::new()
    } else {
        preferences.monitors.clone()
    };
    for other in &shown {
        if !next.contains(&other.device) {
            next.push(other.device.clone());
        }
    }
    if !shown.contains(&display) {
        next.push(display.device.clone());
    } else if shown.len() > 1 {
        next.retain(|device| *device != display.device);
    } else {
        return None;
    }
    // The main display alone needs no name, so the map follows it.
    let main = shown.iter().chain([&display]).find(|other| other.primary);
    if main.is_some_and(|main| next == [main.device.as_str()]) {
        next.clear();
    }
    Some(next)
}

/// The title and the text that tell the person where the map couldn't go: on the
/// `screens` with these numbers in the menu, or without any, on the desktop.
fn refusal(screens: &[usize]) -> (String, String) {
    match screens {
        [] => (
            "The map couldn't go on the desktop".into(),
            "Windows didn't allow it.\nTo try again, open the menu. Clear the check mark of Desktop background, or of a screen in its list, then select it again.".into(),
        ),
        [screen] => (
            format!("The map couldn't go on Screen {screen}"),
            format!("Windows didn't allow it.\nTo try again, open the menu and select Desktop background. Clear the check mark of Screen {screen}, then select Screen {screen} again."),
        ),
        [others @ .., last] => {
            let others: Vec<_> = others.iter().map(usize::to_string).collect();
            (
                format!("The map couldn't go on {} screens", screens.len()),
                format!(
                    "Windows didn't allow it on Screens {} and {last}.\nTo try again, open the menu and select Desktop background. Clear the check marks of these screens, then select them again.",
                    others.join(", "),
                ),
            )
        }
    }
}

/// The screen point that a mouse or menu message packs into one value.
pub(super) fn point(packed: isize) -> POINT {
    POINT {
        x: i32::from(packed as i16),
        y: i32::from((packed >> 16) as i16),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_person_ticks_any_displays_and_the_main_one_serves_without_a_choice() {
        let display = |device: &str, primary| Monitor {
            device: device.into(),
            rect: RECT::default(),
            primary,
        };
        let all = [display("A", false), display("B", true), display("C", false)];
        let [a, b, c] = &all;
        let names = |names: &[&str]| {
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        };
        let choices = |desktop, monitors: &[&str]| Preferences {
            desktop,
            monitors: names(monitors),
            ..Default::default()
        };
        let on = |monitors: &[&str]| choices(true, monitors);
        let off = |monitors: &[&str]| choices(false, monitors);

        assert!(shown(&off(&["A"]), &all).is_empty());
        assert_eq!(shown(&on(&[]), &all), [b]);
        assert_eq!(shown(&on(&["gone"]), &all), [b]);
        assert_eq!(shown(&on(&["A", "B", "gone"]), &all), [b, a]);

        // The display that Windows can't describe can be the chosen one.
        assert_eq!(targets(&on(&["gone"]), &all, true), [b]);
        assert!(targets(&on(&["gone"]), &all, false).is_empty());
        assert_eq!(targets(&on(&["A", "gone"]), &all, false), [a]);
        // Without a choice it can be the main one.
        assert_eq!(targets(&on(&[]), &all, false), [b]);
        assert!(targets(&on(&[]), &all[..1], false).is_empty());

        // Off: the selected display alone.
        assert_eq!(toggled(&off(&["C"]), &all, a), Some(names(&["A"])));
        assert_eq!(toggled(&off(&["C"]), &all, b), Some(Vec::new()));
        // On: one more, one less, and none.
        assert_eq!(toggled(&on(&[]), &all, c), Some(names(&["B", "C"])));
        assert_eq!(toggled(&on(&["B", "C"]), &all, b), Some(names(&["C"])));
        assert_eq!(toggled(&on(&["B", "C"]), &all, c), Some(Vec::new()));
        assert_eq!(toggled(&on(&[]), &all, b), None);
        // A display that is unplugged keeps its choice.
        assert_eq!(
            toggled(&on(&["gone"]), &all, a),
            Some(names(&["gone", "B", "A"]))
        );
    }

    #[test]
    fn a_refusal_names_its_screens_and_fits_the_notification() {
        let (title, text) = refusal(&[2]);
        assert!(title.contains("Screen 2"));
        assert!(text.contains("select Screen 2 again"));

        let (title, text) = refusal(&[1, 3]);
        assert!(title.contains("2 screens"));
        assert!(text.contains("Screens 1 and 3"));

        // The menu lists at most 16 screens.
        for count in 0..=16 {
            let (title, text) = refusal(&(1..=count).collect::<Vec<_>>());
            assert!(title.encode_utf16().count() <= 63);
            assert!(text.encode_utf16().count() <= 255);
        }
    }
}
