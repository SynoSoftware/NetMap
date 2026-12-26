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

/// The message that Explorer sends to every window after it started: icons that
/// it showed before are gone. Nothing when Windows can't register it.
pub(crate) fn taskbar_created() -> Option<u32> {
    // SAFETY: This registers a process-wide message name, no callback runs.
    let message = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    (message != 0).then_some(message)
}

/// The icon in the notification area, which goes when this value is dropped. Its
/// owner window must live until then.
///
/// Every call to the shell can dispatch messages that other threads sent, so no
/// caller holds a borrow across one.
pub(crate) struct Tray {
    data: NOTIFYICONDATAW,
}

impl Tray {
    pub(crate) fn new(owner: HWND, callback: u32) -> Result<Self> {
        // SAFETY: The icon is this module's resource. The Tray destroys this copy,
        // or this function does when it makes none.
        let icon = unsafe {
            LoadIconMetric(
                Some(GetModuleHandleW(None)?.into()),
                PCWSTR(usize::from(ids::IDR_NETMAP) as *const u16),
                LIM_SMALL,
            )?
        };
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: owner,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: callback,
            hIcon: icon,
            ..Default::default()
        };
        text(&mut data.szTip, "NetMap");
        // Only an icon that Windows accepted becomes a Tray, because dropping one
        // deletes the icon that this window has now.
        if let Err(error) = add(&data) {
            // SAFETY: Nothing else uses this copy.
            unsafe {
                let _ = DestroyIcon(icon);
            }
            return Err(error);
        }
        Ok(Self { data })
    }

    /// Shows the icon again after Explorer lost it. Windows refuses this while
    /// the icon is still there.
    pub(crate) fn readd(&self) -> Result<()> {
        add(&self.data)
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
        // SAFETY: Delete only the icon identified by our owner HWND and ID, which
        // is still valid here. Nothing else uses HICON.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
            let _ = DestroyIcon(self.data.hIcon);
        }
    }
}

fn add(data: &NOTIFYICONDATAW) -> Result<()> {
    // SAFETY: The callback HWND and the HICON outlive both calls.
    unsafe {
        if !Shell_NotifyIconW(NIM_ADD, data).as_bool() {
            return Err(failed(
                "Windows could not add NetMap to the notification area",
            ));
        }
        let mut version = *data;
        version.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        if !Shell_NotifyIconW(NIM_SETVERSION, &version).as_bool() {
            let _ = Shell_NotifyIconW(NIM_DELETE, data);
            return Err(failed(
                "Windows could not initialize NetMap's notification icon",
            ));
        }
    }
    Ok(())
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
