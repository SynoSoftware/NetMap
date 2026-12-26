// Ported from TinyTorrent2 MapRenderer.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use crate::map::viewport;
use std::ops::RangeInclusive;
use windows_numerics::Vector2;

/// A box in map coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Extent {
    pub low: Vector2,
    pub high: Vector2,
}

impl Extent {
    pub fn empty() -> Self {
        Self {
            low: Vector2::new(f32::MAX, f32::MAX),
            high: Vector2::new(f32::MIN, f32::MIN),
        }
    }
    pub fn of(points: &[Vector2]) -> Self {
        points.iter().fold(Self::empty(), |extent, point| {
            extent.with(Self {
                low: *point,
                high: *point,
            })
        })
    }
    pub fn with(self, other: Self) -> Self {
        Self {
            low: Vector2::new(self.low.X.min(other.low.X), self.low.Y.min(other.low.Y)),
            high: Vector2::new(self.high.X.max(other.high.X), self.high.Y.max(other.high.Y)),
        }
    }
    pub fn moved(self, longitude: f32) -> Self {
        let offset = Vector2::new(longitude, 0.0);
        Self {
            low: self.low + offset,
            high: self.high + offset,
        }
    }
    pub fn grown(self, margin: Vector2) -> Self {
        Self {
            low: self.low - margin,
            high: self.high + margin,
        }
    }
    pub fn within(self, other: Self) -> Self {
        Self {
            low: Vector2::new(self.low.X.max(other.low.X), self.low.Y.max(other.low.Y)),
            high: Vector2::new(self.high.X.min(other.high.X), self.high.Y.min(other.high.Y)),
        }
    }
    /// Whether it shows in `view` when moved by `turn` turns of longitude.
    pub fn shows(self, view: Self, turn: i32) -> bool {
        self.moved(360.0 * turn as f32).overlaps(view)
    }
    /// The turns that bring its longitudes into `view`.
    pub fn turns(self, view: Self) -> RangeInclusive<i32> {
        viewport::turns((self.low.X, self.high.X), (view.low.X, view.high.X))
    }
    pub fn appears(self, view: Self) -> bool {
        self.turns(view).any(|turn| self.shows(view, turn))
    }
    pub fn overlaps(self, other: Self) -> bool {
        self.high.X >= other.low.X
            && self.low.X <= other.high.X
            && self.high.Y >= other.low.Y
            && self.low.Y <= other.high.Y
    }
    pub fn holds(self, point: Vector2) -> bool {
        self.contains(Self {
            low: point,
            high: point,
        })
    }
    pub fn contains(self, other: Self) -> bool {
        other.low.X >= self.low.X
            && other.high.X <= self.high.X
            && other.low.Y >= self.low.Y
            && other.high.Y <= self.high.Y
    }
}
