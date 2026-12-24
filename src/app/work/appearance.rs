use crate::map::{Palette, palette::argb};
use windows::{
    UI::ViewManagement::{UIColorType, UISettings},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::Result,
};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Palettes {
    pub system: Palette,
    pub light: Palette,
    pub dark: Palette,
    /// Whether the person lets Windows show transparency.
    pub transparency: bool,
}

pub(super) fn read() -> Result<Palettes> {
    // SAFETY: This registered worker initializes and balances its own WinRT
    // apartment; all UISettings interfaces drop before uninitialization.
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let result = (|| {
        let settings = UISettings::new()?;
        let background = settings.GetColorValue(UIColorType::Background)?;
        let dark =
            u32::from(background.R) + u32::from(background.G) + u32::from(background.B) < 384;
        let palette = |dark| -> Result<Palette> {
            let accent = settings.GetColorValue(if dark {
                UIColorType::AccentLight3
            } else {
                UIColorType::AccentDark2
            })?;
            Ok(Palette::new(
                dark,
                argb(u32::from_be_bytes([accent.A, accent.R, accent.G, accent.B])),
            ))
        };
        let light = palette(false)?;
        let dark_palette = palette(true)?;
        Ok(Palettes {
            system: if dark { dark_palette } else { light },
            light,
            dark: dark_palette,
            transparency: settings.AdvancedEffectsEnabled()?,
        })
    })();
    // SAFETY: All apartment-affine objects were scoped inside the closure.
    unsafe {
        RoUninitialize();
    }
    result
}
