use super::*;

#[derive(Clone, Copy)]
pub(super) struct Windowed {
    pub(super) placement: WINDOWPLACEMENT,
    /// The window that the person used before this one covered the screen.
    pub(super) front: HWND,
    style: i32,
    extended: i32,
}

impl Host {
    /// Covers `bounds` with the window, which stays hidden until its caller
    /// shows it.
    pub(super) fn enter_fullscreen(&self, bounds: RECT) -> Result<()> {
        let window = self.window.get();
        if window.is_invalid() {
            return Ok(());
        }
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        // SAFETY: Save plain native values before changing our own window. The
        // saved state is installed before any call can dispatch resize messages.
        unsafe {
            GetWindowPlacement(window, &mut placement)?;
            let front = GetForegroundWindow();
            if !self.window_open() {
                placement.showCmd = SW_HIDE.0 as u32;
            } else if IsIconic(window).as_bool() {
                // A minimized window could not cover the screen.
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            } else if placement.showCmd == SW_SHOWNORMAL.0 as u32 {
                // The person can have turned to another program by then.
                placement.showCmd = SW_SHOWNOACTIVATE.0 as u32;
            }
            let _ = ShowWindow(window, SW_HIDE);
            let style = GetWindowLongW(window, GWL_STYLE);
            let extended = GetWindowLongW(window, GWL_EXSTYLE);
            self.fullscreen.replace(Some(Windowed {
                placement,
                front,
                style,
                extended,
            }));
            SetWindowLongW(window, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW.0 as i32));
            SetWindowLongW(
                window,
                GWL_EXSTYLE,
                extended & !((WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_DLGMODALFRAME).0 as i32),
            );
            if let Err(error) = SetWindowPos(
                window,
                None,
                bounds.left,
                bounds.top,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            ) {
                let _ = self.restore_fullscreen();
                return Err(error);
            }
        }
        self.layout_window()
    }

    pub(super) fn restore_fullscreen(&self) -> Result<()> {
        let Some(saved) = *self.fullscreen.borrow() else {
            return Ok(());
        };
        let window = self.window.get();
        // SAFETY: No feature borrow spans native reentry. Restore the exact
        // styles/placement captured on entry without replacing an HWND or model.
        // The saved state stays until then: a move between screens must not
        // rescale either size.
        let restored = unsafe {
            let _ = ShowWindow(window, SW_HIDE);
            SetWindowLongW(window, GWL_STYLE, saved.style);
            SetWindowLongW(window, GWL_EXSTYLE, saved.extended);
            SetWindowPlacement(window, &saved.placement).and_then(|_| {
                SetWindowPos(
                    window,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                )
            })
        };
        self.fullscreen.take();
        restored?;
        self.layout()
    }
}
