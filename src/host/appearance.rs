use super::*;
use crate::map::Appearance;
use windows::Win32::{
    Graphics::{
        Direct2D::Common::D2D1_COLOR_F,
        Gdi::{COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor},
    },
    UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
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
        let mut appearance = self.app.map.appearance();
        let colors = appearance.colors();
        let moving = self.moving();
        let transparency = self.app.transparency();
        appearance.translucent =
            appearance.contrast.is_none() && !self.on_desktop() && !moving && transparency;
        // This runs for every snapshot, and DWM redraws the frame at each set.
        let frame = Some((appearance, moving, transparency));
        if self.frame.replace(frame) != frame {
            let dark = appearance.contrast.is_none() && colors.background.r < 0.5;
            acrylic::shape(self.window.get(), dark, !moving);
            // Without the blur, the map must cover the desktop itself.
            appearance.translucent &= acrylic::blur(self.window.get(), appearance.translucent);
            if let Some(card) = self.card.get() {
                card.set_surface(self.surface());
            }
            if self.app.map.set_appearance(appearance) {
                self.apply_map_update(crate::map::Update {
                    changed: true,
                    capture: self.app.map.capture(),
                });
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
            translucent: app.map.appearance().translucent,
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

pub(super) fn colorref(value: D2D1_COLOR_F) -> u32 {
    (value.r * 255.0).round() as u32
        | ((value.g * 255.0).round() as u32) << 8
        | ((value.b * 255.0).round() as u32) << 16
}
