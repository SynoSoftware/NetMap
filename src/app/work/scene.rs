use std::{
    collections::{HashMap, HashSet},
    net::IpAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
    },
};

use super::{Reply, Reporter};
use crate::{
    connections::Snapshot,
    geography::World,
    geolocation::{Geolocation, Location},
    map::model::{Located, Model},
};
use windows_numerics::Vector2;

pub(crate) struct Request {
    pub id: u64,
    pub source: u64,
    pub world: Arc<World>,
    pub snapshot: Arc<Snapshot>,
    pub sampled: std::time::Instant,
    pub cities: bool,
    pub meridian: f32,
    pub scale: f32,
    pub shown: Vector2,
    pub version: u64,
}

// Location/cache/model work stays on this registered worker. The cache is
// bounded by addresses in the latest facts and is invalidated as one dataset
// generation; neither paint nor pan reads MMDB or scans observations.
pub(super) fn run(
    requests: Receiver<Request>,
    reporter: Reporter,
    geolocation: Arc<Mutex<Geolocation>>,
    cancelled: Arc<AtomicBool>,
) {
    let mut cache: HashMap<IpAddr, Option<Location>> = HashMap::new();
    let mut version = None;
    let mut previous: Option<Request> = None;
    let mut prepared = Arc::new(Model::default());
    while !cancelled.load(Ordering::Acquire) {
        let request = match requests.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(request) => request,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };
        reporter.wake(); // A queued slot is available for the latest pending request.
        if cancelled.load(Ordering::Acquire) {
            break;
        }
        // Destinations keep their landings while only the connections change.
        let retained = previous.as_ref().is_some_and(|old| {
            Arc::ptr_eq(&old.world, &request.world)
                && old.source == request.source
                && old.cities == request.cities
                && old.meridian == request.meridian
                && old.scale == request.scale
                && old.shown == request.shown
                && old.version == request.version
        });
        let changed = previous.as_ref().is_none_or(|old| {
            !retained
                || old.snapshot.interval != request.snapshot.interval
                || old.snapshot.observations != request.snapshot.observations
        });
        if changed {
            let addresses: HashSet<_> = request
                .snapshot
                .observations
                .iter()
                .map(|observation| observation.tuple.remote.address())
                .collect();
            if version != Some(request.version) {
                cache.clear();
                version = Some(request.version);
            }
            cache.retain(|address, _| addresses.contains(address));
            let Ok(geo) = geolocation.lock() else {
                break;
            };
            let actual_version = geo.report().version;
            if actual_version != request.version {
                continue;
            }
            for address in addresses {
                if cancelled.load(Ordering::Acquire) {
                    return;
                }
                cache.entry(address).or_insert_with(|| {
                    // Private/local endpoints remain counted, without misleading
                    // geographic destinations even if a dataset supplies one.
                    if placeless(address) {
                        None
                    } else {
                        geo.find(address).ok().flatten()
                    }
                });
            }
            drop(geo);
            let mut model = Model::arrange(
                &request.world,
                request
                    .snapshot
                    .observations
                    .iter()
                    .map(|observation| Located {
                        observation,
                        location: cache
                            .get(&observation.tuple.remote.address())
                            .and_then(Option::as_ref),
                    }),
                request.cities,
                request.meridian,
                request.scale,
            );
            model.merge(
                request.meridian,
                request.shown,
                retained.then_some(prepared.as_ref()),
            );
            model.sampled = request.snapshot.interval.end;
            prepared = Arc::new(model);
        }
        if !reporter.send(Reply::Scene {
            traffic: super::traffic::describe(&request.snapshot, &cache),
            id: request.id,
            model: Arc::clone(&prepared),
            at: request.snapshot.interval.end,
            sampled: request.sampled,
        }) {
            break;
        }
        previous = Some(request);
    }
}

/// Whether a location for the address could only mislead: it names no one place
/// on the public internet.
fn placeless(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => {
            let [first, second, ..] = ip.octets();
            ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.is_multicast()
                || first == 0
                || first >= 240
                || first == 100 && (64..128).contains(&second)
        }
        IpAddr::V6(ip) => {
            if let Some(ip) = ip.to_ipv4_mapped() {
                return placeless(IpAddr::V4(ip));
            }
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_unicast_link_local()
                || ip.is_unique_local()
                || ip.is_multicast()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_addresses_have_a_place() {
        for address in [
            "127.0.0.1",
            "10.0.0.1",
            "169.254.1.2",
            "100.64.1.2",
            "224.0.0.1",
            "255.255.255.255",
            "0.0.0.0",
            "240.0.0.1",
            "::1",
            "fc00::1",
            "fe80::1",
            "ff02::1",
            "::",
            "::ffff:127.0.0.1",
        ] {
            assert!(placeless(address.parse().unwrap()), "{address}");
        }
        for address in ["8.8.8.8", "100.128.0.1", "2606:4700:4700::1111"] {
            assert!(!placeless(address.parse().unwrap()), "{address}");
        }
    }
}
