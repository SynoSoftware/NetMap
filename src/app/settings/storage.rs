use super::{Detail, Origin, Preferences, Shortcut, Theme};
use crate::geography::Point;
use std::{io, path::Path};

/// Stands between the names of displays, which cannot hold it.
const NEXT: &str = "|";

fn encode(value: &Preferences) -> String {
    let (origin, point) = match value.origin {
        Origin::Automatic => (
            "automatic",
            Point {
                latitude: 0.0,
                longitude: 0.0,
            },
        ),
        Origin::Manual(point) => ("manual", point),
    };
    format!(
        "NetMap preferences 1\ndetail={}\nbright={}\nfade={}\norigin={origin}\nlatitude={}\nlongitude={}\ndesktop={}\nmonitor={}\nmove_key={}\ntheme={}\n",
        match value.detail {
            Detail::Countries => "countries",
            Detail::Cities => "cities",
        },
        value.bright_seconds,
        value.fade_seconds,
        point.latitude,
        point.longitude,
        value.desktop,
        value.monitors.join(NEXT),
        value.move_key,
        match value.theme {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        },
    )
}

/// Whether NetMap can use the choices, and the file can hold them.
fn valid(value: &Preferences) -> bool {
    // The shared frame clock represents elapsed time in u64 milliseconds.
    let highlight = value
        .bright_seconds
        .checked_add(value.fade_seconds)
        .and_then(|seconds| seconds.checked_mul(1000));
    let placed = match value.origin {
        Origin::Automatic => true,
        Origin::Manual(point) => {
            (-90.0..=90.0).contains(&point.latitude) && (-180.0..=180.0).contains(&point.longitude)
        }
    };
    value.bright_seconds > 0
        && highlight.is_some()
        && placed
        && value.monitors.iter().all(|monitor| {
            monitor.len() <= 256
                && !monitor.contains(NEXT)
                && !monitor.chars().any(char::is_control)
        })
}

fn decode(text: &str) -> io::Result<Preferences> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "The settings file is damaged.");
    let mut lines = text.lines();
    if lines.next() != Some("NetMap preferences 1") {
        return Err(invalid());
    }
    let mut fields = std::collections::HashMap::new();
    for line in lines {
        let (key, value) = line.split_once('=').ok_or_else(invalid)?;
        // Earlier versions could hide programs, with one such line for each.
        if key != "excluded" && fields.insert(key, value).is_some() {
            return Err(invalid());
        }
    }
    let field = |key| fields.get(key).copied().ok_or_else(invalid);
    let value = Preferences {
        detail: match field("detail")? {
            "countries" => Detail::Countries,
            "cities" => Detail::Cities,
            _ => return Err(invalid()),
        },
        theme: match fields.get("theme").copied() {
            None | Some("system") => Theme::System,
            Some("light") => Theme::Light,
            Some("dark") => Theme::Dark,
            _ => return Err(invalid()),
        },
        bright_seconds: field("bright")?.parse().map_err(|_| invalid())?,
        fade_seconds: field("fade")?.parse().map_err(|_| invalid())?,
        origin: match field("origin")? {
            "automatic" => Origin::Automatic,
            "manual" => Origin::Manual(Point {
                latitude: field("latitude")?.parse().map_err(|_| invalid())?,
                longitude: field("longitude")?.parse().map_err(|_| invalid())?,
            }),
            _ => return Err(invalid()),
        },
        desktop: match fields.get("desktop").copied() {
            None => Preferences::default().desktop,
            Some(desktop) => desktop.parse().map_err(|_| invalid())?,
        },
        monitors: fields
            .get("monitor")
            .copied()
            .unwrap_or_default()
            .split(NEXT)
            .filter(|monitor| !monitor.is_empty())
            .map(Into::into)
            .collect(),
        move_key: match fields.get("move_key") {
            None => Shortcut::default(),
            Some(key) => key.parse().map_err(|()| invalid())?,
        },
    };
    if valid(&value) {
        Ok(value)
    } else {
        Err(invalid())
    }
}

// Only registered workers call these I/O entry points. A rollback file is
// authoritative until its removal commits a replacement, including after a
// crash or a partially failed native rename. Never infer success from the new
// canonical file alone while that recovery record still exists.
pub fn load(directory: &Path) -> io::Result<Preferences> {
    read_current(&crate::app::storage::File::open(directory, "preferences")?)
}

/// For the collector. It has administrator rights, so in the person's own folder
/// it must only read: another program could turn a write there against Windows.
pub fn peek(directory: &Path) -> io::Result<Preferences> {
    crate::app::storage::File::peek(directory, "preferences").and_then(|text| decode(&text))
}

fn read_current(file: &crate::app::storage::File<'_>) -> io::Result<Preferences> {
    match file.read() {
        Ok(text) => decode(&text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Preferences::default()),
        Err(error) => Err(error),
    }
}

pub fn save(directory: &Path, previous: &Preferences, desired: &Preferences) -> io::Result<()> {
    if !valid(desired) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "NetMap can't use these settings.",
        ));
    }
    // Another NetMap process must not interleave this small transaction. An
    // exclusive non-waiting open gives it a retryable error. The empty file
    // persists; the native handle owns the lock and cannot leave a stale lock.
    let file = crate::app::storage::File::open(directory, "preferences")?;
    let previous = match read_current(&file) {
        Ok(previous) => previous,
        Err(error) if error.kind() == io::ErrorKind::InvalidData => previous.clone(),
        Err(error) => return Err(error),
    };
    file.commit(&encode(&previous), &encode(desired))
}

#[cfg(test)]
mod tests {
    use super::*;
    const FILE_NAME: &str = "preferences.txt";
    const ROLLBACK: &str = "preferences.rollback";
    const LOCK: &str = "preferences.lock";
    use std::{
        fs::{self, OpenOptions},
        os::windows::fs::OpenOptionsExt,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn saved_choices_round_trip_and_malformed_values_are_rejected() {
        let value = Preferences {
            origin: Origin::Manual(Point {
                latitude: -5.5,
                longitude: 123.25,
            }),
            detail: Detail::Cities,
            theme: Theme::Dark,
            desktop: true,
            monitors: vec![r"\\.\DISPLAY4".into(), r"\\.\DISPLAY5".into()],
            move_key: "Ctrl+Shift+F9".parse().unwrap(),
            ..Preferences::default()
        };
        assert_eq!(decode(&encode(&value)).unwrap(), value);
        assert!(decode(&encode(&value).replace("bright=10", "bright=0")).is_err());
        assert!(decode(&encode(&value).replace("123.25", "NaN")).is_err());
        assert!(decode(&(encode(&value) + "bright=20\n")).is_err());
        let legacy = encode(&Preferences::default())
            .lines()
            .filter(|line| {
                !line.starts_with("desktop=")
                    && !line.starts_with("monitor=")
                    && !line.starts_with("move_key=")
                    && !line.starts_with("theme=")
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(decode(&legacy).unwrap(), Preferences::default());
        let removed = "speeds=top-left\nshow_cpu=true\nexcluded=C:\\a.exe\nexcluded=C:\\b.exe\n";
        assert_eq!(decode(&(encode(&value) + removed)).unwrap(), value);
        assert!(decode(&encode(&value).replace("theme=dark", "theme=invalid")).is_err());
        assert!(decode(&encode(&value).replace("desktop=true", "desktop=1")).is_err());
        assert!(decode(&encode(&value).replace(r"\\.\DISPLAY4", "bad\0monitor")).is_err());
        assert!(decode(&encode(&value).replace("fade=20", "fade=18446744073709551615")).is_err());
    }

    #[test]
    fn blocked_commit_keeps_previous_choices_recoverable_after_restart() {
        let directory = std::env::temp_dir().join(format!(
            "netmap-preferences-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let previous = Preferences::default();
        let desired = Preferences {
            bright_seconds: 15,
            ..previous.clone()
        };
        save(&directory, &previous, &previous).unwrap();
        let blocker = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(directory.join(FILE_NAME))
            .unwrap();
        assert!(save(&directory, &previous, &desired).is_err());
        assert_eq!(load(&directory).unwrap(), previous);
        drop(blocker);
        // Even a new canonical file cannot win before rollback removal.
        fs::write(directory.join(FILE_NAME), encode(&desired)).unwrap();
        assert_eq!(load(&directory).unwrap(), previous);
        save(&directory, &previous, &desired).unwrap();
        assert_eq!(load(&directory).unwrap(), desired);
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 2);
        let lock = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(directory.join(LOCK))
            .unwrap();
        assert!(save(&directory, &desired, &previous).is_err());
        assert!(load(&directory).is_err());
        assert!(!directory.join(ROLLBACK).exists());
        drop(lock);
        assert_eq!(load(&directory).unwrap(), desired);
        fs::remove_file(directory.join(FILE_NAME)).unwrap();
        fs::remove_file(directory.join(LOCK)).unwrap();
        fs::remove_dir(directory).unwrap();
    }
}
