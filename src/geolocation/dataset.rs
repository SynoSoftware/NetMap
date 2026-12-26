// Download policy ported from TinyTorrent2 Geolocation.cs at 95be5335eff5261d4f94b2e77a4bc0db0dcbf151.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::app::work::http;
use flate2::read::GzDecoder;
use std::{
    fmt,
    io::{Read, Write},
    os::windows::ffi::OsStrExt,
    sync::atomic::{AtomicBool, Ordering},
};
use windows::{
    Win32::{Storage::FileSystem::*, System::SystemInformation::GetSystemTime},
    core::{HSTRING, PCWSTR},
};

// The current Lite archive is roughly 60 MiB, expanding to roughly 125 MiB.
// Keep streaming bounds well above it while rejecting runaway responses/gzip.
const ARCHIVE_LIMIT: u64 = 512 * 1024 * 1024;
const DATABASE_LIMIT: u64 = 1024 * 1024 * 1024;
const UNPACKED: &str = "city.mmdb.tmp";
const SERVER: &str = "download.db-ip.com";

#[cfg(test)]
pub(crate) mod native_checks;

#[derive(Clone, Debug)]
pub enum Phase {
    Downloading { bytes: u64, total: Option<u64> },
    Unpacking,
    Validating,
    Installing,
}

#[derive(Debug)]
pub enum Error {
    Cancelled,
    Http(http::Error),
    File(io::Error),
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("The download was canceled."),
            Self::Http(error) => error.fmt(f),
            Self::File(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for Error {}
impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::File(error)
    }
}
impl From<http::Error> for Error {
    fn from(error: http::Error) -> Self {
        if matches!(error, http::Error::Cancelled) {
            Self::Cancelled
        } else {
            Self::Http(error)
        }
    }
}

#[derive(Clone, Copy)]
struct Month {
    year: u16,
    month: u16,
}
impl Month {
    fn current() -> Self {
        // SAFETY: This value-returning clock query does not retain any pointer.
        let time = unsafe { GetSystemTime() };
        Self {
            year: time.wYear,
            month: time.wMonth,
        }
    }
    fn previous(self) -> Self {
        if self.month == 1 {
            Self {
                year: self.year - 1,
                month: 12,
            }
        } else {
            Self {
                year: self.year,
                month: self.month - 1,
            }
        }
    }
    /// Sorts by date.
    fn name(self) -> String {
        format!("{:04}-{:02}", self.year, self.month)
    }
    fn path(self) -> String {
        format!("/free/dbip-city-lite-{}.mmdb.gz", self.name())
    }
}

/// Whether the calendar allows newer data than that of `month`.
pub fn may_be_newer(month: &str) -> bool {
    Month::current().name().as_str() > month
}

/// Whether the server has newer data than that of `month`. DB-IP publishes some
/// hours into a month, so until then the month before can be the newest.
pub fn is_newer(month: &str, cancelled: &AtomicBool) -> Result<bool, Error> {
    let current = Month::current();
    for candidate in [current, current.previous()] {
        if candidate.name().as_str() > month && http::exists(SERVER, &candidate.path(), cancelled)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub struct Candidate {
    path: PathBuf,
}
impl Candidate {
    /// Starts an empty file. One that an interrupted download left is used
    /// again; one that another NetMap still writes or reads is refused. The file
    /// comes last, so it closes before the candidate deletes it.
    fn create(path: PathBuf) -> io::Result<(Self, File)> {
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(0)
            .open(&path)?;
        Ok((Self { path }, file))
    }
}
impl Drop for Candidate {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn check_cancel(cancelled: &AtomicBool) -> Result<(), Error> {
    if cancelled.load(Ordering::Acquire) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

fn windows_path(path: &Path) -> HSTRING {
    HSTRING::from_wide(&path.as_os_str().encode_wide().collect::<Vec<_>>())
}

/// Prepares a validated same-directory candidate without touching the installed
/// database. Only the registered dataset worker calls this function.
pub fn build(
    directory: &Path,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(Phase),
) -> Result<Candidate, Error> {
    check_cancel(cancelled)?;
    std::fs::create_dir_all(directory)?;
    let (archive, mut output) = Candidate::create(directory.join("city.gz.part"))?;
    let month = Month::current();
    progress(Phase::Downloading {
        bytes: 0,
        total: None,
    });
    let transfer = http::download(
        SERVER,
        &month.path(),
        &mut output,
        ARCHIVE_LIMIT,
        cancelled,
        |bytes, total| progress(Phase::Downloading { bytes, total }),
    );
    match transfer {
        Err(http::Error::Status(404)) => {
            // A month's file may not yet exist during publication. Other server
            // or transport failures retain their actual error and do not retry.
            output.set_len(0)?;
            http::download(
                SERVER,
                &month.previous().path(),
                &mut output,
                ARCHIVE_LIMIT,
                cancelled,
                |bytes, total| progress(Phase::Downloading { bytes, total }),
            )?;
        }
        other => other?,
    }
    check_cancel(cancelled)?;
    output.sync_all()?;
    drop(output);
    check_cancel(cancelled)?;
    progress(Phase::Unpacking);
    let mut decoder = GzDecoder::new(File::open(&archive.path)?);
    let (candidate, mut output) = Candidate::create(directory.join(UNPACKED))?;
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        check_cancel(cancelled)?;
        let count = decoder.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > DATABASE_LIMIT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "The city data is larger than expected.",
            )
            .into());
        }
        output.write_all(&buffer[..count])?;
    }
    check_cancel(cancelled)?;
    output.sync_all()?;
    drop(output);
    check_cancel(cancelled)?;
    progress(Phase::Validating);
    check_cancel(cancelled)?;
    validate(&candidate)?;
    check_cancel(cancelled)?;
    Ok(candidate)
}

fn validate(candidate: &Candidate) -> io::Result<()> {
    let database = Database::open(&candidate.path, CITIES)?;
    database.reader.verify().map_err(invalid)
}

impl Geolocation {
    /// Serializes the short commit with lookup readers. The caller holds this
    /// owner only on a worker; cancellation cannot interrupt a commit halfway.
    pub fn install(&mut self, candidate: Candidate, directory: &Path) -> io::Result<Report> {
        let target = directory.join(CURRENT);
        let backup = directory.join(BACKUP);
        let target_exists = target.try_exists()?;
        let serves_backup = self
            .cities
            .database()
            .is_some_and(|database| database.path == backup);
        if !serves_backup {
            let _ = std::fs::remove_file(&backup);
        }
        // Windows replaces no mapped file. From here to the end, a backup that
        // exists holds the data that was in use.
        self.cities = Dataset::Missing;
        let kept = windows_path(&backup);
        // SAFETY: Paths are owned same-directory files. Native strings live for
        // each synchronous worker call; the map/UI holds no file/owner borrow.
        let replaced = unsafe {
            if target_exists {
                ReplaceFileW(
                    &windows_path(&target),
                    &windows_path(&candidate.path),
                    if serves_backup {
                        PCWSTR::null()
                    } else {
                        PCWSTR(kept.as_ptr())
                    },
                    REPLACE_FILE_FLAGS(0),
                    None,
                    None,
                )
            } else {
                MoveFileExW(
                    &windows_path(&candidate.path),
                    &windows_path(&target),
                    MOVEFILE_WRITE_THROUGH,
                )
            }
        }
        .map_err(|error| io::Error::other(error.to_string()))
        .and_then(|_| {
            #[cfg(test)]
            native_checks::after_replace(&target, &backup)?;
            Database::open(&target, CITIES)
        });
        match replaced {
            Ok(database) => {
                self.cities = Dataset::Ready(Box::new(database));
                self.version += 1;
                let _ = std::fs::remove_file(&backup);
                Ok(self.report())
            }
            Err(error) => {
                // Without a backup, the earlier data never left its place. If
                // another process blocks the move, the backup serves from there.
                // SAFETY: This moves only our own file, after its mapping ended.
                unsafe {
                    let _ = MoveFileExW(
                        &windows_path(&backup),
                        &windows_path(&target),
                        MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
                    );
                }
                self.cities = load_city(directory);
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn months_sort_by_date_also_across_a_year() {
        let january = Month {
            year: 2027,
            month: 1,
        };
        assert_eq!(january.previous().name(), "2026-12");
        assert!(january.name() > january.previous().name());
        assert!(may_be_newer("2026-10"));
        assert!(!may_be_newer("9999-12"));
    }
    #[test]
    fn a_download_that_stops_leaves_no_file() {
        let name = format!("netmap-stopped-{}.part", std::process::id());
        let path = std::env::temp_dir().join(name);
        let stop = || -> io::Result<()> {
            let (_candidate, mut output) = Candidate::create(path.clone())?;
            output.write_all(b"part")?;
            Err(io::Error::other("Disk is full"))
        };
        assert_eq!(stop().unwrap_err().to_string(), "Disk is full");
        assert!(!path.exists());
    }

    #[test]
    fn january_falls_back_to_december_of_the_previous_year() {
        assert_eq!(
            Month {
                year: 2026,
                month: 1
            }
            .previous()
            .path(),
            "/free/dbip-city-lite-2025-12.mmdb.gz"
        );
        assert_eq!(
            Month {
                year: 2026,
                month: 10
            }
            .previous()
            .path(),
            "/free/dbip-city-lite-2026-09.mmdb.gz"
        );
    }

    #[test]
    #[ignore = "Uses NETMAP_TEST_CITY_DATABASE from a completed owned download"]
    fn blocked_replacement_preserves_version_and_backup_survives_restart() {
        let source = PathBuf::from(
            std::env::var_os("NETMAP_TEST_CITY_DATABASE").expect("Set NETMAP_TEST_CITY_DATABASE"),
        );
        let directory = std::env::temp_dir().join(format!(
            "netmap-install-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        let target = directory.join("city.mmdb");
        std::fs::copy(&source, &target).unwrap();
        let mut geo = Geolocation {
            cities: load(&target, CITIES),
            countries: Dataset::Missing,
            version: 41,
        };
        let address = "8.8.8.8".parse().unwrap();
        let before = geo.find(address).unwrap();
        assert!(before.as_ref().unwrap().point.is_some());
        let blocker = Database::open(&target, CITIES).unwrap();
        let path = directory.join(UNPACKED);
        std::fs::copy(&source, &path).unwrap();
        let candidate = Candidate { path: path.clone() };
        assert!(geo.install(candidate, &directory).is_err());
        assert_eq!(geo.version, 41);
        assert_eq!(geo.find(address).unwrap(), before);
        drop(blocker);
        drop(geo);
        // NetMap ended after the old file moved and before the new one opened.
        let backup = directory.join(BACKUP);
        std::fs::rename(&target, &backup).unwrap();
        std::fs::write(&target, "damaged").unwrap();
        let mut restarted = Geolocation::default();
        let report = restarted.load(&directory.join("no assets"), &directory);
        assert!(matches!(report.cities, Availability::Ready { .. }));
        assert_eq!(restarted.find(address).unwrap(), before);
        std::fs::copy(&source, &path).unwrap();
        let report = restarted.install(Candidate { path }, &directory).unwrap();
        assert_eq!(report.version, 2);
        assert_eq!(restarted.find(address).unwrap(), before);
        assert!(!backup.exists());
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 1);
        drop(restarted);
        std::fs::remove_file(&target).unwrap();
        std::fs::remove_dir(&directory).unwrap();
    }
}
