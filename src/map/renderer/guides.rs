// Ported from TinyTorrent2 MapRenderer.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use super::{device::Device, extent::Extent};
use crate::{
    geography::Point,
    map::{
        model::DestinationKey,
        viewport::{Viewport, project, wrap},
    },
};
use std::{
    collections::HashMap,
    f64::consts::PI,
    rc::{Rc, Weak},
};
use windows::{Win32::Graphics::Direct2D::ID2D1PathGeometry1, core::Result};
use windows_numerics::{Vector2, Vector3};

/// The shortest way over the globe from an origin to an end.
#[derive(Clone, Copy)]
pub(super) struct GreatCircle {
    from: Vector3,
    tangent: Vector3,
    angle: f64,
}

impl GreatCircle {
    fn new(origin: Point, end: Point) -> Self {
        let from = sphere(origin);
        let to = sphere(end);
        let angle = f64::from(from.dot(&to).clamp(-1.0, 1.0)).acos();
        let mut tangent = to - from * angle.cos() as f32;
        if tangent.length_squared() < 0.00000001 {
            // The ends meet or lie opposite, so any direction is the shortest.
            let other = if from.Z.abs() < 0.9 {
                Vector3::unit_z()
            } else {
                Vector3::unit_y()
            };
            tangent = Vector3::new(
                from.Y * other.Z - from.Z * other.Y,
                from.Z * other.X - from.X * other.Z,
                from.X * other.Y - from.Y * other.X,
            );
        }
        Self {
            from,
            tangent: tangent / tangent.length_squared().sqrt(),
            angle,
        }
    }

    /// The point a fraction of the way from the origin to the end.
    pub fn at(&self, fraction: f64) -> Point {
        let travelled = self.angle * fraction;
        let direction = self.from * travelled.cos() as f32 + self.tangent * travelled.sin() as f32;
        let (x, y, z) = (
            f64::from(direction.X),
            f64::from(direction.Y),
            f64::from(direction.Z),
        );
        Point {
            longitude: y.atan2(x).to_degrees(),
            latitude: z.atan2(x.hypot(y)).to_degrees(),
        }
    }

    /// The box around the whole circle part, from the box around points on it.
    fn bounds(&self, mut sampled: Extent) -> Extent {
        // Its northernmost and southernmost points can lie between two samples.
        // Longitude only grows or only falls, except at a pole.
        let phase = f64::from(self.tangent.Z).atan2(f64::from(self.from.Z));
        for turn in -1..=1 {
            let angle = phase + f64::from(turn) * PI;
            if angle <= 0.0 || angle >= self.angle {
                continue;
            }
            let latitude = self.at(angle / self.angle).latitude;
            sampled.low.Y = sampled.low.Y.min(-latitude as f32);
            sampled.high.Y = sampled.high.Y.max(-latitude as f32);
            if latitude.abs() > 89.99 {
                sampled.low.X = -180.0;
                sampled.high.X = 180.0;
            }
        }
        sampled
    }

    /// The circle's lines on the map, split where it crosses the seam. They stay
    /// within a quarter DIP of it on a map of `scale` DIPs a degree.
    fn trace(&self, meridian: f32, scale: f32) -> Vec<Vec<Vector2>> {
        let start = project(self.at(0.0), meridian);
        let mut trace = Trace {
            circle: self,
            meridian,
            tolerance: 0.25 / scale,
            lines: vec![vec![start]],
        };
        let count = 8.max((self.angle * 48.0).ceil() as usize);
        let mut previous = (0.0, start);
        for index in 1..=count {
            let along = index as f64 / count as f64;
            let next = (along, project(self.at(along), meridian));
            trace.curve(previous, next, 0);
            previous = next;
        }
        trace.lines
    }
}

struct Trace<'a> {
    circle: &'a GreatCircle,
    meridian: f32,
    tolerance: f32,
    lines: Vec<Vec<Vector2>>,
}

impl Trace<'_> {
    fn curve(&mut self, from: (f64, Vector2), to: (f64, Vector2), depth: usize) {
        let sample = |along: f64| (along, project(self.circle.at(along), self.meridian));
        let middle = sample((from.0 + to.0) / 2.0);
        let last = Vector2::new(wrap(to.1.X, from.1.X), to.1.Y);
        let strays = |(_, mut point): (f64, Vector2)| {
            point.X = wrap(point.X, (from.1.X + last.X) / 2.0);
            distance_squared(point, from.1, last) > self.tolerance * self.tolerance
        };
        // The quarter points find a bend whose middle lies on the chord. The
        // depth bounds the work at a pole.
        if depth < 16
            && (strays(middle)
                || strays(sample((from.0 + middle.0) / 2.0))
                || strays(sample((middle.0 + to.0) / 2.0)))
        {
            self.curve(from, middle, depth + 1);
            self.curve(middle, to, depth + 1);
        } else {
            self.append(from.1, to.1);
        }
    }

    fn append(&mut self, previous: Vector2, point: Vector2) {
        if (point.X - previous.X).abs() > 180.0 {
            let unwrapped = wrap(point.X, previous.X);
            let edge = if previous.X > 0.0 { 180.0 } else { -180.0 };
            let amount = if unwrapped == previous.X {
                0.0
            } else {
                (edge - previous.X) / (unwrapped - previous.X)
            };
            let height = previous.Y + (point.Y - previous.Y) * amount;
            self.lines
                .last_mut()
                .unwrap()
                .push(Vector2::new(edge, height));
            self.lines.push(vec![Vector2::new(-edge, height)]);
        }
        self.lines.last_mut().unwrap().push(point);
    }
}

pub(super) fn distance_squared(point: Vector2, start: Vector2, end: Vector2) -> f32 {
    let line = end - start;
    let length = line.length_squared();
    let along = if length > 0.0 {
        ((point - start).dot(&line) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (point - (start + line * along)).length_squared()
}

fn sphere(point: Point) -> Vector3 {
    let longitude = point.longitude.to_radians();
    let latitude = point.latitude.to_radians();
    Vector3::new(
        (latitude.cos() * longitude.cos()) as f32,
        (latitude.cos() * longitude.sin()) as f32,
        latitude.sin() as f32,
    )
}

/// The way of one arc in map coordinates.
pub(super) struct Guide {
    pub circle: GreatCircle,
    pub path: ID2D1PathGeometry1,
    pub lines: Vec<Vec<Vector2>>,
    pub reach: Extent,
    /// Its length in map degrees.
    pub degrees: f32,
    /// The scale its lines are exact at, in DIPs a degree.
    pub scale: f32,
    pub start: Vector2,
    pub end: Vector2,
}

impl Guide {
    fn new(device: &Device, origin: Point, end: Point, meridian: f32, scale: f32) -> Result<Self> {
        let circle = GreatCircle::new(origin, end);
        let lines = circle.trace(meridian, scale);
        let sampled = lines
            .iter()
            .map(|line| Extent::of(line))
            .fold(Extent::empty(), Extent::with);
        Ok(Self {
            path: device.path(lines.iter().map(Vec::as_slice), false)?,
            reach: circle.bounds(sampled),
            degrees: lines
                .iter()
                .flat_map(|line| line.windows(2))
                .map(|ends| (ends[1] - ends[0]).length_squared().sqrt())
                .sum(),
            circle,
            lines,
            scale,
            start: project(origin, meridian),
            end: project(end, meridian),
        })
    }

    /// Whether the arc or its glow shows in the view, `turn` turns away.
    pub fn reaches(&self, view: &Viewport, turn: i32) -> bool {
        let margin = Vector2::new(30.0, 30.0) / view.axis_scale();
        self.reach.grown(margin).shows(super::visible(view), turn)
    }

    pub fn shows(&self, view: &Viewport) -> bool {
        (-1..=1).any(|turn| self.reaches(view, turn))
    }
}

/// The guides in use, shared by every window.
#[derive(Default)]
pub(super) struct Guides {
    origin: Option<Point>,
    meridian: f32,
    guides: HashMap<DestinationKey, Weak<Guide>>,
}

impl Guides {
    pub fn update(&mut self, origin: Option<Point>, meridian: f32) {
        if self.origin != origin || self.meridian != meridian {
            self.guides.clear();
            self.origin = origin;
            self.meridian = meridian;
        }
        self.guides.retain(|_, guide| guide.strong_count() > 0);
    }

    /// The guide to `end`, exact at `scale` or a larger one.
    pub fn guide(
        &mut self,
        device: &Device,
        key: &DestinationKey,
        origin: Point,
        end: Point,
        scale: f32,
    ) -> Result<Rc<Guide>> {
        if let Some(guide) = self.guides.get(key).and_then(Weak::upgrade)
            && guide.scale >= scale
        {
            return Ok(guide);
        }
        let guide = Rc::new(Guide::new(device, origin, end, self.meridian, scale)?);
        self.guides.insert(key.clone(), Rc::downgrade(&guide));
        Ok(guide)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(longitude: f64, latitude: f64) -> Point {
        Point {
            longitude,
            latitude,
        }
    }

    #[test]
    fn lines_follow_the_circle_within_a_quarter_dip_at_every_scale() {
        let circle = GreatCircle::new(point(-74.0, 40.7), point(151.2, -33.9));
        for scale in [2.0, 64.0] {
            let lines = circle.trace(-74.0, scale);
            for index in 0..=1000 {
                let sample = project(circle.at(f64::from(index) / 1000.0), -74.0);
                let nearest = lines
                    .iter()
                    .flat_map(|line| line.windows(2))
                    .map(|ends| distance_squared(sample, ends[0], ends[1]))
                    .fold(f32::MAX, f32::min);
                assert!(nearest.sqrt() * scale < 0.3, "{index} at {scale}");
            }
        }
    }

    #[test]
    fn a_circle_across_the_seam_splits_there() {
        let lines = GreatCircle::new(point(170.0, 10.0), point(-170.0, 20.0)).trace(0.0, 4.0);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].last().unwrap().X, 180.0);
        assert_eq!(lines[1][0].X, -180.0);
    }

    #[test]
    fn bounds_hold_the_northernmost_point_between_two_samples() {
        let circle = GreatCircle::new(point(-60.0, 50.0), point(60.0, 50.0));
        let ends = Extent::of(&[
            project(point(-60.0, 50.0), 0.0),
            project(point(60.0, 50.0), 0.0),
        ]);
        let north = -circle.at(0.5).latitude as f32;
        assert!((circle.bounds(ends).low.Y - north).abs() < 0.001);
        assert!(north < -60.0);
    }
}
