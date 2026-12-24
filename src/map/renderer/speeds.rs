// Speed presentation ported from TinyTorrent2 InspectorPane.xaml and Peers.cs at 95be5335eff5261d4f94b2e77a4bc0db0dcbf151.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use super::device::Device;
use crate::{
    connections::Rates,
    map::{Prepared, SpeedCorner},
    units::rate,
};
use std::sync::Arc;
use windows::{
    Win32::Graphics::{
        Direct2D::{
            Common::{D2D_RECT_F, D2D1_COLOR_F},
            D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ROUNDED_RECT, ID2D1SolidColorBrush,
        },
        DirectWrite::*,
    },
    core::{Result, w},
};
use windows_numerics::{Matrix3x2, Vector2};

const MARGIN: f32 = 16.0;
/// Between the download and the upload speed.
const GAP: &str = "\u{2002}\u{2005}";

/// The PC's speeds, and under them its connections. At the bottom, a hint.
pub(super) struct Speeds {
    factory: IDWriteFactory,
    rate_format: IDWriteTextFormat,
    count_format: IDWriteTextFormat,
    ink: ID2D1SolidColorBrush,
    soft: ID2D1SolidColorBrush,
    down: ID2D1SolidColorBrush,
    up: ID2D1SolidColorBrush,
    ground: ID2D1SolidColorBrush,
    value: Option<Value>,
    hint: Option<Hint>,
}

struct Hint {
    words: Arc<str>,
    available: f32,
    text: Text,
}

struct Value {
    rates: Option<Rates>,
    expected: bool,
    counts: Arc<str>,
    available: f32,
    speeds: Text,
    details: Text,
}

struct Text {
    layout: IDWriteTextLayout,
    width: f32,
    height: f32,
}

impl Speeds {
    pub fn new(device: &Device) -> Result<Self> {
        // SAFETY: Text resources and brushes remain on their creating UI thread.
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let create = |size: f32, line: f32| {
                let format = factory.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!(""),
                )?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, 0.8 * line)?;
                Ok::<_, windows::core::Error>(format)
            };
            let brush = || {
                device
                    .context
                    .CreateSolidColorBrush(&crate::map::Palette::default().ink, None)
            };
            Ok(Self {
                rate_format: create(20.0, 28.0)?,
                count_format: create(13.0, 18.0)?,
                factory,
                ink: brush()?,
                soft: brush()?,
                down: brush()?,
                up: brush()?,
                ground: brush()?,
                value: None,
                hint: None,
            })
        }
    }

    pub fn prepare(&mut self, prepared: &Prepared) -> Result<()> {
        let colors = prepared.appearance.colors();
        let soft = if prepared.appearance.contrast.is_some() {
            colors.ink
        } else {
            D2D1_COLOR_F {
                a: 0.75 * colors.ink.a,
                ..colors.ink
            }
        };
        let available = (prepared.viewport.size.X - 2.0 * MARGIN).clamp(1.0, 560.0);
        // SAFETY: The brushes belong to this render thread.
        unsafe {
            self.ink.SetColor(&colors.ink);
            self.soft.SetColor(&soft);
            self.down.SetColor(&colors.download);
            self.up.SetColor(&colors.upload);
            self.ground.SetColor(&colors.background);
        }
        if self
            .hint
            .as_ref()
            .is_none_or(|hint| hint.words != prepared.hint || hint.available != available)
        {
            self.hint = Some(Hint {
                words: Arc::clone(&prepared.hint),
                available,
                text: self.text(&prepared.hint, &self.count_format, available)?,
            });
        }
        if self.value.as_ref().is_some_and(|value| {
            value.rates == prepared.speeds.rates
                && value.expected == prepared.speeds.expected
                && value.counts == prepared.traffic
                && value.available == available
        }) {
            return Ok(());
        }
        let speeds = match prepared.speeds.rates {
            Some(rates) => {
                let down = format!("↓ {}{GAP}", rate(rates.received));
                let up = down.encode_utf16().count() as u32;
                let text = format!("{down}↑ {}", rate(rates.sent));
                let speeds = self.text(&text, &self.rate_format, available)?;
                for (brush, start) in [(&self.down, 0), (&self.up, up)] {
                    let arrow = DWRITE_TEXT_RANGE {
                        startPosition: start,
                        length: 1,
                    };
                    // SAFETY: The layout keeps its own reference to the brush.
                    unsafe { speeds.layout.SetDrawingEffect(brush, arrow)? };
                }
                speeds
            }
            None => {
                let text = if prepared.speeds.expected {
                    "Measuring speeds…"
                } else {
                    "Speeds not measured"
                };
                self.text(text, &self.rate_format, available)?
            }
        };
        let details = self.text(&prepared.traffic, &self.count_format, available)?;
        self.value = Some(Value {
            rates: prepared.speeds.rates,
            expected: prepared.speeds.expected,
            counts: Arc::clone(&prepared.traffic),
            available,
            speeds,
            details,
        });
        Ok(())
    }

    fn text(&self, text: &str, format: &IDWriteTextFormat, available: f32) -> Result<Text> {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: DirectWrite copies the text and fills the local record.
        unsafe {
            let layout = self
                .factory
                .CreateTextLayout(&text, format, available, 1024.0)?;
            layout.GetMetrics(&mut metrics)?;
            let width = metrics.width.min(available);
            // The lines of one text align with each other inside its width.
            layout.SetMaxWidth(width)?;
            Ok(Text {
                layout,
                width,
                height: metrics.height,
            })
        }
    }

    fn draw_hint(&self, device: &Device, size: Vector2) {
        let Some(hint) = self.hint.as_ref().filter(|hint| !hint.words.is_empty()) else {
            return;
        };
        let text = &hint.text;
        let left = (size.X - text.width) / 2.0;
        let top = size.Y - 3.0 * MARGIN - text.height;
        let ground = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: left - 14.0,
                top: top - 8.0,
                right: left + text.width + 14.0,
                bottom: top + text.height + 8.0,
            },
            radiusX: 8.0,
            radiusY: 8.0,
        };
        // SAFETY: Main BeginDraw is live and the text layout is retained.
        unsafe {
            let context = &device.context;
            context.SetTransform(&Matrix3x2::identity());
            context.FillRoundedRectangle(&ground, &self.ground);
            context.DrawRoundedRectangle(&ground, &self.soft, 1.0, None);
            context.DrawTextLayout(
                Vector2::new(left, top),
                &text.layout,
                &self.ink,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }

    pub fn draw(&self, device: &Device, prepared: &Prepared) {
        self.draw_hint(device, prepared.viewport.size);
        let Some(value) = &self.value else {
            return;
        };
        let size = prepared.viewport.size;
        let height = value.speeds.height + value.details.height;
        if size.X < 4.0 * MARGIN || size.Y < height + 2.0 * MARGIN {
            return;
        }
        let mut top = match prepared.speeds.corner {
            SpeedCorner::Top => MARGIN,
            SpeedCorner::Bottom => size.Y - MARGIN - height,
        };
        // SAFETY: Main BeginDraw is live and the text layouts are retained.
        unsafe {
            device.context.SetTransform(&Matrix3x2::identity());
            for (text, brush) in [(&value.speeds, &self.ink), (&value.details, &self.soft)] {
                let left = size.X - MARGIN - text.width;
                let _ = text.layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                device.context.DrawTextLayout(
                    Vector2::new(left, top),
                    &text.layout,
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                );
                top += text.height;
            }
        }
    }
}
