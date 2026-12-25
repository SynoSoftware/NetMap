// Lookup policy ported from TinyTorrent2 Geolocation.cs at 95be5335eff5261d4f94b2e77a4bc0db0dcbf151.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use crate::geography::Point;
use maxminddb::{Reader, geoip2};
use memmap2::Mmap;
use std::{
    fs::{File, OpenOptions},
    io,
    net::IpAddr,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    Storage::FileSystem::FILE_SHARE_READ,
    System::Time::FileTimeToSystemTime,
};

pub mod dataset;

const CITIES: &str = "DBIP-City-Lite";
const COUNTRIES: &str = "DBIP-Country-Lite";

#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub code: Box<str>,
    pub country: Box<str>,
    pub city: Option<Box<str>>,
    pub point: Option<Point>,
}

#[derive(Clone, Debug)]
pub enum Availability {
    Missing,
    Ready { month: Box<str>, built: SystemTime },
    Failed(String),
}

impl Availability {
    /// Whether DB-IP has a newer month. It publishes on the first of each one.
    pub fn outdated(&self, now: SystemTime) -> bool {
        const LONGEST_MONTH: Duration = Duration::from_hours(32 * 24);
        matches!(self, Self::Ready { built, .. }
            if now.duration_since(*built).is_ok_and(|age| age > LONGEST_MONTH))
    }
}

#[derive(Clone, Debug)]
pub struct Report {
    pub version: u64,
    pub cities: Availability,
}

#[derive(Default)]
pub struct Geolocation {
    cities: Dataset,
    /// Ships with NetMap and serves while there is no city data.
    countries: Dataset,
    version: u64,
}

#[derive(Default)]
enum Dataset {
    #[default]
    Missing,
    Ready(Box<Database>),
    Failed(String),
}

impl Dataset {
    fn database(&self) -> Option<&Database> {
        if let Self::Ready(database) = self {
            Some(database)
        } else {
            None
        }
    }

    fn availability(&self) -> Availability {
        match self {
            Self::Missing => Availability::Missing,
            Self::Ready(database) => database.availability(),
            Self::Failed(error) => Availability::Failed(error.clone()),
        }
    }
}

struct Database {
    reader: Reader<Mmap>,
    // The read-only guard denies writable/delete opens for the mapping's entire
    // life. Drop the reader before releasing this guard, including replacement.
    _file: File,
    path: PathBuf,
    month: Box<str>,
}

impl Database {
    fn open(path: &Path, kind: &str) -> io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ.0)
            .open(path)?;
        // SAFETY: The retained file guard excludes writers/deletion. A previously
        // opened incompatible writer also prevents this open from succeeding.
        let mapping = unsafe { Mmap::map(&file)? };
        let reader = Reader::from_source(mapping).map_err(invalid)?;
        if reader.metadata().database_type != kind || reader.metadata().build_epoch == 0 {
            return Err(invalid("The data is of another type."));
        }
        let ticks = reader
            .metadata()
            .build_epoch
            .checked_add(11_644_473_600)
            .and_then(|seconds| seconds.checked_mul(10_000_000))
            .ok_or_else(|| invalid("The data has no valid date."))?;
        let time = FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        let mut date = SYSTEMTIME::default();
        // SAFETY: Both records are initialized stack values. Native conversion
        // validates the metadata timestamp without loading a date/time framework.
        unsafe { FileTimeToSystemTime(&time, &mut date) }
            .map_err(|error| invalid(error.to_string()))?;
        let month = format!("{:04}-{:02}", date.wYear, date.wMonth).into_boxed_str();
        Ok(Self {
            reader,
            _file: file,
            path: path.into(),
            month,
        })
    }

    fn availability(&self) -> Availability {
        Availability::Ready {
            month: self.month.clone(),
            built: SystemTime::UNIX_EPOCH + Duration::from_secs(self.reader.metadata().build_epoch),
        }
    }
}

fn invalid(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

impl Geolocation {
    /// All file/mapping access belongs on registered workers. UI code receives
    /// owned locations and this availability report, never a mapped reader.
    pub fn load(&mut self, assets: &Path, data: &Path) -> Report {
        self.countries = load(&assets.join("country.mmdb"), COUNTRIES);
        self.cities = load_city(data);
        self.version += 1;
        self.report()
    }

    pub fn report(&self) -> Report {
        Report {
            version: self.version,
            cities: self.cities.availability(),
        }
    }

    pub fn find(&self, address: IpAddr) -> io::Result<Option<Location>> {
        let Some(database) = self.cities.database().or(self.countries.database()) else {
            return Ok(None);
        };
        // A country record is a city record without a city and a point.
        let record = database
            .reader
            .lookup(address)
            .and_then(|record| record.decode::<geoip2::City>())
            .map_err(invalid)?;
        let Some(record) = record else {
            return Ok(None);
        };
        let Some(code) = record.country.iso_code else {
            return Ok(None);
        };
        if code.len() != 2 || !code.bytes().all(|byte| byte.is_ascii_uppercase()) {
            return Err(invalid("Invalid country code"));
        }
        let place = &record.location;
        let point = place
            .latitude
            .zip(place.longitude)
            .map(|(latitude, longitude)| Point {
                latitude,
                longitude,
            })
            .filter(|point| {
                (-90.0..=90.0).contains(&point.latitude)
                    && (-180.0..=180.0).contains(&point.longitude)
            });
        Ok(Some(Location {
            code: code.into(),
            country: record.country.names.english.unwrap_or(code).into(),
            city: record.city.names.english.map(Into::into),
            point,
        }))
    }
}

fn load(path: &Path, kind: &str) -> Dataset {
    match Database::open(path, kind) {
        Ok(database) => Dataset::Ready(Box::new(database)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Dataset::Missing,
        Err(error) => Dataset::Failed(error.to_string()),
    }
}

fn load_city(directory: &Path) -> Dataset {
    let current = load(&directory.join("city.mmdb"), CITIES);
    if matches!(current, Dataset::Ready(_)) {
        return current;
    }
    // A prior process can end between replacement and reader reopening. An
    // independently flushed backup remains usable even when its restore was
    // blocked; validate it through the same reader and retain its actual path.
    let Ok(entries) = std::fs::read_dir(directory) else {
        return current;
    };
    let mut backups = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            let stamp = name
                .strip_prefix("city-")?
                .strip_suffix(".mmdb.backup")?
                .rsplit_once('-')?
                .1
                .parse::<u128>()
                .ok()?;
            Some((stamp, entry.path()))
        })
        .collect::<Vec<_>>();
    backups.sort_unstable_by_key(|(stamp, _)| std::cmp::Reverse(*stamp));
    for (_, path) in backups {
        if let ready @ Dataset::Ready(_) = load(&path, CITIES) {
            return ready;
        }
    }
    current
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_is_outdated_once_the_next_month_is_out() {
        let built = SystemTime::UNIX_EPOCH + Duration::from_hours(24 * 20_000);
        let ready = Availability::Ready {
            month: "2024-10".into(),
            built,
        };
        assert!(!ready.outdated(built + Duration::from_hours(24 * 31)));
        assert!(ready.outdated(built + Duration::from_hours(24 * 33)));
        // A clock behind the data, and data that is not there, need no update.
        assert!(!ready.outdated(SystemTime::UNIX_EPOCH));
        assert!(!Availability::Missing.outdated(built));
    }

    #[test]
    fn countries_serve_while_there_is_no_city_data() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut geo = Geolocation::default();
        let report = geo.load(&assets, Path::new("no such folder"));
        assert!(matches!(report.cities, Availability::Missing));
        geo.countries.database().unwrap().reader.verify().unwrap();
        let location = geo.find("8.8.8.8".parse().unwrap()).unwrap().unwrap();
        assert_eq!(
            (&*location.code, &*location.country),
            ("US", "United States")
        );
        assert!(location.point.is_none() && location.city.is_none());
        assert!(geo.find("192.168.1.1".parse().unwrap()).unwrap().is_none());
    }
}
