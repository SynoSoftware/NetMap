use std::{
    collections::{HashMap, HashSet},
    net::IpAddr,
    sync::Arc,
};

use crate::{connections::Snapshot, geolocation::Location};

/// The text under the speeds: the PC's connections and countries.
pub(super) fn describe(
    snapshot: &Snapshot,
    locations: &HashMap<IpAddr, Option<Location>>,
) -> Arc<str> {
    let count = |count: usize, one: &str, more: &str| {
        format!("{count} {}", if count == 1 { one } else { more })
    };
    let remote: Vec<_> = snapshot
        .observations
        .iter()
        .map(|observation| observation.tuple.remote.address())
        .filter(|address| !address.is_loopback())
        .collect();
    let countries: HashSet<_> = remote
        .iter()
        .filter_map(|address| locations.get(address)?.as_ref())
        .map(|location| &location.code)
        .collect();
    let mut text = count(remote.len(), "connection", "connections");
    if !countries.is_empty() {
        text += " · ";
        text += &count(countries.len(), "country", "countries");
    }
    text.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::{Bytes, Counts, Coverage, Window};

    #[test]
    fn the_counts_leave_out_this_pc() {
        let snapshot = Snapshot {
            observations: crate::app::native_checks::observations().into(),
            counts: Counts::default(),
            interval: Window {
                begin: std::time::Duration::ZERO,
                end: std::time::Duration::from_secs(2),
            },
            coverage: Coverage::Complete,
            bytes: Bytes::default(),
            unattributed: Bytes::default(),
            total_bytes: Bytes::default(),
            rates: None,
            ambiguous_events: 0,
        };
        let place = |code: &str| {
            Some(Location {
                code: code.into(),
                country: code.into(),
                city: None,
                point: None,
            })
        };
        let mut locations = HashMap::from([
            ("8.8.8.8".parse().unwrap(), place("US")),
            ("1.1.1.1".parse().unwrap(), None),
        ]);
        assert_eq!(&*describe(&snapshot, &HashMap::new()), "4 connections");
        assert_eq!(
            &*describe(&snapshot, &locations),
            "4 connections · 1 country"
        );
        locations.insert("9.9.9.9".parse().unwrap(), place("CH"));
        assert_eq!(
            &*describe(&snapshot, &locations),
            "4 connections · 2 countries"
        );
    }
}
