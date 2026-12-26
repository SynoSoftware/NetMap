// Ported from TinyTorrent2 MapViewport.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use crate::geography::Point;
use std::ops::RangeInclusive;
use windows_numerics::{Matrix3x2, Vector2};

pub const MAX_ZOOM: f32 = 128.0;

#[derive(Clone, Copy, PartialEq)]
pub struct Viewport {
    pub size: Vector2,
    pub scale: f32,
    pub offset: Vector2,
    pub meridian: f32,
    pub zoom: f32,
    pub ratio: f32,
    pub center: Vector2,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            size: Vector2::zero(),
            scale: 0.0,
            offset: Vector2::zero(),
            meridian: 0.0,
            zoom: 1.0,
            ratio: 1.0,
            center: Vector2::zero(),
        }
    }
}

impl Viewport {
    pub fn resize(&mut self, width: f64, height: f64) {
        self.size = Vector2::new(width as f32, height as f32);
        self.scale = ((width - 24.0) / 360.0)
            .min((height - 20.0) / 180.0)
            .max(0.0) as f32;
        self.offset = self.size / 2.0;
        self.set_view(self.zoom, self.center);
    }

    pub fn fitted(&self) -> bool {
        self.zoom == 1.0 && self.center == Vector2::zero()
    }

    pub fn geographic_center(&self) -> Point {
        Point {
            // Zooming can put the empty space beyond a pole in the middle.
            latitude: -f64::from(self.center.Y).clamp(-90.0, 90.0),
            longitude: f64::from(wrap(self.center.X + self.meridian, 0.0)),
        }
    }

    /// Puts a place in the middle.
    pub fn show(&mut self, center: Point, zoom: f32) {
        self.set_view(zoom, project(center, self.meridian));
    }

    pub fn view_scale(&self) -> f32 {
        self.scale * self.zoom
    }

    pub fn axis_scale(&self) -> Vector2 {
        Vector2::new(self.ratio, 1.0) * self.view_scale()
    }

    pub fn transform(&self) -> Matrix3x2 {
        let scale = self.axis_scale();
        Matrix3x2::scale(scale.X, scale.Y)
            * Matrix3x2::translation(
                self.offset.X - self.center.X * scale.X,
                self.offset.Y - self.center.Y * scale.Y,
            )
    }

    /// The transform for the copy of the world that is `turn` turns away.
    pub fn turned(&self, turn: i32) -> Matrix3x2 {
        Matrix3x2::translation(360.0 * turn as f32, 0.0) * self.transform()
    }

    pub fn coordinates(&self, point: Point) -> Vector2 {
        project(point, self.meridian)
    }

    pub fn screen(&self, point: Point) -> Vector2 {
        let mut mapped = self.coordinates(point);
        mapped.X = wrap(mapped.X, self.center.X);
        self.to_screen(mapped)
    }

    pub fn to_screen(self, point: Vector2) -> Vector2 {
        let matrix = self.transform();
        Vector2::new(
            point.X * matrix.M11 + point.Y * matrix.M21 + matrix.M31,
            point.X * matrix.M12 + point.Y * matrix.M22 + matrix.M32,
        )
    }

    pub fn to_map(self, point: Vector2) -> Vector2 {
        (point - self.offset) / self.axis_scale() + self.center
    }

    /// The turns at which some of the world can show. A country's outline can
    /// reach a whole turn from the meridian.
    pub fn turns(&self) -> RangeInclusive<i32> {
        let (low, high) = (self.to_map(Vector2::zero()), self.to_map(self.size));
        turns((-360.0, 360.0), (low.X, high.X))
    }

    /// Where a place is on the screen in each drawn turn of the world. A wide
    /// window shows more than one.
    pub fn copies(&self, point: Point) -> impl Iterator<Item = Vector2> {
        let place = self.coordinates(point);
        self.turns()
            .map(move |turn| self.to_screen(place + Vector2::new(360.0 * turn as f32, 0.0)))
    }

    /// This view with `margin` DIPs more of the map beyond each edge.
    pub(super) fn grown(self, margin: Vector2) -> Self {
        Self {
            size: self.size + margin * 2.0,
            offset: self.offset + margin,
            ..self
        }
    }

    /// Carries this view's DIPs to where `other` shows the same places, across
    /// the seam when that way is shorter.
    pub(super) fn onto(&self, other: &Self) -> Matrix3x2 {
        let scale = other.axis_scale() / self.axis_scale();
        let center = Vector2::new(wrap(self.center.X, other.center.X), self.center.Y);
        // Equal views move by whole DIPs, so a picture keeps its exact pixels.
        let moved =
            (center - other.center) * other.axis_scale() + other.offset - self.offset * scale;
        Matrix3x2::scale(scale.X, scale.Y) * Matrix3x2::translation(moved.X, moved.Y)
    }

    /// Whether a picture of this view with `margin` DIPs beyond each edge shows
    /// all of `other` at the same zoom, with half its margin to spare.
    pub(super) fn covers(&self, other: &Self, margin: Vector2) -> bool {
        // A move toward a pole changes only the horizontal scale.
        let widened = other.ratio / self.ratio - 1.0;
        if self.size != other.size
            || self.meridian != other.meridian
            || self.scale != other.scale
            || self.zoom != other.zoom
            || widened.abs() > 0.05
        {
            return false;
        }
        let matrix = self.onto(other);
        let half = margin / 2.0;
        matrix.M31 <= half.X * matrix.M11
            && matrix.M32 <= half.Y * matrix.M22
            && (self.size.X + half.X) * matrix.M11 + matrix.M31 >= other.size.X
            && (self.size.Y + half.Y) * matrix.M22 + matrix.M32 >= other.size.Y
    }

    pub fn rebase(&mut self, meridian: f32) {
        if meridian == self.meridian {
            return;
        }
        if !self.fitted() {
            self.center.X = wrap(self.center.X + self.meridian - meridian, 0.0);
        }
        self.meridian = meridian;
    }

    /// The horizontal scale for a latitude in the middle. Empty space beyond a
    /// pole does not count, because it would squeeze the world.
    fn ratio(&self, zoom: f32, latitude: f32) -> f32 {
        // The farthest latitude in the middle that leaves no empty space.
        let limit = if self.scale > 0.0 {
            (90.0 - self.offset.Y / (self.scale * zoom)).max(0.0)
        } else {
            0.0
        };
        f64::from(latitude.clamp(-limit, limit)).to_radians().cos() as f32
    }

    pub(super) fn set_view(&mut self, zoom: f32, center: Vector2) {
        self.center = Vector2::new(wrap(center.X, 0.0), center.Y);
        self.zoom = zoom;
        self.ratio = self.ratio(zoom, center.Y);
    }

    /// Zooms and keeps the place at `anchor` where it is, even when that leaves
    /// empty space beyond a pole. An anchor in that space keeps the pole in
    /// place, so the world never leaves the window.
    pub fn zoom_at(&mut self, factor: f32, mut anchor: Vector2) {
        if self.scale <= 0.0 {
            return;
        }
        let zoom = (self.zoom * factor).clamp(1.0, MAX_ZOOM);
        if zoom == self.zoom {
            return;
        }
        let mut point = self.to_map(anchor);
        if point.Y.abs() > 90.0 {
            point.Y = point.Y.clamp(-90.0, 90.0);
            anchor.Y = self.to_screen(point).Y;
        }
        self.place(zoom, point, anchor, f32::INFINITY);
        // Zooming in and out at one spot ends at the whole world again, apart
        // from rounding.
        if zoom == 1.0 && (self.center * self.scale).length_squared() < 0.25 {
            self.fit();
        }
    }

    /// Moves the map until `point` is at `anchor`, but takes a pole no farther
    /// than the middle. A zoom can already have taken it farther.
    pub fn hold(&mut self, zoom: f32, point: Vector2, anchor: Vector2) {
        self.hold_from(self.center, zoom, point, anchor);
    }

    /// The same for a move that began with `start` in the middle.
    pub(super) fn hold_from(&mut self, start: Vector2, zoom: f32, point: Vector2, anchor: Vector2) {
        if self.scale > 0.0 {
            let limit = start.Y.abs().max(90.0);
            self.place(zoom, point, anchor, limit);
        }
    }

    fn place(&mut self, zoom: f32, point: Vector2, anchor: Vector2, limit: f32) {
        let moved = (anchor - self.offset) / (self.scale * zoom);
        let latitude = (point.Y - moved.Y).clamp(-limit, limit);
        let longitude = point.X - moved.X / self.ratio(zoom, latitude);
        self.set_view(zoom, Vector2::new(longitude, latitude));
    }

    pub fn pan(&mut self, delta: Vector2) {
        if self.scale > 0.0 {
            self.hold(
                self.zoom,
                self.center - delta / self.axis_scale(),
                self.offset,
            );
        }
    }

    pub fn fit(&mut self) {
        self.set_view(1.0, Vector2::zero());
    }

    pub fn reveal(&mut self, destination: Point) {
        if self.scale <= 0.0 {
            return;
        }
        let point = self.screen(destination);
        let inset = Vector2::new(self.offset.X.min(12.0), self.offset.Y.min(12.0));
        let visible = Vector2::new(
            point.X.clamp(inset.X, 2.0 * self.offset.X - inset.X),
            point.Y.clamp(inset.Y, 2.0 * self.offset.Y - inset.Y),
        );
        if visible != point {
            self.hold(self.zoom, self.to_map(point), visible);
        }
    }
}

/// Map coordinates: degrees east of the meridian and degrees south.
pub fn project(point: Point, meridian: f32) -> Vector2 {
    Vector2::new(
        wrap((point.longitude - f64::from(meridian)) as f32, 0.0),
        -point.latitude as f32,
    )
}

pub fn wrap(longitude: f32, center: f32) -> f32 {
    longitude + whole_turns(longitude, center)
}

/// The whole turns, in degrees, that bring a longitude nearest to `center`.
pub(super) fn whole_turns(longitude: f32, center: f32) -> f32 {
    360.0 * ((center - longitude) / 360.0).round_ties_even()
}

/// The turns that bring some of the longitudes of `place` into those of `view`.
/// Each goes from its lowest to its highest longitude on the map.
pub(super) fn turns(place: (f32, f32), view: (f32, f32)) -> RangeInclusive<i32> {
    let first = ((view.0 - place.1) / 360.0).ceil();
    let last = ((view.1 - place.0) / 360.0).floor();
    first as i32..=last as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> Viewport {
        let mut view = Viewport::default();
        view.resize(1280.0, 720.0);
        view
    }

    fn near(actual: Vector2, expected: Vector2) {
        assert!(
            (actual - expected).length_squared() < 0.0001,
            "{actual:?} != {expected:?}"
        );
    }

    #[test]
    fn half_turns_follow_source_midpoint_to_even_wrapping() {
        for (input, expected) in [
            (180.0, 180.0),
            (-180.0, -180.0),
            (540.0, -180.0),
            (-540.0, 180.0),
        ] {
            assert_eq!(wrap(input, 0.0), expected);
        }
    }

    #[test]
    fn zoom_keeps_the_geographic_pointer_anchor_at_the_same_pixel() {
        let mut view = view();
        let anchor = Vector2::new(800.0, 300.0);
        let map_point = view.to_map(anchor);
        view.zoom_at(4.0, anchor);
        near(view.to_screen(map_point), anchor);
        near(view.to_map(anchor), map_point);
    }

    #[test]
    fn zooming_out_near_a_pole_keeps_the_pointed_place_and_shows_empty_space() {
        let mut view = view();
        let start = view;
        let anchor = Vector2::new(300.0, 80.0);
        let point = view.to_map(anchor);
        for factor in [1.25, 1.25, 1.25, 0.8, 0.8, 0.8] {
            view.zoom_at(factor, anchor);
            near(view.to_screen(point), anchor);
        }
        assert!(view == start);

        // The whole world shows again around another place.
        view.zoom_at(4.0, Vector2::new(640.0, 40.0));
        let anchor = Vector2::new(640.0, 700.0);
        let point = view.to_map(anchor);
        view.zoom_at(0.25, anchor);
        near(view.to_screen(point), anchor);
        assert!(view.to_map(Vector2::zero()).Y < -90.0);

        // The zoom took the pole past the middle. A pan takes it no farther, and
        // it never jumps.
        let latitude = view.center.Y;
        assert!(latitude < -90.0);
        view.pan(Vector2::new(0.0, 100.0));
        assert_eq!(view.center.Y, latitude);
        view.pan(Vector2::new(0.0, -1.0));
        assert!((view.center.Y - latitude - 1.0 / view.scale).abs() < 0.001);
    }

    #[test]
    fn the_whole_world_pans_up_and_down_until_a_pole_is_in_the_middle() {
        let mut view = view();
        let place = Vector2::new(20.0, 30.0);
        let start = view.to_screen(place);
        for delta in [Vector2::new(0.0, 150.0), Vector2::new(0.0, -150.0)] {
            view.fit();
            view.pan(delta);
            near(view.to_screen(place), start + delta);
            view.pan(delta * 100.0);
            let pole = Vector2::new(0.0, -90.0 * delta.Y.signum());
            near(view.to_screen(pole), view.offset);
        }
    }

    #[test]
    fn zooming_over_empty_space_keeps_the_world_in_the_window() {
        let mut view = Viewport::default();
        view.resize(1000.0, 1000.0);
        let anchor = Vector2::new(500.0, 5.0);
        let pole = view.to_screen(Vector2::new(0.0, -90.0));
        assert!(pole.Y > anchor.Y);
        for _ in 0..30 {
            view.zoom_at(1.25, anchor);
            assert!((view.to_screen(Vector2::new(0.0, -90.0)).Y - pole.Y).abs() < 0.1);
        }
    }

    #[test]
    fn a_picture_follows_a_moved_view_across_the_seam_until_half_its_margin_is_used() {
        let margin = Vector2::new(160.0, 90.0);
        let mut drawn = view();
        drawn.zoom_at(4.0, drawn.offset);
        // The next step east crosses the seam.
        drawn.pan(Vector2::new(-179.9 * drawn.axis_scale().X, 0.0));
        let mut moved = drawn;
        moved.pan(Vector2::new(-70.0, 0.0));
        assert!(drawn.center.X > 0.0 && moved.center.X < 0.0);
        let grown = drawn.grown(margin);
        let matrix = grown.onto(&moved);
        let point = grown.to_screen(moved.center + Vector2::new(360.0, 0.0));
        near(
            Vector2::new(
                point.X * matrix.M11 + matrix.M31,
                point.Y * matrix.M22 + matrix.M32,
            ),
            moved.offset,
        );
        assert!(drawn.covers(&moved, margin));
        moved.pan(Vector2::new(-20.0, 0.0));
        assert!(!drawn.covers(&moved, margin));
        let mut zoomed = drawn;
        zoomed.zoom_at(1.01, zoomed.offset);
        assert!(!drawn.covers(&zoomed, margin));
    }

    #[test]
    fn copies_of_a_place_reach_both_edges_of_a_wide_view() {
        for (width, height, center) in [
            (1920.0, 400.0, 100.0),
            (1920.0, 300.0, 0.0),
            (1280.0, 720.0, 0.0),
        ] {
            let mut view = Viewport::default();
            view.resize(width, height);
            view.set_view(1.0, Vector2::new(center, 0.0));
            let turn = 360.0 * view.axis_scale().X;
            for longitude in [-179.0, 0.0, 179.0] {
                let copies: Vec<_> = view
                    .copies(Point {
                        longitude,
                        latitude: 0.0,
                    })
                    .map(|point| point.X)
                    .collect();
                assert!(
                    copies[0] <= turn && copies[copies.len() - 1] >= view.size.X - turn,
                    "{longitude} in {width}x{height}: {copies:?}"
                );
            }
        }
    }

    #[test]
    fn a_full_longitude_turn_returns_to_the_same_view() {
        let mut view = view();
        view.zoom_at(8.0, view.offset);
        let original = view.center;
        view.pan(Vector2::new(360.0 * view.axis_scale().X, 0.0));
        near(view.center, original);
    }

    #[test]
    fn changing_origin_keeps_nonfitted_geographic_center_and_zoom() {
        let mut view = view();
        view.rebase(139.7);
        view.zoom_at(16.0, Vector2::new(780.0, 270.0));
        let longitude = wrap(view.center.X + view.meridian, 0.0);
        let latitude = view.center.Y;
        view.rebase(-58.4);
        assert!((wrap(view.center.X + view.meridian, longitude) - longitude).abs() < 0.0001);
        assert_eq!(view.center.Y, latitude);
        assert_eq!(view.zoom, 16.0);
    }

    #[test]
    fn fitted_origin_changes_follow_the_new_meridian() {
        let mut view = view();
        view.rebase(139.7);
        assert!(view.fitted());
        near(
            view.screen(Point {
                longitude: f64::from(view.meridian),
                latitude: 0.0,
            }),
            view.offset,
        );
    }

    #[test]
    fn poles_stay_finite_and_zoom_has_the_source_limit() {
        let mut view = view();
        view.zoom_at(1000.0, view.offset);
        view.pan(Vector2::new(0.0, 1e9));
        assert_eq!(view.zoom, MAX_ZOOM);
        assert!(view.ratio > 0.0 && view.ratio.is_finite());
        assert!(view.axis_scale().X > 0.0);
        view.fit();
        assert!(view.fitted());
    }

    #[test]
    fn zero_size_zoom_does_not_create_invalid_coordinates() {
        let mut view = Viewport::default();
        view.resize(0.0, 0.0);
        view.zoom_at(2.0, Vector2::new(1.0, 1.0));
        assert_eq!(view.zoom, 1.0);
        assert!(view.center.X.is_finite() && view.center.Y.is_finite());
    }
}
