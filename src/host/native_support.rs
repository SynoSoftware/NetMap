//! What the native checks of the window share, absent from product builds.

use super::*;

type Check = fn(&Host) -> Result<()>;

thread_local! { static REQUESTED: Cell<Option<Check>> = const { Cell::new(None) }; }

/// Runs NetMap's window with `check` in place of its ordinary work.
pub(super) fn run(check: Check) -> Result<()> {
    struct Scope;
    impl Drop for Scope {
        fn drop(&mut self) {
            REQUESTED.set(None);
        }
    }
    REQUESTED.set(Some(check));
    let _scope = Scope;
    crate::app::native_checks::run()
}

/// Runs the check that this test process asked for, if any.
pub(super) fn requested(host: &Host) -> Option<Result<()>> {
    REQUESTED.get().map(|check| check(host))
}

/// Handles one message in the order of the ordinary message loop.
pub(super) fn dispatch(host: &Host, message: &MSG) {
    // SAFETY: The message comes from this UI thread's own queue.
    unsafe {
        if !host.navigation_key(message) {
            let _ = TranslateMessage(message);
            DispatchMessageW(message);
        }
    }
}

/// Waits for one message and handles it. The timer of the check bounds the wait.
pub(super) fn next(host: &Host) -> Result<()> {
    let mut message = MSG::default();
    // SAFETY: Reads this UI thread's own queue, and keeps WM_QUIT for the
    // ordinary message loop.
    unsafe {
        let result = GetMessageW(&mut message, None, 0, 0).0;
        if result <= 0 {
            if result == 0 {
                PostQuitMessage(message.wParam.0 as i32);
            }
            return Err(failure("The window ended before the check did"));
        }
    }
    dispatch(host, &message);
    Ok(())
}

/// Handles the messages that wait now.
pub(super) fn pump(host: &Host) -> Result<()> {
    for _ in 0..512 {
        let mut message = MSG::default();
        // SAFETY: As in `next`.
        unsafe {
            if !PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                return Ok(());
            }
            if message.message == WM_QUIT {
                PostQuitMessage(message.wParam.0 as i32);
                return Err(failure("The window ended before the check did"));
            }
        }
        dispatch(host, &message);
    }
    Err(failure("The message queue did not become empty"))
}

pub(super) fn require(value: bool, reason: &str) -> Result<()> {
    if value { Ok(()) } else { Err(failure(reason)) }
}

pub(super) fn failure(reason: &str) -> Error {
    Error::new(E_FAIL, reason)
}
