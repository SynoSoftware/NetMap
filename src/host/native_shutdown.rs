//! Opt-in checks of the real Host close path and registered Work finalization.

use super::{
    native_support::{dispatch, failure, require, run},
    *,
};
use crate::app::work::native_shutdown::{self, Kind, Ready};
use std::time::{Duration, Instant};

const TIMER: usize = 0x4e53;

#[test]
#[ignore = "Creates owned native windows and loopback HTTP; run alone with a process watchdog"]
fn native_close_cancels_an_outstanding_http_body_read() -> Result<()> {
    run(|host| exercise(host, Kind::HttpRead))?;
    native_shutdown::verify_http_completed().map_err(|error| failure(&error.to_string()))
}

#[test]
#[ignore = "The real five-second fallback terminates this test process with exit 1; use the shutdown wrapper"]
fn native_close_initiates_five_second_fallback_for_uncooperative_work() -> Result<()> {
    run(|host| exercise(host, Kind::Uncooperative))?;
    Err(failure(
        "Uncooperative registered work did not invoke the real process fallback",
    ))
}

fn exercise(host: &Host, kind: Kind) -> Result<()> {
    let window = host.window.get();
    let result = journey(host, window, kind);
    // SAFETY: Only this fixture's timer/window are touched, on their UI thread.
    // A successful real Exit has already destroyed both; never destroy null.
    unsafe {
        if IsWindow(Some(window)).as_bool() {
            let _ = KillTimer(Some(window), TIMER);
            let cleanup = DestroyWindow(window);
            return result.and(cleanup);
        }
    }
    result
}

fn journey(host: &Host, window: HWND, kind: Kind) -> Result<()> {
    // SAFETY: Owned normal Host only. A callback-free timer bounds the ordinary
    // UI wait while readiness is polled; no worker accesses a window or UI state.
    unsafe {
        let _ = ShowWindow(window, SW_SHOWNORMAL);
        if SetTimer(Some(window), TIMER, 20, None) == 0 {
            return Err(Error::from_thread());
        }
    }
    let check =
        native_shutdown::start(&host.app, kind).map_err(|error| failure(&error.to_string()))?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(ready) = check.ready().map_err(|error| failure(&error.to_string()))? {
            let expected = matches!(
                (kind, ready),
                (Kind::HttpRead, Ready::PendingRead { bytes: 65536 })
                    | (Kind::Uncooperative, Ready::Uncooperative)
            );
            require(
                expected,
                "Registered worker reported the wrong shutdown readiness",
            )?;
            break;
        }
        require(
            Instant::now() < deadline,
            "Registered shutdown job did not become ready",
        )?;
        next_message(host, false)?;
    }

    let close_tick = native_shutdown::tick();
    native_shutdown::record(
        kind,
        "close_requested",
        &format!("\"window\":{}", window.0 as usize),
    );
    // SAFETY: Exit command to this check's exact owned main HWND. Production
    // code performs cancellation and destruction; this fixture does neither.
    unsafe {
        PostMessageW(
            Some(window),
            WM_COMMAND,
            WPARAM(usize::from(ids::IDM_EXIT)),
            LPARAM(0),
        )?;
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        // SAFETY: Query only the exact HWND owned before the close request.
        let alive = unsafe { IsWindow(Some(window)).as_bool() };
        if !alive {
            require(
                host.window.get().is_invalid(),
                "Native window died without Host detachment",
            )?;
            native_shutdown::record(
                kind,
                "window_removed",
                &format!(
                    "\"window\":{},\"close_elapsed_ms\":{}",
                    window.0 as usize,
                    native_shutdown::tick().saturating_sub(close_tick)
                ),
            );
            return Ok(());
        }
        require(
            Instant::now() < deadline,
            "Exit did not remove the owned Host HWND",
        )?;
        next_message(host, true)?;
    }
}

fn next_message(host: &Host, closing: bool) -> Result<()> {
    let mut message = MSG::default();
    // SAFETY: Ordinary UI-thread message wait, bounded by the owned timer until
    // Exit destroys it. Preserve WM_QUIT for the outer production Host loop.
    unsafe {
        let result = GetMessageW(&mut message, None, 0, 0).0;
        if result == 0 {
            PostQuitMessage(message.wParam.0 as i32);
            return require(
                closing,
                "Host retired before the pending operation was ready",
            );
        }
        if result < 0 {
            return Err(Error::from_thread());
        }
    }
    dispatch(host, &message);
    Ok(())
}
