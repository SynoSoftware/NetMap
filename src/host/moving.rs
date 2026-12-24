//! Moving the map that is on the desktop. It comes in front of the icons, at
//! the size it has there, takes the mouse, and goes back behind them.

use super::*;
use crate::app::settings::Shortcut;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const HINT: &str = "Drag to move  ·  Wheel to zoom  ·  Esc when done";
const ASK: &str = "Press the new keys for moving the map  ·  Esc to cancel";
const UNFIT: &str = "Hold Win, Ctrl or Alt, and press a letter, a number or F1 to F24";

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

    pub(super) fn move_map(&self) {
        let Some(monitor) = self.desktop_monitor.borrow().clone() else {
            return;
        };
        self.leave_desktop();
        if let Err(error) = self
            .ensure_map()
            .and_then(|_| self.enter_fullscreen(monitor.rect))
        {
            self.open_map();
            self.hosting_error("The map could not be moved", &error.to_string());
            return;
        }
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

    pub(super) fn end_moving(&self) {
        self.choosing.set(false);
        self.show_hint("");
    }

    /// Holds the key only while the person looks at the map: most of it is in
    /// sight, or the desktop has the focus. Otherwise every other program can
    /// use it. While the map moves, the same key ends that.
    pub(super) fn refresh_key(&self) {
        let window = self.window.get();
        if window.is_invalid() {
            return;
        }
        let wanted = if self.moving() {
            !self.choosing.get()
        } else {
            self.on_desktop() && (self.in_sight.get() >= 0.5 || activity::desktop_foreground())
        };
        let key = wanted.then(|| self.app.preferences().committed.move_key);
        if let Some(refused) = self.hotkey.set(window, key) {
            self.hosting_error(
                &format!("{refused} does not move the map"),
                "Another program uses this key.\nTo choose another key, open the menu and choose Change move key.",
            );
        }
    }

    /// Asks for the key in the line that says how to move the map.
    pub(super) fn change_key(&self) {
        if !self.moving() {
            self.move_map();
        }
        if self.moving() {
            self.choosing.set(true);
            self.refresh_key();
            self.show_hint(ASK);
        }
    }

    pub(super) fn choose_key(&self, key: u16) {
        match VIRTUAL_KEY(key) {
            VK_ESCAPE => return self.close_map(),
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
                "Another program uses {shortcut}. Press other keys  ·  Esc to cancel"
            ));
        }
        Hotkey::unregister(window);
        let mut desired = self.app.preferences().committed;
        desired.move_key = shortcut;
        if !self.app.save_preferences(desired) {
            return self.show_hint("The key could not be saved. Press the keys again");
        }
        self.choosing.set(false);
        self.show_hint(&format!("{shortcut} now moves the map  ·  {HINT}"));
        self.refresh_key();
    }
}
