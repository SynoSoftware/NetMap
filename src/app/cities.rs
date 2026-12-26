use super::{Problem, UPDATE_CITIES};
use crate::geolocation::{
    Availability, Report,
    dataset::{self, Error, Phase},
};
use std::time::{Duration, Instant};

/// How long NetMap waits before it asks the server for newer data again.
const CHECK_PAUSE: Duration = Duration::from_hours(1);

#[derive(Default)]
enum Download {
    #[default]
    Idle,
    Running(Phase),
    Failed,
}

/// When NetMap gets city data, by itself or for the person. The report of the
/// location reader says which data is there, so each question takes it.
#[derive(Default)]
pub struct Cities {
    download: Download,
    /// Whether NetMap gets missing data by itself.
    completes: bool,
    /// The month of the data that the server has newer data for.
    outdated: Option<Box<str>>,
    checked: Option<Instant>,
}

impl Cities {
    /// Lets NetMap get missing data by itself, now and after a failure when the
    /// network changes.
    pub fn allow_download(&mut self) {
        self.completes = true;
    }

    /// Lets a download that failed start again.
    pub fn network_changed(&mut self) {
        if matches!(self.download, Download::Failed) {
            self.download = Download::Idle;
        }
    }

    pub fn started(&mut self) {
        self.progress(Phase::Downloading {
            bytes: 0,
            total: None,
        });
    }

    pub fn progress(&mut self, phase: Phase) {
        self.download = Download::Running(phase);
    }

    pub fn finished(&mut self, result: Result<(), Error>) -> Result<(), Problem> {
        match result {
            Ok(()) | Err(Error::Cancelled) => {
                self.download = Download::Idle;
                Ok(())
            }
            Err(error) => {
                self.download = Download::Failed;
                Err(Problem {
                    title: "City data couldn't be downloaded",
                    text: format!(
                        "{error}\nTo try again, open the menu and select {UPDATE_CITIES}."
                    ),
                })
            }
        }
    }

    /// The server has newer data than that of `month`.
    pub fn outdated(&mut self, month: Box<str>) {
        self.outdated = Some(month);
    }

    /// What the map says about the city data; nothing while it is there.
    pub fn status(&self) -> Option<String> {
        match &self.download {
            Download::Running(Phase::Downloading {
                bytes,
                total: Some(total),
            }) => Some(format!(
                "Getting city data · {}%",
                bytes * 100 / (*total).max(1)
            )),
            Download::Running(Phase::Downloading { total: None, .. }) => {
                Some("Getting city data".into())
            }
            Download::Running(_) => Some("Preparing city data".into()),
            Download::Idle | Download::Failed => None,
        }
    }

    pub fn can_download(&self, report: Option<&Report>) -> bool {
        report.is_some() && !matches!(self.download, Download::Running(_))
    }

    /// Whether there is data to get: any while there is none, and then only
    /// newer data.
    pub fn can_update(&self, report: Option<&Report>) -> bool {
        let month = month(report);
        self.can_download(report) && (month.is_none() || self.outdated.as_deref() == month)
    }

    /// Whether NetMap gets the missing data by itself now.
    pub fn downloads_by_itself(&self, report: Option<&Report>) -> bool {
        self.completes
            && report.is_some()
            && month(report).is_none()
            && matches!(self.download, Download::Idle)
    }

    /// The month to ask the server about now: once an hour while the calendar
    /// allows newer data and none is known.
    pub fn check(&mut self, report: Option<&Report>, now: Instant) -> Option<Box<str>> {
        let month = month(report)?;
        let recent = |checked| now.saturating_duration_since(checked) < CHECK_PAUSE;
        if !self.completes
            || self.outdated.as_deref() == Some(month)
            || self.checked.is_some_and(recent)
            || !dataset::may_be_newer(month)
        {
            return None;
        }
        self.checked = Some(now);
        Some(month.into())
    }

    #[cfg(test)]
    pub fn failed(&self) -> bool {
        matches!(self.download, Download::Failed)
    }
}

/// The month of the city data in use. Data that can't be read counts as none.
fn month(report: Option<&Report>) -> Option<&str> {
    match &report?.cities {
        Availability::Ready { month } => Some(month),
        Availability::Missing | Availability::Failed(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn netmap_gets_missing_data_by_itself_until_a_download_fails() {
        let missing = Report {
            version: 1,
            cities: Availability::Missing,
        };
        let unreadable = Report {
            version: 1,
            cities: Availability::Failed("It is damaged.".into()),
        };
        let mut cities = Cities::default();
        // The screen saver never allows it.
        assert!(!cities.downloads_by_itself(Some(&missing)));
        cities.allow_download();
        assert!(!cities.downloads_by_itself(None));
        assert!(cities.downloads_by_itself(Some(&missing)));
        assert!(cities.downloads_by_itself(Some(&unreadable)));

        cities.started();
        assert!(!cities.downloads_by_itself(Some(&missing)));
        let failure = Error::File(std::io::Error::other("Disk is full"));
        assert!(cities.finished(Err(failure)).is_err());
        assert!(!cities.downloads_by_itself(Some(&missing)));
        assert!(cities.can_update(Some(&missing)));
        cities.network_changed();
        assert!(cities.downloads_by_itself(Some(&missing)));

        // A network change leaves a download that runs alone.
        cities.started();
        cities.network_changed();
        assert!(!cities.can_download(Some(&missing)));
    }

    #[test]
    fn netmap_asks_for_newer_data_once_an_hour_until_it_knows_of_some() {
        // A month so long ago that the calendar always allows newer data.
        let old = Report {
            version: 1,
            cities: Availability::Ready {
                month: "2000-01".into(),
            },
        };
        let now = Instant::now();
        let mut cities = Cities::default();
        assert_eq!(cities.check(Some(&old), now), None);
        cities.allow_download();
        assert_eq!(cities.check(None, now), None);
        assert_eq!(cities.check(Some(&old), now).as_deref(), Some("2000-01"));
        let early = now + CHECK_PAUSE - Duration::from_secs(1);
        assert_eq!(cities.check(Some(&old), early), None);
        let later = now + CHECK_PAUSE;
        assert!(cities.check(Some(&old), later).is_some());
        cities.outdated("2000-01".into());
        assert_eq!(cities.check(Some(&old), later + CHECK_PAUSE), None);
    }
}
