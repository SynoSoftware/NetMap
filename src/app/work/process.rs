use std::{
    fs::File,
    io::{self, Read},
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};
use windows::{
    Win32::{
        Foundation::{FILETIME, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Security::Cryptography::{
            BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash,
            BCryptFinishHash, BCryptHashData,
        },
        System::{
            Com::CoTaskMemFree,
            SystemInformation::GetSystemDirectoryW,
            Threading::{
                GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
                QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
            },
        },
        UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    },
    core::PWSTR,
};

use crate::connections::ProcessId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Explore,
    Terminate,
    VirusTotal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub process: ProcessId,
    pub created: u64,
}

/// Worker-only. The held handle identifies the validated process throughout
/// the action; a reused numeric PID never authorizes termination.
pub(crate) fn run(action: Action, target: Target, cancelled: &AtomicBool) -> io::Result<String> {
    check_cancelled(cancelled)?;
    let process = open(action, target)?;
    let handle = HANDLE(process.as_raw_handle());
    check_cancelled(cancelled)?;
    match action {
        Action::Explore => explore(target.process.pid, cancelled),
        Action::Terminate => {
            // SAFETY: The owned handle has termination rights and its creation
            // time matches the selected process instance. No PID is reopened.
            unsafe { TerminateProcess(handle, 1) }.map_err(native)?;
            Ok(format!(
                "Termination requested for PID {}",
                target.process.pid
            ))
        }
        Action::VirusTotal => {
            let path = image_path(handle)?;
            let mut file = File::open(path)?;
            let before = file.metadata()?;
            let hash = sha256(&mut file, cancelled)?;
            let after = file.metadata()?;
            if before.len() != after.len() || before.modified()? != after.modified()? {
                return Err(io::Error::other(
                    "The executable changed while it was being hashed",
                ));
            }
            check_cancelled(cancelled)?;
            super::shell_launch(
                &format!("https://www.virustotal.com/gui/file/{hash}/detection"),
                "",
                "open",
                None,
            )?;
            Ok(format!(
                "Opened VirusTotal for PID {}'s executable SHA-256. No file was uploaded.",
                target.process.pid
            ))
        }
    }
}

fn open(action: Action, target: Target) -> io::Result<OwnedHandle> {
    let rights = PROCESS_QUERY_LIMITED_INFORMATION
        | PROCESS_SYNCHRONIZE
        | if action == Action::Terminate {
            PROCESS_TERMINATE
        } else {
            Default::default()
        };
    // SAFETY: Only the explicitly selected PID is opened, with action-specific
    // rights. The successful open transfers its close obligation to OwnedHandle.
    let handle = unsafe { OpenProcess(rights, false, target.process.pid) }.map_err(native)?;
    // SAFETY: OpenProcess returned a uniquely owned, valid process handle.
    let process = unsafe { OwnedHandle::from_raw_handle(handle.0) };
    let (mut created, mut exited, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: The held process and all exclusively borrowed outputs are live.
    unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) }
        .map_err(native)?;
    let created = u64::from(created.dwLowDateTime) | u64::from(created.dwHighDateTime) << 32;
    if created != target.created {
        return Err(io::Error::other(
            "The selected process has ended or its PID now belongs to another process",
        ));
    }
    // SAFETY: This zero-time query never waits. The held process has the
    // synchronization right; a signalled process object has already exited.
    match unsafe { WaitForSingleObject(handle, 0) } {
        WAIT_TIMEOUT => Ok(process),
        WAIT_OBJECT_0 => Err(io::Error::other("The selected process has ended")),
        _ => Err(io::Error::last_os_error()),
    }
}

fn image_path(process: HANDLE) -> io::Result<PathBuf> {
    let mut path = vec![0u16; 32768];
    let mut length = path.len() as u32;
    // SAFETY: The held process handle and complete initialized output remain
    // live through the query; length is in UTF-16 units without a terminator.
    unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
    }
    .map_err(native)?;
    Ok(std::ffi::OsString::from_wide(&path[..length as usize]).into())
}

fn explore(pid: u32, cancelled: &AtomicBool) -> io::Result<String> {
    let mut directory = std::env::current_exe()?;
    directory.pop();
    let mut directories = vec![directory];
    if let Some(paths) = std::env::var_os("PATH") {
        directories.extend(std::env::split_paths(&paths));
    }
    // SAFETY: This worker requests the current user's standard Downloads path.
    // The returned COM allocation is released after copying its string.
    if let Ok(path) = unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None) } {
        // SAFETY: Successful known-folder output is a live terminated string.
        let directory = unsafe { path.to_string() };
        // SAFETY: SHGetKnownFolderPath allocated this pointer with CoTaskMemAlloc.
        unsafe { CoTaskMemFree(Some(path.0.cast())) };
        if let Ok(directory) = directory {
            directories.push(PathBuf::from(directory));
        }
    }
    for directory in directories {
        for name in ["procexp64.exe", "procexp.exe"] {
            check_cancelled(cancelled)?;
            let executable = directory.join(name);
            if executable.is_file() {
                // Process Explorer's own usage documents /s:<PID>. This hands
                // off the PID; the external tool owns its resulting selection.
                super::shell_launch(
                    &executable.to_string_lossy(),
                    &format!("/s:{pid}"),
                    "open",
                    None,
                )?;
                return Ok(format!("Requested PID {pid} in Process Explorer"));
            }
        }
    }
    let mut system = vec![0u16; 32768];
    // SAFETY: This initialized output is exclusively borrowed for the call.
    let length = unsafe { GetSystemDirectoryW(Some(&mut system)) } as usize;
    if length == 0 || length >= system.len() {
        return Err(io::Error::last_os_error());
    }
    let task_manager =
        PathBuf::from(std::ffi::OsString::from_wide(&system[..length])).join("Taskmgr.exe");
    check_cancelled(cancelled)?;
    super::shell_launch(&task_manager.to_string_lossy(), "", "open", None)?;
    Ok(format!(
        "Task Manager opened. Find PID {pid} in Details; automatic process selection is unavailable."
    ))
}

struct Hash(BCRYPT_HASH_HANDLE);

impl Drop for Hash {
    fn drop(&mut self) {
        // SAFETY: This wrapper owns the successfully created CNG hash handle.
        let _ = unsafe { BCryptDestroyHash(self.0) };
    }
}

fn sha256(reader: &mut impl Read, cancelled: &AtomicBool) -> io::Result<String> {
    let mut handle = BCRYPT_HASH_HANDLE::default();
    // SAFETY: The Windows SHA-256 pseudo-handle needs no close; CNG allocates
    // the hash object's backing storage and returns a uniquely owned handle.
    unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut handle, None, None, 0) }
        .ok()
        .map_err(native)?;
    let hash = Hash(handle);
    let mut buffer = [0u8; 64 * 1024];
    loop {
        check_cancelled(cancelled)?;
        let length = reader.read(&mut buffer)?;
        if length == 0 {
            break;
        }
        // SAFETY: The owned hash and bounded input slice remain live.
        unsafe { BCryptHashData(hash.0, &buffer[..length], 0) }
            .ok()
            .map_err(native)?;
    }
    let mut digest = [0u8; 32];
    // SAFETY: SHA-256 writes exactly 32 bytes into this initialized output.
    unsafe { BCryptFinishHash(hash.0, &mut digest, 0) }
        .ok()
        .map_err(native)?;
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn check_cancelled(cancelled: &AtomicBool) -> io::Result<()> {
    if cancelled.load(Ordering::Acquire) {
        Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Process action cancelled",
        ))
    } else {
        Ok(())
    }
}

fn native(error: windows::core::Error) -> io::Error {
    io::Error::other(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn termination_handle_rejects_a_different_native_creation_time() {
        use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId};

        let (mut created, mut exited, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        // SAFETY: This test only reads its own process times into initialized
        // outputs. No process action is performed, even if an assertion fails.
        let pid = unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            )
            .unwrap();
            GetCurrentProcessId()
        };
        let mut target = Target {
            process: ProcessId { pid, generation: 1 },
            created: u64::from(created.dwLowDateTime) | u64::from(created.dwHighDateTime) << 32,
        };
        assert!(open(Action::Terminate, target).is_ok());
        target.created ^= 1;
        assert!(open(Action::Terminate, target).is_err());
    }

    #[test]
    fn executable_hash_uses_standard_sha256() {
        let cancelled = AtomicBool::new(false);
        assert_eq!(
            sha256(&mut &b""[..], &cancelled).unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256(&mut &b"abc"[..], &cancelled).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn cancelled_hash_does_not_read_the_executable() {
        struct Unread;
        impl Read for Unread {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                panic!("cancelled action read input")
            }
        }
        assert_eq!(
            sha256(&mut Unread, &AtomicBool::new(true))
                .unwrap_err()
                .kind(),
            io::ErrorKind::Interrupted
        );
    }
}
