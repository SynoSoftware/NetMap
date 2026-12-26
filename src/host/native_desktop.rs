//! Real Desktop discovery, preference saves and hosting race regression.

use super::{
    native_support::{failure, next, pump, require, run},
    *,
};
use crate::{
    app::{native_checks as facts, work::native_desktop as discovery},
    map::{Command, Direction, viewport::Viewport},
};
use std::time::{Duration, Instant};

const TIMER: usize = 0x4e44;
thread_local! { static TICKS: Cell<u32> = const { Cell::new(0) }; }

#[test]
#[ignore = "Uses real Explorer discovery and owned-map attachment with isolated preference saves; run alone with a process watchdog"]
fn native_desktop_disable_and_recovery_preserve_current_intent() -> Result<()> {
    run(exercise)
}

fn exercise(host: &Host) -> Result<()> {
    let result = journey(host);
    // Take the owned map off the desktop before destroying the main HWND, also
    // on failure. No Explorer window is destroyed and no worker is joined here.
    host.leave_desktop();
    // SAFETY: All fixture gates have dropped before cleanup of our timer/HWND.
    let cleanup = unsafe {
        let _ = KillTimer(Some(host.window.get()), TIMER);
        DestroyWindow(host.window.get())
    };
    result.and(cleanup)
}

fn journey(host: &Host) -> Result<()> {
    // SAFETY: Only the owned main HWND is shown. The timer keeps the ordinary
    // message pump bounded while discovery workers wait at their gate, and its
    // callback only counts.
    unsafe {
        let _ = ShowWindow(host.window.get(), SW_SHOWNORMAL);
        if SetTimer(Some(host.window.get()), TIMER, 20, Some(tick)) == 0 {
            return Err(Error::from_thread());
        }
    }
    let snapshot = facts::facts(&host.app, facts::observations(), 100, 1);
    let _model = facts::scene(&host.app, &snapshot, false);
    pump(host)?;
    for _ in 0..32 {
        if host.app.map.viewport().zoom == 128.0 {
            break;
        }
        host.navigate(Command::ZoomIn);
    }
    host.navigate(Command::Pan(Direction::Right));
    let viewport = host.app.map.viewport();
    require(
        viewport.zoom == 128.0 && !viewport.fitted(),
        "Desktop continuity requires a real 128x non-fitted view",
    )?;
    let map = host.map_window.get();
    normal(host, map, viewport)?;

    let disabled_gate = discovery::arm_next().map_err(native_error)?;
    command(host, ids::IDM_DESKTOP)?;
    let disabled = ready(host, &disabled_gate)?;
    require(
        saved(host, true),
        "Enable Desktop did not save before its discovery",
    )?;
    heartbeat(host)?;
    command(host, ids::IDM_DESKTOP)?;
    wait(
        host,
        "Disabling Desktop did not finish its actual preference save",
        || Ok(saved(host, false)),
    )?;
    disabled_gate.release().map_err(native_error)?;
    wait(
        host,
        "Disabled discovery worker did not finish its ordinary reply",
        || Ok(disabled_gate.passed() && discovery::discovery_finished(&host.app)),
    )?;
    // The worker posts before returning. Drain its actual Endpoint reply and
    // Host refresh before treating an unchanged parent as rejection evidence.
    pump(host)?;
    normal(host, map, viewport)?;
    println!(
        "NETMAP_DESKTOP_CASE {{\"phase\":\"disabled\",\"id\":{},\"monitors\":{},\"map\":{},\"parent\":{},\"zoom\":{},\"ticks\":{}}}",
        disabled.id,
        disabled.monitors,
        map.0 as usize,
        host.window.get().0 as usize,
        viewport.zoom,
        TICKS.get()
    );
    drop(disabled_gate);

    // A new gated worker is positive proof that the disabled reply completed
    // Application's Discovery lifecycle rather than merely failing to attach.
    let obsolete_gate = discovery::arm_next().map_err(native_error)?;
    command(host, ids::IDM_DESKTOP)?;
    let obsolete = ready(host, &obsolete_gate)?;
    require(
        obsolete.id > disabled.id && saved(host, true),
        "Re-enable did not start a fresh actual discovery",
    )?;
    host.recover_desktop();
    for _ in 0..2 {
        // SAFETY: Deliver only a numeric notification to our owned Host. The
        // handler rediscovers current monitors; no OS topology is changed.
        unsafe {
            SendMessageW(host.window.get(), WM_DISPLAYCHANGE, None, None);
        }
    }
    heartbeat(host)?;
    require(
        !host.on_desktop() && parent(map)? == host.window.get(),
        "Held obsolete discovery attached before delivery",
    )?;
    let current_gate = discovery::arm_next().map_err(native_error)?;
    obsolete_gate.release().map_err(native_error)?;
    let current = ready(host, &current_gate)?;
    require(
        obsolete_gate.passed()
            && current.id == obsolete.id + 1
            && !host.on_desktop()
            && parent(map)? == host.window.get(),
        "Obsolete result published or repeated recovery did not coalesce a fresh job",
    )?;
    continuity(host.app.map.viewport(), viewport)?;
    println!(
        "NETMAP_DESKTOP_CASE {{\"phase\":\"coalesced\",\"obsolete_id\":{},\"current_id\":{},\"recoveries\":3,\"monitors\":{},\"map\":{},\"parent\":{},\"zoom\":{},\"ticks\":{}}}",
        obsolete.id,
        current.id,
        current.monitors,
        map.0 as usize,
        host.window.get().0 as usize,
        viewport.zoom,
        TICKS.get()
    );
    drop(obsolete_gate);
    heartbeat(host)?;
    current_gate.release().map_err(native_error)?;
    wait(host, "Current real Desktop result did not attach", || {
        Ok(current_gate.passed() && host.on_desktop())
    })?;
    let valid = host
        .desktops
        .borrow()
        .first()
        .is_some_and(desktop::Attached::valid);
    let desktop = host
        .desktop_windows()
        .first()
        .copied()
        .ok_or_else(|| failure("The desktop has no map window"))?;
    let attached_parent = parent(desktop)?;
    // The window stays open, and both show the same map.
    normal_window(host, map)?;
    require(
        valid && attached_parent != host.window.get() && class(attached_parent)? == "WorkerW",
        "Current result did not establish the real owned-map/Explorer attachment",
    )?;
    continuity(host.app.map.viewport(), viewport)?;
    println!(
        "NETMAP_DESKTOP_CASE {{\"phase\":\"attached\",\"id\":{},\"monitors\":{},\"map\":{},\"parent\":{},\"zoom\":{},\"ticks\":{}}}",
        current.id,
        current.monitors,
        desktop.0 as usize,
        attached_parent.0 as usize,
        host.app.map.viewport().zoom,
        TICKS.get()
    );
    drop(current_gate);

    // Explorer takes our window with it when it replaces the one behind its icons.
    // SAFETY: Destroys only the map's own window, with no borrow held.
    unsafe { DestroyWindow(desktop) }?;
    host.refresh_sight();
    require(!host.on_desktop(), "A lost desktop map still counted")?;
    wait(host, "A lost desktop map did not come back", || {
        Ok(host.on_desktop())
    })?;
    let desktop = host
        .desktop_windows()
        .first()
        .copied()
        .ok_or_else(|| failure("The desktop has no new map window"))?;

    // The window closes and opens, and the desktop keeps its map.
    host.close_map();
    pump(host)?;
    require(
        !host.window_open() && host.desktop_windows() == [desktop],
        "Closing the window took the map off the desktop",
    )?;
    host.move_map();
    require(
        host.moving() && host.desktop_windows() == [desktop],
        "Moving the map took it off the desktop",
    )?;
    host.end_moving();
    require(
        !host.moving() && !host.window_open(),
        "The end of a move opened the window",
    )?;
    host.open_map();
    pump(host)?;
    normal_window(host, map)?;
    host.move_map();
    host.end_moving();
    pump(host)?;
    normal_window(host, map)?;
    require(
        host.desktop_windows() == [desktop],
        "Opening the window took the map off the desktop",
    )?;
    continuity(host.app.map.viewport(), viewport)?;

    command(host, ids::IDM_DESKTOP)?;
    wait(
        host,
        "Final Desktop disable did not save and take the map off the desktop",
        || Ok(saved(host, false) && !host.on_desktop()),
    )?;
    normal(host, map, viewport)?;
    heartbeat(host)?;
    println!(
        "NETMAP_DESKTOP_CASE {{\"phase\":\"restored\",\"desktop\":false,\"map\":{},\"parent\":{},\"zoom\":{},\"ticks\":{}}}",
        map.0 as usize,
        host.window.get().0 as usize,
        host.app.map.viewport().zoom,
        TICKS.get()
    );
    Ok(())
}

fn ready(host: &Host, gate: &discovery::Gate) -> Result<discovery::Ready> {
    let mut result = None;
    wait(
        host,
        "Real Desktop discovery did not reach its bounded reply gate",
        || {
            if let Some(ready) = gate.ready() {
                result = Some(ready);
            }
            Ok(result.is_some())
        },
    )?;
    let ready = result.ok_or_else(|| failure("Discovery readiness missing"))?;
    if let Some(error) = &ready.error {
        return Err(failure(&format!(
            "Actual Explorer discovery unavailable; acceptance incomplete: {error}"
        )));
    }
    require(
        ready.id != 0 && ready.monitors > 0,
        "Actual discovery did not include connected monitors",
    )?;
    Ok(ready)
}

fn saved(host: &Host, desktop: bool) -> bool {
    let preferences = host.app.preferences();
    preferences.committed.desktop == desktop && preferences.chosen() == preferences.committed
}

fn normal(host: &Host, map: HWND, viewport: Viewport) -> Result<()> {
    normal_window(host, map)?;
    require(!host.on_desktop(), "Disabled Desktop did not stay off")?;
    continuity(host.app.map.viewport(), viewport)
}

fn normal_window(host: &Host, map: HWND) -> Result<()> {
    require(
        host.map_window.get() == map && parent(map)? == host.window.get() && host.window_open(),
        "The open window did not keep its map",
    )
}

fn continuity(current: Viewport, previous: Viewport) -> Result<()> {
    let current_centre = current.geographic_center();
    let previous_centre = previous.geographic_center();
    require(
        current.zoom == previous.zoom
            && current.meridian == previous.meridian
            && (current_centre.latitude - previous_centre.latitude).abs() < 0.0001
            && (current_centre.longitude - previous_centre.longitude).abs() < 0.0001,
        "Desktop transition reset the high-zoom geographic view",
    )
}

fn parent(map: HWND) -> Result<HWND> {
    // SAFETY: Map is the same live HWND owned by this fixture's UI thread.
    unsafe { GetParent(map) }
}

fn class(window: HWND) -> Result<String> {
    let mut buffer = [0u16; 256];
    // SAFETY: Non-messaging metadata query of the discovered parent HWND.
    let length = unsafe { GetClassNameW(window, &mut buffer) };
    require(length > 0, "Attached parent class unavailable")?;
    Ok(String::from_utf16_lossy(&buffer[..length as usize]))
}

fn command(host: &Host, id: u16) -> Result<()> {
    // SAFETY: Numeric command through the actual owned Host menu routing path.
    unsafe {
        SendMessageW(
            host.window.get(),
            WM_COMMAND,
            Some(WPARAM(id as usize)),
            None,
        );
    }
    pump(host)
}

unsafe extern "system" fn tick(_: HWND, _: u32, _: usize, _: u32) {
    TICKS.set(TICKS.get() + 1);
}

fn heartbeat(host: &Host) -> Result<()> {
    let before = TICKS.get();
    wait(
        host,
        "Native UI timer did not dispatch while discovery was held",
        || Ok(TICKS.get() > before),
    )
}

fn wait(host: &Host, reason: &str, mut ready: impl FnMut() -> Result<bool>) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        pump(host)?;
        if ready()? {
            return Ok(());
        }
        require(Instant::now() < deadline, reason)?;
        next(host)?;
    }
}

fn native_error(error: std::io::Error) -> Error {
    failure(&error.to_string())
}
