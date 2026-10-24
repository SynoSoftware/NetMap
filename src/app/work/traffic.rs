use std::{collections::HashMap, net::IpAddr, sync::Arc};

use crate::{
    connections::{Coverage, Process, ProcessId, Rates, Snapshot},
    geolocation::Location,
};

/// Prepared beside the map and rows from the same visible observations. Multiple
/// sockets to one remote address/application contribute once to each ranking.
pub(super) fn describe(
    snapshot: &Snapshot,
    processes: &HashMap<ProcessId, Process>,
    locations: &HashMap<IpAddr, Option<Location>>,
) -> Arc<str> {
    let mut totals: HashMap<(IpAddr, Option<ProcessId>), Rates> = HashMap::new();
    for observation in snapshot.observations.iter() {
        if let Some(rates) = observation.rates {
            let total = totals
                .entry((
                    observation.tuple.remote.address(),
                    observation.tuple.process,
                ))
                .or_insert(Rates {
                    received: 0.0,
                    sent: 0.0,
                });
            total.received += rates.received;
            total.sent += rates.sent;
        }
    }
    let mut sources: Vec<_> = totals
        .into_iter()
        .map(|((address, owner), rates)| {
            let location = locations.get(&address).and_then(Option::as_ref);
            let place = location.map(|location| {
                location.city.as_deref().map_or_else(
                    || location.country.to_string(),
                    |city| format!("{city}, {}", location.country),
                )
            });
            let application = owner
                .and_then(|owner| processes.get(&owner))
                .and_then(|process| process.name.as_deref())
                .map_or_else(
                    || {
                        owner.map_or_else(
                            || "Owner not reported".into(),
                            |owner| format!("PID {}", owner.pid),
                        )
                    },
                    str::to_string,
                );
            let label = format!(
                "{}{address} · {application}",
                place.map_or_else(String::new, |place| format!("{place} · "))
            );
            (label, rates)
        })
        .collect();
    let mut lines = Vec::new();
    if snapshot.coverage != Coverage::Complete {
        lines.push("Partial capture · observed traffic only".to_string());
    } else if snapshot
        .observations
        .iter()
        .any(|observation| observation.rates.is_none())
    {
        lines.push("Partial traffic detail · some rates unavailable".to_string());
    }
    for received in [true, false] {
        let rate = |rates: Rates| if received { rates.received } else { rates.sent };
        sources
            .sort_unstable_by(|a, b| rate(b.1).total_cmp(&rate(a.1)).then_with(|| a.0.cmp(&b.0)));
        for (label, rates) in sources
            .iter()
            .filter(|(_, rates)| rate(*rates) > 0.0)
            .take(3)
        {
            lines.push(format!(
                "{} {} · {} {label}",
                if received { "↓" } else { "↑" },
                amount(rate(*rates)),
                if received { "From" } else { "To" }
            ));
        }
    }
    lines.join("\n").into()
}

fn amount(mut bytes: f64) -> String {
    for unit in ["B/s", "KiB/s", "MiB/s", "GiB/s"] {
        if bytes < 1024.0 || unit == "GiB/s" {
            return format!("{bytes:.1} {unit}");
        }
        bytes /= 1024.0;
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::{Bytes, Counts, Window};

    #[test]
    fn sources_rank_numeric_totals_without_losing_unknown_owners_or_double_counting_sockets() {
        let mut observations = crate::app::native_checks::observations();
        for (index, observation) in observations.iter_mut().enumerate() {
            observation.rates = (index < 3).then_some(Rates {
                received: if index == 2 {
                    13.0 * 1_048_576.0
                } else {
                    1024.0
                },
                sent: if index == 0 { 512.0 } else { 0.0 },
            });
        }
        observations[2].tuple.process = None;
        let mut snapshot = Snapshot {
            observations: observations.into(),
            counts: Counts::default(),
            interval: Window {
                begin: std::time::Duration::ZERO,
                end: std::time::Duration::from_secs(2),
            },
            coverage: Coverage::Lost {
                events: 1,
                buffers: 0,
            },
            bytes: Bytes::default(),
            unattributed: Bytes::default(),
            total_bytes: Bytes::default(),
            rates: None,
            ambiguous_events: 0,
        };
        let text = describe(&snapshot, &HashMap::new(), &HashMap::new());
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines[0], "Partial capture · observed traffic only");
        assert!(lines[1].contains("13.0 MiB/s · From 1.1.1.1 · Owner not reported"));
        assert!(lines[2].contains("2.0 KiB/s · From 8.8.8.8"));
        assert!(lines[3].contains("512.0 B/s · To 8.8.8.8"));
        assert_eq!(lines.len(), 4);
        snapshot.coverage = Coverage::Complete;
        assert!(
            describe(&snapshot, &HashMap::new(), &HashMap::new())
                .starts_with("Partial traffic detail · some rates unavailable\n")
        );
    }
}
