use std::{
    collections::{HashMap, HashSet},
    net::IpAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
    },
};

use super::{Reply, Reporter, Source};
use crate::{
    connections::Snapshot,
    geography::World,
    geolocation::{Geolocation, Location},
    map::model::{Located, Model},
};
use windows_numerics::Vector2;

/// What decides where the places are, besides the connections and the world.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Arrangement {
    /// Of the location data.
    pub version: u64,
    pub cities: bool,
    pub meridian: f32,
    pub scale: f32,
    pub shown: Vector2,
}

pub(crate) struct Request {
    pub id: u64,
    pub source: Source,
    pub world: Arc<World>,
    pub snapshot: Arc<Snapshot>,
    pub sampled: std::time::Instant,
    pub arrangement: Arrangement,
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
    let mut previous: Option<Request> = None;
    let mut prepared = Arc::new(Model::default());
    while let Ok(request) = requests.recv() {
        reporter.wake(); // A queued slot is available for the latest pending request.
        if cancelled.load(Ordering::Acquire) {
            break;
        }
        // Destinations keep their landings while only the connections change.
        let retained = previous.as_ref().is_some_and(|old| {
            Arc::ptr_eq(&old.world, &request.world)
                && old.source == request.source
                && old.arrangement == request.arrangement
        });
        let Arrangement {
            version,
            cities,
            meridian,
            scale,
            shown,
        } = request.arrangement;
        let addresses: HashSet<_> = request
            .snapshot
            .observations
            .iter()
            .map(|observation| observation.tuple.remote.address())
            .collect();
        if previous
            .as_ref()
            .is_none_or(|old| old.arrangement.version != version)
        {
            cache.clear();
        }
        cache.retain(|address, _| addresses.contains(address));
        let Ok(geo) = geolocation.lock() else {
            break;
        };
        if geo.report().version != version {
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
            cities,
            meridian,
            scale,
        );
        model.merge(meridian, shown, retained.then_some(prepared.as_ref()));
        model.sampled = request.snapshot.interval.end;
        model.traffic = Some(super::traffic::count(&request.snapshot, &cache));
        prepared = Arc::new(model);
        if !reporter.send(Reply::Scene {
            id: request.id,
            model: Arc::clone(&prepared),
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
