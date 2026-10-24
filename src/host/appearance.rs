use super::*;
use crate::map::Appearance;
use windows::Win32::{
    Graphics::{
        Direct2D::Common::D2D1_COLOR_F,
        Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmGetWindowAttribute, DwmSetWindowAttribute},
        Gdi::{COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor},
    },
    UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        Controls::{
            LVM_GETBKCOLOR, LVM_GETTEXTBKCOLOR, LVM_GETTEXTCOLOR, LVM_SETBKCOLOR,
            LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, TVM_GETBKCOLOR, TVM_GETTEXTCOLOR, TVM_SETBKCOLOR,
            TVM_SETTEXTCOLOR,
        },
    },
};
use windows::core::BOOL;

impl Host {
    pub(super) fn refresh_appearance(&self) {
        if refresh(&self.app) {
            self.apply_map_update(crate::map::Update {
                changed: true,
                capture: self.app.map.capture(),
            });
        }
        self.refresh_native_appearance();
    }

    pub(super) fn refresh_native_appearance(&self) {
        let appearance = self.app.map.appearance();
        let colors = appearance.colors();
        let dark = BOOL::from(appearance.contrast.is_none() && colors.background.r < 0.5);
        let mut current = BOOL::default();
        // SAFETY: The live Host window and its controls belong to this UI thread.
        // DWM copies a BOOL of the supplied size; ListView messages carry colors.
        unsafe {
            if DwmGetWindowAttribute(
                self.window.get(),
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&mut current as *mut BOOL).cast(),
                size_of::<BOOL>() as u32,
            )
            .is_err()
                || current != dark
            {
                let _ = DwmSetWindowAttribute(
                    self.window.get(),
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    (&dark as *const BOOL).cast(),
                    size_of::<BOOL>() as u32,
                );
            }
            if let Some(table) = self.exploration.get() {
                let window = table.window();
                for (get, set, color) in [
                    (LVM_GETBKCOLOR, LVM_SETBKCOLOR, colors.background),
                    (LVM_GETTEXTBKCOLOR, LVM_SETTEXTBKCOLOR, colors.background),
                    (LVM_GETTEXTCOLOR, LVM_SETTEXTCOLOR, colors.ink),
                ] {
                    let color = colorref(color);
                    if SendMessageW(window, get, None, None).0 as u32 != color {
                        SendMessageW(window, set, None, Some(LPARAM(color as isize)));
                    }
                }
            }
            if let Some(pane) = self.processes.get() {
                for (get, set, color) in [
                    (TVM_GETBKCOLOR, TVM_SETBKCOLOR, colors.background),
                    (TVM_GETTEXTCOLOR, TVM_SETTEXTCOLOR, colors.ink),
                ] {
                    let color = colorref(color);
                    if SendMessageW(pane.tree_window(), get, None, None).0 as u32 != color {
                        SendMessageW(pane.tree_window(), set, None, Some(LPARAM(color as isize)));
                    }
                }
            }
        }
    }
}

pub(super) fn refresh(app: &Application) -> bool {
    app.refresh_appearance();
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let mut animations = BOOL(1);
    // SAFETY: Initialized outputs remain exclusively borrowed during these
    // system-setting queries. No settings are changed.
    let appearance = unsafe {
        let available = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&mut contrast as *mut HIGHCONTRASTW).cast()),
            Default::default(),
        )
        .is_ok();
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut animations as *mut BOOL).cast()),
            Default::default(),
        );
        Appearance {
            palette: app.map.appearance().palette,
            contrast: (available && (contrast.dwFlags & HCF_HIGHCONTRASTON) == HCF_HIGHCONTRASTON)
                .then(|| {
                    (
                        color(GetSysColor(COLOR_WINDOW)),
                        color(GetSysColor(COLOR_WINDOWTEXT)),
                    )
                }),
            animations: animations.as_bool(),
        }
    };
    app.map.set_appearance(appearance)
}

fn color(value: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (value & 255) as f32 / 255.0,
        g: ((value >> 8) & 255) as f32 / 255.0,
        b: ((value >> 16) & 255) as f32 / 255.0,
        a: 1.0,
    }
}

fn colorref(value: D2D1_COLOR_F) -> u32 {
    (value.r * 255.0).round() as u32
        | ((value.g * 255.0).round() as u32) << 8
        | ((value.b * 255.0).round() as u32) << 16
}
