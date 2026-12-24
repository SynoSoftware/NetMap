// Ported from TinyTorrent2 MapMotion.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use super::{device::Device, routes::Shown};
use crate::{
    geography::Point,
    map::{Appearance, viewport::Viewport},
};
use windows::{Win32::Graphics::Direct2D::ID2D1Bitmap1, core::Result};
use windows_numerics::Vector2;

/// One window's land and arcs, drawn once and kept until they change. A moving
/// view shows the kept picture in its new place, so it holds some of the map
/// beyond each edge.
pub(super) struct Picture {
    pub land: ID2D1Bitmap1,
    pub arcs: ID2D1Bitmap1,
    /// The window's size in pixels and its DPI.
    pub size: (u32, u32, u32),
    margin: Vector2,
    drawn: Option<Drawn>,
}

pub(super) struct Drawn {
    pub view: Viewport,
    pub facts: Facts,
    /// Whether the rebuild allowance ended before the picture was complete.
    pub unfinished: bool,
    /// Whether some of it waits for the view to rest.
    pub waits: bool,
}

/// What the picture shows, apart from the view.
#[derive(PartialEq)]
pub(super) struct Facts {
    pub appearance: Appearance,
    pub origin: Option<Point>,
    /// The activity's arrangement, which gives the two lists below their meaning.
    pub arrangement: u64,
    /// How much of the download color each country's land takes.
    pub countries: Vec<f32>,
    pub arcs: Vec<Option<Shown>>,
}

impl Picture {
    pub fn new(device: &Device, size: (u32, u32, u32)) -> Result<Self> {
        let (width, height, dpi) = size;
        let margin = (width / 8, height / 8);
        let create = || device.bitmap(width + 2 * margin.0, height + 2 * margin.1);
        Ok(Self {
            land: create()?,
            arcs: create()?,
            size,
            // Whole pixels keep a resting view's picture sharp.
            margin: Vector2::new(margin.0 as f32, margin.1 as f32) * 96.0 / dpi as f32,
            drawn: None,
        })
    }

    /// The view that the picture is drawn for.
    pub fn raster(&self, view: &Viewport) -> Viewport {
        view.grown(self.margin)
    }

    pub fn shows(&self, view: &Viewport, facts: &Facts, moving: bool) -> bool {
        self.drawn.as_ref().is_some_and(|drawn| {
            !drawn.unfinished
                && drawn.facts == *facts
                && if moving {
                    drawn.view.covers(view, self.margin)
                } else {
                    drawn.view == *view && !drawn.waits
                }
        })
    }

    pub fn finish(&mut self, drawn: Drawn) {
        self.drawn = Some(drawn);
    }

    pub fn draw(&self, device: &Device, layer: &ID2D1Bitmap1, view: &Viewport) {
        if let Some(drawn) = &self.drawn {
            device.draw_bitmap(layer, &self.raster(&drawn.view).onto(view));
        }
    }
}
