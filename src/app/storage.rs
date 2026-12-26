use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{
    Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW},
    core::HSTRING,
};

/// Worker-only small-file transaction. The exclusive handle serializes each
/// file across processes; rollback remains authoritative until commit finishes.
pub(super) struct File<'a> {
    directory: &'a Path,
    name: &'a str,
    _lock: fs::File,
}

impl<'a> File<'a> {
    pub fn open(directory: &'a Path, name: &'a str) -> io::Result<Self> {
        fs::create_dir_all(directory)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(directory.join(format!("{name}.lock")))?;
        Ok(Self {
            directory,
            name,
            _lock: lock,
        })
    }

    pub fn commit(&self, previous: &str, desired: &str) -> io::Result<()> {
        let candidate = Temporary::write(self.directory, self.name, desired)?;
        let rollback = self.directory.join(format!("{}.rollback", self.name));
        Temporary::write(self.directory, self.name, previous)?.replace(&rollback)?;
        candidate.replace(&self.directory.join(format!("{}.txt", self.name)))?;
        fs::remove_file(rollback)
    }
}

/// What the file holds now. This neither locks nor creates anything. The collector
/// has administrator rights, so in the person's own folder it must only read:
/// another program could turn a write there against Windows.
pub(super) fn read(directory: &Path, name: &str) -> io::Result<String> {
    match read_text(&directory.join(format!("{name}.rollback"))) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            read_text(&directory.join(format!("{name}.txt")))
        }
        result => result,
    }
}

fn read_text(path: &Path) -> io::Result<String> {
    let mut text = String::new();
    fs::File::open(path)?
        .take(65537)
        .read_to_string(&mut text)?;
    if text.len() > 65536 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "The settings file is too large.",
        ));
    }
    Ok(text)
}

struct Temporary(PathBuf);

impl Temporary {
    fn write(directory: &Path, name: &str, contents: &str) -> io::Result<Self> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = directory.join(format!("{name}-{}-{stamp}.tmp", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let temporary = Self(path);
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        Ok(temporary)
    }

    fn replace(&self, target: &Path) -> io::Result<()> {
        let source = HSTRING::from(self.0.as_path());
        let target = HSTRING::from(target);
        // SAFETY: Owned same-directory paths outlive this synchronous worker
        // call. No native handle or mapping escapes it.
        unsafe {
            MoveFileExW(
                &source,
                &target,
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        }
        .map_err(|error| io::Error::other(error.to_string()))
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
