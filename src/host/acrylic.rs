//! The translucent surface of NetMap's own windows: a blur of what lies behind
//! the window, under a tint of the theme's background.
//! Ported from TinyTorrent2 engine/src/Desktop/Acrylic.cpp at 901a7cbb.

use crate::map::{Appearance, icon_font};
use std::{ffi::c_void, marker::PhantomData, mem::size_of, rc::Rc};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LRESULT, POINT, RECT, SIZE},
        Graphics::{
            Dwm::{
                DWMSBT_NONE, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
                DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
                DwmSetWindowAttribute,
            },
            Gdi::{
                BeginPaint, CreateFontIndirectW, DC_BRUSH, DRAW_TEXT_FORMAT, DeleteObject,
                EndPaint, FillRect, GetDC, GetStockObject, GetSysColor, GetTextExtentPoint32W,
                HBRUSH, HDC, HFONT, MONITOR_DEFAULTTONEAREST, MonitorFromPoint, PAINTSTRUCT,
                RGBQUAD, ReleaseDC, SYS_COLOR_INDEX, SelectObject, SetDCBrushColor,
            },
        },
        System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
        UI::{
            Controls::{
                BP_PAINTPARAMS, BPBF_TOPDOWNDIB, BPPF_ERASE, BeginBufferedPaint, BufferedPaintInit,
                BufferedPaintSetAlpha, BufferedPaintUnInit, CloseThemeData, DTT_COMPOSITED,
                DTT_TEXTCOLOR, DTTOPTS, DrawThemeTextEx, EndBufferedPaint, GetBufferedPaintBits,
                HTHEME, OpenThemeData,
            },
            HiDpi::SystemParametersInfoForDpi,
            WindowsAndMessaging::{
                HTCLIENT, NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS, WINDOW_STYLE, WM_ERASEBKGND,
                WM_NCCALCSIZE, WM_NCHITTEST, WS_CAPTION, WS_POPUP, WS_THICKFRAME,
            },
        },
    },
    core::{BOOL, Error, HSTRING, Result, s, w},
};

/// The style of a small acrylic window. DWM gives this frame rounded corners
/// and a shadow; `message` removes the rest of it.
pub(super) const FRAME: WINDOW_STYLE = WINDOW_STYLE(WS_POPUP.0 | WS_CAPTION.0 | WS_THICKFRAME.0);

/// A length of `value` DIPs, in physical pixels at `dpi`.
pub(super) fn scale(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

/// Blurs what lies behind `window` wherever its surface is transparent. Returns
/// whether Windows accepted it.
///
/// User32 exports this function without documenting it. The documented DWM
/// backdrop turns into a flat fill when the window is inactive.
pub(super) fn blur(window: HWND, enabled: bool) -> bool {
    #[repr(C)]
    struct AccentPolicy {
        state: u32,
        flags: u32,
        color: u32,
        animation: u32,
    }
    #[repr(C)]
    struct CompositionData {
        attribute: u32,
        data: *mut c_void,
        size: usize,
    }
    type Setter = unsafe extern "system" fn(HWND, *mut CompositionData) -> BOOL;
    const ACCENT_POLICY: u32 = 19;
    const BLUR_BEHIND: u32 = 3;

    // SAFETY: User32 is loaded for the process lifetime. The setter keeps this
    // ABI on every supported Windows and copies both live stack records.
    unsafe {
        let Some(setter) = GetModuleHandleW(w!("user32.dll"))
            .ok()
            .and_then(|user32| GetProcAddress(user32, s!("SetWindowCompositionAttribute")))
        else {
            return false;
        };
        let setter: Setter = std::mem::transmute(setter);
        let mut policy = AccentPolicy {
            state: if enabled { BLUR_BEHIND } else { 0 },
            flags: 0,
            color: 0,
            animation: 0,
        };
        setter(
            window,
            &mut CompositionData {
                attribute: ACCENT_POLICY,
                data: (&mut policy as *mut AccentPolicy).cast(),
                size: size_of::<AccentPolicy>(),
            },
        )
        .as_bool()
    }
}

/// Shapes the window's corners and gives its shadow and border the theme.
pub(super) fn shape(window: HWND, dark: bool, round: bool) {
    let dark = BOOL::from(dark);
    let corner = if round {
        DWMWCP_ROUND
    } else {
        DWMWCP_DONOTROUND
    };
    // SAFETY: DWM copies each value of the size given with it.
    unsafe {
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const BOOL).cast(),
            size_of::<BOOL>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const c_void,
            size_of_val(&corner) as u32,
        );
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &DWMSBT_NONE as *const _ as *const c_void,
            size_of_val(&DWMSBT_NONE) as u32,
        );
    }
}

/// Where a window of `size` opens beside `anchor`, on the monitor that has the
/// anchor's middle. It opens below and to the right, or on the other side when
/// the screen leaves no room. A submenu opens level with the anchor instead of
/// below it.
pub(super) fn beside(anchor: RECT, size: SIZE, submenu: bool) -> POINT {
    let middle = POINT {
        x: (anchor.left + anchor.right) / 2,
        y: (anchor.top + anchor.bottom) / 2,
    };
    // SAFETY: Only looks up the monitor at a point.
    let monitor = unsafe { MonitorFromPoint(middle, MONITOR_DEFAULTTONEAREST) };
    let work = super::desktop::work_area(monitor).unwrap_or_default();
    place(anchor, size, submenu, work)
}

fn place(anchor: RECT, size: SIZE, submenu: bool, work: RECT) -> POINT {
    let x = if anchor.right + size.cx <= work.right {
        anchor.right
    } else {
        anchor.left - size.cx
    };
    let below = if submenu { anchor.top } else { anchor.bottom };
    let y = if below + size.cy <= work.bottom {
        below
    } else if submenu {
        work.bottom - size.cy
    } else {
        anchor.top - size.cy
    };
    POINT {
        x: x.min(work.right - size.cx).max(work.left),
        y: y.min(work.bottom - size.cy).max(work.top),
    }
}

/// Answers the messages that every small acrylic window answers alike: it has
/// no frame to draw, and its canvas paints all of it.
pub(super) fn message(message: u32) -> Option<LRESULT> {
    match message {
        WM_NCCALCSIZE => Some(LRESULT(0)),
        WM_ERASEBKGND => Some(LRESULT(1)),
        // The frame's style would let the person resize the window by its edge.
        WM_NCHITTEST => Some(LRESULT(HTCLIENT as isize)),
        _ => None,
    }
}

/// Windows' message font at `dpi`, resized from its 12 px design size to `size`
/// so the person's own font size still counts.
pub(super) struct Font(pub HFONT);

impl Font {
    pub fn text(size: i32, weight: i32, dpi: u32) -> Result<Self> {
        Self::new(size, dpi, |font| font.lfWeight = weight)
    }

    /// Windows' icon font.
    pub fn glyphs(size: i32, dpi: u32) -> Result<Self> {
        let name = icon_font()?;
        // SAFETY: The name is a static string that ends with a null.
        let name = unsafe { name.as_wide() };
        Self::new(size, dpi, |font| {
            font.lfFaceName.fill(0);
            font.lfFaceName[..name.len()].copy_from_slice(name);
        })
    }

    fn new(
        size: i32,
        dpi: u32,
        change: impl FnOnce(&mut windows::Win32::Graphics::Gdi::LOGFONTW),
    ) -> Result<Self> {
        let mut metrics = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        // SAFETY: Windows fills the initialized record of the size it names.
        let font = unsafe {
            SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS.0,
                metrics.cbSize,
                Some((&mut metrics as *mut NONCLIENTMETRICSW).cast()),
                0,
                dpi,
            )?;
            let font = &mut metrics.lfMessageFont;
            font.lfHeight = font.lfHeight * size / 12;
            change(font);
            CreateFontIndirectW(font)
        };
        if font.is_invalid() {
            return Err(Error::from_thread());
        }
        Ok(Self(font))
    }

    /// The size of one line of `text`, in physical pixels.
    pub fn measure(&self, text: &str) -> SIZE {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        // SAFETY: The screen's device context gets its own font back before it
        // is released.
        unsafe {
            let device = GetDC(None);
            let previous = SelectObject(device, self.0.into());
            let _ = GetTextExtentPoint32W(device, &text, &mut size);
            SelectObject(device, previous);
            ReleaseDC(None, device);
        }
        size
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: A canvas restores the device's own font after each text, so
        // no device context still holds this one.
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

/// Keeps this thread's paint buffers between paints.
pub(super) struct Buffers(PhantomData<Rc<()>>);

impl Buffers {
    pub fn new() -> Result<Self> {
        // SAFETY: Balanced by Drop on the same thread, which `Rc` enforces.
        unsafe { BufferedPaintInit()? };
        Ok(Self(PhantomData))
    }
}

impl Drop for Buffers {
    fn drop(&mut self) {
        // SAFETY: Balances the successful initialization in `new`.
        unsafe {
            let _ = BufferedPaintUnInit();
        }
    }
}

/// The colours of a small acrylic window.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Surface {
    pub ink: COLORREF,
    pub soft: COLORREF,
    /// The text of a command that has nothing to do now.
    pub off: COLORREF,
    pub down: COLORREF,
    pub up: COLORREF,
    /// The text of the row under the pointer or the keyboard focus.
    pub chosen: COLORREF,
    /// The softer text of that row.
    pub chosen_soft: COLORREF,
    /// The fill of that row, and its opacity out of 255.
    pub hover: (COLORREF, u8),
    pub line: (COLORREF, u8),
    pub dark: bool,
    tint: COLORREF,
    /// How much of the tint covers the blur, out of 255.
    cover: u8,
}

impl Surface {
    pub fn new(appearance: Appearance) -> Self {
        // SAFETY: Reads process-independent system colours.
        let system = |index| COLORREF(unsafe { GetSysColor(SYS_COLOR_INDEX(index)) });
        let dark = appearance.dark();
        if appearance.contrast.is_some() {
            use windows::Win32::Graphics::Gdi::{
                COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW,
                COLOR_WINDOWTEXT,
            };
            let ink = system(COLOR_WINDOWTEXT.0);
            let chosen = system(COLOR_HIGHLIGHTTEXT.0);
            return Self {
                ink,
                soft: ink,
                off: system(COLOR_GRAYTEXT.0),
                down: ink,
                up: ink,
                chosen,
                chosen_soft: chosen,
                hover: (system(COLOR_HIGHLIGHT.0), 255),
                line: (ink, 255),
                dark,
                tint: system(COLOR_WINDOW.0),
                cover: 255,
            };
        }
        let (tint, cover, base) = if dark {
            (gray(44), 219, gray(255))
        } else {
            (gray(249), 224, gray(0))
        };
        let ink = if dark { base } else { mix(base, tint, 227) };
        let soft = mix(base, tint, if dark { 201 } else { 163 });
        let colors = appearance.colors();
        Self {
            ink,
            soft,
            off: mix(base, tint, 93),
            down: COLORREF(super::appearance::colorref(colors.download)),
            up: COLORREF(super::appearance::colorref(colors.upload)),
            chosen: ink,
            chosen_soft: soft,
            hover: (base, if dark { 26 } else { 18 }),
            line: (base, 26),
            dark,
            tint,
            cover: if appearance.translucent { cover } else { 255 },
        }
    }

    /// Applies the blur and the frame's theme to a window of this surface.
    pub fn apply(&self, window: HWND) {
        shape(window, self.dark, true);
        blur(window, self.cover < 255);
    }
}

fn gray(level: u8) -> COLORREF {
    COLORREF(u32::from_le_bytes([level, level, level, 0]))
}

/// `over` laid at `opacity`, out of 255, on `under`.
fn mix(over: COLORREF, under: COLORREF, opacity: u8) -> COLORREF {
    let (over, under) = (over.0.to_le_bytes(), under.0.to_le_bytes());
    let channel = |index: usize| blend(over[index], under[index], f64::from(opacity) / 255.0);
    COLORREF(u32::from_le_bytes([channel(0), channel(1), channel(2), 0]))
}

fn blend(over: u8, under: u8, alpha: f64) -> u8 {
    (f64::from(over) * alpha + f64::from(under) * (1.0 - alpha)).round() as u8
}

/// How much of the pixel at `x`, `y` lies inside `bounds` with corners of
/// `radius` pixels, from 0 to 1.
fn coverage(bounds: &RECT, radius: i32, x: i32, y: i32) -> f64 {
    let beyond = |low: i32, high: i32, at: i32| {
        let center = f64::from(at) + 0.5;
        (f64::from(low + radius) - center)
            .max(center - f64::from(high - radius))
            .max(0.0)
    };
    let dx = beyond(bounds.left, bounds.right, x);
    let dy = beyond(bounds.top, bounds.bottom, y);
    if dx > 0.0 && dy > 0.0 {
        (f64::from(radius) + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// One WM_PAINT pass over an acrylic window. It fills the tint when created and
/// shows what was drawn when dropped.
pub(super) struct Canvas {
    window: HWND,
    paint: PAINTSTRUCT,
    bounds: RECT,
    device: HDC,
    buffer: isize,
    theme: HTHEME,
}

impl Canvas {
    /// Returns `None` when Windows has no memory for the paint buffer. The
    /// window then keeps its last picture.
    pub fn new(window: HWND, surface: &Surface) -> Option<Self> {
        let mut paint = PAINTSTRUCT::default();
        let mut bounds = RECT::default();
        let mut device = HDC::default();
        // SAFETY: The caller handles WM_PAINT for this live window on its own
        // thread. Drop ends the buffer, the theme and the paint exactly once.
        unsafe {
            let target = BeginPaint(window, &mut paint);
            let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(window, &mut bounds);
            let buffer = BeginBufferedPaint(
                target,
                &bounds,
                BPBF_TOPDOWNDIB,
                Some(&BP_PAINTPARAMS {
                    cbSize: size_of::<BP_PAINTPARAMS>() as u32,
                    dwFlags: BPPF_ERASE,
                    ..Default::default()
                }),
                &mut device,
            );
            if buffer == 0 {
                let _ = EndPaint(window, &paint);
                return None;
            }
            // The surface holds premultiplied colour: the tint laid over
            // transparent black.
            SetDCBrushColor(device, mix(surface.tint, gray(0), surface.cover));
            FillRect(device, &bounds, HBRUSH(GetStockObject(DC_BRUSH).0));
            let _ = BufferedPaintSetAlpha(buffer, None, surface.cover);
            Some(Self {
                window,
                paint,
                bounds,
                device,
                buffer,
                theme: OpenThemeData(Some(window), w!("CompositedWindow::Window")),
            })
        }
    }

    /// Lays `color` at `opacity`, out of 255, over what is drawn inside
    /// `bounds`, with corners of `radius` pixels.
    ///
    /// GDI fills leave the alpha of a 32-bit surface at zero and cannot round
    /// corners smoothly, so this writes the buffer's premultiplied pixels.
    pub fn fill(&mut self, bounds: RECT, (color, opacity): (COLORREF, u8), radius: i32) {
        let mut pixels = std::ptr::null_mut::<RGBQUAD>();
        let mut stride = 0;
        // SAFETY: The buffer is live until Drop and outlives this borrow.
        if unsafe { GetBufferedPaintBits(self.buffer, &mut pixels, &mut stride) }.is_err() {
            return;
        }
        let [red, green, blue, _] = color.0.to_le_bytes();
        for y in bounds.top.max(0)..bounds.bottom.min(self.bounds.bottom) {
            for x in bounds.left.max(0)..bounds.right.min(self.bounds.right) {
                let alpha = f64::from(opacity) / 255.0 * coverage(&bounds, radius, x, y);
                // SAFETY: Both loops stay inside the client area, which the
                // top-down buffer covers with `stride` pixels in each row.
                let pixel =
                    unsafe { &mut *pixels.offset(y as isize * stride as isize + x as isize) };
                pixel.rgbRed = blend(red, pixel.rgbRed, alpha);
                pixel.rgbGreen = blend(green, pixel.rgbGreen, alpha);
                pixel.rgbBlue = blend(blue, pixel.rgbBlue, alpha);
                pixel.rgbReserved = blend(255, pixel.rgbReserved, alpha);
            }
        }
    }

    pub fn text(
        &mut self,
        text: &str,
        mut bounds: RECT,
        format: DRAW_TEXT_FORMAT,
        font: &Font,
        color: COLORREF,
    ) {
        let text = HSTRING::from(text);
        // SAFETY: The font outlives the call, and the device gets its own font
        // back. Composited theme text writes the alpha that plain GDI text omits.
        unsafe {
            let previous = SelectObject(self.device, font.0.into());
            let _ = DrawThemeTextEx(
                self.theme,
                self.device,
                0,
                0,
                &text,
                format,
                &mut bounds,
                Some(&DTTOPTS {
                    dwSize: size_of::<DTTOPTS>() as u32,
                    dwFlags: DTT_COMPOSITED | DTT_TEXTCOLOR,
                    crText: color,
                    ..Default::default()
                }),
            );
            SelectObject(self.device, previous);
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: Ends what `new` began, on the same thread and in reverse.
        unsafe {
            if !self.theme.is_invalid() {
                let _ = CloseThemeData(self.theme);
            }
            let _ = EndBufferedPaint(self.buffer, true);
            let _ = EndPaint(self.window, &self.paint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rounded_fill_covers_its_middle_and_leaves_out_its_corners() {
        let bounds = RECT {
            left: 10,
            top: 10,
            right: 50,
            bottom: 40,
        };
        assert_eq!(coverage(&bounds, 8, 30, 25), 1.0);
        assert_eq!(coverage(&bounds, 8, 30, 10), 1.0);
        assert_eq!(coverage(&bounds, 8, 10, 10), 0.0);
        assert_eq!(coverage(&bounds, 8, 49, 39), 0.0);
        assert_eq!(coverage(&bounds, 0, 10, 10), 1.0);
    }

    const WORK: RECT = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1032,
    };
    const MENU: SIZE = SIZE { cx: 236, cy: 180 };

    #[test]
    fn a_window_opens_away_from_the_screen_edges() {
        let at = |x, y| {
            let anchor = RECT {
                left: x,
                top: y,
                right: x,
                bottom: y,
            };
            let corner = place(anchor, MENU, false, WORK);
            (corner.x, corner.y)
        };
        assert_eq!(at(100, 100), (100, 100));
        // A notification icon lies below the work area's bottom right corner.
        assert_eq!(at(1800, 1060), (1564, 852));
    }

    #[test]
    fn a_submenu_opens_to_the_left_when_the_right_has_no_room() {
        let row = RECT {
            left: 1564,
            top: 900,
            right: 1796,
            bottom: 932,
        };
        let corner = place(row, MENU, true, WORK);
        assert_eq!((corner.x, corner.y), (1328, 852));
    }

    #[test]
    fn a_mix_reaches_both_colours() {
        assert_eq!(mix(gray(255), gray(44), 255).0, gray(255).0);
        assert_eq!(mix(gray(255), gray(44), 0).0, gray(44).0);
    }
}
