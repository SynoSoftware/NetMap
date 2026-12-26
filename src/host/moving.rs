//! Moving the map on the desktop. The window covers the screen in front of the
//! icons, so the map takes the mouse at the size that it has behind them.

use super::*;
use crate::{
    app::settings::{Change, Shortcut},
    map::{Input, SpeedCorner},
};
use windows::Win32::{Foundation::POINT, UI::Input::KeyboardAndMouse::*};

const HINT: &str = "Drag to move  ·  Scroll to zoom  ·  Esc to finish";
const ASK: &str = "Press a new shortcut  ·  Esc to cancel";
const UNFIT: &str = "Use Win, Ctrl, or Alt with a letter, a number, or F1 to F24";

/// The shortcut that Windows sends to NetMap now.
#[derive(Default)]
pub(super) struct Hotkey {
    registered: Cell<Option<Shortcut>>,
    refused: Cell<Option<Shortcut>>,
}

impl Hotkey {
    const ID: i32 = 1;

    fn register(window: HWND, shortcut: Shortcut) -> bool {
        let mut held = MOD_NOREPEAT;
        for (used, modifier) in [
            (shortcut.win, MOD_WIN),
            (shortcut.control, MOD_CONTROL),
            (shortcut.alt, MOD_ALT),
            (shortcut.shift, MOD_SHIFT),
        ] {
            if used {
                held |= modifier;
            }
        }
        // SAFETY: Registers for our live window; Windows refuses a used key.
        unsafe { RegisterHotKey(Some(window), Self::ID, held, u32::from(shortcut.key())) }.is_ok()
    }

    fn unregister(window: HWND) {
        // SAFETY: Releases only this window's own registration.
        unsafe {
            let _ = UnregisterHotKey(Some(window), Self::ID);
        }
    }

    /// Takes or releases the key. Returns a key that Windows refuses, the first
    /// time that it does.
    fn set(&self, window: HWND, wanted: Option<Shortcut>) -> Option<Shortcut> {
        if self.registered.get() == wanted {
            return None;
        }
        if self.registered.take().is_some() {
            Self::unregister(window);
        }
        let shortcut = wanted?;
        if Self::register(window, shortcut) {
            self.registered.set(wanted);
            self.refused.set(None);
            return None;
        }
        (self.refused.replace(wanted) != wanted).then_some(shortcut)
    }
}

impl Host {
    pub(super) fn moving(&self) -> bool {
        self.fullscreen.borrow().is_some()
    }

    /// The display to move the map on: the one with the pointer, if it shows the
    /// map, and otherwise the main one of those that do.
    fn moving_screen(&self) -> Option<RECT> {
        let mut at = POINT::default();
        // SAFETY: Reads the pointer's place into a local point.
        unsafe {
            let _ = GetCursorPos(&mut at);
        }
        let desktops = self.desktops.borrow();
        let mut screens = desktops.iter().map(|desktop| desktop.monitor.rect);
        let first = screens.next()?;
        let pointed = std::iter::once(first).chain(screens).find(|screen| {
            (screen.left..screen.right).contains(&at.x)
                && (screen.top..screen.bottom).contains(&at.y)
        });
        Some(pointed.unwrap_or(first))
    }

    pub(super) fn move_map(&self) {
        let Some(screen) = self.moving_screen() else {
            return;
        };
        if self.moving() {
            return;
        }
        self.app.hover_map(None);
        if let Err(error) = self.enter_fullscreen(screen) {
            self.hosting_error("The map couldn't be moved", &error.to_string());
            return;
        }
        self.app.map.set_corner(SpeedCorner::Top);
        self.show_hint(HINT);
        self.refresh_native_appearance();
        // SAFETY: The person asked to move the map, so its window comes in front.
        unsafe {
            let _ = ShowWindow(self.window.get(), SW_SHOW);
            let _ = SetForegroundWindow(self.window.get());
        }
        self.refresh_activity();
        self.refresh_key();
    }

    pub(super) fn show_hint(&self, hint: &str) {
        if self.app.map.set_hint(hint) {
            self.apply_map_update(crate::map::Update {
                changed: true,
                capture: self.app.map.capture(),
            });
        }
    }

    /// Gives the window its earlier place back, and closes it if it was closed.
    pub(super) fn end_moving(&self) {
        let Some(front) = self.fullscreen.borrow().map(|saved| saved.front) else {
            return;
        };
        self.choosing.set(false);
        self.apply_map_update(self.app.map.input(Input::Cancel));
        // The desktop draws the moved map before the window in front of it goes.
        for desktop in &*self.desktops.borrow() {
            desktop.in_sight.set(1.0);
            // SAFETY: Marks only our own live window.
            unsafe {
                let _ = InvalidateRect(Some(desktop.window()), None, false);
            }
        }
        self.draw_desktops();
        let turned_away = activity::foreign_foreground();
        if let Err(error) = self.restore_fullscreen() {
            self.hosting_error("The window couldn't be restored", &error.to_string());
        }
        if !turned_away {
            // SAFETY: Reads and activates windows by their handles, which Windows
            // checks. The desktop takes the focus when nothing else can.
            unsafe {
                if front != self.window.get() && IsWindowVisible(front).as_bool() {
                    let _ = SetForegroundWindow(front);
                } else if self.window_open() {
                    self.bring_to_front();
                } else {
                    let _ = SetForegroundWindow(GetShellWindow());
                }
            }
        }
        self.app.map.set_corner(SpeedCorner::Bottom);
        self.show_hint("");
        self.save_window_placement();
        self.refresh_native_appearance();
        self.refresh_activity();
        self.refresh_key();
    }

    /// Holds the key only while the person looks at the map: most of it is in
    /// sight, or the desktop has the focus. Otherwise every other program can
    /// use it. While the map moves, the same key ends that.
    pub(super) fn refresh_key(&self) {
        let window = self.window.get();
        if window.is_invalid() {
            return;
        }
        let seen = |desktop: &desktop::Attached| desktop.in_sight.get() >= 0.5;
        let looks = || {
            self.on_desktop()
                && (self.desktops.borrow().iter().any(seen) || activity::desktop_foreground())
        };
        let wanted = !self.choosing.get() && (self.moving() || looks());
        let key = wanted.then(|| self.app.preferences().committed.move_key);
        if let Some(refused) = self.hotkey.set(window, key) {
            self.hosting_error(
                &format!("{refused} doesn't move the map"),
                "Another app uses this shortcut.\nTo change it, right-click the NetMap icon on the taskbar and select Change shortcut.",
            );
        }
    }

    /// Asks for the key in a line on the map: in its window, or on the desktop
    /// when the window is closed.
    pub(super) fn change_key(&self) {
        if !self.moving() {
            if self.window_open() {
                self.open_map();
            } else {
                self.move_map();
            }
        }
        if self.window_open() {
            self.choosing.set(true);
            self.refresh_key();
            self.show_hint(ASK);
        }
    }

    /// Keeps the key as it is, when the window asks for a new one.
    pub(super) fn stop_choosing(&self) {
        if self.choosing.replace(false) {
            self.show_hint("");
            self.refresh_key();
        }
    }

    /// Takes the answer about a new key off the window.
    pub(super) fn clear_hint(&self) {
        // SAFETY: Ends only our own window's timer.
        unsafe {
            let _ = KillTimer(Some(self.window.get()), HINT_TIMER);
        }
        if !self.choosing.get() {
            self.show_hint("");
        }
    }

    pub(super) fn choose_key(&self, key: u16) {
        match VIRTUAL_KEY(key) {
            VK_ESCAPE if self.moving() => return self.close_map(),
            VK_ESCAPE => return self.stop_choosing(),
            VK_CONTROL | VK_MENU | VK_SHIFT | VK_LWIN | VK_RWIN => return,
            _ => {}
        }
        // SAFETY: Reads this UI thread's keyboard state.
        let held = |key: VIRTUAL_KEY| unsafe { GetKeyState(i32::from(key.0)) } < 0;
        let Some(shortcut) = Shortcut::new(
            held(VK_LWIN) || held(VK_RWIN),
            held(VK_CONTROL),
            held(VK_MENU),
            held(VK_SHIFT),
            key,
        ) else {
            return self.show_hint(UNFIT);
        };
        let window = self.window.get();
        if !Hotkey::register(window, shortcut) {
            return self.show_hint(&format!(
                "Another app uses {shortcut}. Press a different one  ·  Esc to cancel"
            ));
        }
        Hotkey::unregister(window);
        self.app.change_preferences([Change::MoveKey(shortcut)]);
        self.choosing.set(false);
        self.show_hint(&format!("{shortcut} now moves the map on the desktop"));
        // SAFETY: The timer belongs to our live window.
        unsafe {
            SetTimer(Some(window), HINT_TIMER, 4000, None);
        }
        self.refresh_key();
    }
}
