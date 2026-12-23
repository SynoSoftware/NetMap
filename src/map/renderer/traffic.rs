// Ported from TinyTorrent2 MapDots.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use crate::map::model::{DestinationKey, TrafficSample};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet},
    time::{Duration, Instant},
};

// These values are judgement, carried over from TinyTorrent2's running map.
const SMALLEST: u64 = 1024;
const SPEED: f32 = 80.0; // DIPs a second on the fitted map.
const TRIP: (f32, f32) = (1.0, 6.0); // Seconds.
const SHORT_ROUTE: f32 = 20.0;
const AREA_PER_DOT: f64 = 10_000.0;
const SPACING: f64 = 15.0;
// Even departures add up to one dot to each route, so the size aims below the
// target and the maximum rarely drops a dot.
const MARGIN: f64 = 0.8;
// Traffic must stay lower this long before the size falls, so it does not
// flicker between two sizes.
const HOLD: Duration = Duration::from_secs(10);
const PHASE_STEP: f64 = 0.618_033_988_749_895;

/// The moving dots. One dot stands for the same number of measured bytes on
/// every route, and leaves when a route has transferred that many.
#[derive(Default)]
pub(super) struct Traffic {
    sample: Option<TrafficSample>,
    lanes: HashMap<DestinationKey, Lane>,
    dots: Vec<Dot>,
    /// The bytes one dot stands for; none before the first traffic.
    size: Option<u64>,
    lower_since: Option<Instant>,
    /// The highest rate this source has shown, in bytes per second.
    peak: f64,
    // Where the next new lane starts within its first dot. Steps of the golden
    // ratio spread the starts evenly; lanes that all started at zero would
    // each wait a whole dot before the map showed any traffic.
    phase: f64,
}

/// The share of its next dot, from 0 to 1, that a route has transferred in each
/// direction. Kept bytes would become many dots when the dot size falls.
struct Lane {
    received: f64,
    sent: f64,
}

pub(super) struct Dot {
    pub key: DestinationKey,
    pub sending: bool,
    start: Instant,
    trip: Duration,
}

impl Dot {
    fn end(&self) -> Instant {
        self.start + self.trip
    }
}

/// The bytes one route transferred in a sample, and its length in DIPs on the
/// fitted map.
pub(super) struct Load {
    pub key: DestinationKey,
    pub received: f64,
    pub sent: f64,
    pub length: f32,
}

impl Load {
    fn trip(&self) -> f64 {
        f64::from((self.length / SPEED).clamp(TRIP.0, TRIP.1))
    }
}

impl Traffic {
    /// Whether the sample is new, so `accept` needs its loads.
    pub fn expects(&self, sample: Option<TrafficSample>) -> bool {
        match (self.sample, sample) {
            (Some(old), Some(new)) => {
                old.source != new.source || (old.window != new.window && old.sampled < new.sampled)
            }
            (old, new) => old != new,
        }
    }

    /// Launches a new sample's dots across its measured window. `area` is the
    /// map's size in square DIPs.
    pub fn accept(
        &mut self,
        sample: Option<TrafficSample>,
        loads: &[Load],
        area: f32,
        now: Instant,
    ) {
        if !self.expects(sample) {
            return;
        }
        // Paint can skip the empty model during source replacement. Carry the
        // boundary with accepted samples, not with a transient rendered frame.
        if self.sample.map(|old| old.source) != sample.map(|new| new.source) {
            *self = Self::default();
        }
        let Some(sample) = sample else {
            return;
        };
        self.dots.retain(|dot| now < dot.end());
        self.sample = Some(sample);
        let measured = sample.window.end.saturating_sub(sample.window.begin);
        let spread = measured.min(Duration::from_secs(2));
        // Launches belong to the measured sample clock. A sample whose launches
        // have passed, as after a hidden window resumes, is never caught up.
        if now >= sample.sampled + spread {
            self.lanes.clear();
            return;
        }
        // A dot on a short route would never leave the fades at its ends.
        let routes: Vec<_> = loads
            .iter()
            .filter(|load| load.length >= SHORT_ROUTE)
            .collect();
        let keys: HashSet<_> = routes.iter().map(|load| &load.key).collect();
        self.lanes.retain(|key, _| keys.contains(key));
        self.dots.retain(|dot| keys.contains(&dot.key));

        let maximum = (f64::from(area) / AREA_PER_DOT).floor().max(1.0);
        self.settle(&routes, measured, spread, maximum, now);
        let Some(size) = self.size else {
            return;
        };
        let size = size as f64;
        let mut launches = Vec::new();
        for load in routes {
            let phase = &mut self.phase;
            let mut start = || {
                *phase = (*phase + PHASE_STEP).fract();
                *phase
            };
            let lane = self.lanes.entry(load.key.clone()).or_insert_with(|| Lane {
                received: start(),
                sent: start(),
            });
            for (bytes, carried, sending) in [
                (load.received, &mut lane.received, false),
                (load.sent, &mut lane.sent, true),
            ] {
                if bytes <= 0.0 {
                    continue;
                }
                let earned = *carried + bytes / size;
                let count = earned.floor();
                for index in 1..=count as usize {
                    let complete = (index as f64 - *carried) * size / bytes;
                    launches.push(Dot {
                        key: load.key.clone(),
                        sending,
                        start: sample.sampled + spread.mul_f64(complete.clamp(0.0, 1.0)),
                        trip: Duration::from_secs_f64(load.trip()),
                    });
                }
                *carried = earned - count;
            }
        }
        launches.retain(|dot| now < dot.end());
        launches.sort_by_key(|dot| dot.start);
        let mut flying: BinaryHeap<_> = self.dots.iter().map(|dot| Reverse(dot.end())).collect();
        launches.retain(|dot| {
            while flying.peek().is_some_and(|end| end.0 <= dot.start) {
                flying.pop();
            }
            let room = flying.len() < maximum as usize;
            if room {
                flying.push(Reverse(dot.end()));
            }
            room
        });
        self.dots.append(&mut launches);
    }

    /// Takes the dot size that keeps the dots in flight near a target, which
    /// grows with the total rate against the highest one seen. The size rises
    /// at once and falls only after `HOLD`. The bytes were `measured` over one
    /// time and leave over the `spread`, which is shorter for a late sample.
    fn settle(
        &mut self,
        routes: &[&Load],
        measured: Duration,
        spread: Duration,
        maximum: f64,
        now: Instant,
    ) {
        let bytes: f64 = routes.iter().map(|load| load.received + load.sent).sum();
        let total = bytes / measured.as_secs_f64();
        let seconds = spread.as_secs_f64();
        // Without traffic the size stays.
        if total <= 0.0 {
            return;
        }
        self.peak = self.peak.max(total);
        // A trickle must not look like a full connection, so the scale starts
        // at 1 MiB/s. The cube root spreads the count from there to the peak.
        let ceiling = self.peak.max(1024.0 * 1024.0);
        let wanted = (maximum * (total / ceiling).cbrt()).max(1.0);
        let in_flight: f64 = routes
            .iter()
            .map(|load| (load.received + load.sent) / seconds * load.trip())
            .sum();
        let needed = routes
            .iter()
            .map(|load| {
                load.received.max(load.sent) / seconds * load.trip() * SPACING
                    / f64::from(load.length)
            })
            .fold(in_flight / (MARGIN * wanted), f64::max);
        let target = fit(needed);
        match self.size {
            Some(size) if target == size => self.lower_since = None,
            Some(size) if target < size => {
                let since = *self.lower_since.get_or_insert(now);
                if now.saturating_duration_since(since) >= HOLD {
                    self.size = Some(target);
                    self.lower_since = None;
                }
            }
            _ => {
                self.size = Some(target);
                self.lower_since = None;
            }
        }
    }

    /// Ends every dot, as when animation is turned off.
    pub fn stop(&mut self) {
        self.dots.clear();
        self.lanes.clear();
    }

    /// The routes that still carry dots, including dots yet to leave.
    pub fn carrying(&self, now: Instant) -> HashSet<&DestinationKey> {
        self.dots
            .iter()
            .filter(|dot| now < dot.end())
            .map(|dot| &dot.key)
            .collect()
    }

    /// The dots in flight, each with its share of the way from the origin.
    pub fn flying(&self, now: Instant) -> impl Iterator<Item = (&Dot, f64)> {
        self.dots.iter().filter_map(move |dot| {
            let progress =
                now.checked_duration_since(dot.start)?.as_secs_f64() / dot.trip.as_secs_f64();
            (progress < 1.0).then_some((
                dot,
                if dot.sending {
                    progress
                } else {
                    1.0 - progress
                },
            ))
        })
    }

    /// The time until the dots next change the picture: `frame` while one moves
    /// on a route in view, and otherwise the next departure or arrival.
    pub fn next(
        &self,
        now: Instant,
        frame: Duration,
        in_view: impl Fn(&DestinationKey) -> bool,
    ) -> Option<Duration> {
        self.dots
            .iter()
            .filter(|dot| now < dot.end())
            .map(|dot| {
                if now < dot.start {
                    dot.start - now
                } else if in_view(&dot.key) {
                    frame
                } else {
                    dot.end() - now
                }
            })
            .min()
    }
}

// The smallest size in the series 1, 1.5, 2, 3, 4, 6 … × SMALLEST that is large
// enough. Powers of two alone would let a small rise in speed halve the dots.
fn fit(needed: f64) -> u64 {
    let mut size = SMALLEST;
    while (size as f64) < needed {
        size = if size.is_power_of_two() {
            size / 2 * 3
        } else {
            size / 3 * 4
        };
    }
    size
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        connections::Window,
        geography::{Point, World},
        geolocation::Location,
        map::model::{Located, Model},
    };

    const AREA: f32 = 1_000_000.0;
    const WINDOW: u64 = 2;

    // A key for each longitude, taken from a real arrangement.
    fn key(longitude: f64) -> DestinationKey {
        let observation = crate::app::native_checks::observations().remove(0);
        let location = Location {
            code: "US".into(),
            country: "United States".into(),
            city: None,
            point: Some(Point {
                longitude,
                latitude: 0.0,
            }),
        };
        let world = World {
            sections: Box::new([]),
            countries: Box::new([]),
        };
        let mut model = Model::arrange(
            &world,
            [Located {
                observation: &observation,
                location: Some(&location),
            }],
            true,
            0.0,
            1.0,
        );
        model.destinations.remove(0).landing.key
    }

    fn sample(sampled: Instant, sequence: u64) -> Option<TrafficSample> {
        Some(TrafficSample {
            source: 1,
            window: Window {
                begin: Duration::from_secs(sequence * WINDOW),
                end: Duration::from_secs((sequence + 1) * WINDOW),
            },
            sampled,
        })
    }

    fn load(received: f64, sent: f64) -> Load {
        Load {
            key: key(10.0),
            received,
            sent,
            length: 160.0,
        }
    }

    #[test]
    fn dots_leave_for_measured_bytes_only() {
        let start = Instant::now();
        let mut traffic = Traffic::default();
        let bytes = 2.0 * 1024.0 * 1024.0;
        let mut launched = [0, 0];
        for sequence in 0..10 {
            let sampled = start + Duration::from_secs(sequence * WINDOW);
            traffic.accept(
                sample(sampled, sequence),
                &[load(bytes, 0.0)],
                AREA,
                sampled,
            );
            for dot in traffic.dots.iter().filter(|dot| dot.start >= sampled) {
                launched[usize::from(dot.sending)] += 1;
            }
        }
        let size = traffic.size.unwrap() as f64;
        assert!((f64::from(launched[0]) - 10.0 * bytes / size).abs() <= 1.0);
        assert_eq!(launched[1], 0);
        let sampled = start + Duration::from_secs(10 * WINDOW);
        traffic.accept(sample(sampled, 10), &[load(0.0, 0.0)], AREA, sampled);
        // A quiet sample launches nothing, and the dots in flight travel on.
        assert!(!traffic.dots.is_empty());
        assert!(traffic.dots.iter().all(|dot| dot.start < sampled));
    }

    #[test]
    fn a_sample_never_replays_and_a_late_one_is_not_caught_up() {
        let start = Instant::now();
        let mut traffic = Traffic::default();
        let loads = [load(1_000_000.0, 1_000_000.0)];
        traffic.accept(sample(start, 0), &loads, AREA, start);
        let count = traffic.dots.len();
        assert!(count > 0);
        traffic.accept(sample(start, 0), &loads, AREA, start);
        assert_eq!(traffic.dots.len(), count);
        let mut resumed = Traffic::default();
        resumed.accept(
            sample(start, 0),
            &loads,
            AREA,
            start + Duration::from_secs(5),
        );
        assert!(resumed.dots.is_empty());
    }

    #[test]
    fn a_new_source_starts_without_old_dots_bytes_or_peak() {
        let start = Instant::now();
        let mut traffic = Traffic::default();
        traffic.accept(sample(start, 0), &[load(9_000_000.0, 0.0)], AREA, start);
        let later = start + Duration::from_millis(100);
        let mut replaced = sample(later, 0).unwrap();
        replaced.source = 2;
        traffic.accept(Some(replaced), &[load(0.0, 0.0)], AREA, later);
        assert!(traffic.dots.is_empty() && traffic.lanes.is_empty());
        assert!(traffic.size.is_none() && traffic.peak == 0.0);
    }

    #[test]
    fn received_dots_travel_to_the_origin_and_sent_dots_from_it() {
        let start = Instant::now();
        let mut traffic = Traffic::default();
        traffic.accept(
            sample(start, 0),
            &[load(1_000_000.0, 1_000_000.0)],
            AREA,
            start,
        );
        for sending in [false, true] {
            let dot = traffic
                .dots
                .iter()
                .find(|dot| dot.sending == sending)
                .unwrap();
            let along = |after| {
                traffic
                    .flying(dot.start + Duration::from_millis(after))
                    .find(|(flying, _)| std::ptr::eq(*flying, dot))
                    .unwrap()
                    .1
            };
            assert_eq!(along(200) > along(100), sending);
        }
    }

    #[test]
    fn the_dot_size_rises_at_once_and_falls_after_ten_quieter_seconds() {
        let start = Instant::now();
        let mut traffic = Traffic::default();
        let mut accept = |sequence: u64, bytes: f64| {
            let sampled = start + Duration::from_secs(sequence * WINDOW);
            traffic.accept(
                sample(sampled, sequence),
                &[load(bytes, 0.0)],
                AREA,
                sampled,
            );
            traffic.size.unwrap()
        };
        let quiet = accept(0, 100_000.0);
        let busy = accept(1, 100_000_000.0);
        assert!(busy > quiet);
        for sequence in 2..7 {
            assert_eq!(accept(sequence, 100_000.0), busy);
        }
        assert!(accept(7, 100_000.0) < busy);
    }

    #[test]
    fn a_smaller_dot_size_launches_only_the_dots_of_its_own_sample() {
        let start = Instant::now();
        let mut traffic = Traffic::default();
        let mut launched = |sequence: u64, bytes: f64| {
            let sampled = start + Duration::from_secs(sequence * WINDOW);
            let loads = [load(bytes, 0.0)];
            traffic.accept(sample(sampled, sequence), &loads, AREA, sampled);
            let count = traffic.dots.iter().filter(|dot| dot.start >= sampled);
            (count.count() as f64, traffic.size.unwrap() as f64)
        };
        let (_, busy) = launched(0, 100_000_000.0);
        for sequence in 1..6 {
            launched(sequence, 100_000.0);
        }
        let (count, size) = launched(6, 100_000.0);
        assert!(size < busy);
        assert!(count <= 100_000.0 / size + 1.0);
    }

    #[test]
    fn a_late_sample_keeps_the_rate_and_makes_the_dots_larger() {
        let start = Instant::now();
        let accepted = |windows: u64| {
            let mut traffic = Traffic::default();
            let mut sample = sample(start, 0).unwrap();
            sample.window.end = Duration::from_secs(windows * WINDOW);
            let loads = [load(windows as f64 * 10_000_000.0, 0.0)];
            traffic.accept(Some(sample), &loads, AREA, start);
            (traffic.peak, traffic.size.unwrap())
        };
        let (rate, size) = accepted(1);
        let (late_rate, late_size) = accepted(2);
        assert_eq!(late_rate, rate);
        assert!(late_size > size);
    }

    #[test]
    fn dots_in_flight_stay_within_the_maximum_for_the_area() {
        let start = Instant::now();
        let mut traffic = Traffic::default();
        let loads: Vec<_> = (0..60)
            .map(|index| Load {
                key: key(f64::from(index)),
                ..load(1_000_000.0, 1_000_000.0)
            })
            .collect();
        for sequence in 0..4 {
            let sampled = start + Duration::from_secs(sequence * WINDOW);
            traffic.accept(sample(sampled, sequence), &loads, 200_000.0, sampled);
            for step in 0..20 {
                let moment = sampled + Duration::from_millis(step * 100);
                assert!(traffic.flying(moment).count() <= 20);
            }
            // Dots that land make room for new ones until the window ends.
            let half = sampled + Duration::from_secs(WINDOW) / 2;
            assert!(traffic.dots.iter().any(|dot| dot.start >= half));
        }
    }

    #[test]
    fn sizes_step_by_a_half_and_a_third() {
        for (needed, size) in [
            (1.0, 1024),
            (1025.0, 1536),
            (1537.0, 2048),
            (2049.0, 3072),
            (100_000.0, 131_072),
        ] {
            assert_eq!(fit(needed), size);
        }
    }
}
