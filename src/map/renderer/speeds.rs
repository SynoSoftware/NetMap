// Speed presentation ported from TinyTorrent2 InspectorPane.xaml and Peers.cs at 95be5335eff5261d4f94b2e77a4bc0db0dcbf151.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use super::device::{Device, alpha};
use crate::{
    connections::Rates,
    map::{Appearance, Help, Prepared, SpeedCorner, Traffic, Usage, icon_font},
    units::{count, rate},
};
use std::sync::Arc;
use windows::{
    Win32::{
        Foundation::E_OUTOFMEMORY,
        Graphics::{
            Direct2D::{
                Common::{D2D_RECT_F, D2D_SIZE_F, D2D1_COLOR_F},
                D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ROUNDED_RECT,
                ID2D1Bitmap1, ID2D1DeviceContext5, ID2D1SolidColorBrush, ID2D1SvgDocument,
            },
            DirectWrite::*,
        },
        UI::Shell::SHCreateMemStream,
    },
    core::{Interface, PCWSTR, Result, w},
};
use windows_numerics::{Matrix3x2, Vector2};

const MARGIN: f32 = 16.0;
/// Between the hint's text and the edge of its ground.
const HINT_PADDING: Vector2 = Vector2 { X: 14.0, Y: 8.0 };

/// An icon stands in a column of its own, so that the words under each other
/// start at the same place whatever the icon's width.
const ICON: f32 = 18.0;
const ICON_GAP: f32 = 6.0;
/// The start of the second column, and the width of both.
const COLUMN: f32 = 144.0;
const WIDTH: f32 = 272.0;
/// The size of NetMap's own icon, as tall as the other icons.
const OWN_ICON: f32 = 14.0;
/// The room around a block for the edge of its letters.
const EDGE: f32 = 4.0;

/// The texts on the map: the PC's numbers in a corner, the help in another, and
/// a hint at the bottom. The numbers and the help cover none of the map, so an
/// edge in the background's color keeps their letters apart from its lines.
pub(super) struct Speeds {
    factory: IDWriteFactory,
    large: Formats,
    small: Formats,
    own_icon: ID2D1SvgDocument,
    ink: ID2D1SolidColorBrush,
    soft: ID2D1SolidColorBrush,
    down: ID2D1SolidColorBrush,
    up: ID2D1SolidColorBrush,
    ground: ID2D1SolidColorBrush,
    edge: ID2D1SolidColorBrush,
    numbers: Option<Block>,
    help: Option<Block>,
    hint: Option<Hint>,
}

struct Formats {
    words: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    line: f32,
}

struct Hint {
    words: Arc<str>,
    available: f32,
    text: Text,
}

struct Text {
    layout: IDWriteTextLayout,
    width: f32,
    height: f32,
}

/// What a block says.
#[derive(Clone, PartialEq)]
enum Subject {
    Numbers {
        rates: Option<Rates>,
        traffic: Option<Traffic>,
        note: Arc<str>,
        usage: Option<Usage>,
    },
    Help {
        help: Help,
        zoom: f32,
        /// Whether the whole world shows, which leaves nothing to pan.
        fitted: bool,
    },
}

#[derive(Clone, Copy)]
enum Icon {
    Glyph(u16),
    Download,
    Upload,
    NetMap,
}

/// An icon and its words. The number or the key among them stands out.
struct Item {
    icon: Icon,
    strong: String,
    soft: String,
}

struct Row {
    large: bool,
    items: Vec<Item>,
}

/// A subject, drawn once and kept until it changes, because moving dots draw the
/// map about 30 times a second.
struct Block {
    subject: Subject,
    appearance: Appearance,
    dpi: f32,
    height: f32,
    picture: ID2D1Bitmap1,
}

impl Subject {
    fn rows(&self) -> Vec<Row> {
        let item = |icon, strong: String, soft: &str| Item {
            icon,
            strong,
            soft: soft.into(),
        };
        let glyph = |code, strong, soft| item(Icon::Glyph(code), strong, soft);
        let row = |items| Row {
            large: false,
            items,
        };
        let top = |items| Row { large: true, items };
        let mut rows = Vec::new();
        match self {
            Self::Numbers {
                rates,
                traffic,
                note,
                usage,
            } => {
                if let Some(rates) = rates {
                    rows.push(top(vec![
                        item(Icon::Download, rate(rates.received), ""),
                        item(Icon::Upload, rate(rates.sent), ""),
                    ]));
                }
                if !note.is_empty() {
                    rows.push(row(vec![glyph(0xe774, String::new(), note)]));
                } else if let Some(traffic) = traffic {
                    let (connections, countries) = traffic.words();
                    let mut items = vec![glyph(0xe71b, count(traffic.connections), connections)];
                    if traffic.countries > 0 {
                        items.push(glyph(0xe774, count(traffic.countries), countries));
                    }
                    rows.push(row(items));
                }
                if let Some(usage) = usage {
                    rows.push(row(vec![
                        glyph(0xe950, format!("{:.0}%", 100.0 * usage.pc), "CPU"),
                        item(
                            Icon::NetMap,
                            format!("{:.1}%", 100.0 * usage.netmap),
                            "by NetMap",
                        ),
                    ]));
                }
            }
            Self::Help { help, zoom, fitted } => {
                let key = |code, keys: &str, does| row(vec![glyph(code, keys.into(), does)]);
                let move_map = || key(0xe7c2, "Drag", "move map");
                let move_window = |keys| key(0xe737, keys, "move window");
                let level = || {
                    let level = (zoom * 100.0).round() as usize;
                    top(vec![glyph(0xe71e, count(level) + "%", "")])
                };
                match help {
                    Help::Scroll => rows.extend([level(), key(0xe962, "Ctrl+Wheel", "fine zoom")]),
                    Help::Keys => rows.extend([level(), key(0xe9a6, "Ctrl+0", "whole map")]),
                    Help::Drag if *fitted => rows.push(move_window("Drag")),
                    Help::Drag => rows.extend([move_map(), move_window("Shift+Drag")]),
                    Help::Moving => rows.extend([
                        move_map(),
                        key(0xe962, "Wheel", "zoom"),
                        key(0xe73e, "Esc", "finish"),
                    ]),
                }
            }
        }
        rows
    }
}

impl Speeds {
    pub fn new(device: &Device) -> Result<Self> {
        // SAFETY: Text resources and brushes remain on their creating UI thread.
        // The stream keeps its own copy of the icon.
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let create = |font: PCWSTR, size: f32, line: f32, baseline: f32| {
                let format = factory.CreateTextFormat(
                    font,
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!(""),
                )?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, baseline)?;
                Ok::<_, windows::core::Error>(format)
            };
            let icons = icon_font()?;
            let formats = |size: f32, icon: f32, line: f32| {
                // An icon fills the height of its font, from the baseline up.
                let icon = create(icons, icon, line, (line + icon) / 2.0)?;
                icon.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                Ok::<_, windows::core::Error>(Formats {
                    words: create(w!("Segoe UI"), size, line, 0.8 * line)?,
                    icon,
                    line,
                })
            };
            let brush = || {
                device
                    .context
                    .CreateSolidColorBrush(&crate::map::Palette::default().ink, None)
            };
            let svg = include_bytes!("../../../resources/netmap.svg");
            let svg = SHCreateMemStream(Some(svg)).ok_or(E_OUTOFMEMORY)?;
            let own_icon = device
                .context
                .cast::<ID2D1DeviceContext5>()?
                .CreateSvgDocument(
                    &svg,
                    D2D_SIZE_F {
                        width: OWN_ICON,
                        height: OWN_ICON,
                    },
                )?;
            Ok(Self {
                large: formats(20.0, 18.0, 28.0)?,
                small: formats(13.0, 14.0, 18.0)?,
                factory,
                own_icon,
                ink: brush()?,
                soft: brush()?,
                down: brush()?,
                up: brush()?,
                ground: brush()?,
                edge: brush()?,
                numbers: None,
                help: None,
                hint: None,
            })
        }
    }

    /// Draws the texts over the map, within the frame.
    pub fn draw(&mut self, device: &Device, prepared: &Prepared) -> Result<()> {
        self.apply_appearance(prepared.appearance);
        let numbers = Subject::Numbers {
            rates: prepared.speeds.rates,
            traffic: prepared.traffic,
            note: Arc::clone(&prepared.note),
            usage: prepared.usage,
        };
        let help = prepared.help.map(|help| Subject::Help {
            help,
            zoom: prepared.viewport.zoom,
            fitted: prepared.viewport.fitted(),
        });
        let kept = self.numbers.take();
        self.numbers = self.block(device, prepared.appearance, numbers, kept)?;
        let kept = self.help.take();
        self.help = match help {
            Some(help) => self.block(device, prepared.appearance, help, kept)?,
            None => None,
        };

        let size = prepared.viewport.size;
        let numbers = self.numbers.as_ref().and_then(|block| {
            let place = numbers_place(size, block.height, prepared.speeds.corner)?;
            Some((block, place))
        });
        if let Some((block, place)) = numbers {
            block.draw(device, Vector2::new(place.left, place.top));
        }
        if let Some(block) = &self.help {
            block.draw(device, Vector2::new(MARGIN, MARGIN));
        }
        self.draw_hint(device, prepared, numbers.map(|(_, place)| place))
    }

    fn apply_appearance(&self, appearance: Appearance) {
        let colors = appearance.colors();
        let soft = if appearance.contrast.is_some() {
            colors.ink
        } else {
            alpha(colors.ink, 0.8)
        };
        // SAFETY: The brushes belong to this render thread.
        unsafe {
            self.ink.SetColor(&colors.ink);
            self.soft.SetColor(&soft);
            self.down.SetColor(&colors.download);
            self.up.SetColor(&colors.upload);
            self.ground.SetColor(&colors.background);
        }
    }

    /// The picture of a subject: the one from before while it still shows the
    /// same. A subject with nothing to say has none.
    fn block(
        &self,
        device: &Device,
        appearance: Appearance,
        subject: Subject,
        kept: Option<Block>,
    ) -> Result<Option<Block>> {
        let dpi = device.dpi();
        if kept.as_ref().is_some_and(|kept| {
            kept.subject == subject && kept.appearance == appearance && kept.dpi == dpi
        }) {
            return Ok(kept);
        }
        let rows = subject.rows();
        if rows.is_empty() {
            return Ok(None);
        }
        let height = rows.iter().map(|row| self.formats(row).line).sum();
        let picture = match kept {
            Some(kept) if kept.height == height && kept.dpi == dpi => kept.picture,
            _ => {
                let pixels = |length: f32| ((length + 2.0 * EDGE) * dpi / 96.0).ceil() as u32;
                device.bitmap(pixels(WIDTH), pixels(height))?
            }
        };
        device.draw_into(&picture, || {
            let mut top = EDGE;
            for row in &rows {
                let formats = self.formats(row);
                for (index, item) in row.items.iter().enumerate() {
                    let left = EDGE + COLUMN * index as f32;
                    let color = appearance.colors().background;
                    self.draw_item(device, item, formats, Vector2::new(left, top), color)?;
                }
                top += formats.line;
            }
            Ok(())
        })?;
        Ok(Some(Block {
            subject,
            appearance,
            dpi,
            height,
            picture,
        }))
    }

    fn formats(&self, row: &Row) -> &Formats {
        if row.large { &self.large } else { &self.small }
    }

    fn draw_item(
        &self,
        device: &Device,
        item: &Item,
        formats: &Formats,
        at: Vector2,
        background: D2D1_COLOR_F,
    ) -> Result<()> {
        let glyph = match item.icon {
            Icon::Glyph(code) => Some((code, &self.ink)),
            Icon::Download => Some((0xe74b, &self.down)),
            Icon::Upload => Some((0xe74a, &self.up)),
            Icon::NetMap => None,
        };
        let icon = glyph
            .map(|(code, brush)| Ok::<_, windows::core::Error>((self.icon(code, formats)?, brush)))
            .transpose()?;
        let gap = if item.strong.is_empty() || item.soft.is_empty() {
            ""
        } else {
            " "
        };
        let words = format!("{}{gap}{}", item.strong, item.soft);
        let layout = self.text(&words, &formats.words, 1024.0)?.layout;
        let words_at = at + Vector2::new(ICON + ICON_GAP, 0.0);
        let context = &device.context;
        let draw = |layout: &IDWriteTextLayout, at: Vector2, brush: &ID2D1SolidColorBrush| {
            // SAFETY: BeginDraw is live, and the layout and brush are retained.
            unsafe { context.DrawTextLayout(at, layout, brush, D2D1_DRAW_TEXT_OPTIONS_NONE) };
        };
        // Two rings of copies around the letters, the outer one fainter.
        for y in -2i32..=2 {
            for x in -2i32..=2 {
                let distance = x * x + y * y;
                if distance > 5 {
                    continue;
                }
                let strength = if distance <= 2 { 1.0 } else { 0.35 };
                // SAFETY: The brush belongs to this render thread.
                unsafe { self.edge.SetColor(&alpha(background, strength)) };
                let offset = Vector2::new(x as f32, y as f32);
                if let Some((icon, _)) = &icon {
                    draw(icon, at + offset, &self.edge);
                }
                draw(&layout, words_at + offset, &self.edge);
            }
        }
        let soft = item.soft.encode_utf16().count() as u32;
        let range = DWRITE_TEXT_RANGE {
            startPosition: words.encode_utf16().count() as u32 - soft,
            length: soft,
        };
        // SAFETY: The layout keeps its own reference to the brush. It had none
        // before, because its own brushes win over the edge's.
        unsafe { layout.SetDrawingEffect(&self.soft, range)? };
        draw(&layout, words_at, &self.ink);
        match &icon {
            Some((icon, brush)) => draw(icon, at, brush),
            None => {
                let inset = Vector2::new(ICON - OWN_ICON, formats.line - OWN_ICON) / 2.0;
                let at = at + inset;
                // SAFETY: BeginDraw is live, and the document belongs to this device.
                unsafe {
                    context.SetTransform(&Matrix3x2::translation(at.X, at.Y));
                    context
                        .cast::<ID2D1DeviceContext5>()?
                        .DrawSvgDocument(&self.own_icon);
                    context.SetTransform(&Matrix3x2::identity());
                }
            }
        }
        Ok(())
    }

    fn icon(&self, code: u16, formats: &Formats) -> Result<IDWriteTextLayout> {
        // SAFETY: DirectWrite copies the text.
        unsafe {
            self.factory
                .CreateTextLayout(&[code], &formats.icon, ICON, formats.line)
        }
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
            layout.SetMaxWidth(width)?;
            Ok(Text {
                layout,
                width,
                height: metrics.height,
            })
        }
    }

    fn draw_hint(
        &mut self,
        device: &Device,
        prepared: &Prepared,
        numbers: Option<D2D_RECT_F>,
    ) -> Result<()> {
        if prepared.hint.is_empty() {
            self.hint = None;
            return Ok(());
        }
        let size = prepared.viewport.size;
        let available = (size.X - 2.0 * MARGIN).max(1.0);
        if self
            .hint
            .as_ref()
            .is_none_or(|hint| hint.words != prepared.hint || hint.available != available)
        {
            self.hint = Some(Hint {
                words: Arc::clone(&prepared.hint),
                available,
                text: self.text(&prepared.hint, &self.small.words, available)?,
            });
        }
        let text = &self.hint.as_ref().unwrap().text;
        let rect = hint_ground(size, Vector2::new(text.width, text.height), numbers);
        let ground = D2D1_ROUNDED_RECT {
            rect,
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
                Vector2::new(rect.left, rect.top) + HINT_PADDING,
                &text.layout,
                &self.ink,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
        Ok(())
    }
}

impl Block {
    fn draw(&self, device: &Device, at: Vector2) {
        // Whole pixels keep the letters sharp.
        let scale = self.dpi / 96.0;
        let whole = |place: f32| ((place - EDGE) * scale).round() / scale;
        let place = Matrix3x2::translation(whole(at.X), whole(at.Y));
        device.draw_bitmap(&self.picture, 1.0, &place);
    }
}

/// The place of the numbers; nothing in a window without room for them, such as
/// the small preview of the screensaver.
fn numbers_place(size: Vector2, height: f32, corner: SpeedCorner) -> Option<D2D_RECT_F> {
    if size.X < WIDTH + 2.0 * MARGIN || size.Y < height + 2.0 * MARGIN {
        return None;
    }
    let right = size.X - MARGIN;
    let top = match corner {
        SpeedCorner::Top => MARGIN,
        SpeedCorner::Bottom => size.Y - MARGIN - height,
    };
    Some(D2D_RECT_F {
        left: right - WIDTH,
        top,
        right,
        bottom: top + height,
    })
}

/// The place of the hint around its `text`: near the bottom, and in a small
/// window above the numbers instead of over them.
fn hint_ground(size: Vector2, text: Vector2, numbers: Option<D2D_RECT_F>) -> D2D_RECT_F {
    let ground = text + HINT_PADDING * 2.0;
    let left = (size.X - ground.X) / 2.0;
    let right = left + ground.X;
    let bottom = size.Y - 3.0 * MARGIN + HINT_PADDING.Y;
    let covers = |numbers: &D2D_RECT_F| {
        numbers.left < right && numbers.top < bottom && numbers.bottom > bottom - ground.Y
    };
    let bottom = numbers
        .filter(covers)
        .map_or(bottom, |numbers| numbers.top - HINT_PADDING.Y);
    D2D_RECT_F {
        left,
        top: bottom - ground.Y,
        right,
        bottom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hint_moves_above_the_numbers_only_where_it_would_cover_them() {
        let text = Vector2::new(240.0, 18.0);
        let place = |width: f32| {
            let size = Vector2::new(width, 400.0);
            let numbers = numbers_place(size, 64.0, SpeedCorner::Bottom).unwrap();
            (hint_ground(size, text, Some(numbers)), numbers)
        };
        let (narrow, numbers) = place(320.0);
        assert!(narrow.bottom < numbers.top && narrow.top > 0.0);
        let (wide, _) = place(1200.0);
        assert_eq!(wide, hint_ground(Vector2::new(1200.0, 400.0), text, None));
    }

    #[test]
    fn dragging_offers_to_move_the_map_only_where_the_map_can_move() {
        let words = |fitted| -> Vec<String> {
            let subject = Subject::Help {
                help: Help::Drag,
                zoom: 1.0,
                fitted,
            };
            let items = subject.rows().into_iter().flat_map(|row| row.items);
            items
                .map(|item| format!("{} {}", item.strong, item.soft))
                .collect()
        };
        assert_eq!(words(true), ["Drag move window"]);
        assert_eq!(words(false), ["Drag move map", "Shift+Drag move window"]);
    }
}
