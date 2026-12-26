use super::*;
use crate::{
    connections::{Bytes, Endpoint, Highlight, Life, Observation, ObservationId, Rates, Tuple},
    geography::{Point, World},
    geolocation::Location,
    map::{
        Appearance,
        model::{Located, Model},
    },
};
use std::{path::Path, sync::Arc};
use windows::{
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct2D::{Common::*, *},
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
        UI::WindowsAndMessaging::*,
    },
    core::{Interface, w},
};

struct Window(HWND);

impl Window {
    fn new(width: i32, height: i32) -> Self {
        // SAFETY: STATIC is a system class. These hidden, unparented test HWNDs
        // have no application callback, borrowed state or system changes.
        Self(unsafe {
            CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!("NetMap renderer proof"),
                WS_POPUP,
                0,
                0,
                width,
                height,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        })
    }
}

fn settle(
    renderer: &mut Renderer,
    window: HWND,
    prepared: &Prepared,
    width: u32,
    height: u32,
    dpi: u32,
) -> Frame {
    let size = PixelSize { width, height, dpi };
    for _ in 0..256 {
        let frame = renderer.paint_target(window, prepared, size).unwrap();
        if !matches!(frame, Frame::Again) {
            return frame;
        }
    }
    panic!("Renderer did not finish its bounded rebuilds");
}

fn live(renderer: &Renderer) -> &Live {
    renderer.live.as_ref().unwrap()
}

fn pixel(renderer: &Renderer, x: u32, y: u32) -> [u8; 3] {
    let device = &live(renderer).device;
    // SAFETY: Drawing has ended. The staging bitmap and mapped bytes remain
    // owned here through Unmap; the fixture alone uses this context.
    unsafe {
        let target: ID2D1Bitmap1 = device.context.GetTarget().unwrap().cast().unwrap();
        let staging = device
            .context
            .CreateBitmap(
                target.GetPixelSize(),
                None,
                0,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ..Default::default()
                },
            )
            .unwrap();
        staging.CopyFromBitmap(None, &target, None).unwrap();
        let mapped = staging.Map(D2D1_MAP_OPTIONS_READ).unwrap();
        let offset = y as usize * mapped.pitch as usize + x as usize * 4;
        let rgb = std::slice::from_raw_parts(mapped.bits.add(offset), 3)
            .try_into()
            .unwrap();
        staging.Unmap().unwrap();
        rgb
    }
}

/// Whether a High Contrast light shows at a point in DIPs. A light has smooth
/// edges, so its middle pixel can miss full white.
fn lit(renderer: &Renderer, point: Vector2, scale: f32) -> bool {
    pixel(renderer, (point.X * scale) as u32, (point.Y * scale) as u32)
        .iter()
        .all(|&channel| channel > 200)
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: This fixture alone owns the HWND on its creating test thread;
        // Renderer was declared after it and releases its target first.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

#[test]
fn closing_the_last_window_releases_the_model() {
    let model = Arc::new(crate::map::model::Model::default());
    let mut renderer = Renderer::default();
    renderer.activity.accept(&model);
    assert_eq!(Arc::strong_count(&model), 2);
    renderer.retain_targets(|_| false);
    assert_eq!(Arc::strong_count(&model), 1);
}

#[test]
fn a_bright_idle_place_asks_for_no_frame_before_it_fades() {
    let mut observation = crate::app::native_checks::observations().remove(0);
    observation.introduced = Duration::from_secs(100);
    observation.rates = None;
    let location = Location {
        code: "US".into(),
        country: "United States".into(),
        city: None,
        point: Some(Point {
            longitude: 10.0,
            latitude: 0.0,
        }),
    };
    let world = World {
        sections: Box::new([]),
        countries: Box::new([]),
    };
    let mut model = Model::arrange(
        &world,
        [Located {
            observation: &observation,
            location: Some(&location),
        }],
        true,
        0.0,
        1.0,
    );
    model.sampled = Duration::from_secs(100);
    let mut prepared = crate::map::Map::default().prepared(None);
    prepared.model = Arc::new(model);
    let mut next = |fade, now| {
        prepared.highlight = Some(Highlight {
            bright: Duration::from_secs(10),
            fade: Duration::from_secs(fade),
        });
        prepared.now = Duration::from_secs(now);
        Visibility::new(&prepared).next
    };
    assert_eq!(next(0, 101), Some(Duration::from_secs(9)));
    // Fading, it changes every two seconds.
    assert_eq!(next(20, 111), Some(Duration::from_secs(1)));
}

#[test]
#[ignore = "Creates an owned hidden D3D/D2D window; checks native sprite/effect/static rendering"]
fn native_active_and_idle_marks_draw_and_static_modes_stop_animation() {
    let window = Window::new(640, 360);
    let second = Window::new(960, 540);
    let mut renderer = Renderer::new(window.0).unwrap();
    let presentations = std::rc::Rc::new(crate::map::Presentations::default());
    renderer
        .observe_presentations(presentations.clone())
        .unwrap();
    let world = Arc::new(
        World::decode(
            &std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/world.bin")).unwrap(),
        )
        .unwrap(),
    );
    let locations = [
        Location {
            code: "US".into(),
            country: "United States".into(),
            city: None,
            point: Some(Point {
                latitude: 40.0,
                longitude: -100.0,
            }),
        },
        Location {
            code: "JP".into(),
            country: "Japan".into(),
            city: None,
            point: Some(Point {
                latitude: 35.0,
                longitude: 139.0,
            }),
        },
    ];
    let observations: Vec<_> = ["8.8.8.8:443", "1.1.1.1:443"]
        .iter()
        .enumerate()
        .map(|(index, address)| Observation {
            id: ObservationId(index as u64 + 1),
            tuple: Tuple {
                local: Endpoint::new("127.0.0.1:40000".parse().unwrap()),
                remote: Endpoint::new(address.parse().unwrap()),
            },
            life: Life::Tcp,
            introduced: Duration::from_secs(10),
            bytes: if index == 0 {
                Bytes {
                    received: 1_000_000,
                    sent: 400_000,
                }
            } else {
                Bytes::default()
            },
            rates: Some(Rates {
                received: if index == 0 { 500_000.0 } else { 0.0 },
                sent: if index == 0 { 200_000.0 } else { 0.0 },
            }),
        })
        .collect();
    let mut viewport = Viewport::default();
    viewport.resize(640.0, 360.0);
    let mut model = Model::arrange(
        &world,
        observations
            .iter()
            .zip(&locations)
            .map(|(observation, location)| Located {
                observation,
                location: Some(location),
            }),
        true,
        0.0,
        viewport.scale,
    );
    model.sampled = Duration::from_secs(10);
    let model = Arc::new(model);
    let mut prepared = Prepared {
        note: Arc::from(""),
        usage: None,
        help: None,
        hint: Arc::from(""),
        viewport,
        world: Some(world),
        model,
        origin: Some(Point {
            latitude: 0.0,
            longitude: 0.0,
        }),
        now: Duration::from_secs(10),
        highlight: Some(Highlight {
            bright: Duration::from_secs(1),
            fade: Duration::from_secs(2),
        }),
        pointed: None,
        appearance: Appearance::default(),
        speeds: crate::map::Speeds::default(),
        rest: None,
        dots: None,
        revision: 0,
    };
    let settled = |renderer: &mut Renderer, prepared: &Prepared| {
        settle(renderer, window.0, prepared, 640, 360, 96)
    };
    assert!(
        matches!(settled(&mut renderer, &prepared), Frame::After(delay) if delay == Duration::from_secs(1)),
        "A mark that will fade must schedule the end of its bright time"
    );
    prepared.appearance.animations = false;
    assert!(
        matches!(settled(&mut renderer, &prepared), Frame::After(delay) if delay == Duration::from_secs(3)),
        "Reduced motion should use the capture-clock removal deadline"
    );
    // Each flip buffer must contain the current appearance before readback.
    prepared.appearance.palette =
        crate::map::Palette::new(true, crate::map::palette::argb(0xff99ebff));
    settled(&mut renderer, &prepared);
    settled(&mut renderer, &prepared);
    assert_eq!(
        pixel(&renderer, 0, 0),
        [44, 44, 44],
        "Source Dark background"
    );
    prepared.appearance.palette = crate::map::Palette::default();
    settled(&mut renderer, &prepared);
    settled(&mut renderer, &prepared);
    assert_eq!(
        pixel(&renderer, 0, 0),
        [255, 255, 255],
        "Source Light background"
    );

    // One place shows one light in ink, whatever its connections transfer.
    let original = Arc::clone(&prepared.model);
    let original_palette = prepared.appearance.palette;
    let original_origin = prepared.origin.take();
    let mixed: Vec<_> = [
        Some(Rates {
            received: 4.0,
            sent: 1.0,
        }),
        Some(Rates {
            received: 1.0,
            sent: 4.0,
        }),
        None,
    ]
    .into_iter()
    .enumerate()
    .map(|(index, rates)| {
        let mut observation = observations[0].clone();
        observation.id = ObservationId(index as u64 + 10);
        observation.rates = rates;
        observation
    })
    .collect();
    prepared.model = Arc::new(Model::arrange(
        prepared.world.as_ref().unwrap(),
        mixed.iter().map(|observation| Located {
            observation,
            location: Some(&locations[0]),
        }),
        true,
        0.0,
        viewport.scale,
    ));
    let color = |r, g, b| D2D1_COLOR_F { r, g, b, a: 1.0 };
    prepared.appearance.palette.download = color(1.0, 0.0, 0.0);
    prepared.appearance.palette.upload = color(0.0, 1.0, 0.0);
    prepared.appearance.palette.ink = color(0.0, 0.0, 1.0);
    settled(&mut renderer, &prepared);
    settled(&mut renderer, &prepared);
    let position = viewport.screen(locations[0].point.unwrap());
    let [blue, green, red] = pixel(&renderer, position.X as u32, position.Y as u32);
    assert!(blue > 200 && green < 80 && red < 80);
    prepared.appearance.contrast = Some((color(0.0, 0.0, 0.0), color(1.0, 1.0, 1.0)));
    settled(&mut renderer, &prepared);
    settled(&mut renderer, &prepared);
    assert!(lit(&renderer, position, 1.0));
    prepared.appearance.contrast = None;
    prepared.appearance.palette = original_palette;
    prepared.origin = original_origin;
    prepared.model = original;

    let city_model = Arc::clone(&prepared.model);
    let origin = prepared.origin.take();
    let country_model = |observations: &[Observation]| {
        Arc::new(Model::arrange(
            prepared.world.as_ref().unwrap(),
            observations
                .iter()
                .zip(&locations)
                .map(|(observation, location)| Located {
                    observation,
                    location: Some(location),
                }),
            false,
            0.0,
            viewport.scale,
        ))
    };
    prepared.model = country_model(&observations);
    settled(&mut renderer, &prepared);
    settled(&mut renderer, &prepared);
    let interior = viewport.screen(Point {
        latitude: 38.0,
        longitude: -116.0,
    });
    let active = pixel(&renderer, interior.X as u32, interior.Y as u32);
    let idle: Vec<_> = observations
        .iter()
        .cloned()
        .map(|mut row| {
            row.rates = Some(Rates {
                received: 0.0,
                sent: 0.0,
            });
            row
        })
        .collect();
    prepared.model = country_model(&idle);
    settled(&mut renderer, &prepared);
    settled(&mut renderer, &prepared);
    let bright = pixel(&renderer, interior.X as u32, interior.Y as u32);
    assert_ne!(
        active, bright,
        "Measured activity must change estimated-country shading"
    );
    prepared.now = Duration::from_secs(14);
    assert!(matches!(settled(&mut renderer, &prepared), Frame::Idle));
    settled(&mut renderer, &prepared);
    assert_ne!(
        bright,
        pixel(&renderer, interior.X as u32, interior.Y as u32),
        "An idle country highlight must disappear at its deadline"
    );
    prepared.model = city_model;
    prepared.origin = origin;
    prepared.now = Duration::from_secs(10);

    // While dots move, a place that leaves the map fades with its line.
    prepared.appearance.animations = true;
    prepared.dots = Some(crate::map::DotSpeed::Medium);
    let place = viewport.screen(locations[0].point.unwrap());
    let brightness_after = |renderer: &mut Renderer, prepared: &mut Prepared, frames| {
        for _ in 0..frames {
            prepared.now += Duration::from_millis(50);
            settled(renderer, prepared);
        }
        let channels = pixel(renderer, place.X as u32, place.Y as u32);
        channels.into_iter().map(i32::from).sum::<i32>()
    };
    let shown = brightness_after(&mut renderer, &mut prepared, 30);
    prepared.model = Arc::new(Model::arrange(
        prepared.world.as_ref().unwrap(),
        [Located {
            observation: &observations[1],
            location: Some(&locations[1]),
        }],
        true,
        0.0,
        viewport.scale,
    ));
    let halfway = brightness_after(&mut renderer, &mut prepared, 10);
    let gone = brightness_after(&mut renderer, &mut prepared, 20);
    assert!(
        shown + 50 < halfway && halfway + 50 < gone,
        "A place must fade from {shown} to {gone}, not show {halfway}"
    );
    prepared.appearance.animations = false;
    prepared.dots = None;
    let mut counted = Model::arrange(
        prepared.world.as_ref().unwrap(),
        observations
            .iter()
            .zip(&locations)
            .map(|(observation, location)| Located {
                observation,
                location: Some(location),
            }),
        true,
        0.0,
        viewport.scale,
    );
    counted.sampled = Duration::from_secs(10);
    counted.traffic = Some(crate::map::Traffic {
        connections: 48,
        countries: 13,
    });
    prepared.model = Arc::new(counted);
    prepared.now = Duration::from_secs(10);
    prepared.speeds.rates = Some(Rates {
        received: 1024.0 * 1024.0,
        sent: 512.0 * 1024.0,
    });
    prepared.usage = Some(crate::map::Usage {
        pc: 0.12,
        netmap: 0.034,
    });
    prepared.help = Some(crate::map::Help::Moving);
    for corner in [
        crate::map::SpeedCorner::Top,
        crate::map::SpeedCorner::Bottom,
    ] {
        prepared.speeds.corner = corner;
        settled(&mut renderer, &prepared);
    }
    prepared.appearance.contrast = Some((
        D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        },
        D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        },
    ));
    assert!(
        matches!(settled(&mut renderer, &prepared), Frame::After(delay) if delay == Duration::from_secs(3))
    );
    // Present rotates the two-buffer flip chain. Warm both buffers before
    // reading the current target, which may already be the next back buffer.
    settled(&mut renderer, &prepared);
    assert_eq!(
        pixel(&renderer, 0, 0),
        [0, 0, 0],
        "High Contrast must use the supplied system background"
    );
    let expired = prepared
        .model
        .destinations
        .iter()
        .find(|destination| {
            let group = &prepared.model.groups[destination.landing.group];
            group.location.code.as_ref() == "JP"
        })
        .unwrap();
    let position = prepared.viewport.screen(expired.landing.point);
    prepared.pointed = Some(expired.landing.key.clone());
    prepared.now = Duration::from_secs(14);
    assert!(
        matches!(settled(&mut renderer, &prepared), Frame::Idle),
        "A pointed, expired idle mark cannot keep a static animation timer alive"
    );
    assert!(
        renderer.hit(&prepared.viewport, position).is_none(),
        "Expired marks must leave hit testing even while pointed"
    );

    // A second target shares the device/context while retaining its own extent
    // and physical-pixel DPI. First use equal DIP extents for shared map detail.
    let context = live(&renderer).device.context.clone();
    let factory = live(&renderer).device.factory.clone();
    renderer.attach(second.0).unwrap();
    settle(&mut renderer, second.0, &prepared, 960, 540, 144);
    settle(&mut renderer, second.0, &prepared, 960, 540, 144);
    assert_eq!(live(&renderer).targets.len(), 2);
    assert_eq!(live(&renderer).device.context, context);
    assert_eq!(live(&renderer).device.factory, factory);
    assert_eq!(pixel(&renderer, 0, 0), [0, 0, 0]);
    let active = prepared.viewport.screen(locations[0].point.unwrap());
    assert!(lit(&renderer, active, 1.5));

    // Resizing one target cannot replace the other's chain or render caches.
    prepared
        .viewport
        .resize(1280.0 * 96.0 / 144.0, 720.0 * 96.0 / 144.0);
    settle(&mut renderer, second.0, &prepared, 1280, 720, 144);
    settle(&mut renderer, second.0, &prepared, 1280, 720, 144);
    let active = prepared.viewport.screen(locations[0].point.unwrap());
    assert!(lit(&renderer, active, 1.5));
    prepared.viewport.resize(640.0, 360.0);
    settled(&mut renderer, &prepared);
    let active = prepared.viewport.screen(locations[0].point.unwrap());
    assert!(lit(&renderer, active, 1.0));
    assert_eq!(live(&renderer).device.context, context);

    // Retirement flushes the old flip chain before this same HWND reattaches.
    renderer.retain_targets(|target| target == window.0);
    assert_eq!(live(&renderer).targets.len(), 1);
    renderer.attach(second.0).unwrap();
    settle(&mut renderer, second.0, &prepared, 960, 540, 144);
    settle(&mut renderer, second.0, &prepared, 960, 540, 144);
    assert_eq!(live(&renderer).device.context, context);
    assert_eq!(pixel(&renderer, 0, 0), [0, 0, 0]);
    drop(context);
    drop(factory);
    renderer.retain_targets(|_| false);
    assert!(renderer.live.is_none());
    settled(&mut renderer, &prepared);
    settled(&mut renderer, &prepared);
    assert_eq!(pixel(&renderer, 0, 0), [0, 0, 0]);

    prepared.viewport.resize(1.0, 1.0);
    assert!(
        matches!(renderer.paint(&prepared, 1, 1, 96).unwrap(), Frame::Idle),
        "A temporarily undrawable view must remain valid"
    );
}
