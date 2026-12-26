use crate::app::{Application, REFRESH_MESSAGE};
use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{E_FAIL, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT, UpdateWindow},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    core::{Error, HSTRING, PCWSTR, Result, w},
};

mod accessibility;
mod acrylic;
mod activity;
mod appearance;
mod card;
mod covering;
pub(crate) mod desktop;
mod fullscreen;
mod hosting;
pub(crate) mod ids;
pub(crate) mod instance;
mod menu;
mod moving;
#[cfg(test)]
pub(crate) mod native_broker;
#[cfg(test)]
mod native_dataset;
#[cfg(test)]
mod native_desktop;
#[cfg(test)]
mod native_dynamics;
#[cfg(test)]
mod native_foreground;
#[cfg(test)]
mod native_lifetime;
#[cfg(test)]
mod native_shutdown;
mod navigation;
pub(crate) mod screensaver;
mod tray;

const TRAY_MESSAGE: u32 = WM_APP + 12;
const SIGHT_TIMER: usize = 3;
const DESKTOP_TIMER: usize = 4;
const HINT_TIMER: usize = 5;
const HELP_TIMER: usize = 6;

pub(crate) fn shell_apartment() -> Result<impl Drop> {
    accessibility::Apartment::new(windows::Win32::System::Com::COINIT_APARTMENTTHREADED)
}

struct Host {
    accessibility: Rc<accessibility::Accessibility>,
    app: Rc<Application>,
    window: Cell<HWND>,
    map_window: Cell<HWND>,
    fullscreen: RefCell<Option<fullscreen::Windowed>>,
    card: OnceCell<card::Card>,
    /// The pointer's last screen point on the map.
    pointer: Cell<windows::Win32::Foundation::POINT>,
    /// Whether the pointer, and not the keyboard, chose the pointed place.
    pointing: Cell<bool>,
    restore_maximized: Cell<bool>,
    activity: RefCell<Option<activity::Activity>>,
    foreground: RefCell<Option<activity::Foreground>>,
    saver_covered: Cell<bool>,
    /// Whether other windows leave any part of the open window in sight.
    in_sight: Cell<bool>,
    /// When the running attempts to put the map on the desktop began.
    desktop_since: Cell<Instant>,
    opens: bool,
    failure: RefCell<Option<Error>>,
    hosting_preferences: RefCell<Option<(bool, Vec<String>)>>,
    exit_requested: Cell<bool>,
    background_requested: Cell<bool>,
    /// What the window's frame and the card were last made for: the map's
    /// appearance, whether the map moves, and whether Windows shows transparency.
    frame: Cell<Option<(crate::map::Appearance, bool, bool)>>,
    hotkey: moving::Hotkey,
    /// Whether the next keys become the shortcut that moves the map.
    choosing: Cell<bool>,
    /// The view to restore once the map has the size it starts with.
    saved_view: Cell<Option<crate::map::View>>,
    /// The displays that the open menu lists.
    displays: RefCell<Vec<desktop::Monitor>>,
    /// The menu that opened last, and whether the map opened it.
    menu: Cell<(HWND, bool)>,
    /// Whether NetMap may still ask once for the right to measure speeds.
    may_measure: Cell<bool>,
    /// The maps behind the icons, with the main display's first.
    desktops: RefCell<Vec<desktop::Attached>>,
    tray: OnceCell<tray::Tray>,
}

/// `opens` shows the map in its window first, also when it is the background.
pub fn run(app: Rc<Application>, opens: bool) -> Result<()> {
    let _apartment =
        accessibility::Apartment::new(windows::Win32::System::Com::COINIT_APARTMENTTHREADED)?;
    let host = Box::new(Host {
        accessibility: Rc::new(accessibility::Accessibility::new()?),
        app,
        window: Cell::new(HWND::default()),
        map_window: Cell::new(HWND::default()),
        fullscreen: RefCell::new(None),
        card: OnceCell::new(),
        pointer: Cell::default(),
        pointing: Cell::new(false),
        restore_maximized: Cell::new(false),
        activity: RefCell::new(None),
        foreground: RefCell::new(None),
        saver_covered: Cell::new(false),
        in_sight: Cell::new(true),
        desktop_since: Cell::new(Instant::now()),
        opens,
        failure: RefCell::new(None),
        hosting_preferences: RefCell::new(None),
        exit_requested: Cell::new(false),
        background_requested: Cell::new(false),
        frame: Cell::new(None),
        hotkey: Default::default(),
        choosing: Cell::new(false),
        saved_view: Cell::new(None),
        displays: RefCell::default(),
        menu: Cell::default(),
        may_measure: Cell::new(false),
        desktops: RefCell::default(),
        tray: OnceCell::new(),
    });
    // SAFETY: All classes use the same stable Box address. The Box outlives
    // every HWND and callback; NCDESTROY removes each native pointer first.
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let cursor = LoadCursorW(None, IDC_ARROW)?;
        let main_class = WNDCLASSW {
            hInstance: instance,
            hIcon: LoadIconW(
                Some(instance),
                PCWSTR(usize::from(ids::IDR_NETMAP) as *const u16),
            )?,
            lpfnWndProc: Some(main_proc),
            hCursor: cursor,
            lpszClassName: w!("NetMap.Window"),
            ..Default::default()
        };
        let map_class = WNDCLASSW {
            style: CS_DBLCLKS,
            hInstance: instance,
            lpfnWndProc: Some(map_proc),
            hCursor: cursor,
            lpszClassName: w!("NetMap.Map"),
            ..Default::default()
        };
        let desktop_class = WNDCLASSW {
            hInstance: instance,
            lpfnWndProc: Some(desktop_proc),
            lpszClassName: w!("NetMap.Desktop"),
            ..Default::default()
        };
        for class in [&main_class, &map_class, &desktop_class] {
            if RegisterClassW(class) == 0 {
                return Err(Error::from_thread());
            }
        }
        let pointer = (&*host as *const Host).cast();
        let window = CreateWindowExW(
            // The map draws every pixel, so the window needs no surface of its own.
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW,
            main_class.lpszClassName,
            w!("NetMap"),
            acrylic::FRAME | WS_CLIPCHILDREN,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            Some(pointer),
        )?;
        let initialization = (|| {
            host.activity.replace(Some(activity::Activity::new(window)));
            host.foreground.replace(activity::Foreground::new(window));
            host.saver_covered.set(activity::saver_foreground());
            let map = CreateWindowExW(
                Default::default(),
                map_class.lpszClassName,
                w!("Network map"),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                Some(window),
                Some(HMENU(ids::IDC_MAP as usize as *mut _)),
                Some(instance),
                Some(pointer),
            )?;
            host.map_window.set(map);
            host.accessibility.attach(map)?;
            menu::register(instance)?;
            card::register(instance)?;
            let _ = host.card.set(card::Card::new(window, host.surface())?);
            host.place_window()?;
            // Without the icon, the map opens in its window.
            let _ = host.show_tray();
            host.layout()?;
            host.refresh_appearance();
            if host.window.get().is_invalid() {
                return Ok(());
            }
            #[cfg(test)]
            if native_broker::requested() {
                return native_broker::exercise(&host);
            }
            #[cfg(test)]
            if native_dataset::requested() {
                return native_dataset::exercise(&host);
            }
            #[cfg(test)]
            if native_dynamics::requested() {
                return native_dynamics::exercise(&host);
            }
            #[cfg(test)]
            if native_desktop::requested() {
                return native_desktop::exercise(&host);
            }
            #[cfg(test)]
            if native_foreground::requested() {
                return native_foreground::exercise(&host);
            }
            #[cfg(test)]
            if native_lifetime::requested() {
                return native_lifetime::exercise(&host);
            }
            #[cfg(test)]
            if native_shutdown::requested() {
                return native_shutdown::exercise(&host);
            }
            host.app.allow_city_download();
            host.app
                .load_world()
                .map_err(|error| Error::new(E_FAIL, error.to_string()))?;
            host.may_measure.set(true);
            host.refresh_status();
            Ok(())
        })();
        if let Err(error) = initialization {
            host.app.cancel_work();
            let _ = DestroyWindow(window);
            return Err(error);
        }
        let mut message = MSG::default();
        loop {
            let result = GetMessageW(&mut message, None, 0, 0).0;
            if result == -1 {
                host.failure.replace(Some(Error::from_thread()));
                break;
            }
            if result == 0 {
                break;
            }
            if host.navigation_key(&message) {
                continue;
            }
            if IsDialogMessageW(window, &message).as_bool() {
                continue;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        host.app.cancel_work();
        if !host.window.get().is_invalid() {
            let _ = DestroyWindow(host.window.get());
        }
    }
    host.failure.take().map_or(Ok(()), Err)
}

impl Host {
    /// Puts the window in the middle of the primary screen, for a person who
    /// has not placed it yet.
    fn place_window(&self) -> Result<()> {
        let window = self.window.get();
        let mut work = RECT::default();
        // SAFETY: Windows fills the local rectangle, and only our window moves.
        unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&mut work as *mut RECT).cast()),
                Default::default(),
            )?;
            let dpi = GetDpiForWindow(window);
            let screen = (work.right - work.left, work.bottom - work.top);
            let width = acrylic::scale(1120, dpi).min(screen.0 * 9 / 10);
            let height = acrylic::scale(700, dpi).min(screen.1 * 9 / 10);
            SetWindowPos(
                window,
                None,
                work.left + (screen.0 - width) / 2,
                work.top + (screen.1 - height) / 2,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
    }

    /// Restores the saved place, and opens the map unless Windows started NetMap
    /// for the desktop. Both choices come from files that load after the window.
    fn restore_window(&self) {
        let window = self.window.get();
        if window.is_invalid() || !self.preferences_loaded() {
            return;
        }
        let Some(placement) = self.app.take_window_placement() else {
            return;
        };
        // The person can open the window before its saved place arrives.
        // SAFETY: Reads our own live window.
        let open = unsafe { IsWindowVisible(window).as_bool() };
        let show = if self.background_enabled() && !self.opens && !open {
            SW_HIDE
        } else {
            SW_SHOWNORMAL
        };
        // SAFETY: Only this UI thread's top-level HWND is affected. Native
        // placement preserves workspace units and relocates off-screen bounds.
        unsafe {
            let restored = placement.is_some_and(|saved| {
                SetWindowPlacement(
                    window,
                    &WINDOWPLACEMENT {
                        length: size_of::<WINDOWPLACEMENT>() as u32,
                        showCmd: show.0 as u32,
                        ptMinPosition: windows::Win32::Foundation::POINT { x: -1, y: -1 },
                        ptMaxPosition: windows::Win32::Foundation::POINT { x: -1, y: -1 },
                        rcNormalPosition: RECT {
                            left: saved.left,
                            top: saved.top,
                            right: saved.right,
                            bottom: saved.bottom,
                        },
                        ..Default::default()
                    },
                )
                .is_ok()
            });
            if !restored {
                let _ = ShowWindow(window, show);
            }
        }
        if self.opens {
            self.bring_to_front();
        }
        self.saved_view.set(placement.and_then(|saved| saved.view));
        if show != SW_HIDE || self.on_desktop() {
            // Windows can report the new size before the window counts as open.
            if let Err(error) = self.layout() {
                self.fail(error);
                return;
            }
            self.show_saved_view();
        }
    }

    fn show_saved_view(&self) {
        if let Some(view) = self.saved_view.take() {
            self.apply_map_update(self.app.map.show(view));
        }
    }

    /// The edge or corner of the window at a screen point that resizes it.
    fn edge(&self, lparam: LPARAM) -> Option<u32> {
        if self.moving() {
            return None;
        }
        let mut bounds = RECT::default();
        // SAFETY: Reads our live window into a local rectangle.
        let dpi = unsafe {
            GetWindowRect(self.window.get(), &mut bounds).ok()?;
            GetDpiForWindow(self.window.get())
        };
        let x = lparam.0 as i16 as i32;
        let y = (lparam.0 >> 16) as i16 as i32;
        resizes(bounds, x, y, acrylic::scale(8, dpi))
    }

    fn save_window_placement(&self) {
        let windowed = self
            .fullscreen
            .borrow()
            .as_ref()
            .map(|saved| saved.placement);
        let mut placement = windowed.unwrap_or(WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        });
        if windowed.is_some()
            // SAFETY: Read our live top-level HWND into initialized stack storage.
            || unsafe { GetWindowPlacement(self.window.get(), &mut placement) }.is_ok()
        {
            self.app
                .save_window_placement(crate::app::placement::Placement {
                    left: placement.rcNormalPosition.left,
                    top: placement.rcNormalPosition.top,
                    right: placement.rcNormalPosition.right,
                    bottom: placement.rcNormalPosition.bottom,
                    maximized: if windowed.is_some() {
                        placement.showCmd == SW_SHOWMAXIMIZED.0 as u32
                    } else {
                        self.restore_maximized.get()
                    },
                    view: self.saved_view.get().or_else(|| self.app.map.view()),
                });
        }
    }

    /// Gives the map the size of the place that the person looks at: the window
    /// while it is open, and otherwise the desktop.
    fn layout(&self) -> Result<()> {
        self.app.map.set_desktop(self.desktop_size());
        self.watch_sight();
        if self.on_desktop() && !self.window_open() {
            self.layout_desktop();
            return Ok(());
        }
        self.layout_window()
    }

    /// Fills the window with the map.
    fn layout_window(&self) -> Result<()> {
        let window = self.window.get();
        let map = self.map_window.get();
        if window.is_invalid() || map.is_invalid() {
            return Ok(());
        }
        self.app.map.attach(map);
        // SAFETY: The map child and both rectangles belong to this UI thread.
        unsafe {
            if IsIconic(window).as_bool() {
                return Ok(());
            }
            let mut client = RECT::default();
            let mut previous = RECT::default();
            GetClientRect(window, &mut client)?;
            GetClientRect(map, &mut previous)?;
            let resized = previous != client;
            if resized {
                SetWindowPos(
                    map,
                    None,
                    0,
                    0,
                    client.right,
                    client.bottom,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )?;
            }
            let mut update = self.app.map.resize(
                client.right.max(0) as u32,
                client.bottom.max(0) as u32,
                GetDpiForWindow(window),
            );
            update.changed |= resized;
            self.apply_map_update(update);
        }
        Ok(())
    }

    fn refresh_status(&self) {
        if self.window.get().is_invalid() {
            return;
        }
        let map = self.map_window.get();
        if !map.is_invalid() {
            let description = self
                .app
                .pointed_description()
                .unwrap_or_else(|| self.app.status());
            self.refresh_card();
            let view = self.app.map.viewport();
            let center = view.geographic_center();
            let help = HSTRING::from(format!(
                "{description}. View: {:.3}×; latitude {:.3}; longitude {:.3}. Arrow keys select a place. Plus and Minus zoom. Ctrl+arrow keys move the map. Ctrl+0 shows the whole world. Esc closes the map.",
                view.zoom, center.latitude, center.longitude,
            ));
            // SAFETY: Native text remains available to ordinary HWND clients.
            // End application borrows before sending a potentially reentrant set.
            unsafe {
                let mut current = vec![0; GetWindowTextLengthW(map).max(0) as usize + 1];
                let length = GetWindowTextW(map, &mut current).max(0) as usize;
                if current[..length] != help[..] {
                    let _ = SetWindowTextW(map, &help);
                    if let Err(error) = self.accessibility.describe(map, &help) {
                        self.fail(error);
                    }
                }
            }
        }
        self.report_problems();
    }

    /// What the map's windows have in common.
    fn drawing_message(&self, window: HWND, message: u32, wparam: WPARAM) -> Option<LRESULT> {
        match message {
            WM_NCCREATE | WM_ERASEBKGND => Some(LRESULT(1)),
            WM_PAINT => {
                self.paint(window);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == 1 => {
                // SAFETY: This is the window's one-shot frame wake. A paint that
                // nobody could see draws nothing.
                unsafe {
                    let _ = KillTimer(Some(window), 1);
                    let _ = InvalidateRect(Some(window), None, false);
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    fn paint(&self, window: HWND) {
        let mut paint = PAINTSTRUCT::default();
        // SAFETY: Begin/EndPaint are paired even when drawing fails or reenters.
        unsafe {
            let _ = BeginPaint(window, &mut paint);
        }
        let on_desktop = window != self.map_window.get();
        let drawing = (|| {
            let visible = if on_desktop {
                self.can_draw_desktop(window)
            } else {
                self.can_draw()
            };
            if !visible {
                return Ok(crate::map::Frame::Idle);
            }
            let mut client = RECT::default();
            // SAFETY: The callback supplied this live map HWND.
            unsafe {
                GetClientRect(window, &mut client)?;
            }
            // SAFETY: The callback supplied this live map HWND.
            let dpi = unsafe { GetDpiForWindow(window) };
            let (width, height) = (client.right.max(0) as u32, client.bottom.max(0) as u32);
            if on_desktop {
                self.app.paint_desktop(window, width, height, dpi)
            } else {
                self.app.paint_map(width, height, dpi)
            }
        })();
        #[cfg(test)]
        native_dynamics::painted(&drawing);
        // SAFETY: paint is the same live stack record passed to BeginPaint.
        unsafe {
            let _ = EndPaint(window, &paint);
            let _ = KillTimer(Some(window), 1);
        }
        match drawing {
            Ok(crate::map::Frame::Again) if !self.window.get().is_invalid() => {
                // SAFETY: A new revision arrived during drawing; request its frame.
                unsafe {
                    let _ = InvalidateRect(Some(window), None, false);
                }
            }
            Ok(crate::map::Frame::After(delay)) if !self.window.get().is_invalid() => {
                // SAFETY: One timer belongs to this map HWND; it is retired on
                // firing or destruction and never keeps a static bright hold busy.
                unsafe {
                    SetTimer(
                        Some(window),
                        1,
                        delay.as_millis().max(1).min(u128::from(u32::MAX)) as u32,
                        None,
                    );
                }
            }
            Ok(_) => {}
            Err(error) if on_desktop => {
                self.desktop_lost(&error.to_string());
            }
            Err(error) => self.fail(error),
        }
        if !on_desktop {
            self.draw_desktops();
        }
    }

    /// Draws each desktop that waits for it now. Windows lets a window paint only
    /// when no window in front of it waits, and during a drag the open window
    /// always does.
    fn draw_desktops(&self) {
        for desktop in self.desktop_windows() {
            // SAFETY: Paints only our own live window, with no borrow held.
            unsafe {
                let _ = UpdateWindow(desktop);
            }
        }
    }

    /// Whether the screen can show anything of NetMap now.
    fn screen_available(&self) -> bool {
        !self.saver_covered.get()
            && self
                .activity
                .borrow()
                .as_ref()
                .is_some_and(activity::Activity::available)
    }

    fn can_draw_desktop(&self, window: HWND) -> bool {
        self.screen_available()
            && self.desktops.borrow().iter().any(|desktop| {
                desktop.window() == window && desktop.in_sight.get() > 0.0 && desktop.valid()
            })
    }

    fn can_draw(&self) -> bool {
        let window = self.window.get();
        self.screen_available()
            && self.in_sight.get()
            && !window.is_invalid()
            // SAFETY: These non-messaging queries borrow our live UI-thread HWND.
            && unsafe { IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() }
    }

    /// Looks every second at what the person can see, while a map shows.
    fn watch_sight(&self) {
        let window = self.window.get();
        // SAFETY: The timer belongs to our own window.
        unsafe {
            if self.on_desktop() || self.window_open() {
                SetTimer(Some(window), SIGHT_TIMER, 1000, None);
            } else {
                let _ = KillTimer(Some(window), SIGHT_TIMER);
            }
        }
    }

    /// Follows what the person can see of the map in the window and on each
    /// display: it stops while nothing of it shows, and its key works while most
    /// of one display does.
    fn refresh_sight(&self) {
        let window = self.window.get();
        let in_sight = !self.window_open() || covering::window_in_sight(window);
        let mut changed = self.in_sight.replace(in_sight) != in_sight;
        for desktop in &*self.desktops.borrow() {
            let in_sight = covering::in_sight(desktop.monitor.rect);
            changed |= (desktop.in_sight.replace(in_sight) > 0.0) != (in_sight > 0.0);
        }
        if changed {
            self.refresh_activity();
        }
        self.refresh_key();
    }

    fn refresh_activity(&self) {
        let map = Some(self.map_window.get()).filter(|map| !map.is_invalid());
        let maps = map.map(|map| (map, self.can_draw()));
        let desktops = self.desktop_windows().into_iter();
        let desktops = desktops.map(|desktop| (desktop, self.can_draw_desktop(desktop)));
        for (window, draws) in maps.into_iter().chain(desktops) {
            // SAFETY: Retire the one-shot frame wake while unavailable. Native
            // resume/visibility notifications request a fresh current-age frame.
            unsafe {
                let _ = KillTimer(Some(window), 1);
                if draws {
                    let _ = InvalidateRect(Some(window), None, false);
                }
            }
        }
    }

    fn fail(&self, error: Error) {
        if self.failure.borrow().is_some() {
            return;
        }
        self.failure.replace(Some(error));
        self.app.cancel_work();
        if !self.window.get().is_invalid() {
            // SAFETY: Close is posted, after borrows end, only to our live window.
            unsafe {
                let _ = PostMessageW(Some(self.window.get()), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// Which edge or corner of `bounds` lies within `reach` pixels of a point.
fn resizes(bounds: RECT, x: i32, y: i32, reach: i32) -> Option<u32> {
    let left = x < bounds.left + reach;
    let right = x >= bounds.right - reach;
    let top = y < bounds.top + reach;
    let bottom = y >= bounds.bottom - reach;
    Some(match (left, right, top, bottom) {
        (true, _, true, _) => HTTOPLEFT,
        (_, true, true, _) => HTTOPRIGHT,
        (true, _, _, true) => HTBOTTOMLEFT,
        (_, true, _, true) => HTBOTTOMRIGHT,
        (true, ..) => HTLEFT,
        (_, true, ..) => HTRIGHT,
        (_, _, true, _) => HTTOP,
        (.., true) => HTBOTTOM,
        _ => return None,
    })
}

impl Drop for Host {
    fn drop(&mut self) {
        self.desktops.take();
    }
}

unsafe fn context(window: HWND, message: u32, lparam: LPARAM) -> *const Host {
    if message == WM_NCCREATE {
        // SAFETY: WM_NCCREATE supplies the CREATESTRUCT passed to CreateWindowEx.
        let creation = unsafe { &*(lparam.0 as *const CREATESTRUCTW) };
        // SAFETY: This stores the stable, run-owned Box pointer without taking ownership.
        unsafe {
            SetWindowLongPtrW(window, GWLP_USERDATA, creation.lpCreateParams as isize);
        }
    }
    // SAFETY: Only our procedures access this slot, cleared at NCDESTROY. run's
    // Box remains alive through message-loop termination and startup failure.
    unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) as *const Host }
}

unsafe extern "system" fn main_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: context follows the CREATESTRUCT/NCDESTROY lifetime described above.
    if let Some(host) = unsafe { context(window, message, lparam).as_ref() } {
        match message {
            // Windows then keeps the title, which names the window on the taskbar.
            WM_NCCREATE => {
                host.window.set(window);
                host.app.set_presentation(Some(window));
            }
            WM_NCHITTEST => {
                return LRESULT(host.edge(lparam).unwrap_or(HTCLIENT) as isize);
            }
            // The style has a frame for its shadow and rounded corners, but
            // Windows must not draw one.
            WM_NCACTIVATE => {
                // SAFETY: A region of -1 keeps the activation and omits the frame.
                return unsafe { DefWindowProcW(window, message, wparam, LPARAM(-1)) };
            }
            WM_SIZE => {
                // GetWindowPlacement can return zero flags while minimized.
                // Keep the last non-minimized state as the restoration target.
                match wparam.0 as u32 {
                    SIZE_MAXIMIZED => host.restore_maximized.set(true),
                    SIZE_RESTORED => host.restore_maximized.set(false),
                    _ => {}
                }
                if let Err(error) = host.layout() {
                    host.fail(error);
                }
                return LRESULT(0);
            }
            WM_DPICHANGED => {
                // SAFETY: Windows supplies a proposed RECT for this DPI transition.
                let rect = unsafe { &*(lparam.0 as *const RECT) };
                // A map that moves covers its screen at every DPI.
                let resized = if host.moving() {
                    Ok(())
                } else {
                    // SAFETY: The proposed coordinates affect our own top-level window.
                    unsafe {
                        SetWindowPos(
                            window,
                            None,
                            rect.left,
                            rect.top,
                            rect.right - rect.left,
                            rect.bottom - rect.top,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        )
                    }
                };
                if let Err(error) = resized.and_then(|_| host.layout()) {
                    host.fail(error);
                }
                return LRESULT(0);
            }
            WM_COMMAND if (wparam.0 & 0xffff) == usize::from(ids::IDM_EXIT) => {
                host.exit_requested.set(true);
                // SAFETY: Close is routed through the window's ordinary lifetime.
                unsafe {
                    let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                return LRESULT(0);
            }
            WM_SYSCOLORCHANGE | WM_THEMECHANGED | WM_SETTINGCHANGE => {
                host.refresh_appearance();
                host.refresh_status();
            }
            WM_POWERBROADCAST | WM_WTSSESSION_CHANGE => {
                let idle = host
                    .activity
                    .borrow_mut()
                    .as_mut()
                    .is_some_and(|activity| activity.message(message, wparam, lparam));
                host.refresh_activity();
                if idle {
                    host.app.map.trim();
                }
                return LRESULT(1);
            }
            activity::FOREGROUND_CHANGED => {
                let covered = activity::saver_foreground();
                if host.saver_covered.replace(covered) != covered {
                    host.refresh_activity();
                }
                // The person went on with something else, so the map goes back.
                if activity::foreign_foreground() {
                    if host.moving() {
                        host.close_map();
                    }
                    host.stop_choosing();
                }
                host.refresh_sight();
                return LRESULT(0);
            }
            WM_TIMER if wparam.0 == SIGHT_TIMER => {
                host.refresh_sight();
                return LRESULT(0);
            }
            WM_TIMER if wparam.0 == HINT_TIMER => {
                host.clear_hint();
                return LRESULT(0);
            }
            WM_TIMER if wparam.0 == HELP_TIMER => {
                host.clear_help();
                return LRESULT(0);
            }
            WM_TIMER if wparam.0 == DESKTOP_TIMER => {
                host.retry_desktop();
                return LRESULT(0);
            }
            WM_HOTKEY => {
                if host.moving() {
                    host.close_map();
                } else {
                    host.move_map();
                }
                return LRESULT(0);
            }
            WM_COMMAND => {
                if host.hosting_command(wparam.0 as u16) {
                    host.refresh_menu();
                    return LRESULT(0);
                }
            }
            WM_SETFOCUS => {
                host.focus_map();
                return LRESULT(0);
            }
            WM_MOUSEWHEEL => {
                let map = host.map_window.get();
                if !map.is_invalid()
                    && let Some(result) = host.map_input(map, message, wparam, lparam)
                {
                    return result;
                }
            }
            WM_GETMINMAXINFO => {
                // SAFETY: Windows provides a writable MINMAXINFO during this message.
                unsafe {
                    let limits = &mut *(lparam.0 as *mut MINMAXINFO);
                    let dpi = GetDpiForWindow(window).max(96) as i32;
                    limits.ptMinTrackSize.x = 320 * dpi / 96;
                    limits.ptMinTrackSize.y = 240 * dpi / 96;
                }
                return LRESULT(0);
            }
            WM_CLOSE => {
                // Only Exit stops NetMap while its icon can open the map again.
                if host.tray.get().is_some()
                    && !host.exit_requested.get()
                    && host.failure.borrow().is_none()
                {
                    host.close_map();
                    return LRESULT(0);
                }
                host.leave_desktop();
                host.save_window_placement();
                host.app.set_presentation(None);
                host.app.cancel_work();
                // SAFETY: Only this application's main window is destroyed.
                unsafe {
                    let _ = DestroyWindow(window);
                }
                return LRESULT(0);
            }
            WM_ENDSESSION if wparam.0 != 0 => {
                // Windows can end this process as soon as this returns.
                host.leave_desktop();
                host.save_window_placement();
                // The drawing holds facts that the workers wait to free.
                host.app.map.detach();
                host.app.finish();
                std::process::exit(0);
            }
            WM_DESTROY => {
                host.foreground.take();
                host.activity.take();
                host.app.set_presentation(None);
                host.app.cancel_work();
                // SAFETY: Only the main presentation ends this UI message loop.
                unsafe {
                    PostQuitMessage(0);
                }
                return LRESULT(0);
            }
            WM_NCDESTROY => {
                host.window.set(HWND::default());
                // SAFETY: Retire native delivery before run releases the Box.
                unsafe {
                    SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                }
            }
            REFRESH_MESSAGE => {
                host.restore_window();
                host.refresh_native_appearance();
                host.apply_hosting_preferences();
                host.accept_desktop();
                host.measure_speeds();
                host.refresh_key();
                host.refresh_status();
                let map = host.map_window.get();
                if wparam.0 != 0 && !host.window.get().is_invalid() && !map.is_invalid() {
                    host.apply_map_update(crate::map::Update {
                        changed: true,
                        capture: host.app.map.capture(),
                    });
                }
                return LRESULT(0);
            }
            instance::OPEN_REQUEST => {
                if host.exit_requested.get() || host.failure.borrow().is_some() {
                    return LRESULT(0);
                }
                // Posted, because this request can arrive inside another call.
                // SAFETY: Posts only to our own window.
                let posted = unsafe {
                    PostMessageW(
                        Some(window),
                        WM_COMMAND,
                        WPARAM(usize::from(ids::IDM_OPEN_MAP)),
                        LPARAM(0),
                    )
                };
                return LRESULT(posted.is_ok().into());
            }
            TRAY_MESSAGE => {
                host.tray_message(wparam, lparam);
                return LRESULT(0);
            }
            WM_DISPLAYCHANGE => {
                host.app.refresh_appearance();
                host.end_moving();
                if host.background_enabled() {
                    host.recover_desktop();
                }
            }
            _ if host
                .tray
                .get()
                .is_some_and(|tray| message == tray.taskbar_created()) =>
            {
                host.recover_desktop();
                return LRESULT(0);
            }
            _ => {}
        }
    }
    if let Some(result) = acrylic::message(message) {
        return result;
    }
    // SAFETY: Unhandled messages retain standard Win32 window behavior.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

unsafe extern "system" fn map_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Every procedure uses the same stable, run-owned context.
    if let Some(host) = unsafe { context(window, message, lparam).as_ref() } {
        if message == WM_NCHITTEST && host.edge(lparam).is_some() {
            // The window under the map resizes itself.
            return LRESULT(HTTRANSPARENT as isize);
        }
        if let Some(result) = host
            .map_input(window, message, wparam, lparam)
            .or_else(|| host.drawing_message(window, message, wparam))
        {
            return result;
        }
        if message == WM_NCDESTROY {
            host.app.map.detach();
            host.accessibility.detach(window);
            host.map_window.set(HWND::default());
            // SAFETY: The native pointer is retired before any Box destruction.
            unsafe {
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            }
        }
    }
    // SAFETY: The native default handles remaining focus/input/window messages.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// The map behind the desktop icons, which leaves all input to Explorer.
unsafe extern "system" fn desktop_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Every procedure uses the same stable, run-owned context.
    if let Some(host) = unsafe { context(window, message, lparam).as_ref() } {
        if let Some(result) = host.drawing_message(window, message, wparam) {
            return result;
        }
        match message {
            WM_NCHITTEST => return LRESULT(HTTRANSPARENT as isize),
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_NCDESTROY => {
                host.app.map.detach_surface(window);
                // SAFETY: The native pointer is retired before any Box destruction.
                unsafe {
                    SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                }
            }
            _ => {}
        }
    }
    // SAFETY: The native default handles the remaining window messages.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

pub fn show_startup_error(error: &Error) {
    // SAFETY: The strings remain alive for the modal call; no model is borrowed.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(format!("NetMap couldn't start.\n\n{error}")),
            w!("NetMap"),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_resizes_at_its_edges_and_corners_only() {
        let bounds = RECT {
            left: 100,
            top: 50,
            right: 900,
            bottom: 650,
        };
        let at = |x, y| resizes(bounds, x, y, 8);
        assert_eq!(at(500, 300), None);
        assert_eq!(at(108, 58), None);
        assert_eq!(at(107, 300), Some(HTLEFT));
        assert_eq!(at(892, 300), Some(HTRIGHT));
        assert_eq!(at(500, 57), Some(HTTOP));
        assert_eq!(at(500, 642), Some(HTBOTTOM));
        assert_eq!(at(100, 50), Some(HTTOPLEFT));
        assert_eq!(at(899, 649), Some(HTBOTTOMRIGHT));
    }
}
