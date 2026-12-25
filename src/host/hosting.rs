use super::*;
use crate::map::{Input, SpeedCorner};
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

    /// Closes the window. The map returns to the desktop when that is on.
    pub(super) fn close_map(&self) {
        self.app.hover_map(None);
        self.end_moving();
        if self.background_enabled() {
            self.use_desktop();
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
        self.save_window_placement();
        if let Err(error) = self.restore_fullscreen() {
            self.hosting_error("The window couldn't be restored", &error.to_string());
        }
        // SAFETY: Hides only our own window. Its icon opens it again.
        unsafe {
            let _ = ShowWindow(self.window.get(), SW_HIDE);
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
        let choice = (preferences.desktop, preferences.monitor);
        if self.hosting_preferences.borrow().as_ref() == Some(&choice) {
            return;
        }
        let previous = self.hosting_preferences.replace(Some(choice.clone()));
        if previous.is_none() && (self.opens || self.window_open()) {
            // The person started NetMap to see the map, or already opened it.
            return;
        }
        if choice.0 {
            if previous.is_none_or(|old| !old.0) || self.behind_icons() {
                self.leave_desktop();
                self.use_desktop();
            }
        } else if self.behind_icons() {
            self.open_map();
        }
    }

    pub(super) fn on_desktop(&self) -> bool {
        self.desktop_attachment.borrow().is_some()
    }

    /// Whether the map is on the desktop now or on its way there, also while
    /// the person moves it. The saved choice says only where it goes when the
    /// window closes.
    fn behind_icons(&self) -> bool {
        self.on_desktop() || self.background_requested.get() || self.moving()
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
                let index = usize::from(id - ids::IDM_DISPLAY_FIRST);
                let Some(display) = self.displays.borrow().get(index).cloned() else {
                    return true;
                };
                let mut desired = self.app.preferences().committed;
                // An empty name follows the primary display when that changes.
                desired.monitor = if display.primary {
                    String::new()
                } else {
                    display.device
                };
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

    pub(super) fn use_desktop(&self) {
        if self.on_desktop() || self.background_requested.get() {
            return;
        }
        // Without its icon, a map on the desktop could not be opened or ended.
        if self.tray.get().is_none()
            && let Err(error) = self.show_tray()
        {
            self.desktop_failed(&error.to_string());
            return;
        }
        self.app.hover_map(None);
        self.save_window_placement();
        self.background_requested.set(true);
        self.apply_map_update(self.app.map.input(Input::Cancel));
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
            let choice = self.app.preferences().committed.monitor;
            let monitor = desktop::chosen(&monitors, &choice)
                .ok_or_else(|| "No connected display is available".to_string())?;
            self.ensure_map().map_err(|error| error.to_string())?;
            let attached = desktop::attach(self.map_window.get(), &attachment, monitor)
                .map_err(|error| error.to_string())?;
            self.desktop_monitor.replace(Some(monitor.clone()));
            self.desktop_attachment.replace(Some(attached));
            self.app.set_background(true);
            // SAFETY: The timer belongs to our live window.
            unsafe {
                SetTimer(Some(self.window.get()), SIGHT_TIMER, 1000, None);
            }
            // Notifications and this icon's menu use the bottom of the screen.
            self.app.map.set_corner(SpeedCorner::Top);
            self.layout_desktop().map_err(|error| error.to_string())?;
            self.show_saved_view();
            // SAFETY: Keep normal placement and controls hidden while the same
            // map HWND is displayed under Explorer. After a move the person
            // returns to the desktop, and not to the window that was used last.
            unsafe {
                if self.moving() && !activity::foreign_foreground() {
                    let _ = SetForegroundWindow(GetShellWindow());
                }
                let _ = ShowWindow(self.window.get(), SW_HIDE);
            }
            // A moved map stayed in front until it was on the desktop again.
            self.restore_fullscreen()
                .map_err(|error| error.to_string())?;
            self.refresh_native_appearance();
            self.refresh_activity();
            Ok(())
        });
        if let Err(error) = result {
            self.leave_desktop();
            self.desktop_failed(&error);
        }
    }

    fn window_open(&self) -> bool {
        // SAFETY: Reads our own live window.
        unsafe { IsWindowVisible(self.window.get()).as_bool() }
    }

    /// Explorer can be busy while Windows signs a person in, which is when it
    /// starts NetMap. So the map opens in its window only after some tries.
    fn desktop_failed(&self, error: &str) {
        if !self.window_open() && self.started.elapsed() < EXPLORER_WAIT {
            // SAFETY: The timer belongs to our live window.
            unsafe {
                SetTimer(Some(self.window.get()), DESKTOP_TIMER, 1000, None);
            }
            return;
        }
        self.open_map();
        eprintln!("The map could not go on the desktop: {error}");
        self.hosting_error(
            "The map couldn't go on the desktop",
            "Windows didn't allow it.\nTo try again, close the map.",
        );
    }

    pub(super) fn retry_desktop(&self) {
        // SAFETY: Ends only our own window's timer.
        unsafe {
            let _ = KillTimer(Some(self.window.get()), DESKTOP_TIMER);
        }
        if self.background_enabled() && !self.window_open() {
            self.use_desktop();
        }
    }

    pub(super) fn layout_desktop(&self) -> Result<()> {
        let Some(monitor) = self.desktop_monitor.borrow().clone() else {
            return Ok(());
        };
        let map = self.map_window.get();
        // SAFETY: The existing map child is owned by this thread. Desktop
        // attachment already established its rectangle in Explorer coordinates.
        let dpi = unsafe { GetDpiForWindow(map) }.max(96);
        self.apply_map_update(self.app.map.resize(
            (monitor.rect.right - monitor.rect.left).max(0) as u32,
            (monitor.rect.bottom - monitor.rect.top).max(0) as u32,
            dpi,
        ));
        Ok(())
    }

    pub(super) fn leave_desktop(&self) {
        self.background_requested.set(false);
        let attached = self.desktop_attachment.take();
        if let Some(attached) = attached
            && let Err(error) = attached.detach()
        {
            eprintln!("The map could not leave the desktop: {error}");
            self.hosting_error(
                "The map couldn't leave the desktop",
                "Windows didn't allow it.\nTo try again, exit NetMap and open it again.",
            );
        }
        self.desktop_monitor.take();
        self.app.set_background(false);
        self.in_sight.set(1.0);
        // SAFETY: Ends only our own window's timer.
        unsafe {
            let _ = KillTimer(Some(self.window.get()), SIGHT_TIMER);
        }
    }

    pub(super) fn open_map(&self) {
        self.leave_desktop();
        self.end_moving();
        self.app.map.set_corner(SpeedCorner::Bottom);
        if let Err(error) = self
            .restore_fullscreen()
            .and_then(|_| self.ensure_map())
            .and_then(|_| self.layout())
        {
            self.fail(error);
            return;
        }
        self.show_saved_view();
        self.refresh_native_appearance();
        // SAFETY: Open map is an explicit user command to activate our window.
        unsafe {
            let _ = ShowWindow(self.window.get(), SW_SHOWNORMAL);
            let _ = SetForegroundWindow(self.window.get());
        }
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
            // A map on the desktop stays there: only Open map takes it away.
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
        if self.on_desktop() {
            items.push(menu::Item::Command {
                id: ids::IDM_MOVE_MAP,
                label: "Move map".into(),
                shortcut: self.app.preferences().committed.move_key.to_string(),
                checked: false,
            });
        }
        if self.on_desktop() || self.moving() {
            items.push(command(ids::IDM_MOVE_KEY, "Change shortcut", false));
        }
        let displays = desktop::monitors().unwrap_or_default();
        if displays.len() > 1 {
            let choice = self.app.preferences().committed.monitor;
            let used = desktop::chosen(&displays, &choice).map(|used| used.device.clone());
            items.push(menu::Item::Submenu {
                label: "Display",
                items: (ids::IDM_DISPLAY_FIRST..=ids::IDM_DISPLAY_LAST)
                    .zip(&displays)
                    .enumerate()
                    .map(|(index, (id, display))| {
                        let checked = used.as_ref() == Some(&display.device);
                        command(id, &display.label(index + 1), checked)
                    })
                    .collect(),
            });
        }
        self.displays.replace(displays);
        items.push(command(
            ids::IDM_CAPTURE,
            "Measure speeds",
            self.app.capturing(),
        ));
        if let Some(label) = self.app.city_command() {
            items.push(command(ids::IDM_GET_CITY, label, false));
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

    pub(super) fn ensure_map(&self) -> Result<()> {
        if !self.map_window.get().is_invalid() {
            return Ok(());
        }
        // SAFETY: Recreate only our own child if Explorer destroyed its former
        // parent. The stable Host allocation and Application state survive.
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let map = CreateWindowExW(
                Default::default(),
                w!("NetMap.Map"),
                w!("Network map"),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                Some(self.window.get()),
                Some(HMENU(ids::IDC_MAP as usize as *mut _)),
                Some(instance),
                Some((self as *const Host).cast()),
            )?;
            self.map_window.set(map);
            self.accessibility.attach(map)?;
            self.app.map.attach(map)?;
        }
        Ok(())
    }
}

/// The screen point that a mouse or menu message packs into one value.
pub(super) fn point(packed: isize) -> POINT {
    POINT {
        x: i32::from(packed as i16),
        y: i32::from((packed >> 16) as i16),
    }
}
