// Ported from TinyTorrent2 MapModel.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use super::viewport::project;
use crate::{
    connections::{Observation, ObservationId, Rates},
    geography::{Area, Point, World},
    geolocation::Location,
};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};
use windows_numerics::Vector2;

/// What a person reads about one place on the map.
#[derive(Clone, PartialEq)]
pub struct Facts {
    pub name: String,
    pub connections: usize,
    pub active: usize,
    pub rates: Option<Rates>,
    /// Some of the place's traffic is missing from `rates`.
    pub partial: bool,
}

impl Facts {
    pub fn counts(&self) -> String {
        let noun = if self.connections == 1 {
            "connection"
        } else {
            "connections"
        };
        format!("{} {noun}, {} active", self.connections, self.active)
    }
}

fn coordinates(point: Point) -> (u64, u64) {
    // Numeric equality treats both signs of zero as the same coordinate.
    let bits = |value: f64| if value == 0.0 { 0 } else { value.to_bits() };
    (bits(point.longitude), bits(point.latitude))
}

// The order settles which of two equally busy places a destination lands at.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DestinationKey {
    code: Box<str>,
    coordinates: (u64, u64),
    estimated: bool,
}

pub struct Located<'a> {
    pub observation: &'a Observation,
    pub location: Option<&'a Location>,
}

#[derive(Debug)]
pub struct Group {
    pub location: Location,
    /// Whether it holds one place, and not a whole country.
    pub city: bool,
    pub point: Point,
    pub estimated: bool,
    pub observations: Vec<ObservationId>,
    pub active: usize,
    pub rates: Option<Rates>,
    pub partial: bool,
    pub introduced: Duration,
    pub regions: Vec<Region>,
}

impl Group {
    fn new(location: &Location, point: Point, cities: bool) -> Self {
        Self {
            location: location.clone(),
            city: cities,
            point,
            estimated: !cities,
            observations: Vec::new(),
            active: 0,
            rates: None,
            partial: false,
            introduced: Duration::ZERO,
            regions: Vec::new(),
        }
    }

    fn add(&mut self, observation: &Observation, location: &Location) {
        self.observations.push(observation.id);
        self.estimated |= location.point.is_none();
        self.introduced = self.introduced.max(observation.introduced);
        if observation.rates.is_some_and(|rates| rates.total() > 0.0) {
            self.active += 1;
        }
        if let Some(rates) = observation.rates {
            let total = self.rates.get_or_insert(Rates {
                received: 0.0,
                sent: 0.0,
            });
            total.received += rates.received;
            total.sent += rates.sent;
        } else if observation.unmeasured() {
            self.partial = true;
        }
    }

    pub fn name(&self) -> String {
        if !self.city {
            return self.location.country.to_string();
        }
        match (&self.location.city, self.location.point) {
            (Some(city), _) => format!("{city}, {}", self.location.country),
            (_, Some(point)) => format!(
                "{:.3}, {:.3} · {}",
                point.latitude, point.longitude, self.location.country
            ),
            _ => self.location.country.to_string(),
        }
    }
}

/// Where a group places its connections: its coordinate, or one region of its
/// estimated distribution.
#[derive(Debug)]
pub struct Placement {
    pub key: DestinationKey,
    pub group: usize,
    pub point: Point,
    pub share: f64,
    pub area: Option<Box<str>>,
}

/// What the map shows at one point: the placements too close to tell apart at
/// the shown zoom. Its arc and light stand for all of them, at the landing.
#[derive(Debug)]
pub struct Destination {
    pub landing: Placement,
    pub others: Vec<Placement>,
}

impl From<Placement> for Destination {
    fn from(landing: Placement) -> Self {
        Self {
            landing,
            others: Vec::new(),
        }
    }
}

impl Destination {
    pub fn members(&self) -> impl Iterator<Item = &Placement> {
        std::iter::once(&self.landing).chain(&self.others)
    }
}

#[derive(Clone, Debug)]
pub struct Region {
    pub name: Box<str>,
    pub point: Point,
    population: f64,
}

#[derive(Default, Debug)]
pub struct Model {
    pub countries: HashMap<Box<str>, usize>,
    pub groups: Vec<Group>,
    pub destinations: Vec<Destination>,
    pub unlocated: usize,
    /// The end of the sample it shows, on the collection clock.
    pub sampled: Duration,
}

impl Model {
    /// Worker-side arrangement uses fitted scale only. Zoom and pan consume the
    /// resulting destinations without redistributing the underlying observations.
    pub fn arrange<'a>(
        world: &World,
        observations: impl IntoIterator<Item = Located<'a>>,
        cities: bool,
        meridian: f32,
        scale: f32,
    ) -> Self {
        let countries: HashMap<_, _> = world
            .countries
            .iter()
            .map(|country| (country.code.as_ref(), country))
            .collect();
        let mut model = Self::default();
        let mut locations = HashMap::new();
        let mut country_order = Vec::new();
        let mut location_order = Vec::new();
        for Located {
            observation,
            location,
        } in observations
        {
            let Some(location) = location else {
                model.unlocated += 1;
                continue;
            };
            let country = countries.get(location.code.as_ref());
            let Some(point) = location
                .point
                .or_else(|| country.map(|country| country.anchor))
            else {
                model.unlocated += 1;
                continue;
            };
            let group = match model.countries.get(location.code.as_ref()) {
                Some(&group) => group,
                None => {
                    let group = model.groups.len();
                    model.groups.push(Group::new(
                        location,
                        country.map_or(point, |country| country.anchor),
                        false,
                    ));
                    model.groups[group].estimated = !cities;
                    model.countries.insert(location.code.clone(), group);
                    country_order.push(group);
                    group
                }
            };
            model.groups[group].add(observation, location);
            if !cities {
                continue;
            }
            let key = (location.code.as_ref(), location.point.map(coordinates));
            let group = *locations.entry(key).or_insert_with(|| {
                let group = model.groups.len();
                model.groups.push(Group::new(location, point, true));
                location_order.push(group);
                group
            });
            model.groups[group].add(observation, location);
        }
        for index in if cities {
            location_order
        } else {
            country_order
        } {
            let group = &mut model.groups[index];
            let country = countries.get(group.location.code.as_ref());
            if !group.estimated || country.is_none_or(|country| country.areas.is_empty()) {
                model
                    .destinations
                    .push(placement(index, group, group.point, 1.0, None).into());
                continue;
            }
            group.regions = regions(&country.unwrap().areas, meridian, scale);
            let used = &group.regions[..reach(&group.regions, group.active.max(1))];
            let total: f64 = used.iter().map(|region| region.population).sum();
            for region in used {
                model.destinations.push(
                    placement(
                        index,
                        group,
                        region.point,
                        region.population / total,
                        Some(region.name.clone()),
                    )
                    .into(),
                );
            }
        }
        model
    }

    /// Shows placements closer than `GROUPING` on the map drawn at `shown` DIPs
    /// per degree of longitude and latitude as one destination. Each takes the
    /// nearest landing in reach or becomes a landing, most connections first,
    /// so a line of close places cannot chain into one. `previous` is the model
    /// on screen when it was merged for the same view and places: its landings
    /// stay, so changing connection counts never move an arc.
    pub fn merge(&mut self, meridian: f32, shown: Vector2, previous: Option<&Model>) {
        if shown.X <= 0.0 {
            // A map without a size shows nothing to tell apart.
            return;
        }
        let placements: Vec<_> = std::mem::take(&mut self.destinations)
            .into_iter()
            .flat_map(|destination| std::iter::once(destination.landing).chain(destination.others))
            .collect();
        let mut landings = Landings {
            positions: placements
                .iter()
                .map(|placement| project(placement.point, meridian) * shown)
                .collect(),
            cells: HashMap::new(),
        };
        let mut landing = vec![None; placements.len()];
        if let Some(previous) = previous {
            let indices: HashMap<_, _> = placements
                .iter()
                .enumerate()
                .map(|(index, placement)| (&placement.key, index))
                .collect();
            for destination in &previous.destinations {
                let Some(&kept) = indices.get(&destination.landing.key) else {
                    continue;
                };
                for member in destination.members() {
                    if let Some(&index) = indices.get(&member.key) {
                        landing[index] = Some(kept);
                    }
                }
                landings.add(kept);
            }
        }
        let connections = |index: usize| {
            let placement: &Placement = &placements[index];
            self.groups[placement.group].observations.len() as f64 * placement.share
        };
        let mut unplaced: Vec<_> = (0..placements.len())
            .filter(|&index| landing[index].is_none())
            .collect();
        unplaced.sort_by(|&a, &b| {
            connections(b)
                .total_cmp(&connections(a))
                .then_with(|| placements[a].key.cmp(&placements[b].key))
        });
        for index in unplaced {
            landing[index] = landings.nearest(index).or_else(|| {
                landings.add(index);
                Some(index)
            });
        }
        // Destinations and their members keep the order of the placements.
        let mut destinations: HashMap<usize, usize> = HashMap::new();
        let mut others = Vec::new();
        for (index, placement) in placements.into_iter().enumerate() {
            match landing[index] {
                Some(at) if at != index => others.push((at, placement)),
                _ => {
                    destinations.insert(index, self.destinations.len());
                    self.destinations.push(placement.into());
                }
            }
        }
        for (at, placement) in others {
            self.destinations[destinations[&at]].others.push(placement);
        }
    }

    /// The rates a destination's arc shows: each member's share of its group's.
    pub fn rates(&self, destination: &Destination) -> Option<Rates> {
        destination
            .members()
            .filter_map(|member| Some((self.groups[member.group].rates?, member.share)))
            .fold(None, |total, (rates, share)| {
                let total = total.unwrap_or(Rates {
                    received: 0.0,
                    sent: 0.0,
                });
                Some(Rates {
                    received: total.received + rates.received * share,
                    sent: total.sent + rates.sent * share,
                })
            })
    }

    /// The destination's groups, each once although an estimated group can
    /// place several of its regions there.
    pub fn groups_of<'a>(
        &'a self,
        destination: &'a Destination,
    ) -> impl Iterator<Item = &'a Group> {
        let mut seen = HashSet::new();
        destination
            .members()
            .filter(move |member| seen.insert(member.group))
            .map(|member| &self.groups[member.group])
    }

    pub fn destination(&self, key: &DestinationKey) -> Option<&Destination> {
        self.destinations
            .iter()
            .find(|destination| destination.landing.key == *key)
    }

    /// The landing's name, with the number of the other places.
    pub fn name(&self, destination: &Destination) -> String {
        let name = self.groups[destination.landing.group].name();
        match self.groups_of(destination).count() {
            1 => name,
            2 => format!("{name} and 1 more place"),
            count => format!("{name} and {} more places", count - 1),
        }
    }

    pub fn facts(&self, destination: &Destination) -> Facts {
        let mut facts = Facts {
            name: self.name(destination),
            connections: 0,
            active: 0,
            rates: None,
            partial: false,
        };
        for group in self.groups_of(destination) {
            facts.connections += group.observations.len();
            facts.active += group.active;
            facts.partial |= group.partial;
            if let Some(measured) = group.rates {
                let total = facts.rates.get_or_insert(Rates {
                    received: 0.0,
                    sent: 0.0,
                });
                total.received += measured.received;
                total.sent += measured.sent;
            }
        }
        facts
    }

    pub fn describe(&self, destination: &Destination) -> String {
        let facts = self.facts(destination);
        let rates = facts.rates.map_or_else(
            || "Speeds are off".to_string(),
            |rates| {
                let partial = if facts.partial {
                    "\nSome traffic isn't measured"
                } else {
                    ""
                };
                format!(
                    "Receiving {}\nSending {}{partial}",
                    crate::units::rate(rates.received),
                    crate::units::rate(rates.sent)
                )
            },
        );
        let precision = match &destination.landing.area {
            // Only one region names where an estimate places its share.
            Some(area) if destination.others.is_empty() => format!(
                "Estimated location near {area}, with {:.0}% of the country's traffic",
                destination.landing.share * 100.0
            ),
            _ if self.groups_of(destination).any(|group| group.estimated) => {
                "Only the country is known".to_string()
            }
            _ => "Approximate location".to_string(),
        };
        format!("{}\n{}\n{rates}\n{precision}", facts.name, facts.counts())
    }
}

// Destinations closer than this many DIPs would draw arcs that cannot be told
// apart, so they show as one. This is TinyTorrent2's Small place grouping.
const GROUPING: f32 = 4.0;

/// Finds the landings near a point in a grid of `GROUPING`-sized cells, because
/// the placements can number in the thousands.
struct Landings {
    positions: Vec<Vector2>,
    cells: HashMap<(i32, i32), Vec<usize>>,
}

impl Landings {
    fn cell(&self, index: usize) -> (i32, i32) {
        let position = self.positions[index] / GROUPING;
        (position.X.floor() as i32, position.Y.floor() as i32)
    }

    fn add(&mut self, index: usize) {
        let cell = self.cell(index);
        self.cells.entry(cell).or_default().push(index);
    }

    fn nearest(&self, index: usize) -> Option<usize> {
        let (column, row) = self.cell(index);
        (column - 1..=column + 1)
            .flat_map(|column| (row - 1..=row + 1).map(move |row| (column, row)))
            .filter_map(|cell| self.cells.get(&cell))
            .flatten()
            .map(|&landing| {
                let apart = self.positions[landing] - self.positions[index];
                (landing, apart.length_squared())
            })
            .filter(|&(_, apart)| apart < GROUPING * GROUPING)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(landing, _)| landing)
    }
}

fn placement(
    index: usize,
    group: &Group,
    point: Point,
    share: f64,
    area: Option<Box<str>>,
) -> Placement {
    Placement {
        key: DestinationKey {
            code: group.location.code.clone(),
            coordinates: coordinates(point),
            estimated: group.estimated,
        },
        group: index,
        point,
        share,
        area,
    }
}

fn regions(areas: &[Area], meridian: f32, scale: f32) -> Vec<Region> {
    let mut regions: Vec<Region> = Vec::new();
    let mut positions: Vec<Vector2> = Vec::new();
    for area in areas {
        let position = project(area.point, meridian) * scale;
        if let Some(index) = positions
            .iter()
            .position(|&other| (other - position).length_squared().sqrt() < 25.0)
        {
            regions[index].population += area.population;
        } else {
            regions.push(Region {
                name: area.name.clone(),
                point: area.point,
                population: area.population,
            });
            positions.push(position);
        }
    }
    regions.sort_by(|a, b| b.population.total_cmp(&a.population));
    regions
}

// A region first receives a connection once each more populous region has
// floor(Pj / Pi) connections. This is the source's D'Hondt placement rule.
fn reach(regions: &[Region], connections: usize) -> usize {
    let mut reached = 0;
    while reached < regions.len() {
        let mut first = 1_u64;
        for region in regions.iter().take(reached) {
            if first > connections as u64 {
                break;
            }
            first += (region.population / regions[reached].population).floor() as u64;
        }
        if first > connections as u64 {
            break;
        }
        reached += 1;
    }
    reached
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::{Bytes, Endpoint, Life, ProcessId, TcpState, Tuple};

    // One place per longitude, holding the given number of connections.
    fn places(counts: &[(f64, usize)]) -> Model {
        let mut model = Model::default();
        for (index, &(longitude, count)) in counts.iter().enumerate() {
            let point = Point {
                latitude: 0.0,
                longitude,
            };
            let location = Location {
                code: "US".into(),
                country: "United States".into(),
                city: Some(format!("City {index}").into()),
                point: Some(point),
            };
            let mut group = Group::new(&location, point, true);
            group.observations = (0..count as u64).map(ObservationId).collect();
            group.rates = Some(Rates {
                received: 1.0,
                sent: 2.0,
            });
            model
                .destinations
                .push(placement(index, &group, point, 1.0, None).into());
            model.groups.push(group);
        }
        model
    }

    fn shown(model: &Model) -> Vec<(f64, usize)> {
        model
            .destinations
            .iter()
            .map(|destination| {
                (
                    destination.landing.point.longitude,
                    destination.others.len(),
                )
            })
            .collect()
    }

    #[test]
    fn close_places_show_as_one_at_the_busiest_without_chaining() {
        let mut model = places(&[(0.0, 1), (3.0, 5), (6.0, 1), (9.0, 2)]);
        model.merge(0.0, Vector2::one(), None);
        // 0 and 6 join 3; 9 lies 6 DIPs from it although 6 lies between them.
        assert_eq!(shown(&model), [(3.0, 2), (9.0, 0)]);
        let busiest = &model.destinations[0];
        assert_eq!(
            model.rates(busiest),
            Some(Rates {
                received: 3.0,
                sent: 6.0,
            })
        );
        assert_eq!(
            model.name(busiest),
            "City 1, United States and 2 more places"
        );
        // Twice the scale tells the places apart.
        let mut zoomed = places(&[(0.0, 1), (3.0, 5), (6.0, 1), (9.0, 2)]);
        zoomed.merge(0.0, Vector2::one() * 2.0, None);
        assert_eq!(shown(&zoomed), [(0.0, 0), (3.0, 0), (6.0, 0), (9.0, 0)]);
    }

    #[test]
    fn a_landing_stays_while_it_shows_although_another_place_grows_busier() {
        let mut before = places(&[(0.0, 5), (3.0, 1)]);
        before.merge(0.0, Vector2::one(), None);
        let mut after = places(&[(0.0, 1), (3.0, 9)]);
        after.merge(0.0, Vector2::one(), Some(&before));
        assert_eq!(shown(&after), [(0.0, 1)]);
        let mut without = places(&[(3.0, 9)]);
        without.merge(0.0, Vector2::one(), Some(&before));
        assert_eq!(shown(&without), [(3.0, 0)]);
    }

    #[test]
    fn missing_measurements_preserve_known_group_rates() {
        let point = Point {
            latitude: 10.0,
            longitude: 20.0,
        };
        let location = Location {
            code: "US".into(),
            country: "United States".into(),
            city: None,
            point: Some(point),
        };
        let mut group = Group::new(&location, point, true);
        for (index, rates) in [
            None,
            Some(Rates {
                received: 4.0,
                sent: 1.0,
            }),
            Some(Rates {
                received: 1.0,
                sent: 4.0,
            }),
            Some(Rates {
                received: 2.0,
                sent: 2.0,
            }),
            Some(Rates {
                received: 0.0,
                sent: 0.0,
            }),
            None,
        ]
        .into_iter()
        .enumerate()
        {
            group.add(
                &Observation {
                    id: ObservationId(index as u64),
                    tuple: Tuple {
                        process: Some(ProcessId {
                            pid: 1,
                            generation: 1,
                        }),
                        local: Endpoint::new("127.0.0.1:1".parse().unwrap()),
                        remote: Endpoint::new("8.8.8.8:443".parse().unwrap()),
                    },
                    life: Life::Tcp(TcpState::Established),
                    introduced: Duration::ZERO,
                    bytes: Bytes::default(),
                    total_bytes: Bytes::default(),
                    process_bytes: Bytes::default(),
                    rates,
                },
                &location,
            );
            if index == 0 {
                assert!(group.rates.is_none());
                assert!(group.partial);
            }
        }
        assert_eq!(group.active, 3);
        assert_eq!(
            group.rates,
            Some(Rates {
                received: 7.0,
                sent: 7.0,
            })
        );
        assert!(group.partial);
    }
}
