// Native resource integration for the ported TinyTorrent2 MapRenderer.cs.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use std::collections::HashMap;
use windows::{
    Win32::{
        Foundation::{HMODULE, HWND},
        Graphics::{
            Direct2D::{
                Common::{
                    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
                    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
                    D2D1_FILL_MODE_ALTERNATE, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
                },
                D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET,
                D2D1_BITMAP_PROPERTIES1, D2D1_BUFFER_PRECISION_8BPC_UNORM,
                D2D1_COLOR_INTERPOLATION_MODE_STRAIGHT, D2D1_COLOR_SPACE_SRGB,
                D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_EXTEND_MODE_CLAMP,
                D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_LAYER_PARAMETERS1, D2D1_LINE_JOIN_ROUND, D2D1_PRIMITIVE_BLEND_ADD,
                D2D1_PRIMITIVE_BLEND_SOURCE_OVER, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
                D2D1_STROKE_STYLE_PROPERTIES1, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
                D2D1CreateFactory, ID2D1Bitmap1, ID2D1Brush, ID2D1DeviceContext3, ID2D1Factory1,
                ID2D1GeometryRealization, ID2D1GradientStopCollection1, ID2D1Image, ID2D1Layer,
                ID2D1PathGeometry1, ID2D1RadialGradientBrush, ID2D1SolidColorBrush,
                ID2D1StrokeStyle1,
            },
            Direct3D::{
                D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0,
                D3D_FEATURE_LEVEL_11_1,
            },
            Direct3D11::{
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
                ID3D11Device, ID3D11DeviceContext,
            },
            DirectComposition::{
                DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget,
            },
            Dxgi::{
                Common::{
                    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
                },
                DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG,
                DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice,
                IDXGIDevice3, IDXGIFactory2, IDXGIOutput, IDXGISurface, IDXGISwapChain1,
            },
        },
    },
    core::{Error, Interface, Result},
};
use windows_numerics::{Matrix3x2, Vector2};

pub struct Device {
    pub contrast: bool,
    pub context: ID2D1DeviceContext3,
    pub factory: ID2D1Factory1,
    pub land: ID2D1SolidColorBrush,
    pub edge: ID2D1SolidColorBrush,
    rounded: ID2D1StrokeStyle1,
    d3d: ID3D11Device,
    swap_factory: IDXGIFactory2,
    composition: IDCompositionDevice,
    immediate: ID3D11DeviceContext,
    targets: HashMap<isize, Target>,
    target: isize,
    size: (u32, u32, u32),
    #[cfg(test)]
    pub(super) gpu: Option<super::resource_checks::Gpu>,
    #[cfg(test)]
    pub(super) observations: Option<std::rc::Rc<crate::map::Presentations>>,
}

struct Target {
    bitmap: Option<ID2D1Bitmap1>,
    swap_chain: IDXGISwapChain1,
    /// Shows the swap chain in its window for as long as it lives.
    _shown: IDCompositionTarget,
    size: (u32, u32, u32),
}

impl Device {
    pub fn new() -> Result<Self> {
        // SAFETY: All objects remain on this UI thread. COM retains each
        // device dependency for the lifetime of the resources created from it.
        unsafe {
            let mut device = None;
            let mut immediate = None;
            let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
            if D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut immediate),
            )
            .is_err()
            {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut immediate),
                )?;
            }
            let device: ID3D11Device = device.unwrap();
            let dxgi: IDXGIDevice = device.cast()?;
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let context: ID2D1DeviceContext3 = factory
                .CreateDevice(&dxgi)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?
                .cast()?;
            // The window's pixels can be transparent, and only grayscale text
            // has an edge that fits every color behind it.
            context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let swap_factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let composition = DCompositionCreateDevice(&dxgi)?;
            let palette = crate::map::Palette::default();
            let land = context.CreateSolidColorBrush(&palette.land, None)?;
            let edge = context.CreateSolidColorBrush(&palette.edge, None)?;
            let rounded = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES1 {
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    ..Default::default()
                },
                None,
            )?;
            Ok(Self {
                contrast: false,
                context,
                factory,
                land,
                edge,
                rounded,
                d3d: device,
                swap_factory,
                composition,
                immediate: immediate.unwrap(),
                targets: HashMap::new(),
                target: 0,
                size: (0, 0, 0),
                #[cfg(test)]
                gpu: None,
                #[cfg(test)]
                observations: None,
            })
        }
    }

    pub fn attach(&mut self, window: HWND) -> Result<()> {
        let key = window.0 as isize;
        if self.targets.contains_key(&key) {
            return Ok(());
        }
        // Only a swap chain that DirectComposition shows can be transparent.
        // SAFETY: All targets use this UI thread's device and live native windows.
        let (swap_chain, shown) = unsafe {
            let swap_chain = self.swap_factory.CreateSwapChainForComposition(
                &self.d3d,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: 1,
                    Height: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    ..Default::default()
                },
                None::<&IDXGIOutput>,
            )?;
            let visual = self.composition.CreateVisual()?;
            visual.SetContent(&swap_chain)?;
            let shown = self.composition.CreateTargetForHwnd(window, false)?;
            shown.SetRoot(&visual)?;
            self.composition.Commit()?;
            (swap_chain, shown)
        };
        self.targets.insert(
            key,
            Target {
                swap_chain,
                _shown: shown,
                bitmap: None,
                size: (1, 1, 0),
            },
        );
        Ok(())
    }

    pub fn retain_targets(&mut self, mut keep: impl FnMut(HWND) -> bool) {
        // Detach before dropping any bitmap or flip chain. Flush native deferred
        // destruction before a later attachment can reuse the same HWND.
        // SAFETY: Resource retirement remains on the owning UI thread.
        unsafe {
            self.context.SetTarget(None::<&ID2D1Image>);
        }
        let count = self.targets.len();
        self.targets.retain(|&key, _| keep(HWND(key as _)));
        if self.targets.len() != count {
            // SAFETY: Commit retires the released windows' visuals, and Flush
            // submits destruction. Neither waits for the GPU.
            unsafe {
                let _ = self.composition.Commit();
                self.immediate.ClearState();
                self.immediate.Flush();
            }
        }
    }

    pub fn select(&mut self, window: HWND, width: u32, height: u32, dpi: u32) -> Result<bool> {
        let key = window.0 as isize;
        let target = self.targets.get_mut(&key).unwrap();
        let dpi_changed = target.size.2 != dpi;
        // SAFETY: Release the context and retained bitmap references before
        // ResizeBuffers. All other HWND targets retain their own buffers.
        unsafe {
            if target.size != (width, height, dpi) {
                self.context.SetTarget(None::<&ID2D1Image>);
                target.bitmap = None;
                target.swap_chain.ResizeBuffers(
                    2,
                    width,
                    height,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )?;
            }
            if target.bitmap.is_none() {
                let surface: IDXGISurface = target.swap_chain.GetBuffer(0)?;
                target.bitmap = Some(self.context.CreateBitmapFromDxgiSurface(
                    &surface,
                    Some(&D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: dpi as f32,
                        dpiY: dpi as f32,
                        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                        ..Default::default()
                    }),
                )?);
            }
            self.context.SetTarget(target.bitmap.as_ref().unwrap());
            self.context.SetDpi(dpi as f32, dpi as f32);
        }
        target.size = (width, height, dpi);
        self.target = key;
        self.size = (width, height, dpi);
        Ok(dpi_changed)
    }

    pub fn apply_appearance(&mut self, appearance: crate::map::Appearance) {
        self.contrast = appearance.contrast.is_some();
        let colors = appearance.colors();
        // SAFETY: Brush updates stay on their owning render thread.
        unsafe {
            self.land.SetColor(&colors.land);
            self.edge.SetColor(&colors.edge);
        }
    }

    pub fn begin(&self, appearance: crate::map::Appearance) {
        #[cfg(test)]
        if let Some(gpu) = &self.gpu {
            gpu.begin();
        }
        // SAFETY: Renderer brackets drawing on this thread with one live target.
        unsafe {
            self.context.BeginDraw();
            self.context.Clear(Some(&appearance.colors().background));
        }
    }

    pub fn end(&self) -> Result<()> {
        // SAFETY: Renderer pairs this with BeginDraw, including drawing failures.
        unsafe {
            let (mut stage, mut detail) = (0, 0);
            self.context
                .EndDraw(Some(&mut stage), Some(&mut detail))
                .map_err(|error| {
                    Error::new(
                        error.code(),
                        format!("Map draw stage {stage}/{detail}: {error}"),
                    )
                })?;
            #[cfg(test)]
            if let Some(gpu) = &self.gpu {
                gpu.end();
            }
            #[cfg(test)]
            if let Some(observations) = &self.observations
                && let Some(path) = observations.capture.borrow_mut().take()
            {
                // A requested test image must copy this completed drawing
                // before flip-model Present advances to another back buffer.
                super::resource_checks::readback(&self.context, &path)?;
            }
            #[cfg(test)]
            if let Some(observations) = &self.observations {
                observations.attempts.set(observations.attempts.get() + 1);
            }
            self.targets[&self.target]
                .swap_chain
                .Present(1, Default::default())
                .ok()?;
            #[cfg(test)]
            if let Some(observations) = &self.observations {
                observations.returned.set(Some(std::time::Instant::now()));
            }
        }
        Ok(())
    }

    /// Releases spare driver storage before prolonged presentation unavailability.
    /// Retained map resources and targets remain valid for the next frame.
    pub(super) fn trim(&self) {
        // SAFETY: The renderer calls this between drawing sessions on the owning
        // UI thread. Clear bindings before flushing deferred destruction; Trim
        // must be the last D3D operation before the renderer becomes idle.
        unsafe {
            self.immediate.ClearState();
            self.immediate.Flush();
            if let Ok(device) = self.d3d.cast::<IDXGIDevice3>() {
                device.Trim();
            }
        }
    }

    #[cfg(test)]
    pub(super) fn immediate(&self) -> &ID3D11DeviceContext {
        &self.immediate
    }

    /// Draws into `target` in a session of its own, so call it outside the
    /// frame's.
    pub fn record(&self, target: &ID2D1Image, draw: impl FnOnce()) -> Result<()> {
        // SAFETY: This session is paired here on the render thread, and the
        // window's target returns even when the drawing fails.
        unsafe {
            let window = self.context.GetTarget()?;
            self.context.SetTarget(target);
            self.context.BeginDraw();
            draw();
            self.context.SetTransform(&Matrix3x2::identity());
            let ended = self.context.EndDraw(None, None);
            self.context.SetTarget(&window);
            ended
        }
    }

    /// Draws into a cleared `layer` instead of the window, within the frame.
    pub fn draw_into(&self, layer: &ID2D1Bitmap1, draw: impl FnOnce() -> Result<()>) -> Result<()> {
        // SAFETY: BeginDraw is live on this thread. The window's target returns
        // even when drawing into the layer fails.
        unsafe {
            let window = self.context.GetTarget()?;
            self.context.SetTarget(layer);
            self.context.SetTransform(&Matrix3x2::identity());
            self.context.Clear(Some(&D2D1_COLOR_F::default()));
            let drawn = draw();
            self.context.SetTransform(&Matrix3x2::identity());
            self.context.SetTarget(&window);
            drawn
        }
    }

    pub fn draw_bitmap(&self, bitmap: &ID2D1Bitmap1, opacity: f32, transform: &Matrix3x2) {
        // SAFETY: BeginDraw is live, and the bitmap belongs to this device.
        unsafe {
            self.context.SetTransform(transform);
            self.context.DrawBitmap(
                bitmap,
                None,
                opacity,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
            self.context.SetTransform(&Matrix3x2::identity());
        }
    }

    /// Draws the mix of two bitmaps, with `amount` of the second one.
    pub fn draw_mixed(
        &self,
        from: &ID2D1Bitmap1,
        to: &ID2D1Bitmap1,
        amount: f32,
        transform: &Matrix3x2,
    ) {
        // Drawn over each other, two faint copies of a line are fainter than the
        // line. Added up in a layer of their own, they are exactly as clear.
        // SAFETY: BeginDraw is live, and the layer is popped below.
        unsafe {
            let layer = D2D1_LAYER_PARAMETERS1 {
                contentBounds: D2D_RECT_F {
                    left: -f32::MAX,
                    top: -f32::MAX,
                    right: f32::MAX,
                    bottom: f32::MAX,
                },
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                ..Default::default()
            };
            self.context.PushLayer(&layer, None::<&ID2D1Layer>);
            self.draw_bitmap(from, 1.0 - amount, transform);
            self.context.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
            self.draw_bitmap(to, amount, transform);
            self.context
                .SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            self.context.PopLayer();
        }
    }

    /// A transparent bitmap that can be drawn into and drawn, in pixels.
    pub fn bitmap(&self, width: u32, height: u32) -> Result<ID2D1Bitmap1> {
        // SAFETY: Creation reads only the local properties.
        unsafe {
            self.context.CreateBitmap(
                D2D_SIZE_U { width, height },
                None,
                0,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: self.dpi(),
                    dpiY: self.dpi(),
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                    ..Default::default()
                },
            )
        }
    }

    pub fn stops(&self, stops: &[(f32, D2D1_COLOR_F)]) -> Result<ID2D1GradientStopCollection1> {
        let stops: Vec<_> = stops
            .iter()
            .map(|&(position, color)| D2D1_GRADIENT_STOP { position, color })
            .collect();
        // SAFETY: Creation copies the bounded slice.
        unsafe {
            self.context.CreateGradientStopCollection(
                &stops,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_BUFFER_PRECISION_8BPC_UNORM,
                D2D1_EXTEND_MODE_CLAMP,
                D2D1_COLOR_INTERPOLATION_MODE_STRAIGHT,
            )
        }
    }

    pub fn radial(
        &self,
        center: Vector2,
        radius: Vector2,
        stops: &ID2D1GradientStopCollection1,
    ) -> Result<ID2D1RadialGradientBrush> {
        // SAFETY: The brush retains the stop collection of the same device.
        unsafe {
            self.context.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center,
                    gradientOriginOffset: Vector2::zero(),
                    radiusX: radius.X,
                    radiusY: radius.Y,
                },
                None,
                stops,
            )
        }
    }

    pub fn dpi(&self) -> f32 {
        self.size.2 as f32
    }

    pub fn border_width(&self) -> f32 {
        0.5f32.max(96.0 / self.size.2 as f32)
    }

    pub fn tolerance(&self, scale: f32) -> f32 {
        0.25 * 96.0 / self.size.2 as f32 / scale
    }

    pub fn path<'a>(
        &self,
        figures: impl IntoIterator<Item = &'a [Vector2]>,
        closed: bool,
    ) -> Result<ID2D1PathGeometry1> {
        // SAFETY: The sink is local, its input slices live through each native copy,
        // and Close completes the path before exposing it to drawing or realization.
        unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.SetFillMode(D2D1_FILL_MODE_ALTERNATE);
            for points in figures {
                let Some(first) = points.first() else {
                    continue;
                };
                sink.BeginFigure(*first, D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLines(&points[1..]);
                sink.EndFigure(if closed {
                    D2D1_FIGURE_END_CLOSED
                } else {
                    D2D1_FIGURE_END_OPEN
                });
            }
            sink.Close()?;
            Ok(path)
        }
    }

    pub fn stroke(&self, path: &ID2D1PathGeometry1, scale: Vector2, width: f32) -> Result<Stroke> {
        // SAFETY: Widen after both axis scales so the pen stays round. The cached
        // realization owns its tessellation; temporary transformed geometry can drop.
        unsafe {
            let widened = self
                .factory
                .CreateTransformedGeometry(path, &Matrix3x2::scale(scale.X, scale.Y))?;
            let geometry = self.context.CreateStrokedGeometryRealization(
                &widened,
                self.tolerance(1.0),
                width,
                &self.rounded,
            )?;
            Ok(Stroke { geometry, scale })
        }
    }
}

/// A map-space line that was widened at its own scale.
pub struct Stroke {
    pub geometry: ID2D1GeometryRealization,
    pub scale: Vector2,
}

impl Stroke {
    /// Draws it where `transform` carries the map, in a brush in map space.
    pub fn draw(&self, device: &Device, transform: &Matrix3x2, brush: &ID2D1Brush) {
        let narrowed = Matrix3x2::scale(1.0 / self.scale.X, 1.0 / self.scale.Y);
        // SAFETY: A drawing session is live, and every resource belongs to this
        // thread. The brush takes the scale that the geometry already has.
        unsafe {
            brush.SetTransform(&Matrix3x2::scale(self.scale.X, self.scale.Y));
            device.context.SetTransform(&(narrowed * *transform));
            device
                .context
                .DrawGeometryRealization(&self.geometry, brush);
        }
    }
}

/// Whether what was made for one scale still looks right at another.
pub fn scale_fits(made: Vector2, scale: Vector2, tolerance: f32) -> bool {
    let change = scale / made - Vector2::one();
    change.X.abs() <= tolerance && change.Y.abs() <= tolerance
}

pub fn alpha(mut color: D2D1_COLOR_F, opacity: f32) -> D2D1_COLOR_F {
    color.a *= opacity;
    color
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: Retire the bitmap and D3D bindings on their owning thread.
        unsafe {
            self.context.SetTarget(None::<&ID2D1Image>);
            self.immediate.ClearState();
        }
        // A flip chain's final release must precede the destruction flush before
        // Renderer can create another chain for the same HWND during recovery.
        self.targets.clear();
        // SAFETY: The retained immediate context submits deferred destruction;
        // this is not a wait for GPU completion.
        unsafe {
            self.immediate.Flush();
        }
    }
}
