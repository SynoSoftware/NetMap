// Ported from TinyTorrent2 MapRenderer.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use super::strength;
use crate::{
    connections::Rates,
    map::model::{DestinationKey, Model},
};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

/// More arcs than this cover the map without telling more.
const LIMIT: usize = 200;
const FADE: Duration = Duration::from_millis(1600);
// Each step redraws every arc and its glow. Sixteen still look smooth.
const STEPS: u32 = 16;
// Strength sets colors, and a smaller change shows in none of their levels.
const LEVEL: f32 = 1.0 / 255.0;

/// The arcs and tinted countries of the accepted model, shared by every window.
/// A change in traffic moves their strengths over `FADE`, in steps.
#[derive(Default)]
pub(super) struct Activity {
    model: Arc<Model>,
    pub routes: Vec<Route>,
    pub countries: Vec<Country>,
    /// Counts the changes to what the map draws of them.
    pub revision: u64,
    fade: Option<Fade>,
}

struct Fade {
    started: Instant,
    steps: u32,
    step: u32,
}

pub(super) struct Route {
    pub key: DestinationKey,
    /// The model's index of the destination.
    pub destination: usize,
    pub sending: bool,
    pub strength: Strength,
}

pub(super) struct Country {
    pub code: Box<str>,
    /// The model's index of the group.
    pub group: usize,
    pub active: bool,
    pub strength: Strength,
}

pub(super) struct Strength {
    from: f32,
    to: f32,
    pub shown: f32,
}

impl Strength {
    fn new(from: Option<f32>, to: f32) -> Self {
        let from = from.unwrap_or(to);
        Self {
            from,
            to,
            shown: from,
        }
    }
}

impl Activity {
    pub fn accept(&mut self, model: &Arc<Model>, static_marks: bool, now: Instant) {
        if !Arc::ptr_eq(&self.model, model) {
            self.replace(model, now);
        }
        self.advance(static_marks, now);
    }

    /// Whether strengths still move, so the widths they set will change again.
    pub fn fading(&self) -> bool {
        self.fade.is_some()
    }

    /// The time until the strengths take their next step.
    pub fn next(&self, now: Instant) -> Option<Duration> {
        let fade = self.fade.as_ref()?;
        let due = fade.started + FADE * (fade.step + 1) / fade.steps;
        Some(due.saturating_duration_since(now))
    }

    fn replace(&mut self, model: &Arc<Model>, now: Instant) {
        let due = self.next(now);
        let mut previous: HashMap<_, _> = self
            .routes
            .drain(..)
            .map(|route| (route.key, (route.sending, route.strength.shown)))
            .collect();
        let mut arranged = previous.len();
        let mut busiest: Vec<_> = model
            .destinations
            .iter()
            .enumerate()
            .map(|(index, destination)| {
                let introduced = model.groups_of(destination).map(|group| group.introduced);
                (index, model.rates(destination), introduced.max())
            })
            .collect();
        let total = |rates: Option<Rates>| rates.map_or(0.0, Rates::total);
        busiest.sort_by(|a, b| total(b.1).total_cmp(&total(a.1)).then(b.2.cmp(&a.2)));
        busiest.truncate(LIMIT);
        self.routes = busiest
            .into_iter()
            .map(|(destination, rates, _)| {
                let key = &model.destinations[destination].landing.key;
                let sending = rates.is_some_and(|rates| rates.sent > rates.received);
                let old = previous.remove(key);
                if old.is_some_and(|(old, _)| old == sending) {
                    arranged -= 1;
                } else {
                    arranged += 1;
                }
                Route {
                    key: key.clone(),
                    destination,
                    sending,
                    strength: Strength::new(old.map(|(_, shown)| shown), strength(total(rates))),
                }
            })
            .collect();
        // Rates change the busiest order, which must not reorder the arcs.
        self.routes.sort_by(|a, b| a.key.cmp(&b.key));

        let previous = std::mem::take(&mut self.countries);
        self.countries = model
            .countries
            .iter()
            .map(|(code, &index)| (code, index, &model.groups[index]))
            .filter(|(_, _, group)| group.estimated)
            .map(|(code, index, group)| {
                let old = previous.iter().find(|old| old.code == *code);
                Country {
                    code: code.clone(),
                    group: index,
                    active: group.active > 0,
                    strength: Strength::new(
                        old.map(|old| old.strength.shown),
                        strength(total(group.rates)),
                    ),
                }
            })
            .collect();
        self.countries.sort_by(|a, b| a.code.cmp(&b.code));
        let countries = |countries: &[Country]| -> Vec<_> {
            countries
                .iter()
                .map(|country| (country.code.clone(), country.active))
                .collect()
        };
        if arranged > 0 || countries(&previous) != countries(&self.countries) {
            self.revision += 1;
        }
        self.model = Arc::clone(model);

        let change = self
            .strengths()
            .map(|strength| (strength.to - strength.from).abs())
            .fold(0.0, f32::max);
        self.fade = if change < LEVEL {
            // Small changes add up until one of them shows.
            for strength in self.strengths() {
                strength.to = strength.from;
            }
            None
        } else {
            let steps = ((change / LEVEL).ceil() as u32).clamp(1, STEPS);
            // Frequent samples must not keep postponing the next step.
            let waited = due.map_or(Duration::ZERO, |due| (FADE / steps).saturating_sub(due));
            Some(Fade {
                started: now.checked_sub(waited).unwrap_or(now),
                steps,
                step: 0,
            })
        };
    }

    fn advance(&mut self, static_marks: bool, now: Instant) {
        let Some(fade) = &mut self.fade else {
            return;
        };
        let elapsed = now.saturating_duration_since(fade.started);
        let step = if static_marks || elapsed >= FADE {
            fade.steps
        } else {
            (elapsed.as_nanos() * u128::from(fade.steps) / FADE.as_nanos()) as u32
        };
        if step <= fade.step {
            return;
        }
        fade.step = step;
        let progress = step as f32 / fade.steps as f32;
        if step >= fade.steps {
            self.fade = None;
        }
        for strength in self.strengths() {
            strength.shown = strength.from + (strength.to - strength.from) * progress;
        }
        self.revision += 1;
    }

    fn strengths(&mut self) -> impl Iterator<Item = &mut Strength> {
        self.routes
            .iter_mut()
            .map(|route| &mut route.strength)
            .chain(
                self.countries
                    .iter_mut()
                    .map(|country| &mut country.strength),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geography::{Point, World},
        geolocation::Location,
        map::model::Located,
    };

    fn model(received: f64) -> Arc<Model> {
        let mut observation = crate::app::native_checks::observations().remove(0);
        observation.rates = Some(Rates {
            received,
            sent: 0.0,
        });
        let location = Location {
            code: "US".into(),
            country: "United States".into(),
            city: None,
            point: Some(Point {
                longitude: 10.0,
                latitude: 0.0,
            }),
        };
        let world = World {
            sections: Box::new([]),
            countries: Box::new([]),
        };
        Arc::new(Model::arrange(
            &world,
            [Located {
                observation: &observation,
                location: Some(&location),
            }],
            true,
            0.0,
            1.0,
        ))
    }

    #[test]
    fn traffic_moves_the_strength_in_steps_and_only_steps_redraw() {
        let start = Instant::now();
        let mut activity = Activity::default();
        activity.accept(&model(0.0), false, start);
        assert!(!activity.fading());
        let revision = activity.revision;
        activity.accept(&model(100_000.0), false, start);
        assert_eq!(activity.revision, revision);
        assert_eq!(activity.next(start), Some(FADE / STEPS));
        activity.accept(&activity.model.clone(), false, start + FADE / STEPS);
        assert_eq!(activity.revision, revision + 1);
        assert!(activity.routes[0].strength.shown > 0.0);
        activity.accept(&activity.model.clone(), false, start + FADE);
        assert!(!activity.fading());
        assert_eq!(
            activity.routes[0].strength.shown,
            super::strength(100_000.0)
        );
        let revision = activity.revision;
        activity.accept(&model(100_001.0), false, start + FADE);
        assert_eq!(activity.revision, revision);
    }

    #[test]
    fn static_marks_take_new_strengths_at_once() {
        let start = Instant::now();
        let mut activity = Activity::default();
        activity.accept(&model(0.0), true, start);
        activity.accept(&model(100_000.0), true, start);
        assert!(!activity.fading());
        assert_eq!(
            activity.routes[0].strength.shown,
            super::strength(100_000.0)
        );
    }

    #[test]
    fn frequent_samples_do_not_postpone_the_next_step() {
        let start = Instant::now();
        let mut activity = Activity::default();
        activity.accept(&model(0.0), false, start);
        activity.accept(&model(100_000.0), false, start);
        let half = FADE / STEPS / 2;
        activity.accept(&model(200_000.0), false, start + half);
        assert!(activity.next(start + half).unwrap() <= half);
    }
}
