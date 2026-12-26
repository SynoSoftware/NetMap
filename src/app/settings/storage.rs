use super::{Detail, Preferences, Theme};
use crate::map::{DotSpeed, Dots};
use std::{io, path::Path};

/// Stands between the names of displays, which cannot hold it.
const NEXT: &str = "|";

fn encode(value: &Preferences) -> String {
    format!(
        "NetMap preferences 1\ndetail={}\nbright={}\nfade={}\ndesktop={}\nmonitor={}\nmove_key={}\ntheme={}\ndots={}\ndot_speed={}\nstats={}\n",
        match value.detail {
            Detail::Countries => "countries",
            Detail::Cities => "cities",
        },
        value.bright_seconds,
        value.fade_seconds,
        value.desktop,
        value.monitors.join(NEXT),
        value.move_key,
        match value.theme {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        },
        match value.dots {
            Dots::Off => "off",
            Dots::Window => "window",
            Dots::Everywhere => "everywhere",
        },
        match value.dot_speed {
            DotSpeed::Slow => "slow",
            DotSpeed::Medium => "medium",
            DotSpeed::Fast => "fast",
        },
        value.stats,
    )
}

/// Whether NetMap can use the choices, and the file can hold them.
fn valid(value: &Preferences) -> bool {
    // The shared frame clock represents elapsed time in u64 milliseconds.
    let highlight = value
        .bright_seconds
        .checked_add(value.fade_seconds)
        .and_then(|seconds| seconds.checked_mul(1000));
    value.bright_seconds > 0
        && highlight.is_some()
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
    let required = |key| fields.get(key).copied().ok_or_else(invalid);
    let mut value = Preferences {
        detail: match required("detail")? {
            "countries" => Detail::Countries,
            "cities" => Detail::Cities,
            _ => return Err(invalid()),
        },
        bright_seconds: required("bright")?.parse().map_err(|_| invalid())?,
        fade_seconds: required("fade")?.parse().map_err(|_| invalid())?,
        ..Preferences::default()
    };
    // The files of earlier versions lack some of the other choices.
    if let Some(&theme) = fields.get("theme") {
        value.theme = match theme {
            "system" => Theme::System,
            "light" => Theme::Light,
            "dark" => Theme::Dark,
            _ => return Err(invalid()),
        };
    }
    if let Some(desktop) = fields.get("desktop") {
        value.desktop = desktop.parse().map_err(|_| invalid())?;
    }
    if let Some(monitors) = fields.get("monitor") {
        value.monitors = monitors
            .split(NEXT)
            .filter(|monitor| !monitor.is_empty())
            .map(Into::into)
            .collect();
    }
    if let Some(key) = fields.get("move_key") {
        value.move_key = key.parse().map_err(|()| invalid())?;
    }
    if let Some(&dots) = fields.get("dots") {
        value.dots = match dots {
            "off" => Dots::Off,
            "window" => Dots::Window,
            "everywhere" => Dots::Everywhere,
            _ => return Err(invalid()),
        };
    }
    if let Some(&speed) = fields.get("dot_speed") {
        value.dot_speed = match speed {
            "slow" => DotSpeed::Slow,
            "medium" => DotSpeed::Medium,
            "fast" => DotSpeed::Fast,
            _ => return Err(invalid()),
        };
    }
    if let Some(stats) = fields.get("stats") {
        value.stats = stats.parse().map_err(|_| invalid())?;
    }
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

/// Changes the saved choices, and returns them as they are now. `change` gets
/// what the file holds, so a file that can't be read is never overwritten; one
/// with damaged contents gets the defaults.
pub fn change(
    directory: &Path,
    change: impl FnOnce(&mut Preferences) -> io::Result<()>,
) -> io::Result<Preferences> {
    // Another NetMap process must not interleave this small transaction. An
    // exclusive non-waiting open gives it a retryable error. The empty file
    // persists; the native handle owns the lock and cannot leave a stale lock.
    let file = crate::app::storage::File::open(directory, "preferences")?;
    let previous = match read_current(&file) {
        Ok(previous) => previous,
        Err(error) if error.kind() == io::ErrorKind::InvalidData => Preferences::default(),
        Err(error) => return Err(error),
    };
    let mut desired = previous.clone();
    change(&mut desired)?;
    if !valid(&desired) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "NetMap can't use these settings.",
        ));
    }
    file.commit(&encode(&previous), &encode(&desired))?;
    Ok(desired)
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
            detail: Detail::Cities,
            theme: Theme::Dark,
            desktop: true,
            monitors: vec![r"\\.\DISPLAY4".into(), r"\\.\DISPLAY5".into()],
            move_key: "Ctrl+Shift+F9".parse().unwrap(),
            dots: Dots::Everywhere,
            dot_speed: DotSpeed::Slow,
            stats: true,
            ..Preferences::default()
        };
        assert_eq!(decode(&encode(&value)).unwrap(), value);
        assert!(decode(&encode(&value).replace("bright=10", "bright=0")).is_err());
        assert!(decode(&(encode(&value) + "bright=20\n")).is_err());
        let legacy = encode(&Preferences::default())
            .lines()
            .filter(|line| {
                !line.starts_with("desktop=")
                    && !line.starts_with("monitor=")
                    && !line.starts_with("move_key=")
                    && !line.starts_with("theme=")
                    && !line.starts_with("dots=")
                    && !line.starts_with("dot_speed=")
                    && !line.starts_with("stats=")
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(decode(&legacy).unwrap(), Preferences::default());
        assert!(decode("NetMap preferences 1\n").is_err());
        let removed = "speeds=top-left\nshow_cpu=true\norigin=manual\nlatitude=-5.5\nlongitude=123.25\nexcluded=C:\\a.exe\nexcluded=C:\\b.exe\n";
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
        let save = |desired: &Preferences| {
            change(&directory, |saved| {
                saved.clone_from(desired);
                Ok(())
            })
        };
        save(&previous).unwrap();
        let blocker = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(directory.join(FILE_NAME))
            .unwrap();
        assert!(save(&desired).is_err());
        assert_eq!(load(&directory).unwrap(), previous);
        drop(blocker);
        // Even a new canonical file cannot win before rollback removal.
        fs::write(directory.join(FILE_NAME), encode(&desired)).unwrap();
        assert_eq!(load(&directory).unwrap(), previous);
        assert_eq!(peek(&directory).unwrap(), previous);
        assert_eq!(save(&desired).unwrap(), desired);
        assert_eq!(load(&directory).unwrap(), desired);
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 2);
        let lock = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(directory.join(LOCK))
            .unwrap();
        assert!(save(&previous).is_err());
        assert!(load(&directory).is_err());
        assert!(!directory.join(ROLLBACK).exists());
        drop(lock);
        assert_eq!(load(&directory).unwrap(), desired);
        // Only damaged contents give way to the defaults.
        fs::write(directory.join(FILE_NAME), "damaged").unwrap();
        change(&directory, |saved| {
            assert_eq!(*saved, Preferences::default());
            Ok(())
        })
        .unwrap();
        fs::remove_file(directory.join(FILE_NAME)).unwrap();
        fs::remove_file(directory.join(LOCK)).unwrap();
        fs::remove_dir(directory).unwrap();
    }
}
