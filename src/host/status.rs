use super::*;
use crate::app::status::{Capture, Progress};
use windows::Win32::{
    Foundation::{POINT, SIZE},
    Graphics::Gdi::{GetDC, GetTextExtentPoint32W, MapWindowPoints, ReleaseDC, SelectObject},
    UI::Controls::*,
};

pub(super) struct Controls {
    progress: HWND,
    cancel: HWND,
    information: Cell<HICON>,
    warning: Cell<HICON>,
    marquee: Cell<bool>,
    detail: RefCell<String>,
}

impl Host {
    pub(super) fn create_status_controls(
        &self,
        instance: HINSTANCE,
        window: HWND,
        status: HWND,
    ) -> Result<()> {
        // SAFETY: These native controls share the Host's UI thread and parent
        // lifetime. The button is a main-window child so its command follows
        // the same route as the Location menu's Cancel command.
        unsafe {
            let progress = CreateWindowExW(
                Default::default(),
                PROGRESS_CLASSW,
                w!("City data progress"),
                WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                Some(status),
                None,
                Some(instance),
                None,
            )?;
            let cancel = CreateWindowExW(
                Default::default(),
                w!("BUTTON"),
                w!("&Cancel"),
                WS_CHILD | WS_TABSTOP | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                Some(window),
                Some(HMENU(ids::IDM_CANCEL_CITY as usize as *mut _)),
                Some(instance),
                None,
            )?;
            SetWindowPos(
                cancel,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )?;
            let _ = self.status_controls.set(Controls {
                progress,
                cancel,
                information: Cell::new(HICON::default()),
                warning: Cell::new(HICON::default()),
                marquee: Cell::new(false),
                detail: RefCell::new(String::new()),
            });
            self.accessibility.name(status, w!("Connection status"))?;
            self.accessibility
                .name(progress, w!("City data progress"))?;
        }
        Ok(())
    }

    pub(super) fn status_font(&self, font: HFONT) -> Result<()> {
        let Some(controls) = self.status_controls.get() else {
            return Ok(());
        };
        // SAFETY: Query only the Host's live UI-thread window.
        let dpi = unsafe { GetDpiForWindow(self.window.get()) }.max(96) as i32;
        let size = 16 * dpi / 96;
        // SAFETY: Shared system icons need no destruction. All controls have
        // switched fonts before Host frees the previous font.
        unsafe {
            controls.information.set(HICON(
                LoadImageW(None, IDI_INFORMATION, IMAGE_ICON, size, size, LR_SHARED)?.0,
            ));
            controls.warning.set(HICON(
                LoadImageW(None, IDI_WARNING, IMAGE_ICON, size, size, LR_SHARED)?.0,
            ));
            for window in [controls.progress, controls.cancel] {
                SendMessageW(
                    window,
                    WM_SETFONT,
                    Some(WPARAM(font.0 as usize)),
                    Some(LPARAM(1)),
                );
            }
            SendMessageW(
                self.status.get(),
                SB_SETMINHEIGHT,
                Some(WPARAM((26 * dpi / 96) as usize)),
                None,
            );
        }
        Ok(())
    }

    pub(super) fn detach_status(&self) {
        self.accessibility.detach(self.status.get());
        if let Some(controls) = self.status_controls.get() {
            self.accessibility.detach(controls.progress);
        }
    }

    pub(super) fn refresh_status_bar(&self) -> Result<()> {
        let Some(controls) = self.status_controls.get() else {
            return Ok(());
        };
        let status = self.status.get();
        if status.is_invalid() {
            return Ok(());
        }
        let summary = self.app.status_bar();
        let (capture, mut warning) = match summary.capture {
            Capture::Starting => ("Starting capture", false),
            Capture::RequestingPermission => ("Administrator consent", false),
            Capture::Connecting => ("Connecting capture", false),
            Capture::Complete => ("Live capture", false),
            Capture::WarmingUp => ("Measuring traffic", false),
            Capture::Restricted => ("Restricted capture", true),
            Capture::Lost => ("Trace events lost", true),
        };
        let rates = summary.rates.map_or_else(
            || "↓ —   ↑ —".into(),
            |rates| format!("↓ {}   ↑ {}", rate(rates.received), rate(rates.sent)),
        );
        let counts = format!(
            "{} observed · {} active",
            summary.observations, summary.active
        );
        let locations = summary
            .located
            .map(|(located, unmapped)| format!("{located} mapped · {unmapped} unmapped"));
        let mut detail = format!(
            "{}. {}",
            self.app
                .map
                .graphics_mode()
                .unwrap_or("Graphics unavailable"),
            summary.detail,
        );
        if let Some(message) = self
            .activity
            .borrow()
            .as_ref()
            .and_then(|activity| activity.warning().map(str::to_owned))
        {
            detail.push(' ');
            detail.push_str(&message);
            warning = true;
        }
        if let Some(notice) = self.notice.borrow().as_ref() {
            detail.push(' ');
            detail.push_str(notice);
            warning = true;
        }
        let detail_changed = *controls.detail.borrow() != detail;
        if detail_changed {
            controls.detail.replace(detail.clone());
            self.accessibility
                .describe(status, &HSTRING::from(&detail))?;
        }
        if self.window.get().is_invalid() || self.status.get() != status {
            return Ok(());
        }
        // SAFETY: All model/feature borrows have ended. Native reads and sets
        // below address only this presentation's UI-thread-owned controls.
        unsafe {
            let mut client = RECT::default();
            GetClientRect(status, &mut client)?;
            let dpi = GetDpiForWindow(self.window.get()).max(96) as i32;
            let px = |value: i32| value * dpi / 96;
            let width = (client.right - px(4)).max(0);
            let icon = if warning {
                controls.warning.get()
            } else {
                controls.information.get()
            };
            let capture_width = text_width(status, capture) + px(32);
            let mut parts = Vec::with_capacity(4);
            let operation = summary.operation.as_ref();
            let progress = operation.and_then(|operation| operation.progress.as_ref());
            let cancel = operation.is_some_and(|operation| operation.cancellable);
            let progress_width = if progress.is_some() { px(90) } else { 0 };
            let cancel_width = if cancel {
                text_width(controls.cancel, "Cancel") + px(24)
            } else {
                0
            };
            if let Some(operation) = operation {
                // The operation always owns the first, flexible part. Keep its
                // progress and Cancel reachable before admitting summary groups.
                let minimum = px(100) + progress_width + cancel_width + px(20);
                let mut remaining = width;
                if remaining >= minimum + capture_width {
                    parts.push((capture.to_owned(), capture_width, icon));
                    remaining -= capture_width;
                }
                let rates = summary.resources.as_deref().unwrap_or(&rates);
                let rate_width = text_width(status, rates) + px(18);
                if remaining >= minimum + rate_width {
                    parts.push((rates.to_owned(), rate_width, HICON::default()));
                    remaining -= rate_width;
                }
                let reserved = progress_width + cancel_width + px(20);
                parts.insert(
                    0,
                    (
                        operation.text.clone(),
                        remaining - reserved,
                        HICON::default(),
                    ),
                );
                parts.insert(1, (String::new(), reserved, HICON::default()));
            } else {
                parts.push((capture.to_owned(), capture_width.min(width), icon));
                let mut remaining = width - capture_width;
                for text in [Some(rates), Some(counts), summary.resources.or(locations)]
                    .into_iter()
                    .flatten()
                {
                    let part_width = text_width(status, &text) + px(18);
                    if part_width <= remaining {
                        remaining -= part_width;
                        parts.push((text, part_width, HICON::default()));
                    }
                }
            }
            let mut right = 0;
            let mut edges: Vec<i32> = parts
                .iter()
                .map(|(_, width, _)| {
                    right += width;
                    right
                })
                .collect();
            if let Some(last) = edges.last_mut() {
                *last = -1;
            }
            let mut current = [0i32; 4];
            let count = SendMessageW(
                status,
                SB_GETPARTS,
                Some(WPARAM(current.len())),
                Some(LPARAM(current.as_mut_ptr() as isize)),
            )
            .0 as usize;
            let parts_changed = count != edges.len() || current[..count.min(4)] != edges[..];
            if parts_changed {
                SendMessageW(
                    status,
                    SB_SETPARTS,
                    Some(WPARAM(edges.len())),
                    Some(LPARAM(edges.as_ptr() as isize)),
                );
            }
            let tip = HSTRING::from(&detail);
            for (index, (text, _, icon)) in parts.iter().enumerate() {
                controls::status(status, index, text);
                if SendMessageW(status, SB_GETICON, Some(WPARAM(index)), None).0 != icon.0 as isize
                {
                    SendMessageW(
                        status,
                        SB_SETICON,
                        Some(WPARAM(index)),
                        Some(LPARAM(icon.0 as isize)),
                    );
                }
                if detail_changed || parts_changed {
                    SendMessageW(
                        status,
                        SB_SETTIPTEXTW,
                        Some(WPARAM(index)),
                        Some(LPARAM(tip.as_ptr() as isize)),
                    );
                }
            }
            let mut bounds = RECT::default();
            SendMessageW(
                status,
                SB_GETRECT,
                Some(WPARAM(usize::from(operation.is_some()))),
                Some(LPARAM(&mut bounds as *mut RECT as isize)),
            );
            let right = bounds.right - px(5);
            let bottom = bounds.bottom - px(2);
            let top = bounds.top + px(2);
            let cancel_bounds = RECT {
                left: right - cancel_width,
                top,
                right,
                bottom,
            };
            let progress_bounds = RECT {
                left: cancel_bounds.left - progress_width - if cancel { px(6) } else { 0 },
                top: top + px(3),
                right: cancel_bounds.left - if cancel { px(6) } else { 0 },
                bottom: bottom - px(3),
            };
            if progress.is_some() {
                controls::place(status, &[(controls.progress, progress_bounds)]);
            }
            if cancel {
                let mut points = [
                    POINT {
                        x: cancel_bounds.left,
                        y: top,
                    },
                    POINT {
                        x: right,
                        y: bottom,
                    },
                ];
                MapWindowPoints(Some(status), Some(self.window.get()), &mut points);
                controls::place(
                    self.window.get(),
                    &[(
                        controls.cancel,
                        RECT {
                            left: points[0].x,
                            top: points[0].y,
                            right: points[1].x,
                            bottom: points[1].y,
                        },
                    )],
                );
            }
            let indeterminate = matches!(progress, Some(Progress::Indeterminate));
            let style = GetWindowLongW(controls.progress, GWL_STYLE) as u32;
            if (style & PBS_MARQUEE != 0) != indeterminate {
                SetWindowLongW(
                    controls.progress,
                    GWL_STYLE,
                    (if indeterminate {
                        style | PBS_MARQUEE
                    } else {
                        style & !PBS_MARQUEE
                    }) as i32,
                );
            }
            let marquee = indeterminate && self.app.map.appearance().animations;
            if controls.marquee.replace(marquee) != marquee {
                SendMessageW(
                    controls.progress,
                    PBM_SETMARQUEE,
                    Some(WPARAM(usize::from(marquee))),
                    Some(LPARAM(30)),
                );
            }
            if let Some(Progress::Percent(percent)) = progress {
                let percent = usize::from((*percent).min(100));
                if SendMessageW(controls.progress, PBM_GETPOS, None, None).0 as usize != percent {
                    SendMessageW(controls.progress, PBM_SETPOS, Some(WPARAM(percent)), None);
                }
            }
            if !cancel && windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() == controls.cancel
            {
                self.focus_map();
                if self.window.get().is_invalid() || self.status.get() != status {
                    return Ok(());
                }
            }
            controls::visible(controls.progress, progress.is_some());
            controls::visible(controls.cancel, cancel);
        }
        Ok(())
    }
}

fn text_width(window: HWND, text: &str) -> i32 {
    let text: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE::default();
    // SAFETY: The DC is released and its previous object restored before return.
    // The selected font remains owned by Host for the lifetime of this call.
    unsafe {
        let dc = GetDC(Some(window));
        let font = SendMessageW(window, WM_GETFONT, None, None);
        let previous = SelectObject(dc, HFONT(font.0 as *mut _).into());
        let _ = GetTextExtentPoint32W(dc, &text, &mut size);
        SelectObject(dc, previous);
        ReleaseDC(Some(window), dc);
    }
    size.cx
}

fn rate(bytes: f64) -> String {
    let (value, unit) = if bytes >= 1_073_741_824.0 {
        (bytes / 1_073_741_824.0, "GiB/s")
    } else if bytes >= 1_048_576.0 {
        (bytes / 1_048_576.0, "MiB/s")
    } else if bytes >= 1024.0 {
        (bytes / 1024.0, "KiB/s")
    } else {
        (bytes, "B/s")
    };
    if value < 10.0 {
        format!("{value:.1} {unit}")
    } else {
        format!("{value:.0} {unit}")
    }
}
