//! How a window that shows the map paints it, and when it paints again.

use crate::map::Frame;
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT},
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    core::Result,
};

/// The one timer that a window has for its next frame. It fires once, so a map
/// that stands still wakes nothing.
pub(super) const FRAME_TIMER: usize = 1;

/// Answers WM_PAINT. `draw` gets the window's width, height and DPI, and says
/// when it needs the next frame. After an error there is no next frame.
pub(super) fn paint(window: HWND, draw: impl FnOnce(u32, u32, u32) -> Result<Frame>) -> Result<()> {
    let mut paint = PAINTSTRUCT::default();
    // SAFETY: Begin/EndPaint are paired even when drawing fails or reenters.
    unsafe {
        let _ = BeginPaint(window, &mut paint);
    }
    let drawing = (|| {
        let mut client = RECT::default();
        // SAFETY: The callback supplied this live window.
        let dpi = unsafe {
            GetClientRect(window, &mut client)?;
            GetDpiForWindow(window).max(96)
        };
        draw(client.right.max(0) as u32, client.bottom.max(0) as u32, dpi)
    })();
    // SAFETY: paint is the same live stack record passed to BeginPaint. Windows
    // refuses the other calls for a window that went away while it drew.
    unsafe {
        let _ = EndPaint(window, &paint);
        let _ = KillTimer(Some(window), FRAME_TIMER);
        match drawing? {
            Frame::Idle => {}
            Frame::Again => {
                let _ = InvalidateRect(Some(window), None, false);
            }
            Frame::After(delay) => {
                let delay = delay.as_millis().clamp(1, u128::from(u32::MAX)) as u32;
                SetTimer(Some(window), FRAME_TIMER, delay, None);
            }
        }
    }
    Ok(())
}

/// Asks for a frame now if the person can see the window, and otherwise for none.
pub(super) fn wake(window: HWND, visible: bool) {
    // SAFETY: Retires and marks only our own window.
    unsafe {
        let _ = KillTimer(Some(window), FRAME_TIMER);
        if visible {
            let _ = InvalidateRect(Some(window), None, false);
        }
    }
}
