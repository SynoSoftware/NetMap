// Ported from TinyTorrent2 MapMotion.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use super::{GLIDE, device::Device, routes::Shown};
use crate::{
    geography::Point,
    map::{Appearance, viewport::Viewport},
};
use std::time::Duration;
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
    /// The arcs from before a change, and when it came. They glide into the new
    /// ones, and their bitmap then waits for the next change.
    earlier: Option<(ID2D1Bitmap1, Duration)>,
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
            earlier: None,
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

    /// Keeps the arcs that show now, before a redraw gives them other `facts`.
    pub fn keep_earlier(
        &mut self,
        device: &Device,
        view: &Viewport,
        facts: &Facts,
        now: Duration,
    ) -> Result<()> {
        // Only arcs in the same place and colors can glide.
        let Some(drawn) = self.drawn.as_ref().filter(|drawn| {
            drawn.view == *view
                && drawn.facts.appearance == facts.appearance
                && drawn.facts.origin == facts.origin
        }) else {
            self.earlier = None;
            return Ok(());
        };
        // A redraw can also finish the same change. A second change during a
        // glide joins it, because the mix that shows then has no bitmap.
        if drawn.facts == *facts || self.gliding(now).is_some() {
            return Ok(());
        }
        let spare = match self.earlier.take() {
            Some((bitmap, _)) => bitmap,
            None => {
                // SAFETY: This reads a property of a live bitmap.
                let size = unsafe { self.arcs.GetPixelSize() };
                device.bitmap(size.width, size.height)?
            }
        };
        self.earlier = Some((std::mem::replace(&mut self.arcs, spare), now));
        Ok(())
    }

    pub fn drop_earlier(&mut self) {
        self.earlier = None;
    }

    /// The earlier arcs while they glide, and how much of the new ones shows.
    pub fn gliding(&self, now: Duration) -> Option<(&ID2D1Bitmap1, f32)> {
        let (arcs, since) = self.earlier.as_ref()?;
        // Another source of connections brings another clock.
        let passed = now.checked_sub(*since)?;
        (passed < GLIDE).then(|| (arcs, passed.div_duration_f32(GLIDE)))
    }

    pub fn finish(&mut self, drawn: Drawn) {
        self.drawn = Some(drawn);
    }

    pub fn draw_land(&self, device: &Device, view: &Viewport) {
        if let Some(drawn) = &self.drawn {
            device.draw_bitmap(&self.land, 1.0, &self.raster(&drawn.view).onto(view));
        }
    }

    pub fn draw_arcs(&self, device: &Device, view: &Viewport, now: Duration) {
        let Some(drawn) = &self.drawn else {
            return;
        };
        let place = self.raster(&drawn.view).onto(view);
        match self.gliding(now) {
            Some((earlier, amount)) => device.draw_mixed(earlier, &self.arcs, amount, &place),
            None => device.draw_bitmap(&self.arcs, 1.0, &place),
        }
    }
}
