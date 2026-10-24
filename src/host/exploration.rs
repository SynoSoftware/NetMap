use super::*;
use crate::app::exploration::Event;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum View {
    Map,
    Table,
    Both,
}

#[derive(Clone, Copy)]
pub(super) struct SplitDrag {
    stacked: bool,
    fraction: f64,
    pointer: i32,
}

pub(super) struct Header {
    filter: HWND,
    pub(super) clear: HWND,
    back: HWND,
}

impl Host {
    pub(super) fn create_exploration_header(
        &self,
        instance: HINSTANCE,
        window: HWND,
    ) -> Result<()> {
        use windows::Win32::System::SystemServices::{SS_CENTERIMAGE, SS_ENDELLIPSIS};
        // SAFETY: Ordinary native siblings use the main window's command route,
        // font, layout and lifetime. All connections remains the sole clear command.
        unsafe {
            let filter = CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!("All connections"),
                WS_CHILD | WS_CLIPSIBLINGS | WINDOW_STYLE(SS_CENTERIMAGE.0 | SS_ENDELLIPSIS.0),
                0,
                0,
                1,
                1,
                Some(window),
                Some(HMENU(ids::IDC_EXPLORATION_FILTER as usize as *mut _)),
                Some(instance),
                None,
            )?;
            let clear = CreateWindowExW(
                Default::default(),
                w!("BUTTON"),
                w!("&All connections"),
                WS_CHILD | WS_TABSTOP | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                Some(window),
                Some(HMENU(ids::IDM_ALL_CONNECTIONS as usize as *mut _)),
                Some(instance),
                None,
            )?;
            let back = CreateWindowExW(
                Default::default(),
                w!("BUTTON"),
                w!("Back to &programs"),
                WS_CHILD | WS_TABSTOP | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                Some(window),
                Some(HMENU(ids::IDM_BACK_PROGRAMS as usize as *mut _)),
                Some(instance),
                None,
            )?;
            let _ = self.exploration_header.set(Header {
                filter,
                clear,
                back,
            });
        }
        Ok(())
    }

    pub(super) fn exploration_font(&self, font: HFONT) {
        if let Some(header) = self.exploration_header.get() {
            // SAFETY: Host switches these controls before releasing the old font.
            unsafe {
                for window in [header.filter, header.clear, header.back] {
                    SendMessageW(
                        window,
                        WM_SETFONT,
                        Some(WPARAM(font.0 as usize)),
                        Some(LPARAM(1)),
                    );
                }
            }
        }
    }

    pub(super) fn exploration_layout(
        &self,
        width: i32,
        height: i32,
        dpi: u32,
        fit: bool,
    ) -> (RECT, RECT) {
        self.split_bounds.set(RECT::default());
        let full = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        match self.view.get() {
            View::Map => (full, RECT::default()),
            View::Table => (RECT::default(), full),
            View::Both => {
                let gutter = (16 * dpi.max(96) / 96) as i32;
                let side =
                    ((width - gutter).max(0) as f64 * (1.0 - self.side_fraction.get())) as i32;
                let below =
                    ((height - gutter).max(0) as f64 * (1.0 - self.stacked_fraction.get())) as i32;
                let scale = |w: i32, h: i32| {
                    ((w as f64 * 96.0 / dpi.max(1) as f64 - 24.0) / 360.0)
                        .min((h as f64 * 96.0 / dpi.max(1) as f64 - 20.0) / 180.0)
                        .max(0.0)
                };
                let (side_fit, below_fit) = (scale(side, height), scale(width, below));
                if fit && self.split_drag.get().is_none() && side_fit != below_fit {
                    self.stacked.set(below_fit > side_fit);
                }
                if self.stacked.get() {
                    self.split_bounds.set(RECT {
                        left: 0,
                        top: below,
                        right: width,
                        bottom: (below + gutter).min(height),
                    });
                    (
                        RECT {
                            bottom: below,
                            ..full
                        },
                        RECT {
                            top: (below + gutter).min(height),
                            ..full
                        },
                    )
                } else {
                    self.split_bounds.set(RECT {
                        left: side,
                        top: 0,
                        right: (side + gutter).min(width),
                        bottom: height,
                    });
                    (
                        RECT {
                            right: side,
                            ..full
                        },
                        RECT {
                            left: (side + gutter).min(width),
                            ..full
                        },
                    )
                }
            }
        }
    }

    pub(super) fn place_exploration(&self, rect: RECT) {
        let Some(table) = self.exploration.get() else {
            return;
        };
        controls::visible(self.map_window.get(), self.view.get() != View::Table);
        let visible = self.view.get() != View::Map;
        controls::visible(table.window(), visible);
        if let Some(header) = self.exploration_header.get() {
            controls::visible(header.filter, visible);
            controls::visible(header.clear, visible);
            controls::visible(header.back, visible && table.showing_connections());
        }
        if visible {
            // SAFETY: Layout queries only the Host's live UI-thread window.
            let dpi = unsafe { GetDpiForWindow(self.window.get()) }.max(96) as i32;
            let px = |value: i32| value * dpi / 96;
            let stacked = table.showing_connections() && rect.right - rect.left < px(440);
            let header_bottom = (rect.top + px(if stacked { 68 } else { 36 })).min(rect.bottom);
            let mut rectangles = vec![(
                table.window(),
                RECT {
                    top: header_bottom,
                    ..rect
                },
            )];
            if let Some(header) = self.exploration_header.get() {
                controls::set_text(
                    header.back,
                    if stacked {
                        "&Back"
                    } else {
                        "Back to &programs"
                    },
                );
                let clear_left = (rect.right - px(132)).max(rect.left);
                let back_left = if stacked {
                    rect.left + px(4)
                } else if table.showing_connections() {
                    (clear_left - px(148)).max(rect.left)
                } else {
                    clear_left
                };
                rectangles.push((
                    header.filter,
                    RECT {
                        left: rect.left + px(8),
                        top: rect.top + px(4),
                        right: if stacked {
                            rect.right - px(8)
                        } else {
                            (back_left - px(8)).max(rect.left + px(8))
                        },
                        bottom: if stacked {
                            rect.top + px(32)
                        } else {
                            header_bottom - px(4)
                        },
                    },
                ));
                rectangles.push((
                    header.clear,
                    RECT {
                        left: clear_left,
                        top: rect.top + px(if stacked { 36 } else { 4 }),
                        right: rect.right - px(4),
                        bottom: header_bottom - px(4),
                    },
                ));
                rectangles.push((
                    header.back,
                    RECT {
                        left: back_left,
                        top: rect.top + px(if stacked { 36 } else { 4 }),
                        right: if stacked {
                            (back_left + px(92)).min(clear_left - px(4)).max(back_left)
                        } else {
                            (clear_left - px(4)).max(back_left)
                        },
                        bottom: if stacked {
                            rect.top + px(64)
                        } else {
                            header_bottom - px(4)
                        },
                    },
                ));
            }
            controls::place(self.window.get(), &rectangles);
        }
    }

    pub(super) fn refresh_exploration(&self) {
        if self.on_desktop() {
            return;
        }
        if self.app.take_source_reset()
            && let Some(table) = self.exploration.get()
        {
            table.clear_selection();
            if let Some(retired) = table.show_connections(None) {
                self.app.retire_rows(retired);
            }
        }
        if self.app.take_exploration_request() {
            if let Some(table) = self.exploration.get()
                && let Some(retired) = table.show_connections(None)
            {
                self.app.retire_rows(retired);
            }
            self.view.set(View::Both);
            if let Err(error) = self.layout(true) {
                self.fail(error);
                return;
            }
        }
        if let (Some(table), Some(rows)) = (self.exploration.get(), self.app.exploration_rows()) {
            let (_, retired) = table.set_rows(rows.clone(), self.app.exploration_filter().as_ref());
            if let Some(retired) = retired {
                self.app.retire_rows(retired);
            }
            if table.has_selection() {
                self.app.reconcile_row_place(table.selected_place());
            }
        }
        if let Some(header) = self.exploration_header.get() {
            controls::visible(
                header.back,
                self.view.get() != View::Map
                    && self
                        .exploration
                        .get()
                        .is_some_and(|table| table.showing_connections()),
            );
            let filter = self.app.exploration_filter_description().map(|filter| {
                format!(
                    "{filter} · {}",
                    if self
                        .exploration
                        .get()
                        .is_some_and(|table| table.showing_connections())
                    {
                        "Connections"
                    } else {
                        "Programs"
                    }
                )
            });
            controls::set_text(
                header.filter,
                &filter.unwrap_or_else(|| "All connections".into()),
            );
            controls::enable(
                header.clear,
                self.app.exploration_filter().is_some()
                    || self.app.selected_place().is_some()
                    || self
                        .exploration
                        .get()
                        .is_some_and(|table| table.has_selection()),
            );
        }
    }

    pub(super) fn exploration_command(&self, id: u16) -> bool {
        if id == ids::IDM_BACK_PROGRAMS {
            self.show_program_connections(None);
            return true;
        }
        let view = match id {
            ids::IDM_MAP_ONLY => Some(View::Map),
            ids::IDM_TABLE_ONLY => Some(View::Table),
            ids::IDM_MAP_TABLE | ids::IDM_ALL_CONNECTIONS => Some(View::Both),
            _ => None,
        };
        if let Some(view) = view {
            self.cancel_split();
            self.view.set(view);
            if id == ids::IDM_ALL_CONNECTIONS || view == View::Table {
                self.clear_exploration();
            }
            if let Err(error) = self.layout(true) {
                self.fail(error);
            }
            self.refresh_exploration();
            // SAFETY: Focus follows the visible native control after layout.
            unsafe {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(
                    if view == View::Table {
                        self.exploration
                            .get()
                            .map_or(self.map_window.get(), |table| table.window())
                    } else {
                        self.map_window.get()
                    },
                ));
            }
            return true;
        }
        if matches!(id, ids::IDM_MORE_MAP | ids::IDM_MORE_TABLE) {
            let fraction = if self.stacked.get() {
                &self.stacked_fraction
            } else {
                &self.side_fraction
            };
            fraction.set(
                (fraction.get()
                    + if id == ids::IDM_MORE_TABLE {
                        0.05
                    } else {
                        -0.05
                    })
                .clamp(0.15, 0.85),
            );
            if let Err(error) = self.layout(false) {
                self.fail(error);
            }
            return true;
        }
        false
    }

    pub(super) fn clear_exploration(&self) {
        if let Some(table) = self.exploration.get() {
            table.clear_selection();
            if let (_, Some(retired)) = table.filter(None) {
                self.app.retire_rows(retired);
            }
        }
        self.app.clear_inspection();
    }

    pub(super) fn escape_exploration(&self) {
        let selected = self.app.selected_place().is_some()
            || self.app.exploration_filter().is_some()
            || self
                .exploration
                .get()
                .is_some_and(|table| table.has_selection());
        let fullscreen = self.fullscreen.borrow().is_some();
        if selected {
            self.clear_exploration();
        } else if self.view.get() != View::Map {
            self.exploration_command(ids::IDM_MAP_ONLY);
        } else if fullscreen {
            if let Err(error) = self.restore_fullscreen() {
                self.fail(error);
            }
        } else {
            self.clear_exploration();
        }
    }

    pub(super) fn exploration_notification(&self, lparam: LPARAM) -> Option<LRESULT> {
        if lparam.0 == 0 {
            return None;
        }
        let table = self.exploration.get()?;
        // SAFETY: WM_NOTIFY supplies a live header; the feature checks its HWND
        // and notification code before reading a larger native payload.
        let (result, event) = unsafe { table.notify(lparam.0 as *mut _) }?;
        match event {
            Some(Event::Selected(place)) => {
                self.app.select_place(place);
            }
            Some(Event::Clear) => self.escape_exploration(),
            Some(Event::Inspect(id)) => self.app.inspect_process(id),
            Some(Event::ProcessAction(action, target)) => self.app.process_action(action, target),
            Some(Event::Exclude(path)) => self.app.exclude_software(&path),
            Some(Event::Connections(program)) => self.show_program_connections(Some(program)),
            Some(Event::Programs) => self.show_program_connections(None),
            None => {}
        }
        Some(result)
    }

    fn show_program_connections(&self, program: Option<crate::app::exploration::Program>) {
        if let Some(table) = self.exploration.get()
            && let Some(retired) = table.show_connections(program)
        {
            self.app.retire_rows(retired);
        }
        if let Err(error) = self.layout(false) {
            self.fail(error);
        }
        self.refresh_exploration();
    }

    pub(super) fn update_exploration_menu(&self, menu: HMENU) {
        // SAFETY: Refresh only our existing native command checks.
        unsafe {
            for (id, view) in [
                (ids::IDM_MAP_ONLY, View::Map),
                (ids::IDM_TABLE_ONLY, View::Table),
                (ids::IDM_MAP_TABLE, View::Both),
            ] {
                let _ = CheckMenuItem(
                    menu,
                    id as u32,
                    (MF_BYCOMMAND
                        | if self.view.get() == view {
                            MF_CHECKED
                        } else {
                            MF_UNCHECKED
                        })
                    .0,
                );
            }
        }
    }

    /// The native host's unused client gutter supplies split interaction. The
    /// standard window background and child controls keep their own painting.
    pub(super) fn split_input(&self, message: u32, lparam: LPARAM) -> Option<LRESULT> {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture};
        if self.on_desktop() || self.view.get() != View::Both {
            return None;
        }
        let x = lparam.0 as i16 as i32;
        let y = (lparam.0 >> 16) as i16 as i32;
        let bounds = self.split_bounds.get();
        let inside = x >= bounds.left && x < bounds.right && y >= bounds.top && y < bounds.bottom;
        match message {
            WM_LBUTTONDOWN if inside => {
                let stacked = self.stacked.get();
                let fraction = if stacked {
                    self.stacked_fraction.get()
                } else {
                    self.side_fraction.get()
                };
                // SAFETY: Capture only our own UI-thread host. Store the drag
                // after native acceptance; nested capture notifications see none.
                unsafe {
                    let _ = SetCapture(self.window.get());
                }
                // SAFETY: Non-messaging query of this thread's current capture.
                if unsafe { GetCapture() } == self.window.get() {
                    self.split_drag.set(Some(SplitDrag {
                        stacked,
                        fraction,
                        pointer: if stacked { y } else { x },
                    }));
                }
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE if self.split_drag.get().is_some() || inside => {
                let stacked = self
                    .split_drag
                    .get()
                    .map_or(self.stacked.get(), |drag| drag.stacked);
                // SAFETY: Set only the cursor for this host's native client area.
                unsafe {
                    if let Ok(cursor) =
                        LoadCursorW(None, if stacked { IDC_SIZENS } else { IDC_SIZEWE })
                    {
                        SetCursor(Some(cursor));
                    }
                }
                if let Some(drag) = self.split_drag.get() {
                    let table = self.exploration.get()?;
                    let mut rect = RECT::default();
                    // SAFETY: Native child bounds are read on their owning thread.
                    unsafe {
                        if GetWindowRect(table.window(), &mut rect).is_err() {
                            return Some(LRESULT(0));
                        }
                    }
                    let extent = if stacked {
                        bounds.top + rect.bottom - rect.top
                    } else {
                        bounds.left + rect.right - rect.left
                    };
                    if extent > 0 {
                        let fraction = (drag.fraction
                            - f64::from((if stacked { y } else { x }) - drag.pointer)
                                / f64::from(extent))
                        .clamp(0.15, 0.85);
                        if stacked {
                            self.stacked_fraction.set(fraction);
                        } else {
                            self.side_fraction.set(fraction);
                        }
                        if let Err(error) = self.layout(false) {
                            self.fail(error);
                        }
                    }
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONUP if self.split_drag.take().is_some() => {
                // SAFETY: Retire drag state before ReleaseCapture can reenter.
                unsafe {
                    if GetCapture() == self.window.get() {
                        let _ = ReleaseCapture();
                    }
                }
                Some(LRESULT(0))
            }
            WM_CANCELMODE | WM_CAPTURECHANGED if self.split_drag.get().is_some() => {
                self.cancel_split();
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    pub(super) fn cancel_split(&self) {
        let Some(drag) = self.split_drag.take() else {
            return;
        };
        if drag.stacked {
            self.stacked_fraction.set(drag.fraction);
        } else {
            self.side_fraction.set(drag.fraction);
        }
        // SAFETY: Release only our own host's capture, after ending the drag.
        unsafe {
            use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture};
            if GetCapture() == self.window.get() {
                let _ = ReleaseCapture();
            }
        }
        if let Err(error) = self.layout(false) {
            self.fail(error);
        }
    }
}
