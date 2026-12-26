//! How much of the map other windows leave in sight. Windows does not report
//! this for a window under Explorer's icons, and does not stop the drawing of one
//! that others cover.

use std::mem::size_of;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::{
                CombineRgn, CreateRectRgnIndirect, DeleteObject, EnumDisplayMonitors,
                GetMonitorInfoW, GetRegionData, HDC, HMONITOR, HRGN, MONITOR_DEFAULTTONEAREST,
                MONITORINFO, MonitorFromRect, NULLREGION, RGN_AND, RGN_DIFF, RGN_OR, RGNDATA,
            },
        },
        UI::WindowsAndMessaging::*,
    },
    core::BOOL,
};

/// The share of a screen, without its taskbar, that no window covers. Without an
/// answer from Windows, all of it counts as in sight.
pub(super) fn in_sight(screen: RECT) -> f32 {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: Windows fills the local record. The region stays owned here, and
    // the callback borrows it only while EnumWindows runs.
    unsafe {
        if !GetMonitorInfoW(
            MonitorFromRect(&screen, MONITOR_DEFAULTTONEAREST),
            &mut info,
        )
        .as_bool()
        {
            return 1.0;
        }
        let open = Region(CreateRectRgnIndirect(&info.rcWork));
        if open.0.is_invalid() {
            return 1.0;
        }
        let all = open.area();
        uncovered(open, HWND::default()).area() / all.max(1.0)
    }
}

/// Whether the windows in front of `window` leave any part of it in sight. One
/// that lies outside every screen, or is minimized, counts as in sight.
pub(super) fn window_in_sight(window: HWND) -> bool {
    // SAFETY: These calls only read our own window into local values. The
    // regions stay owned here, and the callback borrows one while it runs.
    unsafe {
        if IsIconic(window).as_bool() {
            return true;
        }
        if cloaked(window) {
            return false;
        }
        let Some(bounds) = frame(window) else {
            return true;
        };
        let own = Region(CreateRectRgnIndirect(&bounds));
        let mut open = Region(CreateRectRgnIndirect(&RECT::default()));
        let _ = EnumDisplayMonitors(
            None,
            Some(&bounds),
            Some(add_work_area),
            LPARAM((&mut open as *mut Region) as isize),
        );
        CombineRgn(Some(open.0), Some(open.0), Some(own.0), RGN_AND);
        open.area() == 0.0 || uncovered(open, window).area() > 0.0
    }
}

/// What stays of `region` without the windows in front of `last`.
fn uncovered(region: Region, last: HWND) -> Region {
    let mut open = Open { region, last };
    // SAFETY: The callback borrows the local record only while this runs. It ends
    // early on purpose, which EnumWindows reports as a failure.
    unsafe {
        let _ = EnumWindows(Some(subtract), LPARAM((&mut open as *mut Open) as isize));
    }
    open.region
}

struct Open {
    region: Region,
    last: HWND,
}

struct Region(HRGN);

impl Region {
    fn area(&self) -> f32 {
        // SAFETY: The buffer has the size that Windows asks for, is aligned for
        // the header, and holds the header's count of rectangles after it.
        unsafe {
            let size = GetRegionData(self.0, 0, None);
            let mut data = vec![0u64; (size as usize).div_ceil(8)];
            let header = data.as_mut_ptr().cast::<RGNDATA>();
            if size == 0 || GetRegionData(self.0, size, Some(header)) == 0 {
                return 0.0;
            }
            let count = (*header).rdh.nCount as usize;
            let first = (&raw const (*header).Buffer).cast::<RECT>();
            std::slice::from_raw_parts(first, count)
                .iter()
                .map(|part| (part.right - part.left) as f32 * (part.bottom - part.top) as f32)
                .sum()
        }
    }
}

impl Drop for Region {
    fn drop(&mut self) {
        // SAFETY: This region has no other owner.
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

/// Adds a screen without its taskbar, which `subtract` does not count.
unsafe extern "system" fn add_work_area(
    monitor: HMONITOR,
    _: HDC,
    _: *mut RECT,
    open: LPARAM,
) -> BOOL {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `window_in_sight` owns the region through this synchronous
    // enumeration, and Windows fills the local record.
    unsafe {
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let open = &*(open.0 as *const Region);
            let work = Region(CreateRectRgnIndirect(&info.rcWork));
            CombineRgn(Some(open.0), Some(open.0), Some(work.0), RGN_OR);
        }
    }
    true.into()
}

unsafe extern "system" fn subtract(window: HWND, open: LPARAM) -> BOOL {
    // SAFETY: `uncovered` owns the record through this synchronous enumeration,
    // and every other call only reads the window.
    unsafe {
        let open = &*(open.0 as *const Open);
        if window == open.last {
            return false.into();
        }
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() || !opaque(window) {
            return true.into();
        }
        let Some(bounds) = frame(window) else {
            return true.into();
        };
        let open = open.region.0;
        let hidden = Region(CreateRectRgnIndirect(&bounds));
        (CombineRgn(Some(open), Some(open), Some(hidden.0), RGN_DIFF) != NULLREGION).into()
    }
}

/// What a window shows of itself on the screen, without its shadow.
fn frame(window: HWND) -> Option<RECT> {
    let mut bounds = RECT::default();
    // SAFETY: Windows fills the local rectangle.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut bounds as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .is_ok()
    .then_some(bounds)
}

/// Whether Windows hides a window that counts as visible, such as one on another
/// virtual desktop.
fn cloaked(window: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: Windows fills the local value.
    unsafe {
        let _ = DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        );
    }
    cloaked != 0
}

/// Whether a visible window hides what lies behind it. Full-screen overlays
/// have one of these styles, and the desktop itself is a window too.
fn opaque(window: HWND) -> bool {
    let clear = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let mut class = [0u16; 16];
    // SAFETY: These calls only read the window into local values.
    let length = unsafe {
        if GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & clear.0 != 0 {
            return false;
        }
        GetClassNameW(window, &mut class).max(0) as usize
    };
    !cloaked(window)
        && !["Progman", "WorkerW"]
            .iter()
            .any(|desktop| class[..length].iter().copied().eq(desktop.encode_utf16()))
}
