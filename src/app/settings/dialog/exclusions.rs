use super::*;
use windows::core::PWSTR;

struct Exclusions {
    window: Cell<HWND>,
    paths: RefCell<Vec<String>>,
    fonts: Cell<Option<native::Fonts>>,
}

pub(super) fn show(owner: HWND, paths: Vec<String>) -> Result<Vec<String>> {
    let dialog = Exclusions {
        window: Cell::new(HWND::default()),
        paths: RefCell::new(paths),
        fonts: Cell::new(None),
    };
    native::modal(
        owner,
        IDD_SETTINGS_EXCLUSIONS,
        Some(procedure),
        LPARAM(&dialog as *const _ as isize),
    )?;
    Ok(std::mem::take(&mut *dialog.paths.borrow_mut()))
}

impl Exclusions {
    fn item(&self, id: u16) -> HWND {
        control::item(self.window.get(), id)
    }

    fn fonts(&self) {
        let Ok(fonts) = native::Fonts::new(self.window.get()) else {
            return;
        };
        let old = self.fonts.replace(Some(fonts));
        native::font(self.window.get(), fonts.normal);
        // SAFETY: The replacement font remains owned until all controls stop
        // using it; enumeration and font assignment stay on the dialog thread.
        unsafe {
            let _ = EnumChildWindows(
                Some(self.window.get()),
                Some(set_font),
                LPARAM(fonts.normal.0 as isize),
            );
        }
        if let Some(old) = old {
            old.release();
        }
    }

    fn fill(&self) {
        let list = self.item(IDC_EXCLUDED);
        // SAFETY: Only this native list is redrawn once after replacing its
        // bounded rows. All captions are copied during synchronous calls.
        unsafe {
            SendMessageW(list, WM_SETREDRAW, Some(WPARAM(0)), None);
            SendMessageW(list, LVM_DELETEALLITEMS, None, None);
            for (index, path) in self.paths.borrow().iter().enumerate() {
                let name = std::path::Path::new(path)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or(path);
                for (column, caption) in [name, path.as_str()].into_iter().enumerate() {
                    let caption = HSTRING::from(caption);
                    let row = LVITEMW {
                        mask: LVIF_TEXT,
                        iItem: index as i32,
                        iSubItem: column as i32,
                        pszText: PWSTR(caption.as_ptr() as *mut _),
                        ..Default::default()
                    };
                    SendMessageW(
                        list,
                        if column == 0 {
                            LVM_INSERTITEMW
                        } else {
                            LVM_SETITEMTEXTW
                        },
                        Some(WPARAM(index)),
                        Some(LPARAM(&row as *const _ as isize)),
                    );
                }
            }
            SendMessageW(list, WM_SETREDRAW, Some(WPARAM(1)), None);
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(list), None, false);
        }
        control::set_text(
            self.item(IDC_EXCLUDED_NOTE),
            if self.paths.borrow().is_empty() {
                "No software is filtered. Hide software from a connection's context menu."
            } else {
                "These executable paths are hidden from the map and connection table. Restoring changes the Settings draft; choose Apply or OK to save."
            },
        );
        self.buttons();
    }

    fn selected(&self) -> Vec<usize> {
        let mut rows = Vec::new();
        let mut current = -1isize;
        loop {
            // SAFETY: Selection belongs to this UI-thread ListView, whose rows
            // correspond exactly to the dialog's bounded path vector.
            current = unsafe {
                SendMessageW(
                    self.item(IDC_EXCLUDED),
                    LVM_GETNEXTITEM,
                    Some(WPARAM(current as usize)),
                    Some(LPARAM(LVNI_SELECTED as isize)),
                )
                .0
            };
            if current < 0 {
                return rows;
            }
            rows.push(current as usize);
        }
    }

    fn buttons(&self) {
        // SAFETY: Native selection is read synchronously on its owning thread.
        let selected =
            unsafe { SendMessageW(self.item(IDC_EXCLUDED), LVM_GETSELECTEDCOUNT, None, None).0 };
        control::enable(self.item(IDC_RESTORE_SELECTED), selected != 0);
        control::enable(self.item(IDC_RESTORE_ALL), !self.paths.borrow().is_empty());
    }

    fn restore(&self, all: bool) {
        {
            let selected = self.selected();
            let mut paths = self.paths.borrow_mut();
            if all {
                paths.clear();
            } else {
                for index in selected.into_iter().rev() {
                    paths.remove(index);
                }
            }
        }
        self.fill();
    }

    fn layout(&self) {
        let window = self.window.get();
        let mut client = RECT::default();
        // SAFETY: This dialog owns all measured and positioned native children.
        unsafe {
            if GetClientRect(window, &mut client).is_err() {
                return;
            }
        }
        let x = |du| native::units(window, du, 0, 0, 0).left;
        let y = |du| native::units(window, 0, du, 0, 0).top;
        let width = client.right;
        let footer = client.bottom - y(25);
        let note_height = native::wrapped_height(self.item(IDC_EXCLUDED_NOTE), width - x(14));
        let top = y(8) + note_height + y(8);
        let rect = |left, top, width, height| RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        };
        control::place(
            window,
            &[
                (
                    self.item(IDC_EXCLUDED_NOTE),
                    rect(x(7), y(8), width - x(14), note_height),
                ),
                (
                    self.item(IDC_EXCLUDED),
                    rect(x(7), top, width - x(14), (footer - y(7) - top).max(1)),
                ),
                (
                    self.item(IDC_RESTORE_SELECTED),
                    rect(x(7), footer, x(80), y(native::BUTTON_HEIGHT)),
                ),
                (
                    self.item(IDC_RESTORE_ALL),
                    rect(x(94), footer, x(70), y(native::BUTTON_HEIGHT)),
                ),
                (
                    self.item(IDOK.0 as u16),
                    rect(width - x(61), footer, x(54), y(native::BUTTON_HEIGHT)),
                ),
            ],
        );
        // SAFETY: Native columns keep horizontal scrolling for long paths;
        // avoid redundant width changes while selection/status updates arrive.
        unsafe {
            for (index, column) in [x(100), (width - x(120)).max(x(220))]
                .into_iter()
                .enumerate()
            {
                let list = self.item(IDC_EXCLUDED);
                if SendMessageW(list, LVM_GETCOLUMNWIDTH, Some(WPARAM(index)), None).0
                    != column as isize
                {
                    SendMessageW(
                        list,
                        LVM_SETCOLUMNWIDTH,
                        Some(WPARAM(index)),
                        Some(LPARAM(column as isize)),
                    );
                }
            }
        }
    }
}

impl Drop for Exclusions {
    fn drop(&mut self) {
        if let Some(fonts) = self.fonts.take() {
            fonts.release();
        }
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    // SAFETY: The stack-owned modal state outlives every dialog/control callback.
    unsafe {
        if message == WM_INITDIALOG {
            SetWindowLongPtrW(window, GWLP_USERDATA, lparam.0);
        }
        let Some(dialog) = (GetWindowLongPtrW(window, GWLP_USERDATA) as *const Exclusions).as_ref()
        else {
            return 0;
        };
        match message {
            WM_INITDIALOG => {
                dialog.window.set(window);
                let list = dialog.item(IDC_EXCLUDED);
                SendMessageW(
                    list,
                    LVM_SETEXTENDEDLISTVIEWSTYLE,
                    Some(WPARAM(
                        (LVS_EX_DOUBLEBUFFER | LVS_EX_FULLROWSELECT | LVS_EX_LABELTIP) as usize,
                    )),
                    Some(LPARAM(
                        (LVS_EX_DOUBLEBUFFER | LVS_EX_FULLROWSELECT | LVS_EX_LABELTIP) as isize,
                    )),
                );
                for (index, caption) in ["Software", "Executable path"].into_iter().enumerate() {
                    let caption = HSTRING::from(caption);
                    let column = LVCOLUMNW {
                        mask: LVCF_TEXT | LVCF_WIDTH,
                        pszText: PWSTR(caption.as_ptr() as *mut _),
                        cx: 100,
                        ..Default::default()
                    };
                    SendMessageW(
                        list,
                        LVM_INSERTCOLUMNW,
                        Some(WPARAM(index)),
                        Some(LPARAM(&column as *const _ as isize)),
                    );
                }
                dialog.fonts();
                dialog.fill();
                native::fit_work_area(window, None);
                dialog.layout();
                let _ = SetFocus(Some(list));
                return 0;
            }
            WM_COMMAND => {
                match wparam.0 as u16 {
                    IDC_RESTORE_SELECTED => dialog.restore(false),
                    IDC_RESTORE_ALL => dialog.restore(true),
                    id if id == IDOK.0 as u16 || id == IDCANCEL.0 as u16 => {
                        let _ = EndDialog(window, 0);
                        return 1;
                    }
                    _ => {}
                }
                dialog.layout();
                return 1;
            }
            WM_NOTIFY => {
                let header = &*(lparam.0 as *const NMHDR);
                if header.idFrom == IDC_EXCLUDED as usize && header.code == LVN_ITEMCHANGED {
                    dialog.buttons();
                }
            }
            WM_SIZE => {
                dialog.layout();
                return 1;
            }
            WM_GETMINMAXINFO => {
                let limits = &mut *(lparam.0 as *mut MINMAXINFO);
                let size = native::minimum(window, 300, 180);
                limits.ptMinTrackSize.x = size.cx;
                limits.ptMinTrackSize.y = size.cy;
                return 1;
            }
            WM_DPICHANGED => {
                dialog.fonts();
                native::fit_work_area(window, Some(*(lparam.0 as *const RECT)));
                dialog.layout();
                return 1;
            }
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE => {
                dialog.fonts();
                native::fit_work_area(window, None);
                dialog.layout();
            }
            WM_CLOSE => {
                let _ = EndDialog(window, 0);
                return 1;
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            }
            _ => {}
        }
        0
    }
}
