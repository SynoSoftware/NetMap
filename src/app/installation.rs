//! The copy that Setup installed, and its start with Windows. Any other copy,
//! such as a development build, never starts with Windows and leaves the
//! installed one's entry alone. Registry reads and writes belong on workers.
use std::{io, path::PathBuf};
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR},
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW,
            RegGetValueW, RegSetKeyValueW,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Where Windows keeps that a person turned a start off in its own settings.
const APPROVED: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
/// AppId in installer/netmap.iss.
const SETUP: PCWSTR = w!(
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{FD9BEE48-5BB4-4EF0-BCE9-1A83362DD084}_is1"
);
const NAME: PCWSTR = w!("NetMap");

/// The installed program, when this process runs from its folder.
pub fn program() -> io::Result<Option<PathBuf>> {
    let Some(folder) = read(HKEY_LOCAL_MACHINE, SETUP, w!("InstallLocation"))? else {
        return Ok(None);
    };
    let folder = PathBuf::from(folder.trim_end_matches('\\'));
    let here = std::env::current_exe()?;
    Ok(here
        .parent()
        .is_some_and(|here| here.as_os_str().eq_ignore_ascii_case(folder.as_os_str()))
        .then(|| folder.join("netmap.exe")))
}

/// Starts NetMap with Windows exactly while the map is the desktop background.
pub fn start_with_windows(desktop: bool) -> io::Result<()> {
    let Some(program) = program()? else {
        return Ok(());
    };
    let command = format!("\"{}\" --sign-in", program.display());
    let current = read(HKEY_CURRENT_USER, RUN, NAME)?;
    if !desktop {
        return delete(RUN);
    }
    if current.as_ref() == Some(&command) {
        return Ok(());
    }
    if current.is_none() {
        // The choice for the background is newer than an earlier entry that the
        // person turned off in Windows. An entry that is there stays turned off.
        delete(APPROVED)?;
    }
    let text = HSTRING::from(command);
    let bytes = (text.len() as u32 + 1) * 2;
    // SAFETY: The terminated string outlives the call, and bytes is its size.
    success(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            REG_SZ.0,
            Some(text.as_ptr().cast()),
            bytes,
        )
    })
}

fn read(root: HKEY, key: PCWSTR, name: PCWSTR) -> io::Result<Option<String>> {
    let mut text = [0u16; 1024];
    let mut bytes = size_of_val(&text) as u32;
    // SAFETY: Windows writes at most `bytes` into the live buffer and
    // terminates the string.
    let result = unsafe {
        RegGetValueW(
            root,
            key,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if result == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    success(result)?;
    let length = text
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(text.len());
    Ok(Some(String::from_utf16_lossy(&text[..length])))
}

fn delete(key: PCWSTR) -> io::Result<()> {
    // SAFETY: Both names are static strings.
    let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME) };
    if result == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        success(result)
    }
}

fn success(result: WIN32_ERROR) -> io::Result<()> {
    if result == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(result.0 as i32))
    }
}
