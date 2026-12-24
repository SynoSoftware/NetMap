//! How much of the map on the desktop other windows leave in sight. Windows does
//! not report this for a window under Explorer's icons.

use std::mem::size_of;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::{
                CombineRgn, CreateRectRgnIndirect, DeleteObject, GetMonitorInfoW, GetRegionData,
                HRGN, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, NULLREGION, RGN_DIFF,
                RGNDATA,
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
        let mut open = Region(CreateRectRgnIndirect(&info.rcWork));
        if open.0.is_invalid() {
            return 1.0;
        }
        let all = open.area();
        // The callback ends the enumeration when nothing stays open, which
        // EnumWindows reports as a failure.
        let _ = EnumWindows(Some(subtract), LPARAM((&mut open as *mut Region) as isize));
        open.area() / all.max(1.0)
    }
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

unsafe extern "system" fn subtract(window: HWND, open: LPARAM) -> BOOL {
    // SAFETY: `in_sight` owns the region through this synchronous enumeration,
    // and every other call only reads the window.
    unsafe {
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() || !opaque(window) {
            return true.into();
        }
        let mut bounds = RECT::default();
        if DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut bounds as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
        .is_err()
        {
            return true.into();
        }
        let open = &*(open.0 as *const Region);
        let hidden = Region(CreateRectRgnIndirect(&bounds));
        (CombineRgn(Some(open.0), Some(open.0), Some(hidden.0), RGN_DIFF) != NULLREGION).into()
    }
}

/// Whether a visible window hides what lies behind it. Full-screen overlays
/// have one of these styles, and the desktop itself is a window too.
fn opaque(window: HWND) -> bool {
    let clear = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let mut cloaked = 0u32;
    let mut class = [0u16; 16];
    // SAFETY: These calls only read the window into local values.
    let length = unsafe {
        if GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & clear.0 != 0 {
            return false;
        }
        // A window on another virtual desktop is visible but cloaked.
        let _ = DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        );
        GetClassNameW(window, &mut class).max(0) as usize
    };
    cloaked == 0
        && !["Progman", "WorkerW"]
            .iter()
            .any(|desktop| class[..length].iter().copied().eq(desktop.encode_utf16()))
}
