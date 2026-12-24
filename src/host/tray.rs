use super::ids;
use std::mem::size_of;
use windows::{
    Win32::{
        Foundation::{E_FAIL, HWND},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{Error, PCWSTR, Result, w},
};

/// UI-thread-owned icon. The caller retains the owner HWND until this value is
/// dropped; Explorer owns only its displayed copy.
pub(crate) struct Tray {
    data: NOTIFYICONDATAW,
    taskbar_created: u32,
}

impl Tray {
    pub(crate) fn new(owner: HWND, callback: u32) -> Result<Self> {
        // SAFETY: This registers a process-wide message name, no callback runs.
        let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        if taskbar_created == 0 {
            return Err(Error::from_thread());
        }
        // SAFETY: The icon is this module's resource, and Tray destroys the copy.
        let icon = unsafe {
            LoadIconMetric(
                Some(GetModuleHandleW(None)?.into()),
                PCWSTR(usize::from(ids::IDR_NETMAP) as *const u16),
                LIM_SMALL,
            )?
        };
        let mut tray = Self {
            data: NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: owner,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
                uCallbackMessage: callback,
                hIcon: icon,
                ..Default::default()
            },
            taskbar_created,
        };
        text(&mut tray.data.szTip, "NetMap");
        tray.readd()?;
        Ok(tray)
    }

    pub(crate) fn taskbar_created(&self) -> u32 {
        self.taskbar_created
    }

    /// Call after TaskbarCreated: Explorer has discarded the previous icon.
    pub(crate) fn readd(&self) -> Result<()> {
        // SAFETY: The callback HWND and our HICON outlive this record.
        unsafe {
            if !Shell_NotifyIconW(NIM_ADD, &self.data).as_bool() {
                return Err(failed(
                    "Windows could not add NetMap to the notification area",
                ));
            }
            let mut version = self.data;
            version.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            if !Shell_NotifyIconW(NIM_SETVERSION, &version).as_bool() {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
                return Err(failed(
                    "Windows could not initialize NetMap's notification icon",
                ));
            }
        }
        Ok(())
    }

    /// Shows what went wrong as the title. The text below it says why, and on
    /// a line of its own what the person can do.
    pub(crate) fn error(&self, title: &str, message: &str) -> Result<()> {
        let mut data = self.data;
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_ERROR | NIIF_RESPECT_QUIET_TIME;
        text(&mut data.szInfoTitle, title);
        text(&mut data.szInfo, message);
        // SAFETY: The shell copies both bounded, terminated stack strings.
        if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool() {
            return Err(failed("Windows could not display NetMap's error"));
        }
        Ok(())
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: Delete only the icon identified by our owner HWND and ID.
        // Host drops Tray before destroying that HWND. Nothing else uses HICON.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
            let _ = DestroyIcon(self.data.hIcon);
        }
    }
}

fn text<const N: usize>(destination: &mut [u16; N], value: &str) {
    // Keep surrogate pairs intact if a native text field needs truncation.
    destination.fill(0);
    let mut length = 0;
    for character in value.chars().take_while(|character| *character != '\0') {
        let mut encoded = [0; 2];
        let units = character.encode_utf16(&mut encoded);
        if length + units.len() >= N {
            break;
        }
        destination[length..length + units.len()].copy_from_slice(units);
        length += units.len();
    }
}

fn failed(message: &str) -> Error {
    Error::new(E_FAIL, message)
}
