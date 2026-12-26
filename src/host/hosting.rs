use super::*;
use crate::map::Input;
use windows::Win32::{
    Foundation::POINT,
    UI::Shell::{NIN_SELECT, NINF_KEY},
};

const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
/// How long a new NetMap waits for Explorer to accept its icon and its map.
const EXPLORER_WAIT: Duration = Duration::from_secs(15);

impl Host {
    pub(super) fn background_enabled(&self) -> bool {
        self.app.preferences().committed.desktop
    }

    pub(super) fn preferences_loaded(&self) -> bool {
        !matches!(
            self.app.preferences().phase,
            crate::app::settings::Phase::Loading
        )
    }

    /// Closes the window. A map on the desktop stays there.
    pub(super) fn close_map(&self) {
        self.app.hover_map(None);
        if self.moving() {
            self.end_moving();
            return;
        }
        if self.tray.get().is_none() {
            // Nothing could open a hidden window again, so this ends NetMap.
            // SAFETY: Posts only to our own window.
            unsafe {
                let _ = PostMessageW(Some(self.window.get()), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            return;
        }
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

    /// Shows the icon that opens the map and its menu.
    pub(super) fn show_tray(&self) -> Result<()> {
        let _ = self
            .tray
            .set(tray::Tray::new(self.window.get(), TRAY_MESSAGE)?);
        Ok(())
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

    /// Which of `displays` show the map, by the saved choice.
    fn shown<'a>(&self, displays: &'a [desktop::Monitor]) -> Vec<&'a desktop::Monitor> {
        let preferences = self.app.preferences().committed;
        if preferences.desktop {
            desktop::chosen(displays, &preferences.monitors)
        } else {
            Vec::new()
        }
    }

    /// Whether the map is on the desktop now or on its way there. The saved
    /// choice can differ, because Explorer can refuse the map.
    fn behind_icons(&self) -> bool {
        self.on_desktop() || self.background_requested.get()
    }

    pub(super) fn hosting_command(&self, id: u16) -> bool {
        match id {
            ids::IDM_OPEN_MAP => self.open_map(),
            ids::IDM_CLOSE_MAP => self.close_map(),
            ids::IDM_MOVE_MAP => self.move_map(),
            ids::IDM_MOVE_KEY => self.change_key(),
            // NetMap has no way to end the capture except to end itself.
            ids::IDM_CAPTURE if self.app.capturing() => {}
            ids::IDM_CAPTURE => self.app.start_capture(true),
            ids::IDM_GET_CITY => self.app.download_city(),
            ids::IDM_DISPLAY_FIRST..=ids::IDM_DISPLAY_LAST => {
                let displays = self.displays.borrow().clone();
                let index = usize::from(id - ids::IDM_DISPLAY_FIRST);
                let Some(display) = displays.get(index) else {
                    return true;
                };
                let mut desired = self.app.preferences().committed;
                let next = desktop::toggled(&self.shown(&displays), &desired.monitors, display);
                desired.desktop = next.is_some();
                // Turned on again, the map returns to the displays it was on.
                desired.monitors = next.unwrap_or(desired.monitors);
                self.app.save_preferences(desired);
            }
            ids::IDM_DESKTOP => {
                let mut desired = self.app.preferences().committed;
                desired.desktop = !desired.desktop;
                self.app.save_preferences(desired);
            }
            _ => return false,
        }
        true
    }

    /// Puts the map on each chosen display that does not show it yet.
    pub(super) fn use_desktop(&self) {
        if self.background_requested.get() {
            return;
        }
        // Without its icon, a map on the desktop could not be opened or ended.
        if self.tray.get().is_none()
            && let Err(error) = self.show_tray()
        {
            self.desktop_failed(&error.to_string());
            return;
        }
        self.background_requested.set(true);
        self.app.discover_desktop();
    }

    pub(super) fn accept_desktop(&self) {
        let Some(result) = self.app.take_desktop_result() else {
            return;
        };
        let requested = self.background_requested.replace(false);
        if !requested || !self.background_enabled() {
            return;
        }
        let result = result.and_then(|(attachment, monitors)| {
            let refused = self.attach_desktops(&attachment, &monitors);
            if self.on_desktop() {
                // SAFETY: The timer belongs to our live window.
                unsafe {
                    SetTimer(Some(self.window.get()), SIGHT_TIMER, 1000, None);
                }
                self.layout().map_err(|error| error.to_string())?;
                self.show_saved_view();
                self.refresh_activity();
            }
            refused.map_or(Ok(()), |error| Err(error.to_string()))
        });
        if let Err(error) = result {
            if !self.on_desktop() {
                self.leave_desktop();
            }
            self.desktop_failed(&error);
        }
    }

    /// Gives each chosen display its map, and takes it off the others. A display
    /// that shows it already keeps its window, so its map does not blink. Returns
    /// the last refusal; the other displays still get their map.
    fn attach_desktops(
        &self,
        attachment: &desktop::Attachment,
        monitors: &[desktop::Monitor],
    ) -> Option<Error> {
        let mut earlier = self.desktops.take();
        let mut refused = None;
        for monitor in self.shown(monitors) {
            let kept = earlier
                .iter()
                .position(|desktop| desktop.monitor == *monitor && desktop.valid());
            let attached = match kept {
                Some(index) => Ok(earlier.swap_remove(index)),
                None => self
                    .create_desktop_window()
                    .and_then(|window| desktop::attach(window, attachment, monitor)),
            };
            match attached {
                Ok(desktop) => self.desktops.borrow_mut().push(desktop),
                Err(error) => refused = Some(error),
            }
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
            if let Err(error) = self.app.map.attach_surface(window) {
                let _ = DestroyWindow(window);
                return Err(error);
            }
            Ok(window)
        }
    }

    pub(super) fn window_open(&self) -> bool {
        // SAFETY: Reads our own live window.
        unsafe { IsWindowVisible(self.window.get()).as_bool() }
    }

    /// Explorer can be busy while Windows signs a person in, which is when it
    /// starts NetMap. So the person hears of it only after some tries.
    fn desktop_failed(&self, error: &str) {
        if self.started.elapsed() < EXPLORER_WAIT {
            // SAFETY: The timer belongs to our live window.
            unsafe {
                SetTimer(Some(self.window.get()), DESKTOP_TIMER, 1000, None);
            }
            return;
        }
        if !self.window_open() {
            self.open_map();
        }
        eprintln!("The map could not go on the desktop: {error}");
        self.hosting_error(
            "The map couldn't go on the desktop",
            "Windows didn't allow it.\nTo try again, turn Desktop background off and on in the menu.",
        );
    }

    pub(super) fn retry_desktop(&self) {
        // SAFETY: Ends only our own window's timer.
        unsafe {
            let _ = KillTimer(Some(self.window.get()), DESKTOP_TIMER);
        }
        if self.background_enabled() {
            self.use_desktop();
        }
    }

    /// Gives the map the size of its first desktop, and lets go of what only the
    /// closed window needs for drawing.
    pub(super) fn layout_desktop(&self) {
        let first = |desktop: &desktop::Attached| (desktop.window(), desktop.monitor.rect);
        let Some((window, screen)) = self.desktops.borrow().first().map(first) else {
            return;
        };
        self.app.map.detach();
        // SAFETY: Reads our own live window. Its attachment already placed it.
        let dpi = unsafe { GetDpiForWindow(window) }.max(96);
        self.apply_map_update(self.app.map.resize(
            (screen.right - screen.left).max(0) as u32,
            (screen.bottom - screen.top).max(0) as u32,
            dpi,
        ));
    }

    pub(super) fn leave_desktop(&self) {
        self.background_requested.set(false);
        self.desktops.take();
        // SAFETY: Ends only our own window's timer.
        unsafe {
            let _ = KillTimer(Some(self.window.get()), SIGHT_TIMER);
        }
        self.refresh_activity();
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
            let _ = SetForegroundWindow(window);
        }
        if let Err(error) = self.layout() {
            self.fail(error);
            return;
        }
        self.show_saved_view();
        self.refresh_activity();
    }

    pub(super) fn recover_desktop(&self) {
        if let Some(tray) = self.tray.get() {
            let _ = tray.readd();
        }
        // Recovery notifications can arrive again after detachment but before
        // the same outstanding discovery completes. Preserve that intent;
        // Application already coalesces discovery while its worker is pending.
        let requested = self.on_desktop() || self.background_requested.get();
        self.leave_desktop();
        if self.background_enabled() && requested {
            self.background_requested.set(true);
            self.app.discover_desktop();
        }
    }

    /// Version 4 of the icon's messages puts the event in the low word of
    /// `lparam` and the icon's screen point in `wparam`.
    pub(super) fn tray_message(&self, wparam: WPARAM, lparam: LPARAM) {
        match (lparam.0 & 0xffff) as u32 {
            // On the desktop the map already shows, so the icon gives its menu.
            NIN_SELECT | NIN_KEYSELECT if !self.behind_icons() => self.open_map(),
            NIN_SELECT | NIN_KEYSELECT | WM_CONTEXTMENU => {
                self.open_menu(point(wparam.0 as isize), false);
            }
            _ => {}
        }
    }

    /// Opens NetMap's menu at a screen point: from the opened map, or from the
    /// notification area.
    pub(super) fn open_menu(&self, at: POINT, on_map: bool) {
        self.app.hover_map(None);
        self.refresh_card();
        let command = |id, label: &str, checked| menu::Item::Command {
            id,
            label: label.into(),
            shortcut: String::new(),
            checked,
        };
        let mut items = vec![
            if on_map {
                menu::Item::Command {
                    id: ids::IDM_CLOSE_MAP,
                    label: if self.moving() {
                        "Back to desktop".into()
                    } else {
                        "Close map".into()
                    },
                    shortcut: "Esc".into(),
                    checked: false,
                }
            } else {
                command(ids::IDM_OPEN_MAP, "Open map", false)
            },
            command(
                ids::IDM_DESKTOP,
                "Desktop background",
                self.background_enabled(),
            ),
        ];
        if self.on_desktop() && !self.moving() {
            items.push(menu::Item::Command {
                id: ids::IDM_MOVE_MAP,
                label: "Move map".into(),
                shortcut: self.app.preferences().committed.move_key.to_string(),
                checked: false,
            });
        }
        if self.on_desktop() {
            items.push(command(ids::IDM_MOVE_KEY, "Change shortcut", false));
        }
        let displays = desktop::monitors().unwrap_or_default();
        if displays.len() > 1 {
            let shown = self.shown(&displays);
            items.push(menu::Item::Submenu {
                label: "Display",
                items: (ids::IDM_DISPLAY_FIRST..=ids::IDM_DISPLAY_LAST)
                    .zip(&displays)
                    .enumerate()
                    .map(|(index, (id, display))| {
                        let checked = shown.contains(&display);
                        command(id, &display.label(index + 1), checked)
                    })
                    .collect(),
            });
        }
        self.displays.replace(displays);
        items.push(command(
            ids::IDM_CAPTURE,
            crate::app::MEASURE_CONNECTIONS,
            self.app.capturing(),
        ));
        if self.app.can_update_city() {
            items.push(command(ids::IDM_GET_CITY, crate::app::UPDATE_CITIES, false));
        }
        items.extend([menu::Item::Separator, command(ids::IDM_EXIT, "Exit", false)]);
        if let Err(error) = menu::open(
            self.window.get(),
            Rc::clone(&self.accessibility),
            self.surface(),
            items,
            at,
        ) {
            self.hosting_error("The menu couldn't open", &error.to_string());
        }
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
        // The elevated collector also reports gaps as restricted coverage.
        if self.may_measure.get() && self.app.restricted() && !self.app.capturing() {
            self.may_measure.set(false);
            self.app.start_capture(false);
        }
    }

    /// Tells the person once about each command that failed.
    pub(super) fn report_problem(&self) {
        let problem = self.app.problem();
        if *self.reported.borrow() == problem {
            return;
        }
        if let (Some(problem), Some(tray)) = (&problem, self.tray.get()) {
            let _ = tray.error(problem.title, &problem.text);
        }
        self.reported.replace(problem);
    }

    pub(super) fn hosting_error(&self, title: &str, message: &str) {
        if let Some(tray) = self.tray.get() {
            let _ = tray.error(title, message);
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
