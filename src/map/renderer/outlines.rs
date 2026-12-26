// Ported from TinyTorrent2 MapRenderer.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use std::{
    borrow::Cow,
    cell::RefCell,
    collections::HashMap,
    rc::{Rc, Weak},
    sync::Arc,
    time::Duration,
};
use windows::{
    Win32::Graphics::Direct2D::{
        Common::D2D1_COLOR_F, D2D1_PRIMITIVE_BLEND_ADD, D2D1_PRIMITIVE_BLEND_SOURCE_OVER,
        ID2D1GeometryRealization, ID2D1PathGeometry1, ID2D1SolidColorBrush,
    },
    core::Result,
};
use windows_numerics::Vector2;

use super::{
    Budget,
    device::{Device, Stroke, scale_fits},
    extent::Extent,
};
use crate::{
    geography::{Country, World},
    map::{Appearance, Palette, viewport::Viewport},
};

// A border's opacity follows its width error, so it looks right further from
// its scale than an arc does.
const TOLERANCE: f32 = 0.1;

pub(super) fn blend(from: D2D1_COLOR_F, to: D2D1_COLOR_F, amount: f32) -> D2D1_COLOR_F {
    let mix = |from: f32, to: f32| ((from + (to - from) * amount) * 255.0).floor() / 255.0;
    D2D1_COLOR_F {
        r: mix(from.r, to.r),
        g: mix(from.g, to.g),
        b: mix(from.b, to.b),
        a: mix(from.a, to.a),
    }
}

pub struct Paths {
    pub world: Arc<World>,
    meridian: f32,
    // Target caches own shapes; the index cannot retain unused detail levels.
    land: Vec<HashMap<u32, Weak<Shape>>>,
}

impl Paths {
    pub fn new(world: Arc<World>, meridian: f32) -> Self {
        Self {
            land: (0..world.countries.len()).map(|_| HashMap::new()).collect(),
            world,
            meridian,
        }
    }

    fn trace(&mut self, country: usize, detail: f32) -> Rc<Shape> {
        let paths = &mut self.land[country];
        if let Some(shape) = paths.get(&detail.to_bits()).and_then(Weak::upgrade) {
            return shape;
        }
        paths.retain(|_, shape| shape.strong_count() > 0);
        let shape = Rc::new(Shape::trace(
            &self.world,
            &self.world.countries[country],
            detail,
            self.meridian,
        ));
        paths.insert(detail.to_bits(), Rc::downgrade(&shape));
        shape
    }
}

/// One window's countries.
pub struct Outlines {
    land_brush: ID2D1SolidColorBrush,
    edge_brush: ID2D1SolidColorBrush,
    /// Empty until the first drawing.
    land: Vec<Option<Outline>>,
    window: Extent,
    window_detail: f32,
    /// The drawn border pieces that were made for another scale.
    stale: Vec<(usize, usize)>,
}

impl Outlines {
    #[cfg(test)]
    pub(super) fn native_rendering(&self, value: &mut super::NativeRendering) {
        use windows::core::Interface;
        value.fill_window = [
            self.window.low.X,
            self.window.low.Y,
            self.window.high.X,
            self.window.high.Y,
        ];
        value.detail = self.window_detail;
        for outline in self.land.iter().flatten() {
            value.shapes.push(Rc::as_ptr(&outline.shape) as usize);
            if let Some(geometry) = outline
                .fill
                .as_ref()
                .and_then(|fill| fill.geometry.as_ref())
            {
                value.fills.push(geometry.as_raw() as usize);
            }
            for stroke in outline
                .pieces
                .iter()
                .filter_map(|piece| piece.stroke.as_ref())
            {
                value.strokes.push(stroke.geometry.as_raw() as usize);
            }
        }
    }

    pub fn new(device: &Device) -> Result<Self> {
        let palette = Palette::default();
        // SAFETY: The brushes stay on this render thread, with their device.
        let (land_brush, edge_brush) = unsafe {
            (
                device.context.CreateSolidColorBrush(&palette.land, None)?,
                device.context.CreateSolidColorBrush(&palette.edge, None)?,
            )
        };
        Ok(Self {
            land_brush,
            edge_brush,
            land: Vec::new(),
            window: Extent::empty(),
            window_detail: 0.0,
            stale: Vec::new(),
        })
    }

    /// Drops what it made, so the next drawing is a first one again.
    pub fn clear(&mut self) {
        self.land.clear();
        self.window = Extent::empty();
        self.window_detail = 0.0;
        self.stale.clear();
    }

    /// Makes the shapes, fills and borders that the view shows. The first call
    /// makes them all, so a map never appears with countries missing. Later
    /// calls keep to the budget and leave the old ones in place until it allows
    /// their replacement.
    pub fn prepare(
        &mut self,
        device: &Device,
        paths: &mut Paths,
        view: &Viewport,
        moving: bool,
        budget: &mut Budget,
    ) -> Result<()> {
        let detail = 2.0f32.powf((0.5 / view.view_scale()).log2().round_ties_even());
        let scale = view.axis_scale();
        let visible = super::visible(view);
        self.move_window(visible, detail);
        self.stale.clear();
        let mut unlimited = Budget::new(Duration::MAX);
        let budget = if self.land.is_empty() {
            self.land = (0..paths.world.countries.len())
                .map(|index| {
                    let shown = !paths.world.countries[index].rings.is_empty();
                    shown.then(|| Outline::new(paths.trace(index, detail)))
                })
                .collect();
            &mut unlimited
        } else {
            budget
        };
        for (country, slot) in self.land.iter_mut().enumerate() {
            let Some(outline) = slot.as_mut() else {
                continue;
            };
            if !outline.shape.extent.appears(visible) {
                continue;
            }
            if outline.shape.detail == detail {
                outline.next = None;
            } else if moving {
                // A zoom passes each detail in a moment, so it is traced once,
                // when the view rests.
                budget.waits = true;
            } else {
                outline.refine(device, paths, country, detail, view, budget)?;
            }
            for turn in -1..=1 {
                if outline.shape.extent.shows(visible, turn) {
                    outline.fill(device, view, self.window, visible, turn, budget)?;
                }
            }
            for (index, piece) in outline.pieces.iter_mut().enumerate() {
                if !piece.shape.extent.appears(visible) {
                    continue;
                }
                match &piece.stroke {
                    None if budget.allows() => {
                        piece.restroke(device, scale)?;
                    }
                    Some(stroke) if !scale_fits(stroke.scale, scale, TOLERANCE) => {
                        self.stale.push((country, index));
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    pub fn stale(&self) -> bool {
        !self.stale.is_empty()
    }

    /// Replaces the stale borders within the budget, so the picture is drawn
    /// again once for all of them.
    pub fn restroke(
        &mut self,
        device: &Device,
        view: &Viewport,
        budget: &mut Budget,
    ) -> Result<()> {
        while let Some(&(country, index)) = self.stale.last()
            && budget.allows()
        {
            let outline = self.land[country].as_mut().unwrap();
            outline.pieces[index].restroke(device, view.axis_scale())?;
            self.stale.pop();
        }
        Ok(())
    }

    /// Draws the prepared land. `tints` holds the countries that differ from
    /// the plain land color. A border whose stroke still waits for the budget
    /// is left to a later picture, because Direct2D would widen it anew in
    /// every one.
    pub fn draw(
        &self,
        device: &Device,
        world: &World,
        view: &Viewport,
        appearance: Appearance,
        tints: &HashMap<&str, D2D1_COLOR_F>,
    ) {
        let visible = super::visible(view);
        let colors = appearance.colors();
        // SAFETY: BeginDraw is live, and every resource belongs to this thread.
        unsafe {
            self.edge_brush.SetColor(&colors.edge);
            // Neighbors add up their smooth edges to full cover, so no seam
            // shows between them.
            device.context.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
            for turn in -1..=1 {
                device.context.SetTransform(&view.turned(turn));
                for (outline, country) in self.land.iter().zip(&world.countries) {
                    if let Some(outline) = outline
                        && outline.shape.extent.shows(visible, turn)
                        && let Some(fill) = &outline.fill
                        && let Some(geometry) = &fill.geometry
                    {
                        let tint = tints.get(country.code.as_ref()).copied();
                        self.land_brush.SetColor(&tint.unwrap_or(colors.land));
                        device
                            .context
                            .DrawGeometryRealization(geometry, &self.land_brush);
                    }
                }
            }
            device
                .context
                .SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
        }
        let scale = view.axis_scale();
        // A border carries half a DIP of ink whatever width it draws at.
        let ink = 0.5 / border_width(device);
        for turn in -1..=1 {
            let transform = view.turned(turn);
            for piece in self
                .land
                .iter()
                .flatten()
                .filter(|outline| outline.shape.extent.shows(visible, turn))
                .flat_map(|outline| &outline.pieces)
                .filter(|piece| piece.shape.extent.shows(visible, turn))
            {
                if let Some(stroke) = &piece.stroke {
                    let opacity = if appearance.contrast.is_some() {
                        1.0
                    } else {
                        let widened = scale / stroke.scale;
                        ink * 2.0 / (widened.X + widened.Y)
                    };
                    // SAFETY: The brush belongs to this render thread's device.
                    unsafe { self.edge_brush.SetOpacity(opacity) };
                    stroke.draw(device, &transform, &self.edge_brush);
                }
            }
        }
    }

    fn move_window(&mut self, visible: Extent, detail: f32) {
        let span = visible.high - visible.low;
        let needed = visible.grown(span / 2.0);
        if self.window_detail == detail {
            for turn in -1..=1 {
                let moved = self.window.moved(360.0 * turn as f32);
                if moved.contains(needed) {
                    self.window = moved;
                    return;
                }
            }
        }
        self.window = visible.grown(span);
        self.window_detail = detail;
    }
}

struct Outline {
    shape: Rc<Shape>,
    pieces: Vec<Piece>,
    fill: Option<Fill>,
    /// This country at another detail, until its borders in view have strokes.
    next: Option<Box<Outline>>,
}

struct Shape {
    rings: Vec<Vec<Vector2>>,
    pieces: Vec<Rc<Line>>,
    extent: Extent,
    detail: f32,
}

impl Shape {
    fn trace(world: &World, country: &Country, detail: f32, meridian: f32) -> Self {
        let mut outline = Self {
            rings: Vec::new(),
            pieces: Vec::new(),
            extent: Extent::empty(),
            detail,
        };
        let mut lines = Vec::new();
        let mut gathered = 0;
        for parts in &country.rings {
            let mut ring = Vec::new();
            for part in parts {
                collect(world, *part, detail, false, &mut ring);
            }
            if ring.is_empty() {
                continue;
            }
            let bounds = Extent::of(&ring);
            let shift = 360.0
                * (-((bounds.low.X + bounds.high.X) / 2.0 - meridian) / 360.0).round_ties_even()
                - meridian;
            let placed = place(&ring, shift);
            outline.extent = outline.extent.with(Extent::of(&placed));
            if placed.len() < 3 {
                continue;
            }
            outline.rings.push(placed);
            for part in parts.iter().filter(|part| part.draws) {
                let mut line = Vec::new();
                collect(world, *part, detail, true, &mut line);
                for start in (0..line.len().saturating_sub(1)).step_by(Piece::LENGTH - 1) {
                    let count = Piece::LENGTH.min(line.len() - start);
                    if gathered + count > Piece::LENGTH {
                        outline
                            .pieces
                            .push(Rc::new(Line::new(std::mem::take(&mut lines))));
                        gathered = 0;
                    }
                    lines.push(place(&line[start..start + count], shift));
                    gathered += count;
                }
            }
        }
        if !lines.is_empty() {
            outline.pieces.push(Rc::new(Line::new(lines)));
        }
        outline
    }
}

impl Outline {
    fn new(shape: Rc<Shape>) -> Self {
        Self {
            pieces: shape
                .pieces
                .iter()
                .map(|piece| Piece {
                    shape: Rc::clone(piece),
                    stroke: None,
                })
                .collect(),
            shape,
            fill: None,
            next: None,
        }
    }

    /// Takes the country's outline at `detail` once the budget has allowed a
    /// stroke for each of its borders in view. Until then the old one shows.
    fn refine(
        &mut self,
        device: &Device,
        paths: &mut Paths,
        country: usize,
        detail: f32,
        view: &Viewport,
        budget: &mut Budget,
    ) -> Result<()> {
        let visible = super::visible(view);
        let started = self.next.take().filter(|next| next.shape.detail == detail);
        let mut next = match started {
            Some(next) => next,
            None if budget.allows() => Box::new(Outline::new(paths.trace(country, detail))),
            None => return Ok(()),
        };
        for piece in &mut next.pieces {
            if piece.stroke.is_none() && piece.shape.extent.appears(visible) {
                if !budget.allows() {
                    self.next = Some(next);
                    return Ok(());
                }
                piece.restroke(device, view.axis_scale())?;
            }
        }
        next.fill = self.fill.take();
        *self = *next;
        Ok(())
    }

    fn fill(
        &mut self,
        device: &Device,
        view: &Viewport,
        window: Extent,
        visible: Extent,
        turn: i32,
        budget: &mut Budget,
    ) -> Result<()> {
        let shift = 360.0 * turn as f32;
        let own_window = window.moved(-shift);
        let turns = (-1..=1)
            .filter(|other| {
                self.shape
                    .extent
                    .moved(360.0 * *other as f32)
                    .overlaps(window)
            })
            .count();
        let clip = if turns > 1 || own_window.contains(self.shape.extent) {
            None
        } else {
            Some(own_window)
        };
        let covers = self.fill.as_ref().is_none_or(|fill| {
            fill.window
                .is_none_or(|made| made.contains(visible.moved(-shift).within(self.shape.extent)))
        });
        let current = self.fill.as_ref().is_some_and(|fill| {
            fill.detail == self.shape.detail && (fill.window.is_none() || fill.window == clip)
        });
        if !current && (!covers || budget.allows()) {
            let rings: Vec<_> = self
                .shape
                .rings
                .iter()
                .map(|ring| {
                    clip.map_or_else(
                        || Cow::Borrowed(ring.as_slice()),
                        |bounds| crop(ring, bounds),
                    )
                })
                .filter(|ring| ring.len() >= 3)
                .collect();
            let geometry = if rings.is_empty() {
                None
            } else {
                let path = device.path(rings.iter().map(|ring| ring.as_ref()), true)?;
                // SAFETY: The line-only path has alternate fill and device-local ownership.
                Some(unsafe {
                    device.context.CreateFilledGeometryRealization(
                        &path,
                        device.tolerance(view.view_scale()),
                    )?
                })
            };
            self.fill = Some(Fill {
                geometry,
                detail: self.shape.detail,
                window: clip,
            });
        }
        Ok(())
    }
}

fn collect(
    world: &World,
    part: crate::geography::Part,
    detail: f32,
    start: bool,
    points: &mut Vec<Vector2>,
) {
    let section = &world.sections[part.section];
    for step in usize::from(!start)..section.len() {
        let vertex = section[if part.reversed {
            section.len() - 1 - step
        } else {
            step
        }];
        if vertex.level >= detail {
            points.push(vertex.position);
        }
    }
}

fn place(points: &[Vector2], shift: f32) -> Vec<Vector2> {
    points
        .iter()
        .map(|point| Vector2::new(point.X + shift, -point.Y))
        .collect()
}

struct Piece {
    shape: Rc<Line>,
    stroke: Option<Stroke>,
}

struct Line {
    lines: Vec<Vec<Vector2>>,
    extent: Extent,
    path: RefCell<Option<ID2D1PathGeometry1>>,
}

impl Line {
    fn new(lines: Vec<Vec<Vector2>>) -> Self {
        let extent = lines.iter().fold(Extent::empty(), |extent, line| {
            extent.with(Extent::of(line))
        });
        Self {
            lines,
            extent,
            path: RefCell::new(None),
        }
    }
}

impl Piece {
    const LENGTH: usize = 512;

    fn line(&self, device: &Device) -> Result<ID2D1PathGeometry1> {
        let mut path = self.shape.path.borrow_mut();
        if path.is_none() {
            *path = Some(device.path(self.shape.lines.iter().map(Vec::as_slice), false)?);
        }
        Ok(path.as_ref().unwrap().clone())
    }

    fn restroke(&mut self, device: &Device, scale: Vector2) -> Result<()> {
        self.stroke = Some(device.stroke(&self.line(device)?, scale, border_width(device))?);
        Ok(())
    }
}

/// Half a DIP, but at least one pixel.
fn border_width(device: &Device) -> f32 {
    0.5f32.max(96.0 / device.dpi())
}

struct Fill {
    geometry: Option<ID2D1GeometryRealization>,
    detail: f32,
    window: Option<Extent>,
}

// Sutherland-Hodgman clips rings independently; alternate fill preserves holes.
fn crop(ring: &[Vector2], window: Extent) -> Cow<'_, [Vector2]> {
    let extent = Extent::of(ring);
    if window.contains(extent) {
        return Cow::Borrowed(ring);
    }
    if !window.overlaps(extent) {
        return Cow::Borrowed(&[]);
    }
    let mut points = ring.to_vec();
    for edge in 0..4 {
        if points.is_empty() {
            break;
        }
        let inside = |point: Vector2| match edge {
            0 => point.X >= window.low.X,
            1 => point.X <= window.high.X,
            2 => point.Y >= window.low.Y,
            _ => point.Y <= window.high.Y,
        };
        let across = |from: Vector2, to: Vector2| {
            let amount = match edge {
                0 => (window.low.X - from.X) / (to.X - from.X),
                1 => (window.high.X - from.X) / (to.X - from.X),
                2 => (window.low.Y - from.Y) / (to.Y - from.Y),
                _ => (window.high.Y - from.Y) / (to.Y - from.Y),
            };
            from + (to - from) * amount
        };
        let mut kept = Vec::new();
        let mut previous = *points.last().unwrap();
        for point in points {
            if inside(point) != inside(previous) {
                kept.push(across(previous, point));
            }
            if inside(point) {
                kept.push(point);
            }
            previous = point;
        }
        points = kept;
    }
    Cow::Owned(points)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_share_country_shapes_without_retaining_unused_detail() {
        let world = Arc::new(World::decode(include_bytes!("../../../assets/world.bin")).unwrap());
        let country = world
            .countries
            .iter()
            .position(|country| country.code.as_ref() == "ZA")
            .unwrap();
        let mut paths = Paths::new(world, 0.0);
        let first = paths.trace(country, 0.5);
        let second = paths.trace(country, 0.5);
        assert!(Rc::ptr_eq(&first, &second));
        let retired = Rc::downgrade(&first);
        drop(first);
        assert!(retired.upgrade().is_some());
        drop(second);
        assert!(retired.upgrade().is_none());
        let next = paths.trace(country, 0.25);
        assert_eq!(next.detail, 0.25);
        assert_eq!(paths.land[country].len(), 1);
    }

    #[test]
    fn a_ring_enclosing_the_crop_keeps_its_four_crossing_edges() {
        let ring = [
            Vector2::new(-5.0, -5.0),
            Vector2::new(5.0, -5.0),
            Vector2::new(5.0, 5.0),
            Vector2::new(-5.0, 5.0),
        ];
        let window = Extent {
            low: Vector2::new(-1.0, -1.0),
            high: Vector2::new(1.0, 1.0),
        };
        let cropped = crop(&ring, window);
        assert_eq!(cropped.len(), 4);
        assert_eq!(Extent::of(&cropped), window);
        assert!(crop(&ring, window.moved(30.0)).is_empty());
    }

    #[test]
    fn source_outline_keeps_holes_and_bounds_each_border_rebuild() {
        let world = World::decode(include_bytes!("../../../assets/world.bin")).unwrap();
        let south_africa = Shape::trace(&world, world.country("ZA").unwrap(), 0.01, 0.0);
        assert!(south_africa.rings.len() > 1, "Lesotho must remain a hole");
        for country in &world.countries {
            let outline = Shape::trace(&world, country, 0.01, 139.7);
            assert!(
                outline
                    .pieces
                    .iter()
                    .all(|piece| piece.lines.iter().map(Vec::len).sum::<usize>() <= Piece::LENGTH)
            );
        }
    }
}
