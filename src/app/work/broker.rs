use crate::{
    app::settings::{Preferences, storage},
    connections::{Collector, Highlight, Publication, pipe},
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

pub(super) type Latest = Arc<Mutex<Option<Publication>>>;

pub(super) fn collect(
    data: PathBuf,
    latest: Latest,
    retired: Arc<AtomicBool>,
    consumers: std::sync::mpsc::SyncSender<crate::connections::etw::Consumer>,
) -> Result<(), String> {
    let (mut collector, consumer) = Collector::new().map_err(|error| error.to_string())?;
    let consumer = consumer.ok_or("Whole-PC collection requires tracing rights")?;
    consumers
        .send(consumer)
        .map_err(|_| "Trace worker unavailable")?;
    let mut highlight = Preferences::default().highlight();
    while !retired.load(Ordering::Acquire) {
        // All clients use this user's canonical committed preferences. The
        // pipe stays read-only; no viewer can mutate collection policy.
        let sample = collector.collect(|| {
            highlight = refresh_highlight(&data, highlight);
            highlight
        });
        if let Some(publication) = sample.map_err(|error| error.to_string())? {
            let previous = latest
                .lock()
                .map_err(|_| "Collector publication unavailable")?
                .replace(publication);
            drop(previous);
        }
        thread::sleep(Collector::POLL_INTERVAL);
    }
    Ok(())
}

/// Keeps the last choice while the file is missing, damaged or being replaced.
fn refresh_highlight(data: &std::path::Path, previous: Highlight) -> Highlight {
    storage::peek(data).map_or(previous, |preferences| preferences.highlight())
}

/// Gives the publications to the viewers, until it has had none for a while,
/// and then tells `ends` how that went.
pub(super) fn serve(
    latest: Latest,
    retired: Arc<AtomicBool>,
    ends: mpsc::Sender<Result<(), String>>,
) {
    let mut server = match pipe::Server::new() {
        Ok(server) => server,
        Err(error) => {
            let _ = ends.send(Err(error.to_string()));
            return;
        }
    };
    let result = run_server(&mut server, &latest, &retired);
    // Closing the pipes waits for Windows. The end is told first, so the time
    // limit of the collector's end also covers that wait.
    let _ = ends.send(result);
}

fn run_server(
    server: &mut pipe::Server,
    latest: &Latest,
    retired: &AtomicBool,
) -> Result<(), String> {
    // Five cadences for initial subscription, three for reconnect. The helper
    // never becomes an unattended logon-wide service after viewers exit.
    let mut deadline = Instant::now() + Duration::from_secs(10);
    let mut last_sample = None;
    while !retired.load(Ordering::Acquire) {
        let publication = latest
            .lock()
            .map_err(|_| "Collector publication unavailable")?
            .clone();
        if let Some(publication) = publication
            && last_sample != Some(publication.sampled)
        {
            server
                .publish(&publication)
                .map_err(|error| error.to_string())?;
            last_sample = Some(publication.sampled);
        }
        server.poll().map_err(|error| error.to_string())?;
        if server.has_clients() {
            deadline = Instant::now() + Duration::from_secs(6);
        }
        if Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saving_preferences_does_not_stop_collection_or_change_retention_early() {
        let directory =
            std::env::temp_dir().join(format!("netmap-broker-settings-{}", std::process::id()));
        let previous = Highlight {
            bright: Duration::from_secs(7),
            fade: Duration::from_secs(9),
        };
        {
            let _transaction = crate::app::storage::File::open(&directory, "preferences").unwrap();
            let retained = refresh_highlight(&directory, previous);
            assert_eq!(retained.bright, previous.bright);
            assert_eq!(retained.fade, previous.fade);
        }
        storage::change(&directory, |saved| {
            saved.bright_seconds = 20;
            Ok(())
        })
        .unwrap();
        assert_eq!(
            refresh_highlight(&directory, previous).bright,
            Duration::from_secs(20)
        );
        std::fs::write(directory.join("preferences.txt"), "damaged").unwrap();
        assert_eq!(
            refresh_highlight(&directory, previous).bright,
            previous.bright
        );
        std::fs::remove_dir_all(directory).unwrap();
    }
}
