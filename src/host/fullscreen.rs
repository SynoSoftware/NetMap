use super::*;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};

pub(super) struct Windowed {
    pub(super) placement: WINDOWPLACEMENT,
    style: i32,
    extended: i32,
    view: exploration::View,
}

impl Host {
    pub(super) fn toggle_fullscreen(&self) {
        if self.on_desktop() || self.background_requested.get() {
            return;
        }
        let active = self.fullscreen.borrow().is_some();
        let result = if active {
            self.restore_fullscreen()
        } else {
            self.enter_fullscreen()
        };
        if let Err(error) = result {
            self.fail(error);
        }
    }

    fn enter_fullscreen(&self) -> Result<()> {
        let window = self.window.get();
        if window.is_invalid() {
            return Ok(());
        }
        self.cancel_split();
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: Save plain native values before changing our own window. The
        // saved state is installed before any call can dispatch resize messages.
        unsafe {
            GetWindowPlacement(window, &mut placement)?;
            GetMonitorInfoW(
                MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            )
            .ok()?;
            let style = GetWindowLongW(window, GWL_STYLE);
            let extended = GetWindowLongW(window, GWL_EXSTYLE);
            self.fullscreen.replace(Some(Windowed {
                placement,
                style,
                extended,
                view: self.view.get(),
            }));
            SetWindowLongW(window, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW.0 as i32));
            SetWindowLongW(
                window,
                GWL_EXSTYLE,
                extended & !((WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_DLGMODALFRAME).0 as i32),
            );
            let bounds = monitor.rcMonitor;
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
        self.layout(true)
    }

    pub(super) fn restore_fullscreen(&self) -> Result<()> {
        let Some(saved) = self.fullscreen.take() else {
            return Ok(());
        };
        self.cancel_split();
        self.view.set(saved.view);
        let window = self.window.get();
        // SAFETY: No feature borrow spans native reentry. Restore the exact
        // styles/placement captured on entry without replacing an HWND or model.
        unsafe {
            SetWindowLongW(window, GWL_STYLE, saved.style);
            SetWindowLongW(window, GWL_EXSTYLE, saved.extended);
            SetWindowPlacement(window, &saved.placement)?;
            SetWindowPos(
                window,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            )?;
        }
        self.layout(true)
    }

    pub(super) fn toggle_maximize(&self) {
        let fullscreen = self.fullscreen.borrow().is_some();
        if fullscreen {
            if let Err(error) = self.restore_fullscreen() {
                self.fail(error);
            }
            return;
        }
        // SAFETY: Maximize/Restore use the standard window-manager behavior.
        unsafe {
            let window = self.window.get();
            let _ = ShowWindow(
                window,
                if IsZoomed(window).as_bool() {
                    SW_RESTORE
                } else {
                    SW_MAXIMIZE
                },
            );
        }
    }
}
