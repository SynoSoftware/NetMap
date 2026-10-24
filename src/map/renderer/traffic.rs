use crate::{
    connections::Bytes,
    map::model::{DestinationKey, Model, Place, TrafficSample},
};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

const MIN_BYTES: u64 = 32 * 1024;
const MAX_DOTS: usize = 128;
const TRAVEL: Duration = Duration::from_millis(1400);

pub(super) struct Traffic {
    sample: Option<TrafficSample>,
    remainder: HashMap<Place, Bytes>,
    dots: Vec<Dot>,
    quantum: u64,
    quiet: Option<Instant>,
}

struct Dot {
    key: DestinationKey,
    sending: bool,
    start: Instant,
}

impl Default for Traffic {
    fn default() -> Self {
        Self {
            sample: None,
            remainder: HashMap::new(),
            dots: Vec::new(),
            quantum: MIN_BYTES,
            quiet: None,
        }
    }
}

impl Traffic {
    pub fn accept(&mut self, model: &Model, now: Instant, fade: Duration) {
        self.dots
            .retain(|dot| now.saturating_duration_since(dot.start) < TRAVEL);
        let Some(sample) = model.traffic else {
            *self = Self::default();
            return;
        };
        // Paint can skip the empty model during source replacement. Carry the
        // boundary with accepted samples, not with a transient rendered frame.
        if self.sample.is_some_and(|old| old.source != sample.source) {
            *self = Self::default();
        }
        if self
            .sample
            .is_some_and(|old| sample.window == old.window || sample.sampled <= old.sampled)
        {
            return;
        }
        self.sample = Some(sample);
        let spread = sample
            .window
            .end
            .saturating_sub(sample.window.begin)
            .min(Duration::from_secs(2));
        // Launches belong to the measured sample clock, including after a late
        // lookup, device recreation or presentation resume. Never catch up.
        if now.saturating_duration_since(sample.sampled) >= spread + TRAVEL {
            self.remainder.clear();
            self.quiet = None;
            return;
        }
        self.dots
            .retain(|dot| model.destinations.iter().any(|d| d.key == dot.key));
        let mut seen = HashSet::new();
        let groups: Vec<_> = model
            .destinations
            .iter()
            .filter(|destination| seen.insert(destination.group))
            .map(|destination| &model.groups[destination.group])
            .collect();
        self.remainder
            .retain(|place, _| groups.iter().any(|group| group.place == *place));
        let total: u128 = groups
            .iter()
            .map(|group| {
                let remainder = self
                    .remainder
                    .get(&group.place)
                    .copied()
                    .unwrap_or_default();
                u128::from(group.bytes.received)
                    + u128::from(group.bytes.sent)
                    + u128::from(remainder.received)
                    + u128::from(remainder.sent)
            })
            .sum();
        let slots = MAX_DOTS - self.dots.len();
        // The quantum only rises under pressure. A lower threshold and the
        // configured fade interval keep ordinary sample variation from flicker.
        if slots > 0 {
            while total / u128::from(self.quantum) > slots as u128 && self.quantum <= u64::MAX / 2 {
                self.quantum *= 2;
                self.quiet = None;
            }
        }
        if self.quantum > MIN_BYTES
            && total / u128::from(self.quantum / 2) <= (MAX_DOTS / 4) as u128
            && total / u128::from(self.quantum / 2) <= slots as u128
        {
            let quiet = *self.quiet.get_or_insert(now);
            if now.saturating_duration_since(quiet) >= fade {
                self.quantum /= 2;
                for remainder in self.remainder.values_mut() {
                    remainder.received %= self.quantum;
                    remainder.sent %= self.quantum;
                }
                self.quiet = Some(now);
            }
        } else {
            self.quiet = None;
        }
        let mut earned = Vec::new();
        for group in groups {
            let remainder = self.remainder.entry(group.place.clone()).or_default();
            for (bytes, carried, sending) in [
                (group.bytes.sent, &mut remainder.sent, true),
                (group.bytes.received, &mut remainder.received, false),
            ] {
                let bytes = u128::from(bytes) + u128::from(*carried);
                let count = (bytes / u128::from(self.quantum)).min(slots as u128) as usize;
                // Quiet routes can eventually earn the current quantum. Keep
                // only its fraction; full chunks that do not fit the live
                // allowance are discarded rather than queued for later replay.
                *carried = (bytes % u128::from(self.quantum)) as u64;
                if slots == 0 || count == 0 {
                    continue;
                }
                let destinations: Vec<_> = model
                    .destinations
                    .iter()
                    .filter(|d| model.groups[d.group].place == group.place)
                    .collect();
                for index in 0..count {
                    let share = (index as f64 + 0.5) / count as f64;
                    let mut cumulative = 0.0;
                    let destination = destinations
                        .iter()
                        .find(|destination| {
                            cumulative += destination.share;
                            share < cumulative
                        })
                        .unwrap_or_else(|| destinations.last().unwrap());
                    earned.push((destination.key.clone(), sending));
                }
            }
        }
        let count = earned.len();
        for (index, (key, sending)) in earned.into_iter().enumerate().take(slots) {
            let start = sample.sampled + spread.mul_f64((index as f64 + 0.5) / count as f64);
            if now.saturating_duration_since(start) < TRAVEL {
                self.dots.push(Dot {
                    key,
                    sending,
                    start,
                });
            }
        }
    }

    pub fn contains(&self, key: &DestinationKey) -> bool {
        self.dots.iter().any(|dot| dot.key == *key)
    }

    pub fn remaining(&self, key: &DestinationKey, now: Instant) -> Option<Duration> {
        self.dots
            .iter()
            .filter(|dot| dot.key == *key)
            .map(|dot| (dot.start + TRAVEL).saturating_duration_since(now))
            .max()
    }

    pub fn positions<'a>(
        &'a self,
        key: &'a DestinationKey,
        now: Instant,
    ) -> impl Iterator<Item = (bool, f32)> + 'a {
        self.dots.iter().filter_map(move |dot| {
            if dot.key != *key || now < dot.start {
                return None;
            }
            let progress = now.duration_since(dot.start).as_secs_f32() / TRAVEL.as_secs_f32();
            (progress < 1.0).then_some((
                dot.sending,
                if dot.sending {
                    progress
                } else {
                    1.0 - progress
                },
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        connections::{Endpoint, Life, Observation, ObservationId, Rates, TcpState, Tuple, Window},
        geography::{Point, World},
        geolocation::Location,
        map::model::Located,
    };

    fn model(sampled: Instant, sequence: u64, bytes: &[Bytes]) -> Model {
        let observations: Vec<_> = bytes
            .iter()
            .enumerate()
            .map(|(index, &bytes)| Observation {
                id: ObservationId(index as u64),
                tuple: Tuple {
                    process: None,
                    local: Endpoint::new("127.0.0.1:1".parse().unwrap()),
                    remote: Endpoint::new("8.8.8.8:443".parse().unwrap()),
                },
                life: Life::Tcp(TcpState::Established),
                introduced: Duration::ZERO,
                bytes,
                total_bytes: bytes,
                process_bytes: Bytes::default(),
                rates: None,
            })
            .collect();
        let locations: Vec<_> = (0..bytes.len())
            .map(|index| Location {
                code: format!("P{index}").into(),
                country: format!("Place {index}").into(),
                city: None,
                point: Some(Point {
                    longitude: index as f64,
                    latitude: 0.0,
                }),
            })
            .collect();
        let mut model = Model::arrange(
            &World {
                sections: Box::new([]),
                countries: Box::new([]),
            },
            observations
                .iter()
                .zip(&locations)
                .map(|(observation, location)| Located {
                    observation,
                    location: Some(location),
                }),
            true,
            0.0,
            1.0,
        );
        model.traffic = Some(TrafficSample {
            source: 1,
            window: Window {
                begin: Duration::from_secs(sequence * 2),
                end: Duration::from_secs(sequence * 2 + 2),
            },
            sampled,
        });
        model
    }

    #[test]
    fn tiny_transfers_accumulate_one_meaningful_dot_and_zero_bytes_earn_none() {
        let start = Instant::now();
        let mut traffic = Traffic::default();
        for sequence in 0..8 {
            let sampled = start + Duration::from_secs(sequence * 2);
            let model = model(
                sampled,
                sequence,
                &[Bytes {
                    received: 4096,
                    sent: 0,
                }],
            );
            traffic.accept(&model, sampled, Duration::from_secs(20));
            assert_eq!(traffic.dots.len(), usize::from(sequence == 7));
        }
        let sampled = start + Duration::from_secs(20);
        let mut idle = model(sampled, 10, &[Bytes::default()]);
        // A rate is presentation context, never permission to invent bytes.
        idle.groups.iter_mut().for_each(|group| {
            group.rates = Some(Rates {
                received: 1_000_000.0,
                sent: 1_000_000.0,
            });
        });
        traffic.accept(&idle, sampled, Duration::from_secs(20));
        assert!(traffic.dots.is_empty());
    }

    #[test]
    fn replacing_the_source_without_painting_empty_state_discards_old_bytes_and_dots() {
        let start = Instant::now();
        let mut traffic = Traffic::default();
        let old = model(
            start,
            0,
            &[Bytes {
                received: MIN_BYTES - 1024,
                sent: MIN_BYTES,
            }],
        );
        traffic.accept(&old, start, Duration::from_secs(20));
        assert_eq!(traffic.dots.len(), 1);
        let mut new = model(
            start + Duration::from_millis(100),
            0,
            &[Bytes {
                received: 1024,
                sent: 0,
            }],
        );
        new.traffic.as_mut().unwrap().source = 2;
        traffic.accept(
            &new,
            start + Duration::from_millis(100),
            Duration::from_secs(20),
        );
        assert!(traffic.dots.is_empty());
        let place = &new.groups[new.destinations[0].group].place;
        assert_eq!(traffic.remainder[place].received, 1024);
    }

    #[test]
    fn measured_directions_are_proportional_and_finish_without_replaying_the_sample() {
        let start = Instant::now();
        let mut sample = model(
            start,
            0,
            &[Bytes {
                received: 2 * MIN_BYTES,
                sent: 4 * MIN_BYTES,
            }],
        );
        let mut traffic = Traffic::default();
        traffic.accept(&sample, start, Duration::from_secs(20));
        assert_eq!(traffic.dots.iter().filter(|dot| dot.sending).count(), 4);
        assert_eq!(traffic.dots.iter().filter(|dot| !dot.sending).count(), 2);
        for sending in [false, true] {
            let dot = traffic
                .dots
                .iter()
                .find(|dot| dot.sending == sending)
                .unwrap();
            let positions = |after| {
                traffic
                    .positions(&dot.key, dot.start + after)
                    .find(|(direction, _)| *direction == sending)
                    .unwrap()
                    .1
            };
            let first = positions(Duration::from_millis(100));
            let second = positions(Duration::from_millis(200));
            assert_eq!(second > first, sending);
        }
        // A newly arranged model for the same window cannot restart its dots.
        sample.traffic.as_mut().unwrap().sampled = start + Duration::from_secs(5);
        traffic.accept(
            &sample,
            start + Duration::from_secs(5),
            Duration::from_secs(20),
        );
        assert!(traffic.dots.is_empty());
        let mut restored = Traffic::default();
        sample.traffic.as_mut().unwrap().sampled = start;
        restored.accept(
            &sample,
            start + Duration::from_secs(5),
            Duration::from_secs(20),
        );
        assert!(
            restored.dots.is_empty(),
            "A resumed target cannot catch up stale traffic"
        );
    }

    #[test]
    fn global_limit_includes_older_dots_and_quantum_falls_only_after_quiet_fade() {
        let start = Instant::now();
        let mut traffic = Traffic::default();
        let heavy = model(
            start,
            0,
            &[Bytes {
                received: 128 * MIN_BYTES,
                sent: 0,
            }],
        );
        traffic.accept(&heavy, start, Duration::from_secs(4));
        assert_eq!(traffic.dots.len(), MAX_DOTS);
        let later = start + Duration::from_secs(1);
        let heavy = model(
            later,
            1,
            &[Bytes {
                received: 128 * MIN_BYTES,
                sent: 128 * MIN_BYTES,
            }],
        );
        traffic.accept(&heavy, later, Duration::from_secs(4));
        assert_eq!(traffic.dots.len(), MAX_DOTS);
        assert!(traffic.dots.iter().any(|dot| dot.start < later));
        let later = start + Duration::from_secs(5);
        let heavy = model(
            later,
            2,
            &[Bytes {
                received: 1024 * MIN_BYTES,
                sent: 512 * MIN_BYTES,
            }],
        );
        traffic.accept(&heavy, later, Duration::from_secs(4));
        assert!(traffic.dots.len() <= MAX_DOTS);
        assert!(traffic.quantum > MIN_BYTES);
        let quantum = traffic.quantum;
        for (sequence, seconds) in [(3, 9), (4, 11), (5, 13)] {
            let sampled = start + Duration::from_secs(seconds);
            traffic.accept(
                &model(sampled, sequence, &[Bytes::default()]),
                sampled,
                Duration::from_secs(4),
            );
            assert_eq!(
                traffic.quantum,
                if seconds < 13 { quantum } else { quantum / 2 }
            );
        }
    }

    #[test]
    fn distributed_destinations_share_the_groups_budget_without_duplicate_country_bytes() {
        let start = Instant::now();
        let mut model = model(
            start,
            0,
            &[
                Bytes {
                    received: 2 * MIN_BYTES,
                    sent: 0,
                },
                Bytes::default(),
            ],
        );
        model.destinations[0].share = 0.5;
        model.destinations[1].share = 0.5;
        model.destinations[1].group = model.destinations[0].group;
        let mut traffic = Traffic::default();
        traffic.accept(&model, start, Duration::from_secs(20));
        assert_eq!(traffic.dots.len(), 2);
        for destination in &model.destinations {
            assert_eq!(
                traffic
                    .dots
                    .iter()
                    .filter(|dot| dot.key == destination.key)
                    .count(),
                1
            );
        }
    }

    #[test]
    fn a_quiet_route_eventually_earns_the_shared_quantum_under_sustained_load() {
        let start = Instant::now();
        let mut traffic = Traffic::default();
        for sequence in 0..8 {
            let sampled = start + Duration::from_secs(sequence * 4);
            let model = model(
                sampled,
                sequence,
                &[
                    Bytes {
                        received: 100 * 512 * 1024,
                        sent: 0,
                    },
                    Bytes {
                        received: 64 * 1024,
                        sent: 0,
                    },
                ],
            );
            traffic.accept(&model, sampled, Duration::from_secs(20));
            assert_eq!(traffic.quantum, 512 * 1024);
            let key = &model.destinations[1].key;
            assert_eq!(
                traffic.dots.iter().filter(|dot| dot.key == *key).count(),
                usize::from(sequence == 7)
            );
        }
    }
}
