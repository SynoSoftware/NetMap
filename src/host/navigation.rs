// Ported from TinyTorrent2 PeerMap/Navigation.cs at 95be5335eff5261d4f94b2e77a4bc0db0dcbf151.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::map::{Capture, Command, Direction, Help, Input, Update};
use windows::Win32::{
    Foundation::POINT,
    Graphics::Gdi::{ClientToScreen, ScreenToClient},
    System::SystemServices::{MK_LBUTTON, MK_SHIFT},
    UI::Controls::WM_MOUSELEAVE,
    UI::HiDpi::GetSystemMetricsForDpi,
    UI::Input::KeyboardAndMouse::*,
};
use windows_numerics::Vector2;

/// The height, in DIPs, of the strip where a title bar would be.
const TITLE: f32 = 32.0;
/// The part of a zoom step that a wheel notch takes with Ctrl.
const FINE: f64 = 0.1;
/// How long the help stays after the person's last step, in milliseconds.
const HELP: u32 = 1500;

impl Host {
    /// Shows the help for what the person does, for a moment.
    fn show_help(&self, help: Help) {
        // On the desktop there is no window to drag.
        let help = match help {
            Help::Drag if self.moving() => Help::Moving,
            help => help,
        };
        self.set_help(Some(help));
        self.time_help();
    }

    pub(super) fn set_help(&self, help: Option<Help>) {
        if self.app.map.set_help(help) {
            self.redraw_window();
        }
    }

    /// Lets the help go after a moment without another step.
    fn time_help(&self) {
        // SAFETY: The timer belongs to our own window.
        unsafe {
            SetTimer(Some(self.window.get()), HELP_TIMER, HELP, None);
        }
    }

    fn keep_help(&self) {
        // SAFETY: Ends only our own window's timer.
        unsafe {
            let _ = KillTimer(Some(self.window.get()), HELP_TIMER);
        }
    }

    pub(super) fn clear_help(&self) {
        // The timer comes again while the person holds the map.
        if self.app.map.pressed() {
            return;
        }
        self.keep_help();
        // On the desktop, the person must always see how to finish.
        self.set_help(self.moving().then_some(Help::Moving));
    }

    /// Shows the pointed place's card beside the pointer, or beside the place
    /// itself when the keyboard chose it.
    pub(super) fn refresh_card(&self) {
        let Some(card) = self.card.get() else {
            return;
        };
        let pointed = if self.app.map.panning() {
            None
        } else {
            self.app.pointed()
        };
        let Some((facts, place)) = pointed else {
            card.hide();
            return;
        };
        let at = if self.pointing.get() {
            self.pointer.get()
        } else {
            let map = self.map_window.get();
            // SAFETY: Maps a point of our live window to the screen.
            unsafe {
                let place = place * (GetDpiForWindow(map) as f32 / 96.0);
                let mut at = POINT {
                    x: place.X as i32,
                    y: place.Y as i32,
                };
                let _ = ClientToScreen(map, &mut at);
                at
            }
        };
        if card.show(facts, at).is_err() {
            card.hide();
        }
    }

    pub(super) fn navigation_key(&self, message: &MSG) -> bool {
        // SAFETY: Only the map's own keys are interpreted here.
        let focus = unsafe { GetFocus() };
        if self.choosing.get() && focus == self.map_window.get() {
            // Windows sends the keys that go with Alt as system keys.
            if matches!(message.message, WM_KEYDOWN | WM_SYSKEYDOWN) {
                self.choose_key(message.wParam.0 as u16);
                return true;
            }
            return message.message == WM_SYSKEYUP;
        }
        if message.message != WM_KEYDOWN {
            return false;
        }
        focus == self.map_window.get() && self.key(message.wParam.0 as u16)
    }

    pub(super) fn focus_map(&self) {
        let map = self.map_window.get();
        if !map.is_invalid() {
            // SAFETY: Focus only our live child, with no model borrow held.
            unsafe {
                let _ = SetFocus(Some(map));
            }
        }
    }

    pub(super) fn navigate(&self, command: Command) {
        if self.map_window.get().is_invalid() {
            return;
        }
        if !matches!(command, Command::Pan(_)) {
            self.show_help(Help::Keys);
        }
        if !self.app.map.available(command) {
            return;
        }
        let update = match command {
            Command::ZoomIn => self.app.zoom_pointed(1.0),
            Command::ZoomOut => self.app.zoom_pointed(-1.0),
            Command::Fit => self.app.navigate(Input::Fit),
            Command::Pan(direction) => self.app.navigate(Input::Pan(direction)),
        };
        self.apply_map_update(update);
        self.focus_map();
    }

    /// Points at the place under a point of the window, in DIPs, or at none.
    pub(super) fn point_at(&self, position: Option<Vector2>) {
        if self.app.hover_map(position) {
            self.redraw_window();
        } else {
            // The card follows the pointer also over the same place.
            self.refresh_card();
        }
    }

    /// Draws the open window again after a change that the desktop does not show:
    /// the pointed place, the help, the hint or the corner of the speeds.
    pub(super) fn redraw_window(&self) {
        let map = self.map_window.get();
        if map.is_invalid() {
            return;
        }
        // SAFETY: Redraws only this live map; no state borrow spans the call.
        unsafe {
            let _ = InvalidateRect(Some(map), None, false);
        }
        self.describe_map();
        self.refresh_card();
    }

    /// Draws the map again, in the window and on the desktop, after something that
    /// both show changed.
    pub(super) fn redraw_map(&self) {
        // The capture belongs here: an origin that changes during a drag ends the
        // drag, and only this call then gives up the mouse.
        self.apply_map_update(Update {
            changed: true,
            capture: self.app.map.capture(),
        });
    }

    pub(super) fn apply_map_update(&self, update: Update) {
        self.app.prepare_scene();
        if update.changed {
            for desktop in self.desktop_windows() {
                // SAFETY: Redraws only our own live window.
                unsafe {
                    let _ = InvalidateRect(Some(desktop), None, false);
                }
            }
        }
        let map = self.map_window.get();
        if map.is_invalid() {
            return;
        }
        if update.changed {
            self.redraw_window();
            if self.map_window.get() != map {
                return;
            }
        }
        // SAFETY: Capture belongs to the UI thread. Set/ReleaseCapture can
        // reenter; its result is accepted by the same pending transition only.
        unsafe {
            if self.app.map.capture() != update.capture {
                return;
            }
            match update.capture {
                Capture::Acquire(id) => {
                    #[cfg(test)]
                    super::native_dynamics::capture_requested(id);
                    SetCapture(map);
                    if self.map_window.get() != map {
                        return;
                    }
                    let update = self.app.navigate(Input::Captured {
                        id,
                        success: GetCapture() == map,
                    });
                    self.apply_map_update(update);
                }
                Capture::Release if GetCapture() == map => {
                    let _ = ReleaseCapture();
                }
                _ => {}
            }
            // Captured mouse input does not generate WM_SETCURSOR. Change the
            // cursor here as well, only while this map owns the pointer.
            let mut point = POINT::default();
            if GetCapture() == map
                || (GetCapture().is_invalid()
                    && GetCursorPos(&mut point).is_ok()
                    && WindowFromPoint(point) == map)
            {
                self.show_cursor();
            }
        }
    }

    /// Gives the pointer the shape for what it does on the map.
    fn show_cursor(&self) {
        let shape = if self.app.map.panning() {
            IDC_SIZEALL
        } else {
            IDC_ARROW
        };
        // SAFETY: Use stock cursors; Windows owns their lifetime.
        unsafe {
            if let Ok(cursor) = LoadCursorW(None, shape) {
                SetCursor(Some(cursor));
            }
        }
    }

    /// Points at what is under the pointer after a mouse move without a button.
    fn follow_pointer(&self, window: HWND, lparam: LPARAM) {
        // SAFETY: Native leave tracking belongs to this live child.
        unsafe {
            let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: window,
                ..Default::default()
            });
        }
        let mut at = hosting::point(lparam.0);
        // SAFETY: Maps a point of our live window to the screen.
        unsafe {
            let _ = ClientToScreen(window, &mut at);
        }
        // Windows repeats a mouse move when a window, such as the card, appears
        // near a still pointer. Only a real move points.
        if self.pointer.replace(at) != at || self.pointing.get() {
            self.pointing.set(true);
            self.point_at(Some(self.map_point(window, lparam, false)));
        }
    }

    fn map_point(&self, window: HWND, lparam: LPARAM, screen: bool) -> Vector2 {
        let mut point = hosting::point(lparam.0);
        // SAFETY: Coordinates refer to our live map. Mouse-wheel/context-menu
        // coordinates are screen pixels; other mouse messages are client pixels.
        let dpi = unsafe {
            if screen {
                let _ = ScreenToClient(window, &mut point);
            }
            GetDpiForWindow(window)
        };
        Vector2::new(point.x as f32, point.y as f32) * (96.0 / dpi as f32)
    }

    fn key(&self, key: u16) -> bool {
        // SAFETY: Query this UI thread's input state without changing it.
        let (alt, control) = unsafe {
            (
                GetKeyState(i32::from(VK_MENU.0)) < 0,
                GetKeyState(i32::from(VK_CONTROL.0)) < 0,
            )
        };
        if alt {
            return false;
        }
        let command = match VIRTUAL_KEY(key) {
            VK_ADD | VK_OEM_PLUS => Some(Command::ZoomIn),
            VK_SUBTRACT | VK_OEM_MINUS => Some(Command::ZoomOut),
            VK_0 | VK_NUMPAD0 if control => Some(Command::Fit),
            VK_LEFT if control => Some(Command::Pan(Direction::Left)),
            VK_RIGHT if control => Some(Command::Pan(Direction::Right)),
            VK_UP if control => Some(Command::Pan(Direction::Up)),
            VK_DOWN if control => Some(Command::Pan(Direction::Down)),
            VK_ESCAPE => {
                if self.app.map.pressed() {
                    let update = self.app.navigate(Input::Cancel);
                    self.apply_map_update(update);
                } else {
                    self.close_map();
                }
                return true;
            }
            VK_LEFT | VK_UP | VK_RIGHT | VK_DOWN => {
                self.pointing.set(false);
                let update = self
                    .app
                    .point_next(matches!(VIRTUAL_KEY(key), VK_LEFT | VK_UP));
                if !update.changed {
                    // The place was in view already, so only the pointing changed.
                    self.redraw_window();
                }
                self.apply_map_update(update);
                return true;
            }
            _ => None,
        };
        if let Some(command) = command {
            self.navigate(command);
            true
        } else {
            false
        }
    }

    fn map_menu(&self, window: HWND, lparam: LPARAM) {
        let at = if lparam.0 == -1 {
            // The keyboard asked, so the menu opens in the middle of the map.
            let mut bounds = RECT::default();
            // SAFETY: Reads our live window into a local rectangle.
            unsafe {
                let _ = GetWindowRect(window, &mut bounds);
            }
            POINT {
                x: (bounds.left + bounds.right) / 2,
                y: (bounds.top + bounds.bottom) / 2,
            }
        } else {
            hosting::point(lparam.0)
        };
        self.open_menu(at, true);
    }

    /// Lets Windows move the window with the pointer, as by a title bar.
    fn drag_window(&self) {
        self.pointing.set(false);
        self.point_at(None);
        self.keep_help();
        let mut at = POINT::default();
        // SAFETY: Windows runs the drag for our live window until the button is
        // up. No model borrow spans it.
        unsafe {
            // Windows holds back other messages until the pointer moves, so the
            // help is drawn first.
            let _ = UpdateWindow(self.map_window.get());
            let _ = GetCursorPos(&mut at);
            SendMessageW(
                self.window.get(),
                WM_NCLBUTTONDOWN,
                Some(WPARAM(HTCAPTION as usize)),
                Some(LPARAM(
                    (at.x as u16 as isize) | ((at.y as u16 as isize) << 16),
                )),
            );
        }
        self.time_help();
    }

    pub(super) fn map_input(
        &self,
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let input = match message {
            WM_LBUTTONDOWN => {
                self.focus_map();
                if self.map_window.get() != window {
                    return Some(LRESULT(0));
                }
                self.show_help(Help::Drag);
                // The whole world leaves nothing to pan. Over a closer view, the
                // top of the window or Shift still moves the window.
                if !self.moving()
                    && (self.app.map.viewport().fitted()
                        || self.map_point(window, lparam, false).Y < TITLE
                        || wparam.0 & MK_SHIFT.0 as usize != 0)
                {
                    self.drag_window();
                    return Some(LRESULT(0));
                }
                // SAFETY: Reads the user's drag distance in DIPs.
                let drag = unsafe {
                    Vector2::new(
                        GetSystemMetricsForDpi(SM_CXDRAG, 96) as f32,
                        GetSystemMetricsForDpi(SM_CYDRAG, 96) as f32,
                    )
                };
                Some(Input::Press {
                    position: self.map_point(window, lparam, false),
                    drag,
                })
            }
            WM_MOUSEMOVE => Some(Input::Move {
                position: self.map_point(window, lparam, false),
                left_down: wparam.0 & MK_LBUTTON.0 as usize != 0,
            }),
            WM_LBUTTONUP => {
                self.time_help();
                Some(Input::Release(self.map_point(window, lparam, false)))
            }
            WM_MOUSELEAVE => {
                self.pointing.set(false);
                self.point_at(None);
                return Some(LRESULT(0));
            }
            WM_LBUTTONDBLCLK => {
                self.show_help(Help::Scroll);
                Some(Input::Zoom {
                    steps: 1.0,
                    anchor: self.map_point(window, lparam, false),
                })
            }
            WM_MOUSEWHEEL => {
                let anchor = self.map_point(window, lparam, true);
                let size = self.app.map.viewport().size;
                if anchor.X < 0.0 || anchor.Y < 0.0 || anchor.X >= size.X || anchor.Y >= size.Y {
                    return None;
                }
                self.show_help(Help::Scroll);
                // Windows sends a touchpad pinch as a wheel with MK_CONTROL. Only
                // the key itself asks for fine steps, so a pinch keeps its speed.
                // SAFETY: Reads this UI thread's keyboard state.
                let fine = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
                let notches = f64::from((wparam.0 >> 16) as i16) / 120.0;
                Some(Input::Zoom {
                    steps: if fine { FINE * notches } else { notches },
                    anchor,
                })
            }
            WM_CANCELMODE | WM_KILLFOCUS => Some(Input::Cancel),
            WM_CAPTURECHANGED if lparam.0 != window.0 as isize => Some(Input::Cancel),
            WM_SETCURSOR if lparam.0 as u16 == HTCLIENT as u16 => {
                self.show_cursor();
                return Some(LRESULT(1));
            }
            WM_CONTEXTMENU => {
                self.map_menu(window, lparam);
                return Some(LRESULT(0));
            }
            _ => None,
        };
        input.map(|input| {
            let panning = self.app.map.panning();
            let update = self.app.navigate(input);
            if message == WM_MOUSEMOVE && !self.app.map.pressed() {
                self.follow_pointer(window, lparam);
            }
            self.apply_map_update(update);
            if panning && !self.app.map.panning() {
                // The last step often changes nothing, so no update described it.
                self.describe_map();
            }
            LRESULT(0)
        })
    }
}
