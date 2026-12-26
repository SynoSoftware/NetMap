use std::{
    os::windows::io::{FromRawHandle, OwnedHandle},
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{E_FAIL, ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM},
        System::Threading::CreateMutexW,
        UI::WindowsAndMessaging::{
            AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, SMTO_ABORTIFHUNG,
            SendMessageTimeoutW, WM_APP,
        },
    },
    core::{Error, PCWSTR, Result, w},
};

/// Keeps NetMap the only one with a map in this sign-in session.
pub struct Instance(#[expect(dead_code, reason = "Its life is what counts")] OwnedHandle);

/// Asks a running NetMap to open its map. It answers 1, or 0 while it closes.
pub(super) const OPEN_REQUEST: u32 = WM_APP + 9;

/// Nothing when NetMap already runs. When the person started this one to see the
/// map, the other one then opens it.
pub fn claim(open: bool) -> Result<Option<Instance>> {
    // An earlier NetMap ends its work for some seconds after its window is gone.
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Some(instance) = first() {
            return Ok(Some(instance));
        }
        if !open || open_running() {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err(Error::new(
        E_FAIL,
        "NetMap is already running, but it doesn't respond.\nTry again in a few seconds.",
    ))
}

fn first() -> Option<Instance> {
    // SAFETY: The name is static. The new handle has this one owner. The last
    // error is read before any other call on this thread.
    unsafe {
        let mutex = CreateMutexW(None, false, w!(r"Local\NetMap.Window")).ok()?;
        let earlier = GetLastError() == ERROR_ALREADY_EXISTS;
        let mutex = OwnedHandle::from_raw_handle(mutex.0);
        (!earlier).then_some(Instance(mutex))
    }
}

fn open_running() -> bool {
    // SAFETY: These calls only name another process's window, and the output
    // outlives the bounded wait. NetMap takes the front that this process gives up.
    unsafe {
        let Ok(window) = FindWindowW(w!("NetMap.Window"), PCWSTR::null()) else {
            return false;
        };
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        let _ = AllowSetForegroundWindow(process);
        let mut answer = 0;
        SendMessageTimeoutW(
            window,
            OPEN_REQUEST,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            2000,
            Some(&mut answer),
        );
        answer == 1
    }
}
