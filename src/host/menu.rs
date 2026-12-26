//! NetMap's one menu, on an acrylic surface. The menu window draws every row.
//! Each row is also a child window of its own, so Windows gives it the focus,
//! the pointer and a name for screen readers.

use super::{
    accessibility::Accessibility,
    acrylic::{self, Buffers, Canvas, Font, Surface, scale},
    hosting,
};
use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::{Rc, Weak},
};
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{
            BeginPaint, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, EndPaint,
            InvalidateRect, MONITOR_DEFAULTTONEAREST, MonitorFromPoint, PAINTSTRUCT,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::GetDpiForMonitor,
            Input::KeyboardAndMouse::{
                EnableWindow, GetActiveWindow, GetFocus, GetKeyState, SetActiveWindow, SetFocus,
                VIRTUAL_KEY, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT,
                VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
            },
            WindowsAndMessaging::*,
        },
    },
    core::{Error, HSTRING, PCWSTR, Result, w},
};

const PADDING: i32 = 4;
const ROW: i32 = 32;
const SEPARATOR: i32 = 9;
const INSET: i32 = 10;
/// The check mark's column, and the gap after it.
const MARK: i32 = 24;
const LEAST_WIDTH: i32 = 236;
const RADIUS: i32 = 4;

const CHECK: &str = "\u{e73e}";
const BULLET: &str = "\u{e915}";
const MORE: &str = "\u{e76c}";

/// What stands before a row. A setting keeps the menu open, so the person can
/// compare the choices.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tick {
    /// The row is a command.
    None,
    /// A setting of its own, on or off.
    Check(bool),
    /// One of several choices, chosen or not.
    Bullet(bool),
}

#[derive(PartialEq)]
pub(super) enum Item {
    Command {
        /// Posted to the owner as WM_COMMAND.
        id: u16,
        label: String,
        shortcut: String,
        tick: Tick,
        /// Whether it has something to do now.
        enabled: bool,
    },
    Submenu {
        label: &'static str,
        items: Rc<[Item]>,
    },
    Separator,
}

impl Item {
    fn label(&self) -> Option<&str> {
        match self {
            Self::Command { label, .. } => Some(label),
            Self::Submenu { label, .. } => Some(label),
            Self::Separator => None,
        }
    }

    /// Whether the pointer and the keys can choose it.
    fn enabled(&self) -> bool {
        match self {
            Self::Command { enabled, .. } => *enabled,
            Self::Submenu { .. } => true,
            Self::Separator => false,
        }
    }

    /// What screen readers say for it.
    fn name(&self) -> HSTRING {
        let label = self.label().unwrap_or_default();
        let state = match self {
            Self::Submenu { .. } => ", submenu",
            Self::Command { tick, .. } => match tick {
                Tick::Check(true) => ", on",
                Tick::Check(false) => ", off",
                Tick::Bullet(true) => ", selected",
                Tick::Bullet(false) => ", not selected",
                Tick::None => "",
            },
            Self::Separator => "",
        };
        HSTRING::from(format!("{label}{state}"))
    }
}

/// Its window holds it, until Windows destroys that window.
pub(super) struct Menu {
    window: Cell<HWND>,
    owner: HWND,
    /// The menu that opened this submenu.
    parent: Option<HWND>,
    items: RefCell<Rc<[Item]>>,
    bounds: Vec<RECT>,
    /// One child window for each item that is not a separator.
    rows: OnceCell<Vec<Option<HWND>>>,
    submenu: Cell<Option<(usize, HWND)>>,
    /// Windows repeats a mouse move when a window appears under a still
    /// pointer; only a real move takes the focus.
    pointer: Cell<POINT>,
    style: Rc<Style>,
}

/// What a menu and its submenu share.
struct Style {
    surface: Cell<Surface>,
    accessibility: Rc<Accessibility>,
    text: Font,
    caption: Font,
    glyphs: Font,
    dpi: u32,
    _buffers: Buffers,
}

pub(super) fn register(instance: HINSTANCE) -> Result<()> {
    let classes: [(PCWSTR, WNDPROC); 2] = [
        (w!("NetMap.Menu"), Some(menu_proc)),
        (w!("NetMap.MenuRow"), Some(row_proc)),
    ];
    // SAFETY: Both procedures live as long as the process and its classes.
    unsafe {
        let cursor = LoadCursorW(None, IDC_ARROW)?;
        for (name, procedure) in classes {
            let class = WNDCLASSW {
                hInstance: instance,
                lpfnWndProc: procedure,
                hCursor: cursor,
                lpszClassName: name,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(Error::from_thread());
            }
        }
    }
    Ok(())
}

/// Opens the menu at a screen point and gives it the focus. The menu closes
/// itself when the person chooses a command, presses Esc or turns elsewhere,
/// and posts the chosen command to `owner`. A setting leaves it open.
pub(super) fn open(
    owner: HWND,
    accessibility: Rc<Accessibility>,
    surface: Surface,
    items: Vec<Item>,
    at: POINT,
) -> Result<Weak<Menu>> {
    let mut dpi = (96, 96);
    // SAFETY: Reads the monitor under a point into local values.
    unsafe {
        GetDpiForMonitor(
            MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST),
            windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI,
            &mut dpi.0,
            &mut dpi.1,
        )?;
    }
    let dpi = dpi.0;
    let style = Rc::new(Style {
        surface: Cell::new(surface),
        accessibility,
        text: Font::text(14, 400, dpi)?,
        caption: Font::text(12, 400, dpi)?,
        glyphs: Font::glyphs(12, dpi)?,
        dpi,
        _buffers: Buffers::new()?,
    });
    let anchor = RECT {
        left: at.x,
        top: at.y,
        right: at.x,
        bottom: at.y,
    };
    let menu = Menu::create(owner, None, items.into(), style, anchor)?;
    let window = menu.window.get();
    // SAFETY: The person asked for this menu, so it takes the foreground. From
    // the notification area, Windows would otherwise leave it without the keys.
    unsafe {
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        let _ = SetFocus(Some(window));
    }
    Ok(Rc::downgrade(&menu))
}

impl Menu {
    /// Creates the window beside `anchor`, hidden.
    fn create(
        owner: HWND,
        parent: Option<HWND>,
        items: Rc<[Item]>,
        style: Rc<Style>,
        anchor: RECT,
    ) -> Result<Rc<Self>> {
        let (size, bounds) = arrange(&items, &style);
        let at = acrylic::beside(anchor, size, parent.is_some());
        let mut pointer = POINT::default();
        // SAFETY: Reads the pointer into a local. Without it, the menu treats
        // the first mouse message as a move.
        unsafe {
            let _ = GetCursorPos(&mut pointer);
        }
        let menu = Rc::new(Self {
            window: Cell::default(),
            owner,
            parent,
            items: RefCell::new(items),
            bounds,
            rows: OnceCell::new(),
            submenu: Cell::new(None),
            pointer: Cell::new(pointer),
            style,
        });
        let mut held = Some(Rc::clone(&menu));
        // SAFETY: WM_NCCREATE takes the window's reference out of `held`, which
        // outlives the call; WM_NCDESTROY drops it. A failure before that leaves
        // it here.
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("NetMap.Menu"),
                w!("NetMap menu"),
                acrylic::FRAME,
                at.x,
                at.y,
                size.cx,
                size.cy,
                Some(parent.unwrap_or(owner)),
                None,
                Some(instance),
                Some((&mut held as *mut Option<Rc<Self>>).cast()),
            )?;
            if let Err(error) = menu.fill(instance) {
                let _ = DestroyWindow(window);
                return Err(error);
            }
        }
        Ok(menu)
    }

    /// Creates the row windows and shows the surface behind them.
    fn fill(&self, instance: HINSTANCE) -> Result<()> {
        let window = self.window.get();
        let items = self.items();
        let mut rows = Vec::with_capacity(items.len());
        for (index, (item, bounds)) in items.iter().zip(&self.bounds).enumerate() {
            if item.label().is_none() {
                rows.push(None);
                continue;
            }
            let name = item.name();
            // SAFETY: The row is a child of this live window, and Windows
            // copies its name.
            let row = unsafe {
                CreateWindowExW(
                    Default::default(),
                    w!("NetMap.MenuRow"),
                    PCWSTR(name.as_ptr()),
                    if item.enabled() {
                        WS_CHILD | WS_VISIBLE
                    } else {
                        WS_CHILD | WS_VISIBLE | WS_DISABLED
                    },
                    bounds.left,
                    bounds.top,
                    bounds.right - bounds.left,
                    bounds.bottom - bounds.top,
                    Some(window),
                    Some(HMENU((index + 1) as *mut _)),
                    Some(instance),
                    None,
                )?
            };
            self.style.accessibility.menu_item(row)?;
            rows.push(Some(row));
        }
        let _ = self.rows.set(rows);
        self.style.surface.get().apply(window);
        Ok(())
    }

    fn items(&self) -> Rc<[Item]> {
        Rc::clone(&self.items.borrow())
    }

    /// Shows the menu as it is now. `items` has the rows that it opened with.
    pub(super) fn refresh(&self, surface: Surface, items: Vec<Item>) {
        if self.style.surface.replace(surface) != surface {
            let submenu = self.submenu.get().map(|(_, submenu)| submenu);
            for window in [Some(self.window.get()), submenu].into_iter().flatten() {
                surface.apply(window);
                redraw(window);
            }
        }
        self.update(items.into());
    }

    /// Shows the same rows with their ticks and commands as they are now.
    fn update(&self, items: Rc<[Item]>) {
        // The map can stop moving meanwhile, and the menu then has other rows.
        if items.len() != self.bounds.len() {
            return;
        }
        let earlier = self.items.replace(Rc::clone(&items));
        for (index, (item, before)) in items.iter().zip(&*earlier).enumerate() {
            let name = item.name();
            let renamed = name != before.name();
            let toggled = item.enabled() != before.enabled();
            if (renamed || toggled)
                && let Some(row) = self.row(index)
            {
                // SAFETY: The row is a live child of this menu, and Windows
                // copies its name. No borrow is held.
                unsafe {
                    // Screen readers hear of each name that is set, also of
                    // the same one.
                    if renamed {
                        let _ = SetWindowTextW(row, &name);
                    }
                    if toggled {
                        // A disabled row would keep the keys from the menu.
                        if !item.enabled() && GetFocus() == row {
                            let _ = SetFocus(Some(self.window.get()));
                        }
                        let _ = EnableWindow(row, item.enabled());
                    }
                }
            }
        }
        if let Some((index, window)) = self.submenu.get()
            && let Item::Submenu { items, .. } = &items[index]
            // SAFETY: The open submenu is live and belongs to this thread.
            && let Some(submenu) = unsafe { state(window).as_ref() }
        {
            submenu.update(Rc::clone(items));
        }
        if items != earlier {
            self.redraw();
        }
    }

    fn row(&self, index: usize) -> Option<HWND> {
        *self.rows.get()?.get(index)?
    }

    /// The highlighted row: the one with an open submenu, or else the one with
    /// the focus.
    fn current(&self) -> Option<usize> {
        if let Some((index, _)) = self.submenu.get() {
            return Some(index);
        }
        // SAFETY: Reads this thread's focus.
        let focus = unsafe { GetFocus() };
        self.rows
            .get()?
            .iter()
            .position(|row| row.is_some_and(|row| row == focus))
    }

    fn highlight(&self, index: usize) {
        // The focus leaves an open submenu before it closes, so Windows never
        // hands it to another program.
        if let Some(row) = self.row(index) {
            // SAFETY: The row is a live child of this thread's menu.
            unsafe {
                let _ = SetFocus(Some(row));
            }
        }
        if self
            .submenu
            .get()
            .is_some_and(|(opened, _)| opened != index)
        {
            self.close_submenu();
        }
    }

    fn step(&self, forward: bool) {
        let items = self.items();
        let count = items.len();
        let start = self.current();
        let mut index = match start {
            Some(index) => index,
            None if forward => count - 1,
            None => 0,
        };
        for _ in 0..count {
            index = (index + if forward { 1 } else { count - 1 }) % count;
            if items[index].enabled() {
                self.highlight(index);
                return;
            }
        }
    }

    fn choose(&self, index: usize, keyboard: bool) {
        match &self.items()[index] {
            Item::Command { id, tick, .. } => {
                let (owner, id) = (self.owner, *id);
                if *tick == Tick::None {
                    self.dismiss();
                }
                // SAFETY: Posting lets the menu finish closing before the
                // command runs.
                unsafe {
                    let _ =
                        PostMessageW(Some(owner), WM_COMMAND, WPARAM(usize::from(id)), LPARAM(0));
                }
            }
            Item::Submenu { .. } => self.open_submenu(index, keyboard),
            Item::Separator => {}
        }
    }

    fn open_submenu(&self, index: usize, keyboard: bool) {
        let all = self.items();
        let Item::Submenu { items, .. } = &all[index] else {
            return;
        };
        let window = match self.submenu.get() {
            Some((opened, window)) if opened == index => window,
            _ => {
                self.close_submenu();
                let mut anchor = self.bounds[index];
                // SAFETY: Maps the row of this live window to the screen.
                unsafe {
                    let mut corner = POINT::default();
                    let _ = windows::Win32::Graphics::Gdi::ClientToScreen(
                        self.window.get(),
                        &mut corner,
                    );
                    anchor.left += corner.x;
                    anchor.right += corner.x;
                    anchor.top += corner.y - scale(PADDING, self.style.dpi);
                    anchor.bottom += corner.y;
                }
                let Ok(submenu) = Self::create(
                    self.owner,
                    Some(self.window.get()),
                    Rc::clone(items),
                    Rc::clone(&self.style),
                    anchor,
                ) else {
                    return;
                };
                let window = submenu.window.get();
                self.submenu.set(Some((index, window)));
                self.redraw();
                // SAFETY: Shows our new window; the pointer or the keyboard
                // decides below whether it takes the focus.
                unsafe {
                    let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                }
                window
            }
        };
        if keyboard {
            // SAFETY: The submenu is live and belongs to this thread.
            if let Some(submenu) = unsafe { state(window).as_ref() } {
                submenu.step(true);
            }
        }
    }

    /// Hides the submenu at once. It is destroyed by a later message, because
    /// its own key handler can be what closes it.
    fn close_submenu(&self) {
        if let Some((_, window)) = self.submenu.take() {
            // SAFETY: Only this menu's own submenu is closed.
            unsafe {
                let _ = ShowWindow(window, SW_HIDE);
                let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            self.redraw();
        }
    }

    /// Closes the whole menu, submenu included, once this message is handled.
    fn dismiss(&self) {
        let root = self.parent.unwrap_or(self.window.get());
        // SAFETY: Posts to a window of this thread.
        unsafe {
            let _ = PostMessageW(Some(root), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    fn key(&self, key: u16) -> bool {
        match VIRTUAL_KEY(key) {
            VK_DOWN => self.step(true),
            VK_UP => self.step(false),
            VK_TAB => {
                // SAFETY: Reads this thread's keyboard state.
                let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
                self.step(!shift);
            }
            VK_HOME | VK_END => {
                let items = self.items();
                let rows = 0..items.len();
                let row = |index: &usize| items[*index].enabled();
                let index = if VIRTUAL_KEY(key) == VK_HOME {
                    rows.clone().find(row)
                } else {
                    rows.clone().rev().find(row)
                };
                if let Some(index) = index {
                    self.highlight(index);
                }
            }
            VK_RETURN | VK_SPACE => {
                if let Some(index) = self.current() {
                    self.choose(index, true);
                }
            }
            VK_RIGHT => {
                if let Some(index) = self.current() {
                    self.open_submenu(index, true);
                }
            }
            VK_LEFT | VK_ESCAPE => match self.parent {
                // SAFETY: The parent menu outlives the submenu it owns.
                Some(parent) => unsafe {
                    if let Some(parent) = state(parent).as_ref()
                        && let Some((index, _)) = parent.submenu.get()
                    {
                        parent.highlight(index);
                        parent.close_submenu();
                    }
                },
                None if VIRTUAL_KEY(key) == VK_ESCAPE => self.dismiss(),
                None => {}
            },
            _ => return self.find(key),
        }
        true
    }

    /// Goes to the next row that starts with a typed letter, as in the menus of
    /// Windows.
    fn find(&self, key: u16) -> bool {
        let Some(letter) = char::from_u32(key.into()).filter(char::is_ascii_alphanumeric) else {
            return false;
        };
        let items = self.items();
        let after = self.current().map_or(0, |index| index + 1);
        let found = (after..items.len()).chain(0..after).find(|&index| {
            let starts = |label: &str| label.starts_with([letter, letter.to_ascii_lowercase()]);
            items[index].enabled() && items[index].label().is_some_and(starts)
        });
        if let Some(index) = found {
            self.highlight(index);
        }
        true
    }

    /// Whether the pointer is at another place than at the last mouse message.
    fn pointer_moved(&self) -> bool {
        let mut at = POINT::default();
        // SAFETY: Reads the pointer into a local.
        let read = unsafe { GetCursorPos(&mut at) };
        read.is_ok() && self.pointer.replace(at) != at
    }

    fn point(&self, index: usize) {
        if !self.pointer_moved() {
            return;
        }
        if self.current() != Some(index) {
            self.highlight(index);
        }
        self.open_submenu(index, false);
    }

    /// Follows the pointer onto a disabled row, which then has no highlight.
    /// Windows gives this menu the messages of such a row.
    fn point_off(&self, y: i32) {
        if !self.pointer_moved() {
            return;
        }
        let items = self.items();
        let mut rows = items.iter().zip(&self.bounds);
        let off = rows.any(|(item, row)| {
            item.label().is_some() && !item.enabled() && (row.top..row.bottom).contains(&y)
        });
        if off && self.current().is_some() {
            // SAFETY: The focus leaves an open submenu before that closes.
            unsafe {
                let _ = SetFocus(Some(self.window.get()));
            }
            self.close_submenu();
            self.redraw();
        }
    }

    fn redraw(&self) {
        redraw(self.window.get());
    }

    fn paint(&self) {
        let style = &*self.style;
        let surface = &style.surface.get();
        let px = |value| scale(value, style.dpi);
        let current = self.current();
        let Some(mut canvas) = Canvas::new(self.window.get(), surface) else {
            return;
        };
        let line = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX;
        let items = self.items();
        for (index, (item, row)) in items.iter().zip(&self.bounds).enumerate() {
            let Some(label) = item.label() else {
                let top = (row.top + row.bottom) / 2;
                let bounds = RECT {
                    top,
                    bottom: top + px(1),
                    ..*row
                };
                canvas.fill(bounds, surface.line, 0);
                continue;
            };
            let chosen = current == Some(index);
            if chosen {
                canvas.fill(*row, surface.hover, px(RADIUS));
            }
            let (ink, soft) = if chosen {
                (surface.chosen, surface.chosen_soft)
            } else if item.enabled() {
                (surface.ink, surface.soft)
            } else {
                (surface.off, surface.off)
            };
            let inner = RECT {
                left: row.left + px(INSET),
                right: row.right - px(INSET),
                ..*row
            };
            let mark = match item {
                Item::Command { tick, .. } => match tick {
                    Tick::Check(true) => Some(CHECK),
                    Tick::Bullet(true) => Some(BULLET),
                    _ => None,
                },
                _ => None,
            };
            if let Some(mark) = mark {
                canvas.text(mark, inner, line | DT_LEFT, &style.glyphs, ink);
            }
            let text = RECT {
                left: inner.left + px(MARK),
                ..inner
            };
            canvas.text(label, text, line | DT_LEFT, &style.text, ink);
            match item {
                Item::Submenu { .. } => {
                    canvas.text(MORE, inner, line | DT_RIGHT, &style.glyphs, ink);
                }
                Item::Command { shortcut, .. } if !shortcut.is_empty() => {
                    canvas.text(shortcut, inner, line | DT_RIGHT, &style.caption, soft);
                }
                _ => {}
            }
        }
    }
}

fn redraw(menu: HWND) {
    // SAFETY: Marks a window of this thread.
    unsafe {
        let _ = InvalidateRect(Some(menu), None, false);
    }
}

/// The menu's size, and the place of each item in it.
fn arrange(items: &[Item], style: &Style) -> (SIZE, Vec<RECT>) {
    let px = |value| scale(value, style.dpi);
    let sizes = items.iter().filter_map(|item| {
        let mut size = style.text.measure(item.label()?);
        if let Item::Command { shortcut, .. } = item
            && !shortcut.is_empty()
        {
            size.cx += style.caption.measure(shortcut).cx;
        }
        Some(size)
    });
    let (widest, tallest) = sizes.fold((0, 0), |(widest, tallest), size| {
        (widest.max(size.cx), tallest.max(size.cy))
    });
    // The label and its shortcut, with a gap between them or an arrow's column.
    let width = (widest + px(2 * PADDING + 2 * INSET + 2 * MARK)).max(px(LEAST_WIDTH));
    let row = px(ROW).max(tallest + px(8));
    let mut top = px(PADDING);
    let bounds = items
        .iter()
        .map(|item| {
            let height = if matches!(item, Item::Separator) {
                px(SEPARATOR)
            } else {
                row
            };
            let bounds = RECT {
                left: px(PADDING),
                top,
                right: width - px(PADDING),
                bottom: top + height,
            };
            top += height;
            bounds
        })
        .collect();
    let size = SIZE {
        cx: width,
        cy: top + px(PADDING),
    };
    (size, bounds)
}

/// The menu that `window` owns.
///
/// # Safety
/// `window` is a live window of the class NetMap.Menu on this thread.
unsafe fn state(window: HWND) -> *const Menu {
    // SAFETY: The caller's contract; the slot is null while the window holds no
    // menu.
    unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) as *const Menu }
}

unsafe extern "system" fn menu_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        // SAFETY: `create` passes a live Option with a reference to the menu. This
        // window owns that reference from here.
        unsafe {
            let creation = &*(lparam.0 as *const CREATESTRUCTW);
            let menu = &mut *(creation.lpCreateParams as *mut Option<Rc<Menu>>);
            if let Some(menu) = menu.take() {
                menu.window.set(window);
                SetWindowLongPtrW(window, GWLP_USERDATA, Rc::into_raw(menu) as isize);
            }
        }
    }
    // SAFETY: This is the procedure of that class.
    if let Some(menu) = unsafe { state(window).as_ref() } {
        match message {
            WM_PAINT => {
                menu.paint();
                return LRESULT(0);
            }
            WM_KEYDOWN if menu.key(wparam.0 as u16) => return LRESULT(0),
            WM_MOUSEMOVE => {
                menu.point_off(hosting::point(lparam.0).y);
                return LRESULT(0);
            }
            WM_ACTIVATE if wparam.0 as u32 & 0xffff == WA_INACTIVE => {
                let next = HWND(lparam.0 as *mut _);
                let ours = menu.parent == Some(next)
                    || menu
                        .submenu
                        .get()
                        .is_some_and(|(_, submenu)| submenu == next);
                if !ours {
                    menu.dismiss();
                }
                return LRESULT(0);
            }
            WM_CLOSE => {
                // Windows gives the activation of a destroyed window to its
                // owner. This menu's owner is the window that the person came
                // from. The submenu's owner is this menu, which goes too, so
                // another program would come to the front.
                let submenu = menu.submenu.get().map(|(_, submenu)| submenu);
                // SAFETY: Reads and changes the activation among this thread's
                // own live windows.
                unsafe {
                    if submenu == Some(GetActiveWindow()) {
                        let _ = SetActiveWindow(window);
                    }
                }
            }
            WM_DESTROY => {
                // Alt+F4 closes a submenu without its parent. The parent can also
                // have a newer submenu, because `close_submenu` posts the close.
                // SAFETY: The parent menu outlives the submenu it owns.
                let parent = unsafe { menu.parent.and_then(|parent| state(parent).as_ref()) };
                if let Some(parent) = parent
                    && parent
                        .submenu
                        .get()
                        .is_some_and(|(_, submenu)| submenu == window)
                {
                    parent.submenu.set(None);
                    parent.redraw();
                }
            }
            WM_NCDESTROY => {
                // SAFETY: The rows are gone. The slot is cleared before the
                // reference that WM_NCCREATE took over is dropped, and no use
                // follows.
                unsafe {
                    let menu = SetWindowLongPtrW(window, GWLP_USERDATA, 0) as *const Menu;
                    let result = DefWindowProcW(window, message, wparam, lparam);
                    drop(Rc::from_raw(menu));
                    return result;
                }
            }
            _ => {}
        }
    }
    if let Some(result) = acrylic::message(message) {
        return result;
    }
    // SAFETY: Everything else keeps Windows' own behaviour.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

unsafe extern "system" fn row_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: A row's parent is always a live menu of this thread.
    let menu = unsafe {
        GetParent(window)
            .ok()
            .and_then(|parent| state(parent).as_ref())
    };
    if let Some(menu) = menu {
        // SAFETY: Reads the ID that `create` gave this row.
        let index = unsafe { GetDlgCtrlID(window) } as usize;
        match message {
            // The menu draws the row, so the row only accepts its own region.
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                // SAFETY: Begin and End are paired for this live window.
                unsafe {
                    BeginPaint(window, &mut paint);
                    let _ = EndPaint(window, &paint);
                }
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_SETFOCUS | WM_KILLFOCUS => {
                menu.redraw();
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                menu.point(index - 1);
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                menu.choose(index - 1, false);
                return LRESULT(0);
            }
            WM_KEYDOWN if menu.key(wparam.0 as u16) => return LRESULT(0),
            WM_DESTROY => menu.style.accessibility.detach(window),
            _ => {}
        }
    }
    // SAFETY: Everything else keeps Windows' own behaviour.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
