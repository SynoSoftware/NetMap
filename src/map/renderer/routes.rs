// Ported from TinyTorrent2 MapRenderer.cs and MapMotion.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use super::{
    Budget, Visibility,
    activity::{Activity, Route},
    device::{Device, Stroke, alpha, scale_fits},
    dots,
    guides::{Guide, Guides, distance_squared},
    marks::{DOT, Marks, Sprite},
    outlines::blend,
};
use crate::{
    geography::Point,
    map::{
        DotSpeed, Prepared,
        model::{Destination, DestinationKey, Model},
        viewport::Viewport,
    },
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
    sync::Arc,
    time::Duration,
};
use windows::{
    Win32::Graphics::Direct2D::{Common::*, *},
    core::{Interface, Result},
};
use windows_numerics::{Matrix3x2, Vector2};

const KEPT: usize = 200;
// Within this change of scale a stroke or brush looks the same.
const TOLERANCE: f32 = 0.05;
/// The arcs fade within this many DIPs of the origin.
const ORIGIN_RADIUS: f32 = 40.0;
/// The arcs and their glow fade within this many DIPs of the destination.
const LANDING_RADIUS: f32 = 30.0;

/// One window's arcs and lights.
#[derive(Default)]
pub(super) struct Routes {
    model: Arc<Model>,
    origin: Option<Point>,
    meridian: f32,
    paints: HashMap<DestinationKey, Paint>,
    // The arcs that left the map last, newest first. Each keeps its guide and
    // brush for its return; its strokes hold most of the memory.
    departed: VecDeque<(DestinationKey, Paint)>,
    /// How each of the activity's arcs shows; none while it is hidden.
    pub arcs: Vec<Option<Shown>>,
    /// The light of each of the model's destinations.
    lights: Vec<Light>,
    /// The lights that left the map and still fade.
    fading: Vec<Fading>,
    /// The drawn arcs that were made for another width or scale.
    stale: Vec<DestinationKey>,
    glow: Option<Glow>,
    halos: Vec<(D2D1_COLOR_F, ID2D1RadialGradientBrush)>,
    mask: Option<(f32, ID2D1RadialGradientBrush)>,
    ink: Option<ID2D1SolidColorBrush>,
    marks: Option<Marks>,
    /// The time of the last frame.
    advanced: Duration,
}

#[derive(Clone, Copy, Default)]
struct Light {
    /// The opacity it goes to. At 0 the pointer does not find the place, and
    /// the light can still be fading.
    target: f32,
    /// How clearly it shows now, on its way to that opacity.
    shown: f32,
}

struct Fading {
    key: DestinationKey,
    point: Point,
    opacity: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Shown {
    opacity: f32,
    style: Style,
}

struct Paint {
    guide: Rc<Guide>,
    style: Style,
    line: Option<(f32, Stroke)>,
    halo: Option<(f32, Stroke)>,
    core: Option<Core>,
    /// The strength that its dots show; negative for received data.
    flow: f32,
    /// How clearly its dots show, on their way to the arc's opacity.
    clarity: f32,
}

/// How an arc looks at its current traffic.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Style {
    strength: f32,
    line: f32,
    /// The glow's width; an arc without traffic has none.
    halo: Option<f32>,
    color: D2D1_COLOR_F,
}

struct Core {
    color: D2D1_COLOR_F,
    scale: Vector2,
    brush: ID2D1RadialGradientBrush,
}

struct Glow {
    view: Viewport,
    arcs: Vec<(DestinationKey, Style)>,
    /// Whether a stroke it recorded has been replaced.
    stale: bool,
    image: ID2D1Image,
}

impl Routes {
    #[cfg(test)]
    pub(super) fn native_rendering(&self, value: &mut super::NativeRendering) {
        let mut paints: Vec<_> = self.paints.iter().collect();
        paints.sort_by(|a, b| a.0.cmp(b.0));
        for (key, paint) in paints {
            value
                .guides
                .push((key.clone(), Rc::as_ptr(&paint.guide) as usize));
            for (_, stroke) in paint.line.iter().chain(&paint.halo) {
                value.route_strokes.push(stroke.geometry.as_raw() as usize);
            }
        }
        value.glow = self
            .glow
            .as_ref()
            .map_or(0, |glow| glow.image.as_raw() as usize);
        value.lights = self
            .marks
            .as_ref()
            .map_or(0, |marks| marks.light.batch.as_raw() as usize);
    }

    pub fn invalidate_dpi(&mut self) {
        self.marks = None;
        self.glow = None;
        self.stale.clear();
        for paint in self.paints.values_mut() {
            paint.line = None;
            paint.halo = None;
        }
    }

    /// Takes the current places and traffic: which arcs and lights show, and
    /// how clearly.
    pub fn arrange(
        &mut self,
        device: &Device,
        activity: &Activity,
        prepared: &Prepared,
        visibility: &Visibility,
        guides: &mut Guides,
    ) -> Result<()> {
        let view = &prepared.viewport;
        if self.origin != prepared.origin || self.meridian != view.meridian {
            self.paints.clear();
            self.departed.clear();
            self.glow = None;
            self.origin = prepared.origin;
            self.meridian = view.meridian;
        }
        let model = &prepared.model;
        if !Arc::ptr_eq(&self.model, model) {
            if prepared.glides() {
                self.carry_lights(model);
            }
            self.model = Arc::clone(model);
        }
        self.lights
            .resize(model.destinations.len(), Light::default());
        for (light, destination) in self.lights.iter_mut().zip(&model.destinations) {
            light.target = visibility.of(destination);
        }
        self.arcs.clear();
        let Some(origin) = self.origin else {
            return Ok(());
        };

        for route in &activity.routes {
            let opacity = self.lights[route.destination].target;
            let shown = if opacity > 0.0 {
                let destination = &model.destinations[route.destination];
                let style = Style::new(prepared, route.sending, route.strength);
                self.paint(device, guides, &route.key, origin, destination, view)?
                    .style = style;
                Some(Shown { opacity, style })
            } else {
                None
            };
            self.arcs.push(shown);
        }
        if self.arcs.iter().flatten().count() < self.paints.len() {
            let shown: HashSet<_> = showing(activity, &self.arcs)
                .map(|(route, _)| &route.key)
                .collect();
            for (key, mut paint) in self.paints.extract_if(|key, _| !shown.contains(key)) {
                paint.line = None;
                paint.halo = None;
                self.departed.push_front((key, paint));
            }
            self.departed.truncate(KEPT);
        }
        Ok(())
    }

    /// The time since the last frame. The next one can come seconds later when
    /// nothing moves, and a change must still start from what the person sees.
    pub fn advance(&mut self, now: Duration) -> Duration {
        let passed = now.saturating_sub(self.advanced).min(4 * dots::FRAME);
        self.advanced = now;
        passed
    }

    /// Gives each light of the next model the opacity that it shows now.
    fn carry_lights(&mut self, next: &Model) {
        let fading = std::mem::take(&mut self.fading);
        let lights = self.model.destinations.iter().zip(&self.lights);
        let mut before: HashMap<_, _> = lights
            .map(|(destination, light)| {
                let landing = &destination.landing;
                (&landing.key, (landing.point, light.shown))
            })
            .chain(
                fading
                    .iter()
                    .map(|old| (&old.key, (old.point, old.opacity))),
            )
            .collect();
        self.lights = next
            .destinations
            .iter()
            .map(|destination| before.remove(&destination.landing.key))
            .map(|old| Light {
                target: 0.0,
                shown: old.map_or(0.0, |(_, opacity)| opacity),
            })
            .collect();
        self.fading = before
            .into_iter()
            .filter(|(_, (_, opacity))| *opacity > 0.0)
            .map(|(key, (point, opacity))| Fading {
                key: key.clone(),
                point,
                opacity,
            })
            .collect();
    }

    /// Moves the lights on by at most `step`. Returns whether some still change.
    pub fn glide_lights(&mut self, step: f32) -> bool {
        if step >= 1.0 {
            for light in &mut self.lights {
                light.shown = light.target;
            }
            self.fading.clear();
            return false;
        }
        for light in &mut self.lights {
            light.shown = dots::toward(light.shown, light.target, step);
        }
        self.fading.retain_mut(|light| {
            light.opacity = dots::toward(light.opacity, 0.0, step);
            light.opacity > 0.0
        });
        let changes = |light: &Light| light.shown != light.target;
        self.lights.iter().any(changes) || !self.fading.is_empty()
    }

    fn paint(
        &mut self,
        device: &Device,
        guides: &mut Guides,
        key: &DestinationKey,
        origin: Point,
        destination: &Destination,
        view: &Viewport,
    ) -> Result<&mut Paint> {
        if !self.paints.contains_key(key) {
            let kept = self.departed.iter().position(|(kept, _)| kept == key);
            let paint = match kept.and_then(|index| self.departed.remove(index)) {
                Some((_, paint)) => paint,
                None => {
                    let end = destination.landing.point;
                    Paint::new(guides.guide(device, key, origin, end, view.scale)?)
                }
            };
            self.paints.insert(key.clone(), paint);
        }
        Ok(self.paints.get_mut(key).unwrap())
    }

    /// Makes what the arcs in `view` need. Runs before the frame's drawing
    /// session, because the glow and the marks record in their own.
    pub fn prepare(
        &mut self,
        device: &Device,
        activity: &Activity,
        prepared: &Prepared,
        view: &Viewport,
        guides: &mut Guides,
        budget: &mut Budget,
    ) -> Result<()> {
        self.stale.clear();
        let Some(origin) = self.origin else {
            self.glow = None;
            return Ok(());
        };
        let moving = prepared.rest.is_some();
        let scale = view.axis_scale();
        let glowing: Vec<_> = showing(activity, &self.arcs)
            .filter(|(_, shown)| shown.style.halo.is_some())
            .map(|(route, shown)| (route.key.clone(), shown.style))
            .collect();
        // Recording the glow at every step of a zoom would slow each one, so a
        // moving view carries the glow of the same arcs along.
        let carried = moving && self.glow.as_ref().is_some_and(|glow| glow.fits(&glowing));
        let mut replaced = false;
        for (route, _) in showing(activity, &self.arcs) {
            let paint = self.paints.get_mut(&route.key).unwrap();
            if !paint.guide.shows(view) {
                continue;
            }
            if paint.guide.scale < view.view_scale() {
                // A zoom passes each detail in a moment, so the arc is traced
                // once, when the view rests.
                if moving {
                    budget.waits = true;
                } else if budget.allows() {
                    let detail = 2.0f32.powf(view.view_scale().log2().ceil());
                    let end = self.model.destinations[route.destination].landing.point;
                    paint.guide = guides.guide(device, &route.key, origin, end, detail)?;
                    paint.line = None;
                    paint.halo = None;
                }
            }
            let current = paint.current(scale, carried);
            if paint.line.is_none() || !current && budget.lasts() {
                replaced |= paint.restyle(device, scale, carried)?;
            } else if !current {
                self.stale.push(route.key.clone());
            }
            // The strokes of a carried glow wait for the view to rest.
            budget.waits |= carried && !fits(&paint.halo, paint.style.halo, scale);
            if paint
                .core
                .as_ref()
                .is_none_or(|core| core.color != paint.style.color)
            {
                paint.core = Some(Core::new(device, &paint.guide, paint.style.color, scale)?);
            }
        }
        if let Some(glow) = &mut self.glow {
            glow.stale |= replaced;
            let current = !glow.stale && glow.view == *view && glow.arcs == glowing;
            if current || carried {
                budget.waits |= !current;
                return Ok(());
            }
        }
        self.glow = if glowing.is_empty() {
            None
        } else {
            Some(self.record_glow(device, view, glowing)?)
        };
        Ok(())
    }

    /// The marks are made outside the frame's drawing session.
    pub fn prepare_marks(&mut self, device: &Device) -> Result<()> {
        if self.marks.is_none() {
            self.marks = Some(Marks::new(device)?);
        }
        Ok(())
    }

    pub fn stale(&self) -> bool {
        !self.stale.is_empty()
    }

    /// Replaces the stale strokes within the budget, so the picture is drawn
    /// again once for all of them.
    pub fn restyle(
        &mut self,
        device: &Device,
        view: &Viewport,
        moving: bool,
        budget: &mut Budget,
    ) -> Result<()> {
        while let Some(key) = self.stale.last()
            && budget.allows()
        {
            if let Some(paint) = self.paints.get_mut(key)
                && paint.restyle(device, view.axis_scale(), moving)?
                && let Some(glow) = &mut self.glow
            {
                glow.stale = true;
            }
            self.stale.pop();
        }
        Ok(())
    }

    fn record_glow(
        &mut self,
        device: &Device,
        view: &Viewport,
        arcs: Vec<(DestinationKey, Style)>,
    ) -> Result<Glow> {
        for (_, style) in &arcs {
            if !self.halos.iter().any(|(color, _)| *color == style.color) {
                let stops = device.stops(&[(0.0, alpha(style.color, 0.3)), (1.0, style.color)])?;
                let halo = device.radial(Vector2::zero(), Vector2::one(), &stops)?;
                self.halos.push((style.color, halo));
            }
        }
        self.halos
            .retain(|(color, _)| arcs.iter().any(|(_, style)| style.color == *color));
        let radius = Vector2::new(LANDING_RADIUS, LANDING_RADIUS) / view.axis_scale();
        // SAFETY: The render thread owns the context and retained resources.
        let commands = unsafe { device.context.CreateCommandList()? };
        device.record(&commands, || {
            for turn in -1..=1 {
                let turned = view.turned(turn);
                for (key, style) in &arcs {
                    let paint = &self.paints[key];
                    let Some((_, stroke)) = &paint.halo else {
                        continue;
                    };
                    if !paint.guide.reaches(view, turn) {
                        continue;
                    }
                    // The command list keeps a brush by value, so every arc of
                    // a color shares one.
                    let halos = &self.halos;
                    let (_, brush) = halos
                        .iter()
                        .find(|(color, _)| *color == style.color)
                        .unwrap();
                    // SAFETY: The brush belongs to this render thread's device.
                    unsafe {
                        brush.SetCenter(paint.guide.end);
                        brush.SetRadiusX(radius.X);
                        brush.SetRadiusY(radius.Y);
                        brush.SetOpacity(0.5 * 0.35 * style.strength * style.strength);
                    }
                    stroke.draw(device, &turned, brush);
                }
            }
        })?;
        // SAFETY: The drawing has ended, and the effects keep what they read.
        unsafe {
            commands.Close()?;
            let crop = device.context.CreateEffect(&CLSID_D2D1Crop)?;
            crop.SetInput(0, &commands, true);
            crop.SetValue(
                D2D1_CROP_PROP_RECT.0 as u32,
                D2D1_PROPERTY_TYPE_VECTOR4,
                &floats(&[-6.0, -6.0, view.size.X + 6.0, view.size.Y + 6.0]),
            )?;
            let blur = device.context.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetInput(0, &crop.GetOutput()?, true);
            blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &1.5_f32.to_ne_bytes(),
            )?;
            blur.SetValue(
                D2D1_PROPERTY_CACHED.0 as u32,
                D2D1_PROPERTY_TYPE_BOOL,
                &1_u32.to_ne_bytes(),
            )?;
            Ok(Glow {
                view: *view,
                arcs,
                stale: false,
                image: blur.GetOutput()?,
            })
        }
    }

    /// Draws the prepared arcs and their glow.
    pub fn draw_arcs(
        &mut self,
        device: &Device,
        activity: &Activity,
        prepared: &Prepared,
        view: &Viewport,
    ) -> Result<()> {
        let Some(origin) = self.origin.filter(|_| !self.paints.is_empty()) else {
            return Ok(());
        };
        let contrast = prepared.appearance.contrast.is_some();
        self.set_ink(device, prepared)?;
        let opacity = self.origin_opacity();
        if self.mask.as_ref().is_none_or(|(made, _)| *made != opacity) {
            // The mask uses only the opacity of its color.
            let stops = [0.0, 0.25, 0.5, 0.75, 1.0].map(|position| {
                let color = D2D1_COLOR_F {
                    a: origin_fade(position, opacity),
                    ..Default::default()
                };
                (position, color)
            });
            let radius = Vector2::new(ORIGIN_RADIUS, ORIGIN_RADIUS);
            let brush = device.radial(Vector2::zero(), radius, &device.stops(&stops)?)?;
            self.mask = Some((opacity, brush));
        }
        let ink = self.ink.as_ref().unwrap();
        let mask = &self.mask.as_ref().unwrap().1;
        // Halfway around the world from an origin, the next turn's copy begins.
        // Both share the edge, so their glows leave no gap and never overlap.
        let place = view.coordinates(origin);
        let edges = [-540.0, -180.0, 180.0, 540.0]
            .map(|longitude| view.to_screen(place + Vector2::new(longitude, 0.0)).X);
        // Each turn's arcs and glow fade at their own origin.
        for ((turn, origin), edge) in (-1..=1).zip(view.copies(origin)).zip(edges.windows(2)) {
            let (left, right) = (edge[0], edge[1]);
            let glow = self
                .glow
                .as_ref()
                .filter(|_| left < view.size.X && right > 0.0);
            let mut arcs = showing(activity, &self.arcs)
                .filter(|(route, _)| self.paints[&route.key].guide.reaches(view, turn))
                .peekable();
            if glow.is_none() && arcs.peek().is_none() {
                continue;
            }
            // SAFETY: BeginDraw is live, and the layer is popped below.
            unsafe {
                mask.SetCenter(origin);
                let mut layer = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: D2D_RECT_F {
                        right: view.size.X,
                        bottom: view.size.Y,
                        ..Default::default()
                    },
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: if contrast { 1.0 } else { 0.8 },
                    opacityBrush: std::mem::ManuallyDrop::new(if contrast {
                        None
                    } else {
                        Some(mask.cast()?)
                    }),
                    ..Default::default()
                };
                device.context.PushLayer(&layer, None::<&ID2D1Layer>);
                std::mem::ManuallyDrop::drop(&mut layer.opacityBrush);
                // One image holds the glow of every turn, so each draws its part.
                if let Some(glow) = glow {
                    device.context.PushAxisAlignedClip(
                        &D2D_RECT_F {
                            left,
                            top: 0.0,
                            right,
                            bottom: view.size.Y,
                        },
                        D2D1_ANTIALIAS_MODE_ALIASED,
                    );
                    device.context.SetTransform(&glow.view.onto(view));
                    device.context.DrawImage(
                        &glow.image,
                        None,
                        None,
                        D2D1_INTERPOLATION_MODE_LINEAR,
                        D2D1_COMPOSITE_MODE_SOURCE_OVER,
                    );
                    device.context.PopAxisAlignedClip();
                }
                let turned = view.turned(turn);
                for (route, shown) in arcs {
                    let paint = &self.paints[&route.key];
                    let (Some((_, stroke)), Some(core)) = (&paint.line, &paint.core) else {
                        continue;
                    };
                    if contrast {
                        stroke.draw(device, &turned, ink);
                    } else {
                        core.brush
                            .SetOpacity((0.18 + 0.82 * shown.style.strength) * shown.opacity);
                        stroke.draw(device, &turned, &core.brush);
                    }
                }
                device.context.SetTransform(&Matrix3x2::identity());
                device.context.PopLayer();
            }
        }
        Ok(())
    }

    /// Draws the origin and one light at each destination, under the arcs.
    pub fn draw_lights(&mut self, device: &Device, prepared: &Prepared) -> Result<()> {
        self.set_ink(device, prepared)?;
        let view = &prepared.viewport;
        if let Some(origin) = self.origin {
            for point in view.copies(origin) {
                // SAFETY: BeginDraw is live, and the brush belongs to this device.
                unsafe {
                    device.context.FillEllipse(
                        &D2D1_ELLIPSE {
                            point,
                            radiusX: 3.0,
                            radiusY: 3.0,
                        },
                        self.ink.as_ref().unwrap(),
                    );
                }
            }
        }
        let ink = prepared.appearance.colors().ink;
        let pointed = prepared.pointed.as_ref();
        let mut lights = Vec::new();
        let landings = self.model.destinations.iter().map(|to| &to.landing);
        let shown = landings
            .zip(&self.lights)
            .map(|(landing, light)| (&landing.key, landing.point, light.shown));
        let fading = self.fading.iter();
        let fading = fading.map(|light| (&light.key, light.point, light.opacity));
        for (key, point, opacity) in shown.chain(fading) {
            if opacity == 0.0 {
                continue;
            }
            let size = if pointed == Some(key) { 1.5 } else { 1.0 };
            let copies = view.copies(point).into_iter();
            lights.extend(copies.filter(|&point| near(view, point, 8.0)).map(|point| {
                let place = Matrix3x2::translation(point.X, point.Y);
                Sprite::new(ink, opacity, Matrix3x2::scale(size, size) * place)
            }));
        }
        let marks = self.marks.as_ref().unwrap();
        let light = if prepared.appearance.contrast.is_some() {
            &marks.solid
        } else {
            &marks.light
        };
        light.draw(device, &lights)
    }

    /// The moving dots of the lines in view, also of those that just left the
    /// map; none while no line there has any. The dots change with the time
    /// `passed`, and become clearer or fainter by at most `step`.
    pub fn dots(
        &mut self,
        activity: &Activity,
        prepared: &Prepared,
        speed: DotSpeed,
        passed: Duration,
        step: f32,
    ) -> Option<Vec<Sprite>> {
        let mut sprites = None;
        for (route, shown) in showing(activity, &self.arcs) {
            let paint = self.paints.get_mut(&route.key).unwrap();
            let traffic = if route.sending {
                route.strength
            } else {
                -route.strength
            };
            let still = paint.flow == 0.0 && traffic == 0.0;
            paint.flow = dots::eased(paint.flow, traffic, passed);
            paint.clarity = dots::toward(paint.clarity, shown.opacity, step);
            if !still {
                paint.add_dots(prepared, speed, &mut sprites);
            }
        }
        for (_, paint) in &mut self.departed {
            paint.clarity = dots::toward(paint.clarity, 0.0, step);
            if paint.clarity > 0.0 && paint.flow != 0.0 {
                paint.add_dots(prepared, speed, &mut sprites);
            }
        }
        sprites
    }

    /// Lets the dots start faint when they are next asked for.
    pub fn stop_dots(&mut self) {
        let departed = self.departed.iter_mut().map(|(_, paint)| paint);
        for paint in self.paints.values_mut().chain(departed) {
            paint.clarity = 0.0;
        }
    }

    pub fn draw_dots(&self, device: &Device, dots: &[Sprite]) -> Result<()> {
        let marks = self.marks.as_ref().unwrap();
        marks.dot.draw(device, dots)
    }

    /// Draws the pointed place's lines again in ink, over the kept picture, so
    /// pointing never draws that picture anew.
    pub fn draw_pointed(&self, device: &Device, prepared: &Prepared) {
        let view = &prepared.viewport;
        let paint = prepared
            .pointed
            .as_ref()
            .and_then(|key| self.paints.get(key));
        let (Some(paint), Some(ink)) = (paint, &self.ink) else {
            return;
        };
        let Some((_, stroke)) = &paint.line else {
            return;
        };
        for turn in -1..=1 {
            if paint.guide.reaches(view, turn) {
                stroke.draw(device, &view.turned(turn), ink);
            }
        }
        // SAFETY: BeginDraw is live on this render thread's device.
        unsafe {
            device.context.SetTransform(&Matrix3x2::identity());
        }
    }

    pub fn hit(&self, view: &Viewport, point: Vector2) -> Option<DestinationKey> {
        if view.view_scale() <= 0.0 {
            return None;
        }
        let light = self
            .model
            .destinations
            .iter()
            .zip(&self.lights)
            .filter(|(_, light)| light.target > 0.0)
            .flat_map(|(destination, _)| {
                view.copies(destination.landing.point)
                    .map(|light| (destination, (light - point).length_squared()))
            })
            .filter(|&(_, distance)| distance <= 12.0 * 12.0)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((destination, _)) = light {
            return Some(destination.landing.key.clone());
        }
        let place = view.to_map(point);
        let reach = Vector2::new(4.0, 4.0) / view.axis_scale();
        let mut nearest: Option<(f32, &DestinationKey)> = None;
        for (key, paint) in &self.paints {
            for turn in -1..=1 {
                let place = place - Vector2::new(360.0 * turn as f32, 0.0);
                if !paint.guide.reach.grown(reach).holds(place) {
                    continue;
                }
                // Both axes in DIPs, so the distance is the one on screen.
                let scale = view.axis_scale();
                for ends in paint.guide.lines.iter().flat_map(|line| line.windows(2)) {
                    let distance =
                        distance_squared(place * scale, ends[0] * scale, ends[1] * scale);
                    if distance <= 4.0 * 4.0 && nearest.is_none_or(|(best, _)| distance < best) {
                        nearest = Some((distance, key));
                    }
                }
            }
        }
        nearest.map(|(_, key)| key.clone())
    }

    /// The strength at the origin, lower when many arcs meet there.
    fn origin_opacity(&self) -> f32 {
        let arcs = self.paints.len() as f32;
        let target = (0.8 * (5.0 / arcs.max(1.0)).sqrt()).clamp(0.1, 0.8);
        1.0 - (1.0 - target) * smooth((arcs - 8.0) / 12.0)
    }

    fn set_ink(&mut self, device: &Device, prepared: &Prepared) -> Result<()> {
        let color = prepared.appearance.colors().ink;
        // SAFETY: The brush belongs to this render thread and device.
        unsafe {
            match &self.ink {
                Some(ink) => ink.SetColor(&color),
                None => self.ink = Some(device.context.CreateSolidColorBrush(&color, None)?),
            }
        }
        Ok(())
    }
}

impl Glow {
    /// Whether it shows the same arcs in the same colors, whatever their
    /// strengths.
    fn fits(&self, arcs: &[(DestinationKey, Style)]) -> bool {
        self.arcs.len() == arcs.len()
            && self
                .arcs
                .iter()
                .zip(arcs)
                .all(|((key, style), (other, shown))| key == other && style.color == shown.color)
    }
}

/// The activity's arcs that show.
fn showing<'a>(
    activity: &'a Activity,
    arcs: &'a [Option<Shown>],
) -> impl Iterator<Item = (&'a Route, Shown)> {
    activity
        .routes
        .iter()
        .zip(arcs)
        .filter_map(|(route, shown)| Some((route, (*shown)?)))
}

impl Style {
    fn new(prepared: &Prepared, sending: bool, strength: f32) -> Self {
        let palette = prepared.appearance.colors();
        let color = if sending {
            palette.upload
        } else {
            palette.download
        };
        let glows = strength > 0.0 && prepared.appearance.contrast.is_none();
        Self {
            strength,
            line: step(width(strength), 4.0),
            halo: glows.then(|| step(2.0 + 3.0 * strength, 2.0)),
            color,
        }
    }
}

impl Paint {
    fn new(guide: Rc<Guide>) -> Self {
        Self {
            guide,
            style: Style {
                strength: 0.0,
                line: 1.0,
                halo: None,
                color: D2D1_COLOR_F::default(),
            },
            line: None,
            halo: None,
            core: None,
            flow: 0.0,
            clarity: 0.0,
        }
    }

    /// Adds its dots, which go the way that most of its traffic goes. What they
    /// look like follows their own strength, so nothing about them jumps.
    fn add_dots(&self, prepared: &Prepared, speed: DotSpeed, sprites: &mut Option<Vec<Sprite>>) {
        let view = &prepared.viewport;
        let length = self.guide.circle.degrees();
        if length < dots::SHORTEST || !self.guide.shows(view) {
            return;
        }
        let sprites = sprites.get_or_insert_default();
        let sending = self.flow > 0.0;
        let strength = self.flow.abs();
        let colors = prepared.appearance.colors();
        let color = if sending {
            colors.upload
        } else {
            colors.download
        };
        let color = blend(color, colors.ink, 0.5);
        // Wider than its line, so it shows on a busy one too.
        let size = (width(strength) / 2.0 + 2.5) / DOT;
        let trip = dots::trip(length, speed);
        for (progress, opacity) in dots::flying(length, trip, strength, prepared.now) {
            let along = if sending { progress } else { 1.0 - progress };
            let copies = view.copies(self.guide.circle.at(along)).into_iter();
            sprites.extend(copies.filter(|&point| near(view, point, DOT)).map(|point| {
                let place = Matrix3x2::translation(point.X, point.Y);
                let transform = Matrix3x2::scale(size, size) * place;
                Sprite::new(color, opacity * self.clarity, transform)
            }));
        }
    }

    /// Whether everything it draws fits its style and the scale. The halo does
    /// not count while the glow is `carried`.
    fn current(&self, scale: Vector2, carried: bool) -> bool {
        fits(&self.line, Some(self.style.line), scale)
            && (carried || fits(&self.halo, self.style.halo, scale))
            && self.core.as_ref().is_none_or(|core| core.current(scale))
    }

    /// Returns whether it replaced the glow's stroke, which it leaves alone
    /// while the glow is `carried`.
    fn restyle(&mut self, device: &Device, scale: Vector2, carried: bool) -> Result<bool> {
        let make = |width: f32| -> Result<_> {
            Ok((width, device.stroke(&self.guide.path, scale, width)?))
        };
        if !fits(&self.line, Some(self.style.line), scale) {
            self.line = Some(make(self.style.line)?);
        }
        let replaced = !carried && !fits(&self.halo, self.style.halo, scale);
        if replaced {
            self.halo = self.style.halo.map(make).transpose()?;
        }
        if self.core.as_ref().is_some_and(|core| !core.current(scale)) {
            self.core = Some(Core::new(device, &self.guide, self.style.color, scale)?);
        }
        Ok(replaced)
    }
}

impl Core {
    /// One brush around the destination carries the brightness along the arc
    /// and its fade at the landing, so an arc needs no layer of its own.
    fn new(device: &Device, guide: &Guide, color: D2D1_COLOR_F, scale: Vector2) -> Result<Self> {
        let length = ((guide.end - guide.start) * scale)
            .length_squared()
            .sqrt()
            .max(1.0);
        let landed = LANDING_RADIUS / length;
        let mut positions = vec![
            0.0,
            landed / 4.0,
            landed / 2.0,
            landed * 0.75,
            landed,
            0.2,
            0.65,
            1.0,
        ];
        positions.retain(|position| *position <= 1.0);
        positions.sort_by(f32::total_cmp);
        let stops: Vec<_> = positions
            .into_iter()
            .map(|position| {
                let along = 1.0 - position;
                let brightness = if along < 0.35 {
                    0.55 + 0.45 * along / 0.35
                } else if along < 0.8 {
                    1.0 - 0.1 * (along - 0.35) / 0.45
                } else {
                    0.9 - 0.25 * (along - 0.8) / 0.2
                };
                let opacity = brightness * landing(position * length);
                (position, alpha(color, opacity))
            })
            .collect();
        let radius = Vector2::new(length, length) / scale;
        Ok(Self {
            color,
            scale,
            brush: device.radial(guide.end, radius, &device.stops(&stops)?)?,
        })
    }

    fn current(&self, scale: Vector2) -> bool {
        scale_fits(self.scale, scale, TOLERANCE)
    }
}

fn fits(made: &Option<(f32, Stroke)>, width: Option<f32>, scale: Vector2) -> bool {
    match (made, width) {
        (Some((made, stroke)), Some(width)) => {
            *made == width && scale_fits(stroke.scale, scale, TOLERANCE)
        }
        (None, None) => true,
        _ => false,
    }
}

fn near(view: &Viewport, point: Vector2, margin: f32) -> bool {
    point.X >= -margin
        && point.Y >= -margin
        && point.X <= view.size.X + margin
        && point.Y <= view.size.Y + margin
}

/// An arc's width in DIPs. Strength is a logarithm, so its power sets busy arcs
/// clearly apart.
fn width(strength: f32) -> f32 {
    1.0 + 6.0 * strength.powf(2.2)
}

/// An arc's strength at a distance in DIPs from its destination.
fn landing(distance: f32) -> f32 {
    0.3 + 0.7 * (distance / LANDING_RADIUS).min(1.0)
}

fn origin_fade(fraction: f32, opacity: f32) -> f32 {
    opacity + (1.0 - opacity) * smooth(fraction)
}

fn smooth(amount: f32) -> f32 {
    let amount = amount.clamp(0.0, 1.0);
    amount * amount * (3.0 - 2.0 * amount)
}

fn step(value: f32, steps: f32) -> f32 {
    (value * steps).round_ties_even() / steps
}

fn floats(values: &[f32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_ne_bytes())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{geography::World, geolocation::Location, map::model::Located};

    fn place(longitude: f64) -> Point {
        Point {
            longitude,
            latitude: 0.0,
        }
    }

    fn model(longitudes: &[f64]) -> Arc<Model> {
        let observations = crate::app::native_checks::observations();
        let locations: Vec<_> = longitudes
            .iter()
            .map(|&longitude| Location {
                code: "US".into(),
                country: "United States".into(),
                city: None,
                point: Some(place(longitude)),
            })
            .collect();
        let world = World {
            sections: Box::new([]),
            countries: Box::new([]),
        };
        let located = observations
            .iter()
            .zip(&locations)
            .map(|(observation, location)| Located {
                observation,
                location: Some(location),
            });
        Arc::new(Model::arrange(&world, located, true, 0.0, 1.0))
    }

    #[test]
    fn a_light_that_leaves_fades_and_returns_from_the_opacity_it_shows() {
        let both = model(&[10.0, 60.0]);
        let first = model(&[10.0]);
        let shown =
            |routes: &Routes| -> Vec<_> { routes.lights.iter().map(|light| light.shown).collect() };
        let mut view = Viewport::default();
        view.resize(1280.0, 720.0);
        let hit = |routes: &Routes| routes.hit(&view, view.screen(place(60.0))).is_some();
        let light = Light {
            target: 1.0,
            shown: 0.5,
        };
        let mut routes = Routes {
            model: Arc::clone(&both),
            lights: vec![light, light],
            ..Routes::default()
        };
        assert!(hit(&routes));

        routes.carry_lights(&first);
        routes.model = first;
        routes.lights[0].target = 1.0;
        assert!(routes.glide_lights(0.25));
        assert_eq!(shown(&routes), [0.75]);
        assert_eq!(routes.fading[0].opacity, 0.25);
        assert!(!hit(&routes), "A light that left takes no pointer");

        routes.carry_lights(&both);
        routes.model = both;
        assert_eq!(shown(&routes), [0.75, 0.25]);
        assert!(routes.fading.is_empty());
        for light in &mut routes.lights {
            light.target = 1.0;
        }
        assert!(!routes.glide_lights(1.0));
        assert_eq!(shown(&routes), [1.0, 1.0]);
    }
}
