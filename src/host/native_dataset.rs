//! Real dataset transaction boundaries, and restart readers.

use super::*;
use crate::{
    app::{
        native_checks as facts,
        work::{
            native_dataset as work,
            native_shutdown::{self, Kind},
        },
    },
    geolocation::{
        Availability,
        dataset::native_checks::{Action, Control},
    },
};
use std::time::{Duration, Instant};

const TIMER: usize = 0x4e44;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Rollback,
    Fallback,
    Restart,
}
thread_local! {
    static REQUESTED: Cell<Option<Mode>> = const { Cell::new(None) };
    static HELD: RefCell<Option<Control>> = const { RefCell::new(None) };
}

pub(super) fn requested() -> bool {
    REQUESTED.get().is_some()
}
struct Scope;
impl Drop for Scope {
    fn drop(&mut self) {
        REQUESTED.set(None);
        HELD.with(|slot| slot.borrow_mut().take());
        work::clear();
    }
}

fn run(mode: Mode) -> Result<()> {
    REQUESTED.set(Some(mode));
    let _scope = Scope;
    if mode == Mode::Fallback {
        native_shutdown::observe(Kind::DatasetFallback);
    }
    facts::run()
}

#[test]
#[ignore = "Uses owned MMDB copies and real installer rollback; run with the dataset wrapper"]
fn native_dataset_reopen_failure_rolls_back_and_retry_installs() -> Result<()> {
    run(Mode::Rollback)
}
#[test]
#[ignore = "Real fallback terminates this process after replacement and before reopen; use the dataset wrapper"]
fn native_dataset_replacement_survives_host_fallback() -> Result<()> {
    run(Mode::Fallback)?;
    Err(failure(
        "Held real dataset install did not reach process fallback",
    ))
}
#[test]
#[ignore = "Reads an interrupted owned profile and its flushed backup; use the dataset wrapper"]
fn native_dataset_restart_reads_replacement_and_recoverable_backup() -> Result<()> {
    run(Mode::Restart)
}

pub(super) fn exercise(host: &Host) -> Result<()> {
    let result = journey(host);
    let window = host.window.get();
    if !window.is_invalid() {
        // SAFETY: Retire only this owned Host timer.
        unsafe {
            let _ = KillTimer(Some(window), TIMER);
        }
    }
    if result.is_err() {
        HELD.with(|slot| slot.borrow_mut().take());
    }
    if window.is_invalid() {
        return result;
    }
    // SAFETY: Destroy only this fixture's still-live ordinary Host. Fallback
    // success already used production Exit and retains its install gate.
    let cleanup = unsafe { DestroyWindow(window) };
    result.and(cleanup)
}

fn journey(host: &Host) -> Result<()> {
    let mode = REQUESTED
        .get()
        .ok_or_else(|| failure("Dataset check was not requested"))?;
    // SAFETY: Callback-free owned timer bounds each native message wait.
    if unsafe { SetTimer(Some(host.window.get()), TIMER, 20, None) } == 0 {
        return Err(Error::from_thread());
    }
    let initial = read(host, work::Read::Load)?;
    usable(&initial)?;
    match mode {
        Mode::Rollback => rollback(host, initial),
        Mode::Fallback => fallback(host, initial.report.version),
        Mode::Restart => {
            require(
                initial
                    .city
                    .as_ref()
                    .is_some_and(|path| path.ends_with("city.mmdb")),
                "Restart did not first open the actual replaced canonical file",
            )?;
            let recovered = read(host, work::Read::Withdraw)?;
            usable(&recovered)?;
            require(
                recovered.location == initial.location
                    && recovered.report.version > initial.report.version
                    && recovered.city.as_ref().is_some_and(|path| {
                        path.extension()
                            .is_some_and(|extension| extension == "backup")
                    }),
                "Restart did not recover the flushed old backup after canonical withdrawal",
            )?;
            println!(
                "NETMAP_DATASET {{\"event\":\"restart_verified\",\"canonical_version\":{},\"backup_version\":{},\"same_lookup\":true,\"backup_reader\":true}}",
                initial.report.version, recovered.report.version
            );
            Ok(())
        }
    }
}

fn rollback(host: &Host, initial: work::Readback) -> Result<()> {
    let mut gate = work::arm(Some(Action::FailReopen))
        .map_err(native)?
        .ok_or_else(|| failure("Reopen-failure gate was not armed"))?;
    host.app.download_city();
    let checkpoint = wait_for(host, || gate.checkpoint().map_err(native))?;
    require(
        checkpoint.displaced.is_some()
            && checkpoint.target.ends_with("city.mmdb")
            && checkpoint
                .backup
                .extension()
                .is_some_and(|extension| extension == "backup"),
        "Real replacement did not reach its owned reopen-failure boundary",
    )?;
    gate.release();
    finish_city(host)?;
    require(
        facts::city_failed(&host.app),
        "Missing target did not produce the actual installer reopen error",
    )?;
    let restored = read(host, work::Read::Current)?;
    usable(&restored)?;
    require(
        restored.report.version == initial.report.version && restored.location == initial.location,
        "Failed reopen changed version or lost the previous usable lookup",
    )?;
    work::arm(None).map_err(native)?;
    host.app.download_city();
    finish_city(host)?;
    let retried = read(host, work::Read::Current)?;
    usable(&retried)?;
    require(
        !facts::city_failed(&host.app)
            && retried.report.version == initial.report.version + 1
            && retried.location == initial.location,
        "Real retry failed to install/reopen and advance the dataset version",
    )?;
    println!(
        "NETMAP_DATASET {{\"event\":\"rollback_retry_verified\",\"before_version\":{},\"rollback_version\":{},\"retry_version\":{},\"same_lookup\":true,\"actual_reopen_error\":true}}",
        initial.report.version, restored.report.version, retried.report.version
    );
    Ok(())
}

fn fallback(host: &Host, version: u64) -> Result<()> {
    let gate = work::arm(Some(Action::Hold))
        .map_err(native)?
        .ok_or_else(|| failure("Installer fallback gate was not armed"))?;
    host.app.download_city();
    let checkpoint = wait_for(host, || gate.checkpoint().map_err(native))?;
    require(
        checkpoint.displaced.is_none()
            && checkpoint.target.ends_with("city.mmdb")
            && facts::location_report(&host.app)
                .is_some_and(|report| matches!(report.cities, Availability::Ready { .. })),
        "Actual replacement boundary lost its previous ready report",
    )?;
    HELD.with(|slot| *slot.borrow_mut() = Some(gate));
    native_shutdown::record(
        Kind::DatasetFallback,
        "dataset_replaced_before_reopen",
        &format!(
            "\"previous_version\":{version},\"backup_flushed\":true,\"gate_maximum_ms\":15000,\"boundary_tick_ms\":{}",
            checkpoint.at
        ),
    );
    let window = host.window.get();
    let since = native_shutdown::tick();
    native_shutdown::record(
        Kind::DatasetFallback,
        "close_requested",
        &format!("\"window\":{}", window.0 as usize),
    );
    // SAFETY: Ends only the exact owned ordinary Host using its actual handler.
    unsafe {
        PostMessageW(
            Some(window),
            WM_COMMAND,
            WPARAM(usize::from(ids::IDM_EXIT)),
            LPARAM(0),
        )?;
    }
    wait_for(host, || {
        // SAFETY: Native lifetime query of the exact HWND captured before close.
        let alive = unsafe { IsWindow(Some(window)).as_bool() };
        Ok((!alive).then_some(()))
    })?;
    require(
        host.window.get().is_invalid(),
        "Real Host close did not detach its native handle",
    )?;
    native_shutdown::record(
        Kind::DatasetFallback,
        "window_removed",
        &format!(
            "\"window\":{},\"close_elapsed_ms\":{}",
            window.0 as usize,
            native_shutdown::tick().saturating_sub(since)
        ),
    );
    native_shutdown::record(Kind::DatasetFallback, "dataset_held_through_finish", "");
    Ok(())
}

fn read(host: &Host, action: work::Read) -> Result<work::Readback> {
    let reading = work::read(&host.app, action).map_err(native)?;
    let mut result = None;
    wait_for(host, || {
        if result.is_none() {
            result = reading.ready().map_err(native)?;
        }
        if result.as_ref().is_some_and(|readback| {
            facts::location_report(&host.app)
                .is_some_and(|report| report.version == readback.report.version)
        }) {
            return Ok(result.take());
        }
        Ok(None)
    })
}

fn usable(read: &work::Readback) -> Result<()> {
    require(
        matches!(read.report.cities, Availability::Ready { .. })
            && read
                .location
                .as_ref()
                .is_some_and(|location| location.point.is_some()),
        "Actual local reader/report did not provide a usable city lookup",
    )
}

fn finish_city(host: &Host) -> Result<()> {
    wait_for(host, || Ok(host.app.can_download_city().then_some(())))
}

fn wait_for<T>(host: &Host, mut ready: impl FnMut() -> Result<Option<T>>) -> Result<T> {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(result) = ready()? {
            return Ok(result);
        }
        require(
            Instant::now() < deadline,
            "Registered dataset operation exceeded its native observation bound",
        )?;
        let mut message = MSG::default();
        // SAFETY: Preserve ordinary UI-thread dispatch while workers own all
        // disk/reader waits. The owned timer wakes this bounded observation loop.
        unsafe {
            let result = GetMessageW(&mut message, None, 0, 0).0;
            if result <= 0 {
                if result == 0 {
                    PostQuitMessage(message.wParam.0 as i32);
                }
                return Err(failure("Host retired during dataset observation"));
            }
            if !host.navigation_key(&message)
                && !IsDialogMessageW(host.window.get(), &message).as_bool()
            {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

fn native(error: std::io::Error) -> Error {
    failure(&error.to_string())
}
fn failure(reason: &str) -> Error {
    Error::new(E_FAIL, reason)
}
fn require(value: bool, reason: &str) -> Result<()> {
    if value { Ok(()) } else { Err(failure(reason)) }
}
