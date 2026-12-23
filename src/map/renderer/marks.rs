// Ported from TinyTorrent2 MapMotion.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use super::device::{Device, alpha};
use windows::{
    Win32::Graphics::Direct2D::{Common::*, *},
    core::Result,
};
use windows_numerics::{Matrix3x2, Vector2};

const LIGHT: f32 = 1.5;
const HALO: f32 = 4.0;
/// How far a dot's tail reaches behind its head.
pub(super) const TAIL: f32 = 8.0;
const GLOW: f32 = 3.5;
const WHITE: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

/// The small white images that a window's lights and moving dots tint.
pub(super) struct Marks {
    /// A destination's light, with a soft halo.
    pub light: Image,
    /// Its High Contrast form.
    pub solid: Image,
    /// A moving dot that heads along +X.
    pub dot: Image,
    pub batch: ID2D1SpriteBatch,
}

pub(super) struct Image {
    bitmap: ID2D1Bitmap1,
    /// Its place around the point it marks.
    place: D2D_RECT_F,
}

/// One tinted image on the screen.
#[repr(C)]
pub(super) struct Sprite {
    tint: D2D1_COLOR_F,
    transform: Matrix3x2,
}

impl Sprite {
    pub fn new(color: D2D1_COLOR_F, opacity: f32, transform: Matrix3x2) -> Self {
        // Direct2D multiplies a sprite's premultiplied pixels by its tint, so
        // the tint must be premultiplied too.
        let a = color.a * opacity;
        Self {
            tint: D2D1_COLOR_F {
                r: color.r * a,
                g: color.g * a,
                b: color.b * a,
                a,
            },
            transform,
        }
    }
}

impl Marks {
    /// Ends its own drawing sessions, so call it outside the frame's.
    pub fn new(device: &Device) -> Result<Self> {
        let circle = |radius: f32| D2D1_ELLIPSE {
            point: Vector2::zero(),
            radiusX: radius,
            radiusY: radius,
        };
        let around = |radius: f32| D2D_RECT_F {
            left: -radius,
            top: -radius,
            right: radius,
            bottom: radius,
        };
        // SAFETY: These resources stay on the render thread, and each drawing
        // closure runs inside the paired session of `Image::new`.
        unsafe {
            let white = device.context.CreateSolidColorBrush(&WHITE, None)?;
            let halo = device.radial(
                Vector2::zero(),
                Vector2::new(HALO, HALO),
                &device.stops(&[
                    (0.0, alpha(WHITE, 0.3)),
                    (0.4, alpha(WHITE, 0.12)),
                    (1.0, alpha(WHITE, 0.0)),
                ])?,
            )?;
            let head = device.radial(
                Vector2::zero(),
                Vector2::new(GLOW, GLOW),
                &device.stops(&[
                    (0.0, WHITE),
                    (0.5, WHITE),
                    (2.25 / GLOW, alpha(WHITE, 0.45)),
                    (1.0, alpha(WHITE, 0.0)),
                ])?,
            )?;
            let fade = device.context.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2::zero(),
                    endPoint: Vector2::new(-TAIL, 0.0),
                },
                None,
                &device.stops(&[(0.0, alpha(WHITE, 0.6)), (1.0, alpha(WHITE, 0.0))])?,
            )?;
            let tail = [
                Vector2::new(0.0, -1.2),
                Vector2::new(0.0, 1.2),
                Vector2::new(-TAIL, 0.0),
            ];
            let tail = device.path([tail.as_slice()], true)?;
            Ok(Self {
                light: Image::new(device, around(HALO + 1.0), || {
                    device.context.FillEllipse(&circle(HALO), &halo);
                    device.context.FillEllipse(&circle(LIGHT), &white);
                })?,
                solid: Image::new(device, around(LIGHT + 1.0), || {
                    device.context.FillEllipse(&circle(LIGHT), &white);
                })?,
                dot: Image::new(
                    device,
                    D2D_RECT_F {
                        left: -TAIL - 1.0,
                        ..around(GLOW + 0.5)
                    },
                    || {
                        device
                            .context
                            .FillGeometry(&tail, &fade, None::<&ID2D1Brush>);
                        device.context.FillEllipse(&circle(GLOW), &head);
                    },
                )?,
                batch: device.context.CreateSpriteBatch()?,
            })
        }
    }

    pub fn draw(&self, device: &Device, image: &Image, sprites: &[Sprite]) -> Result<()> {
        if sprites.is_empty() {
            return Ok(());
        }
        let first = sprites.as_ptr();
        let stride = size_of::<Sprite>() as u32;
        // SAFETY: The strides walk one live slice of `repr(C)` sprites, and a
        // zero stride repeats the one rectangle. AddSprites copies them.
        unsafe {
            self.batch.Clear();
            self.batch.AddSprites(
                sprites.len() as u32,
                &image.place,
                None,
                Some(&raw const (*first).tint),
                Some(&raw const (*first).transform),
                0,
                0,
                stride,
                stride,
            )?;
            device.context.SetTransform(&Matrix3x2::identity());
            // The images already have smooth edges, and Direct2D draws sprites
            // only in aliased mode.
            let antialias = device.context.GetAntialiasMode();
            device.context.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            device.context.DrawSpriteBatch(
                &self.batch,
                0,
                sprites.len() as u32,
                &image.bitmap,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                D2D1_SPRITE_OPTIONS_NONE,
            );
            device.context.SetAntialiasMode(antialias);
        }
        Ok(())
    }
}

impl Image {
    fn new(device: &Device, place: D2D_RECT_F, draw: impl FnOnce()) -> Result<Self> {
        let pixels = |length: f32| (length * device.dpi() / 96.0).ceil() as u32;
        let bitmap = device.bitmap(
            pixels(place.right - place.left),
            pixels(place.bottom - place.top),
        )?;
        // SAFETY: This session is paired here and restores the window's target
        // before the frame starts.
        let size = unsafe {
            let window = device.context.GetTarget()?;
            device.context.SetTarget(&bitmap);
            device.context.BeginDraw();
            device.context.Clear(Some(&D2D1_COLOR_F::default()));
            device
                .context
                .SetTransform(&Matrix3x2::translation(-place.left, -place.top));
            draw();
            device.context.SetTransform(&Matrix3x2::identity());
            let ended = device.context.EndDraw(None, None);
            device.context.SetTarget(&window);
            ended?;
            bitmap.GetSize()
        };
        Ok(Self {
            bitmap,
            // The size in whole pixels, so the image is not resampled.
            place: D2D_RECT_F {
                right: place.left + size.width,
                bottom: place.top + size.height,
                ..place
            },
        })
    }
}
