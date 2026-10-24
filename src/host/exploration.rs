use super::*;
use crate::app::exploration::{Activity, Event, Grouping, Query};
use crate::connections::Protocol;
use windows::Win32::UI::Controls::{EM_SETCUEBANNER, EM_SETLIMITTEXT};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum View {
    Map,
    Table,
    Both,
}

#[derive(Clone, Copy)]
pub(super) enum SplitDrag {
    Map {
        stacked: bool,
        fraction: f64,
        pointer: i32,
    },
    Processes {
        original: u32,
        width: u32,
        pointer: i32,
    },
}

pub(super) struct Header {
    filter: HWND,
    pub(super) clear: HWND,
    back: HWND,
    search_label: HWND,
    search: HWND,
    filter_button: HWND,
    group_label: HWND,
    group: HWND,
    clear_query: HWND,
    updating: Cell<bool>,
}

struct Popup(HMENU);

impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: This scope owns the native popup and any attached submenus.
        unsafe {
            let _ = DestroyMenu(self.0);
        }
    }
}

impl Host {
    pub(super) fn can_escape_exploration(&self, focus: HWND) -> bool {
        let in_pane = self
            .processes
            .get()
            .is_some_and(|pane| pane.contains_focus(focus) || focus == pane.reveal_window());
        let in_header = self.exploration_header.get().is_some_and(|header| {
            // Let the native combo consume Escape to close its dropdown first.
            if focus == header.group {
                // SAFETY: Numeric query of this UI-thread-owned native combo.
                return unsafe { SendMessageW(header.group, CB_GETDROPPEDSTATE, None, None) }.0
                    == 0;
            }
            [
                header.clear,
                header.back,
                header.search,
                header.filter_button,
                header.clear_query,
            ]
            .contains(&focus)
        });
        in_pane
            || in_header
            || self
                .exploration
                .get()
                .is_some_and(|table| table.window() == focus)
    }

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
            let child = |class, caption, style, id: u16| {
                CreateWindowExW(
                    Default::default(),
                    class,
                    caption,
                    WS_CHILD | WS_CLIPSIBLINGS | style,
                    0,
                    0,
                    1,
                    1,
                    Some(window),
                    Some(HMENU(id as usize as *mut _)),
                    Some(instance),
                    None,
                )
            };
            let search_label = child(w!("STATIC"), w!("&Search"), Default::default(), 0)?;
            let search = child(
                w!("EDIT"),
                w!(""),
                WS_TABSTOP | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                ids::IDC_TABLE_SEARCH,
            )?;
            let filter_button = child(
                w!("BUTTON"),
                w!("&Filter…"),
                WS_TABSTOP,
                ids::IDC_TABLE_FILTER,
            )?;
            let group_label = child(w!("STATIC"), w!("Group &by"), Default::default(), 0)?;
            let group = child(
                w!("COMBOBOX"),
                w!(""),
                WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE(CBS_DROPDOWNLIST as u32),
                ids::IDC_TABLE_GROUP,
            )?;
            let clear_query = child(w!("BUTTON"), w!("&Clear"), WS_TABSTOP, ids::IDC_TABLE_CLEAR)?;
            for caption in [w!("Programs"), w!("Processes"), w!("Connections")] {
                SendMessageW(
                    group,
                    CB_ADDSTRING,
                    None,
                    Some(LPARAM(caption.as_ptr() as isize)),
                );
            }
            SendMessageW(search, EM_SETLIMITTEXT, Some(WPARAM(512)), None);
            SendMessageW(
                search,
                EM_SETCUEBANNER,
                Some(WPARAM(1)),
                Some(LPARAM(
                    w!("Search applications or endpoints").as_ptr() as isize
                )),
            );
            let _ = self.exploration_header.set(Header {
                filter,
                clear,
                back,
                search_label,
                search,
                filter_button,
                group_label,
                group,
                clear_query,
                updating: Cell::new(false),
            });
        }
        Ok(())
    }

    pub(super) fn exploration_font(&self, font: HFONT) {
        if let Some(header) = self.exploration_header.get() {
            // SAFETY: Host switches these controls before releasing the old font.
            unsafe {
                for window in [
                    header.filter,
                    header.clear,
                    header.back,
                    header.search_label,
                    header.search,
                    header.filter_button,
                    header.group_label,
                    header.group,
                    header.clear_query,
                ] {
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
        self.process_bounds.set(RECT::default());
        let full = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        match self.view.get() {
            View::Map => (full, RECT::default()),
            View::Table => {
                if self.process_pane.get() {
                    let gutter = (8 * dpi.max(96) / 96) as i32;
                    let minimum = (120 * dpi.max(96) / 96) as i32;
                    let table_minimum = (320 * dpi.max(96) / 96) as i32;
                    let requested =
                        (self.process_width.get().clamp(120, 1200) * dpi.max(96) / 96) as i32;
                    let pane = requested
                        .min((width - table_minimum - gutter).max(minimum))
                        .min((width - gutter).max(0));
                    self.process_bounds.set(RECT {
                        left: pane,
                        right: pane + gutter,
                        ..full
                    });
                    (
                        RECT::default(),
                        RECT {
                            left: pane + gutter,
                            ..full
                        },
                    )
                } else {
                    (RECT::default(), full)
                }
            }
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
        if let Some(pane) = self.processes.get() {
            let bounds = self.process_bounds.get();
            pane.layout(
                self.window.get(),
                RECT {
                    left: 0,
                    top: rect.top,
                    right: bounds.left,
                    bottom: rect.bottom,
                },
                self.view.get() == View::Table && self.process_pane.get(),
            );
            if self.view.get() != View::Table {
                controls::visible(pane.reveal_window(), false);
            }
        }
        if self.view.get() == View::Table {
            self.place_table(rect);
            return;
        }
        if let Some(header) = self.exploration_header.get() {
            for window in [
                header.search_label,
                header.search,
                header.filter_button,
                header.group_label,
                header.group,
                header.clear_query,
            ] {
                controls::visible(window, false);
            }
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

    fn place_table(&self, rect: RECT) {
        let (Some(table), Some(header)) = (self.exploration.get(), self.exploration_header.get())
        else {
            return;
        };
        let query = self.app.exploration_query();
        let current = self
            .app
            .exploration_rows()
            .is_some_and(|rows| rows.query() == &query);
        let context = query.has_filters() || table.showing_connections() || !current;
        // SAFETY: Layout reads only this Host's own DPI context.
        let dpi = unsafe { GetDpiForWindow(self.window.get()) }.max(96) as i32;
        let px = |dip: i32| dip * dpi / 96;
        let width = (rect.right - rect.left) * 96 / dpi;
        let two_rows = width < 340;
        let labelled = width >= 620;
        let height = (processes::control_height(header.search) * 96 / dpi).max(18);
        let row = height + 10;
        let toolbar = if two_rows { row * 2 } else { row };
        let header_height = toolbar + if context { row } else { 0 };
        let mut rectangles = vec![(
            table.window(),
            RECT {
                top: (rect.top + px(header_height)).min(rect.bottom),
                ..rect
            },
        )];
        let mut place = |window, left: i32, top: i32, right: i32, bottom: i32| {
            rectangles.push((
                window,
                RECT {
                    left: (rect.left + px(left)).min(rect.right),
                    top: (rect.top + px(top)).min(rect.bottom),
                    right: (rect.left + px(right.max(left))).min(rect.right),
                    bottom: (rect.top + px(bottom)).min(rect.bottom),
                },
            ))
        };
        let reveal = !self.process_pane.get();
        let reveal_width = if reveal { 90 } else { 0 };
        let group_left = width - 120 - reveal_width;
        let filter_left = group_left - if labelled { 144 } else { 84 };
        let action_top = if two_rows { row + 4 } else { 4 };
        controls::visible(header.search_label, labelled);
        controls::visible(header.group_label, labelled);
        controls::visible(header.search, true);
        controls::visible(header.filter_button, true);
        controls::visible(header.group, true);
        controls::visible(header.clear, false);
        controls::visible(header.filter, context);
        controls::visible(header.back, table.showing_connections());
        controls::visible(header.clear_query, query.has_filters());
        place(header.search_label, 8, 8, 56, 4 + height);
        place(
            header.search,
            if labelled { 60 } else { 8 },
            4,
            if two_rows { width - 8 } else { filter_left - 8 },
            4 + height,
        );
        place(
            header.filter_button,
            if two_rows { 8 } else { filter_left },
            action_top,
            if two_rows { 84 } else { filter_left + 76 },
            action_top + height,
        );
        place(
            header.group_label,
            group_left - 60,
            action_top + 4,
            group_left - 4,
            action_top + height,
        );
        place(
            header.group,
            if two_rows { 92 } else { group_left },
            action_top,
            if two_rows { 204 } else { group_left + 112 },
            action_top + 220,
        );
        if let Some(pane) = self.processes.get() {
            controls::visible(pane.reveal_window(), reveal);
            place(
                pane.reveal_window(),
                width - 94,
                action_top,
                width - 8,
                action_top + height,
            );
        }
        controls::set_text(header.back, "&Back");
        let context_left = if table.showing_connections() { 88 } else { 8 };
        place(header.back, 8, toolbar, 80, toolbar + height);
        place(
            header.filter,
            context_left,
            toolbar,
            width - if query.has_filters() { 80 } else { 8 },
            toolbar + height,
        );
        place(
            header.clear_query,
            width - 72,
            toolbar,
            width - 8,
            toolbar + height,
        );
        controls::place(self.window.get(), &rectangles);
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
            let query = self.app.exploration_query();
            let current = self.view.get() != View::Table || rows.query() == &query;
            controls::enable(table.window(), current);
            if current {
                let (_, retired) = table.set_rows_mode(
                    rows.clone(),
                    self.app.exploration_filter().as_ref(),
                    self.view.get() == View::Table,
                );
                if let Some(retired) = retired {
                    self.app.retire_rows(retired);
                }
            }
            if let Some(pane) = self.processes.get() {
                pane.refresh(&rows, &query);
            }
            if table.has_selection() {
                self.app.reconcile_row_place(table.selected_place());
            }
        }
        if let Some(header) = self.exploration_header.get() {
            if self.view.get() == View::Table {
                let query = self.app.exploration_query();
                header.updating.set(true);
                controls::set_text(header.search, &query.text);
                let group = match query.grouping {
                    Grouping::Programs => 0,
                    Grouping::Processes => 1,
                    Grouping::Connections => 2,
                };
                // SAFETY: Read and update only this native combo's chosen grouping.
                unsafe {
                    if SendMessageW(header.group, CB_GETCURSEL, None, None).0 != group {
                        SendMessageW(
                            header.group,
                            CB_SETCURSEL,
                            Some(WPARAM(group as usize)),
                            None,
                        );
                    }
                }
                let current = self
                    .app
                    .exploration_rows()
                    .is_some_and(|rows| rows.query() == &query);
                let description = if current {
                    query.description()
                } else {
                    "Updating connections…".into()
                };
                controls::set_text(header.filter, &description);
                header.updating.set(false);
                let context = query.has_filters()
                    || self
                        .exploration
                        .get()
                        .is_some_and(|table| table.showing_connections())
                    || !current;
                // SAFETY: Read each child's own visibility style, independent of its parent.
                let visible = |window| unsafe {
                    GetWindowLongW(window, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0
                };
                let layout_changed = visible(header.filter) != context
                    || visible(header.back)
                        != self
                            .exploration
                            .get()
                            .is_some_and(|table| table.showing_connections())
                    || visible(header.clear_query) != query.has_filters();
                if layout_changed && let Err(error) = self.layout(false) {
                    self.fail(error);
                }
                return;
            }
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

    pub(super) fn exploration_command(&self, id: u16, code: u16) -> bool {
        if matches!(
            id,
            ids::IDM_PROCESS_PANE | ids::IDC_PROCESS_HIDE | ids::IDC_PROCESS_REVEAL
        ) {
            if self.view.get() == View::Table {
                self.toggle_process_pane();
            }
            return true;
        }
        if self.view.get() == View::Table {
            let query = self.app.exploration_query();
            if let Some(next) = self
                .processes
                .get()
                .and_then(|pane| pane.command(id, code, &query))
            {
                self.change_table_query(next);
                return true;
            }
            if let Some(header) = self.exploration_header.get() {
                if header.updating.get() {
                    return true;
                }
                let mut next = query.clone();
                let changed = match id {
                    ids::IDC_TABLE_SEARCH if code == EN_CHANGE as u16 => {
                        next.text = controls::text(header.search);
                        true
                    }
                    ids::IDC_TABLE_GROUP if code == CBN_SELCHANGE as u16 => {
                        // SAFETY: Read the native combo's bounded selected index.
                        next.grouping =
                            match unsafe { SendMessageW(header.group, CB_GETCURSEL, None, None) }.0
                            {
                                1 => Grouping::Processes,
                                2 => Grouping::Connections,
                                _ => Grouping::Programs,
                            };
                        true
                    }
                    ids::IDC_TABLE_CLEAR => {
                        next.clear_filters();
                        true
                    }
                    ids::IDC_TABLE_FILTER => {
                        if let Some(next) = self.table_filter_menu(&query) {
                            self.change_table_query(next);
                        }
                        return true;
                    }
                    _ => false,
                };
                if changed {
                    if next != query {
                        self.change_table_query(next);
                    }
                    return true;
                }
            }
        }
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
            self.exploration_command(ids::IDM_MAP_ONLY, 0);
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
        if let Some(pane) = self.processes.get() {
            // SAFETY: Pane checks the native sender before interpreting any payload.
            if let Some(event) = unsafe { pane.notify(lparam, &self.app.exploration_query()) } {
                match event {
                    processes::Event::Query(query) => self.change_table_query(query),
                    processes::Event::Action(action, target) => {
                        self.app.process_action(action, target)
                    }
                }
                return Some(LRESULT(0));
            }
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

    fn change_table_query(&self, query: Query) {
        self.app.set_exploration_query(query);
        if let Err(error) = self.layout(false) {
            self.fail(error);
        }
        self.refresh_exploration();
    }

    fn table_filter_menu(&self, query: &Query) -> Option<Query> {
        let rows = self.app.exploration_rows()?;
        let header = self.exploration_header.get()?;
        // SAFETY: Menus are owned by this UI thread and contain only prepared choices.
        unsafe {
            let menu = Popup(CreatePopupMenu().ok()?);
            let section = |label: &str, entries: &[(&str, u16, bool)]| -> Result<()> {
                let submenu = Popup(CreatePopupMenu()?);
                for &(caption, id, checked) in entries {
                    AppendMenuW(
                        submenu.0,
                        MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED },
                        id as usize,
                        &HSTRING::from(caption),
                    )?;
                }
                AppendMenuW(
                    menu.0,
                    MF_POPUP,
                    submenu.0.0 as usize,
                    &HSTRING::from(label),
                )?;
                std::mem::forget(submenu);
                Ok(())
            };
            section(
                "Activity",
                &[
                    (
                        "Any activity",
                        ids::IDM_FILTER_ACTIVITY_ANY,
                        query.activity == Activity::Any,
                    ),
                    (
                        "Traffic now",
                        ids::IDM_FILTER_ACTIVITY_TRAFFIC,
                        query.activity == Activity::Traffic,
                    ),
                    (
                        "Measured idle",
                        ids::IDM_FILTER_ACTIVITY_IDLE,
                        query.activity == Activity::Idle,
                    ),
                ],
            )
            .ok()?;
            section(
                "Protocol",
                &[
                    (
                        "All protocols",
                        ids::IDM_FILTER_PROTOCOL_ANY,
                        query.protocol.is_none(),
                    ),
                    (
                        "TCP",
                        ids::IDM_FILTER_PROTOCOL_TCP,
                        query.protocol == Some(Protocol::Tcp),
                    ),
                    (
                        "UDP",
                        ids::IDM_FILTER_PROTOCOL_UDP,
                        query.protocol == Some(Protocol::Udp),
                    ),
                ],
            )
            .ok()?;
            let countries = Popup(CreatePopupMenu().ok()?);
            AppendMenuW(
                countries.0,
                MF_STRING
                    | if query.country.is_none() {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                ids::IDM_FILTER_COUNTRY_ANY as usize,
                w!("All countries"),
            )
            .ok()?;
            for (index, country) in rows
                .countries()
                .iter()
                .take((ids::IDM_FILTER_COUNTRY_LAST - ids::IDM_FILTER_COUNTRY_FIRST + 1) as usize)
                .enumerate()
            {
                AppendMenuW(
                    countries.0,
                    MF_STRING
                        | if query.country.as_ref() == Some(country) {
                            MF_CHECKED
                        } else {
                            MF_UNCHECKED
                        },
                    ids::IDM_FILTER_COUNTRY_FIRST as usize + index,
                    &HSTRING::from(country),
                )
                .ok()?;
            }
            AppendMenuW(menu.0, MF_POPUP, countries.0.0 as usize, w!("Country")).ok()?;
            std::mem::forget(countries);
            let mut bounds = RECT::default();
            GetWindowRect(header.filter_button, &mut bounds).ok()?;
            let command = TrackPopupMenu(
                menu.0,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                bounds.left,
                bounds.bottom,
                None,
                self.window.get(),
                None,
            )
            .0 as u16;
            let mut next = self.app.exploration_query();
            match command {
                ids::IDM_FILTER_ACTIVITY_ANY => next.activity = Activity::Any,
                ids::IDM_FILTER_ACTIVITY_TRAFFIC => next.activity = Activity::Traffic,
                ids::IDM_FILTER_ACTIVITY_IDLE => next.activity = Activity::Idle,
                ids::IDM_FILTER_PROTOCOL_ANY => next.protocol = None,
                ids::IDM_FILTER_PROTOCOL_TCP => next.protocol = Some(Protocol::Tcp),
                ids::IDM_FILTER_PROTOCOL_UDP => next.protocol = Some(Protocol::Udp),
                ids::IDM_FILTER_COUNTRY_ANY => next.country = None,
                ids::IDM_FILTER_COUNTRY_FIRST..=ids::IDM_FILTER_COUNTRY_LAST => {
                    next.country = rows
                        .countries()
                        .get((command - ids::IDM_FILTER_COUNTRY_FIRST) as usize)
                        .cloned()
                }
                _ => return None,
            }
            Some(next)
        }
    }

    fn toggle_process_pane(&self) {
        self.cancel_split();
        // SAFETY: Read-only query of this UI thread's current focus.
        let focus = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() };
        let move_focus = self.processes.get().is_some_and(|pane| {
            if self.process_pane.get() {
                pane.contains_focus(focus)
            } else {
                focus == pane.reveal_window()
            }
        });
        self.process_pane.set(!self.process_pane.get());
        if let Err(error) = self.layout(false) {
            self.fail(error);
            return;
        }
        if move_focus && let Some(table) = self.exploration.get() {
            // SAFETY: Focus follows the completed layout only when its old pane was hidden.
            unsafe {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(table.window()));
            }
        }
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
            let _ = CheckMenuItem(
                menu,
                ids::IDM_PROCESS_PANE as u32,
                (MF_BYCOMMAND
                    | if self.process_pane.get() {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    })
                .0,
            );
            let _ = EnableMenuItem(
                menu,
                ids::IDM_PROCESS_PANE as u32,
                MF_BYCOMMAND
                    | if self.view.get() == View::Table {
                        MF_ENABLED
                    } else {
                        MF_GRAYED
                    },
            );
        }
    }

    /// The native host's unused client gutter supplies split interaction. The
    /// standard window background and child controls keep their own painting.
    pub(super) fn split_input(&self, message: u32, lparam: LPARAM) -> Option<LRESULT> {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture};
        if self.on_desktop() || self.view.get() == View::Map {
            return None;
        }
        let x = lparam.0 as i16 as i32;
        let y = (lparam.0 >> 16) as i16 as i32;
        let process_pane = self.view.get() == View::Table;
        let bounds = if process_pane {
            self.process_bounds.get()
        } else {
            self.split_bounds.get()
        };
        let inside = x >= bounds.left && x < bounds.right && y >= bounds.top && y < bounds.bottom;
        match message {
            WM_LBUTTONDOWN if inside => {
                let drag = if process_pane {
                    // SAFETY: Read only this Host's effective DPI for the DIP preference.
                    let dpi = unsafe { GetDpiForWindow(self.window.get()) }.max(96);
                    SplitDrag::Processes {
                        original: self.process_width.get(),
                        width: (bounds.left.max(0) as u32 * 96 / dpi).clamp(120, 1200),
                        pointer: x,
                    }
                } else {
                    let stacked = self.stacked.get();
                    SplitDrag::Map {
                        stacked,
                        fraction: if stacked {
                            self.stacked_fraction.get()
                        } else {
                            self.side_fraction.get()
                        },
                        pointer: if stacked { y } else { x },
                    }
                };
                // SAFETY: Capture only our own UI-thread host. Store the drag
                // after native acceptance; nested capture notifications see none.
                unsafe {
                    let _ = SetCapture(self.window.get());
                }
                // SAFETY: Non-messaging query of this thread's current capture.
                if unsafe { GetCapture() } == self.window.get() {
                    self.split_drag.set(Some(drag));
                }
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE if self.split_drag.get().is_some() || inside => {
                let stacked = match self.split_drag.get() {
                    Some(SplitDrag::Map { stacked, .. }) => stacked,
                    Some(SplitDrag::Processes { .. }) => false,
                    None => !process_pane && self.stacked.get(),
                };
                // SAFETY: Set only the cursor for this host's native client area.
                unsafe {
                    if let Ok(cursor) =
                        LoadCursorW(None, if stacked { IDC_SIZENS } else { IDC_SIZEWE })
                    {
                        SetCursor(Some(cursor));
                    }
                }
                if let Some(drag) = self.split_drag.get() {
                    match drag {
                        SplitDrag::Processes { width, pointer, .. } => {
                            // SAFETY: Native DPI belongs to this same-thread host.
                            let dpi = unsafe { GetDpiForWindow(self.window.get()) }.max(96) as i32;
                            self.process_width
                                .set((width as i32 + (x - pointer) * 96 / dpi).clamp(120, 1200)
                                    as u32);
                        }
                        SplitDrag::Map {
                            stacked,
                            fraction,
                            pointer,
                        } => {
                            let table = self.exploration.get()?;
                            let mut rect = RECT::default();
                            // SAFETY: Native child bounds are read on their owning thread.
                            if unsafe { GetWindowRect(table.window(), &mut rect) }.is_err() {
                                return Some(LRESULT(0));
                            }
                            let extent = if stacked {
                                bounds.top + rect.bottom - rect.top
                            } else {
                                bounds.left + rect.right - rect.left
                            };
                            if extent > 0 {
                                let fraction = (fraction
                                    - f64::from((if stacked { y } else { x }) - pointer)
                                        / f64::from(extent))
                                .clamp(0.15, 0.85);
                                if stacked {
                                    self.stacked_fraction.set(fraction);
                                } else {
                                    self.side_fraction.set(fraction);
                                }
                            }
                        }
                    }
                    if let Err(error) = self.layout(false) {
                        self.fail(error);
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
        match drag {
            SplitDrag::Map {
                stacked: true,
                fraction,
                ..
            } => self.stacked_fraction.set(fraction),
            SplitDrag::Map {
                stacked: false,
                fraction,
                ..
            } => self.side_fraction.set(fraction),
            SplitDrag::Processes { original, .. } => self.process_width.set(original),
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
