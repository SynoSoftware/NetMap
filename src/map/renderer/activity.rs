// Ported from TinyTorrent2 MapRenderer.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    connections::Rates,
    map::model::{DestinationKey, Model},
};
use std::{collections::HashMap, sync::Arc};

/// More arcs than this cover the map without telling more.
const LIMIT: usize = 200;
// Each change redraws the whole kept picture, and a smaller one is not visible.
const CHANGE: f32 = 0.02;

/// The arcs and tinted countries of the accepted model, shared by every window.
#[derive(Default)]
pub(super) struct Activity {
    model: Arc<Model>,
    pub routes: Vec<Route>,
    pub countries: Vec<Country>,
    /// Counts the changes to which they are and to the arcs' directions.
    pub arrangement: u64,
}

pub(super) struct Route {
    pub key: DestinationKey,
    /// The model's index of the destination.
    pub destination: usize,
    pub sending: bool,
    pub strength: f32,
}

pub(super) struct Country {
    pub code: Box<str>,
    /// The model's index of the group.
    pub group: usize,
    pub active: bool,
    pub strength: f32,
}

impl Activity {
    pub fn accept(&mut self, model: &Arc<Model>) {
        if Arc::ptr_eq(&self.model, model) {
            return;
        }
        let old_routes = std::mem::take(&mut self.routes);
        let old_countries = std::mem::take(&mut self.countries);
        let shown: HashMap<_, _> = old_routes.iter().map(|route| (&route.key, route)).collect();
        let mut busiest: Vec<_> = model
            .destinations
            .iter()
            .enumerate()
            .map(|(index, destination)| {
                let introduced = destination
                    .members()
                    .map(|member| model.groups[member.group].introduced);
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
                let old = shown.get(key);
                Route {
                    key: key.clone(),
                    destination,
                    sending: sending(rates, old.map(|old| old.sending)),
                    strength: settled(old.map(|old| old.strength), strength(total(rates))),
                }
            })
            .collect();
        // Rates change the busiest order, which must not reorder the arcs.
        self.routes.sort_by(|a, b| a.key.cmp(&b.key));

        self.countries = model
            .countries
            .iter()
            .map(|(code, &index)| (code, index, &model.groups[index]))
            .filter(|(_, _, group)| group.estimated)
            .map(|(code, index, group)| {
                let old = old_countries.iter().find(|old| old.code == *code);
                Country {
                    code: code.clone(),
                    group: index,
                    active: group.active > 0,
                    strength: settled(old.map(|old| old.strength), strength(total(group.rates))),
                }
            })
            .collect();
        self.countries.sort_by(|a, b| a.code.cmp(&b.code));

        let routes = self.routes.iter().map(Route::arrangement);
        let countries = self.countries.iter().map(Country::arrangement);
        if routes.ne(old_routes.iter().map(Route::arrangement))
            || countries.ne(old_countries.iter().map(Country::arrangement))
        {
            self.arrangement += 1;
        }
        self.model = Arc::clone(model);
    }
}

impl Route {
    /// What a new arrangement changes about it.
    fn arrangement(&self) -> (&DestinationKey, bool) {
        (&self.key, self.sending)
    }
}

impl Country {
    /// What a new arrangement changes about it.
    fn arrangement(&self) -> (&str, bool) {
        (&self.code, self.active)
    }
}

fn strength(rate: f64) -> f32 {
    ((1.0 + rate / 1024.0).ln() / (1.0_f64 + 5.0 * 1024.0).ln()).clamp(0.0, 1.0) as f32
}

/// The strength to show: the old one until the difference is visible.
fn settled(old: Option<f32>, new: f32) -> f32 {
    old.filter(|old| new > 0.0 && (new - old).abs() < CHANGE)
        .unwrap_or(new)
}

/// Whether an arc takes the color of sent data. Near equal rates would change it
/// with every sample, so it changes only when the other way is half again as busy.
fn sending(rates: Option<Rates>, before: Option<bool>) -> bool {
    let Some(rates) = rates else {
        return before.unwrap_or(false);
    };
    match before {
        Some(true) => 1.5 * rates.sent >= rates.received,
        Some(false) => rates.sent > 1.5 * rates.received,
        None => rates.sent > rates.received,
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
    fn an_arc_changes_color_only_for_clearly_more_traffic() {
        let rates = |received, sent| Some(Rates { received, sent });
        assert!(sending(rates(1.0, 2.0), None));
        assert!(!sending(rates(10.0, 12.0), Some(false)));
        assert!(sending(rates(10.0, 16.0), Some(false)));
        assert!(sending(rates(12.0, 10.0), Some(true)));
        assert!(!sending(rates(16.0, 10.0), Some(true)));
        assert!(sending(None, Some(true)));
    }

    #[test]
    fn only_a_visible_change_in_traffic_changes_the_strength() {
        let mut activity = Activity::default();
        activity.accept(&model(0.0));
        let arrangement = activity.arrangement;
        activity.accept(&model(100_000.0));
        let shown = activity.routes[0].strength;
        assert_eq!(shown, super::strength(100_000.0));
        activity.accept(&model(100_001.0));
        assert_eq!(activity.routes[0].strength, shown);
        activity.accept(&model(0.0));
        assert_eq!(activity.routes[0].strength, 0.0);
        assert_eq!(activity.arrangement, arrangement);
    }
}
