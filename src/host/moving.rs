//! Moving the map on the desktop. The window covers the screen in front of the
//! icons, so the map takes the mouse at the size that it has behind them.

use super::*;
use crate::{
    app::settings::{Change, Shortcut},
    map::{Help, Input, SpeedCorner},
};
use windows::Win32::{Foundation::POINT, UI::Input::KeyboardAndMouse::*};

const ASK: &str = "Press a new shortcut  ·  Esc to cancel";
const UNFIT: &str = "Use Win, Ctrl, or Alt with a letter, a number, or F1 to F24";

/// The window as it was before it covered a screen to move the map.
#[derive(Clone, Copy)]
pub(super) struct Windowed {
    pub(super) placement: WINDOWPLACEMENT,
    /// The window that the person used before this one covered the screen.
    front: HWND,
    style: i32,
    extended: i32,
}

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
        self.moving.get().is_some()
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
        self.point_at(None);
        if let Err(error) = self.cover(screen) {
            self.hosting_error("The map couldn't be moved", &error.to_string());
            return;
        }
        self.app.map.set_corner(SpeedCorner::Top);
        self.set_help(Some(Help::Moving));
        self.refresh_native_appearance();
        // SAFETY: The person asked to move the map, so its window comes in front.
        unsafe {
            let _ = ShowWindow(self.window.get(), SW_SHOW);
            let _ = SetForegroundWindow(self.window.get());
        }
        self.refresh_activity();
        self.refresh_key();
    }

    /// Covers `screen` with the window, which stays hidden until its caller shows
    /// it.
    fn cover(&self, screen: RECT) -> Result<()> {
        let window = self.window.get();
        if window.is_invalid() {
            return Ok(());
        }
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        // SAFETY: Reads and changes only our own window, with no borrow held.
        unsafe {
            GetWindowPlacement(window, &mut placement)?;
            let minimized = IsIconic(window).as_bool();
            if !self.window_open() {
                placement.showCmd = SW_HIDE.0 as u32;
            } else if !minimized && placement.showCmd == SW_SHOWNORMAL.0 as u32 {
                // The person can have turned to another program by then.
                placement.showCmd = SW_SHOWNOACTIVATE.0 as u32;
            }
            // ShowWindow below clears these two, and they must not come back.
            let mut cleared = WS_VISIBLE;
            if minimized {
                cleared |= WS_MINIMIZE;
            }
            let style = GetWindowLongW(window, GWL_STYLE) & !(cleared.0 as i32);
            let extended = GetWindowLongW(window, GWL_EXSTYLE);
            // Set before the calls below, which send messages that change sizes.
            self.moving.set(Some(Windowed {
                placement,
                front: GetForegroundWindow(),
                style,
                extended,
            }));
            if minimized {
                // A minimized window could not cover the screen.
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            }
            let _ = ShowWindow(window, SW_HIDE);
            SetWindowLongW(window, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW.0 as i32));
            SetWindowLongW(
                window,
                GWL_EXSTYLE,
                extended & !((WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_DLGMODALFRAME).0 as i32),
            );
            let covered = SetWindowPos(
                window,
                None,
                screen.left,
                screen.top,
                screen.right - screen.left,
                screen.bottom - screen.top,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            )
            .and_then(|_| self.layout_window());
            if covered.is_err() {
                let _ = self.uncover();
            }
            covered
        }
    }

    /// Gives the window its earlier styles and place back.
    fn uncover(&self) -> Result<()> {
        let Some(saved) = self.moving.get() else {
            return Ok(());
        };
        let window = self.window.get();
        // SAFETY: Changes only our own window, with no borrow held.
        let restored = unsafe {
            let _ = ShowWindow(window, SW_HIDE);
            SetWindowLongW(window, GWL_STYLE, saved.style);
            SetWindowLongW(window, GWL_EXSTYLE, saved.extended);
            SetWindowPlacement(window, &saved.placement).and_then(|_| {
                SetWindowPos(
                    window,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                )
            })
        };
        // The map counts as moving until here, because a move between screens
        // must not rescale either size.
        self.moving.set(None);
        restored?;
        self.layout()
    }

    pub(super) fn show_hint(&self, hint: &str) {
        if self.app.map.set_hint(hint) {
            self.redraw_window();
        }
    }

    /// Gives the window its earlier place back, and closes it if it was closed.
    pub(super) fn end_moving(&self) {
        let Some(front) = self.moving.get().map(|saved| saved.front) else {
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
        if let Err(error) = self.uncover() {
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
        self.set_help(None);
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
