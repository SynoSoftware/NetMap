// Ported from TinyTorrent2 MapModel.cs at a04fa9c4ffb40922b1932cc07ad4e02eb43ff3ef.
// This Source Code Form is subject to the Mozilla Public License, v. 2.0.
// If a copy was not distributed with this file, obtain one at https://mozilla.org/MPL/2.0/.

use super::viewport::project;
use crate::{
    connections::{Bytes, Observation, ObservationId, Rates, Window},
    geography::{Area, Point, World},
    geolocation::Location,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};
use windows_numerics::Vector2;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub code: Box<str>,
    coordinates: Option<(u64, u64)>,
    pub cities: bool,
}

fn coordinates(point: Point) -> (u64, u64) {
    // Numeric equality treats both signs of zero as the same coordinate.
    let bits = |value: f64| if value == 0.0 { 0 } else { value.to_bits() };
    (bits(point.longitude), bits(point.latitude))
}

impl Place {
    fn new(location: &Location, cities: bool) -> Self {
        Self {
            code: location.code.clone(),
            coordinates: if cities {
                location.point.map(coordinates)
            } else {
                None
            },
            cities,
        }
    }

    pub fn contains(&self, location: &Location) -> bool {
        self.code == location.code
            && self.coordinates
                == if self.cities {
                    location.point.map(coordinates)
                } else {
                    None
                }
    }
}

/// The places one destination shows, its landing first. Never empty.
pub type Places = Arc<[Place]>;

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
    pub place: Place,
    pub point: Point,
    pub estimated: bool,
    pub observations: Vec<ObservationId>,
    pub active: usize,
    pub rates: Option<Rates>,
    pub bytes: Bytes,
    pub partial: bool,
    pub introduced: Duration,
    pub regions: Vec<Region>,
    location: Location,
}

impl Group {
    fn new(location: &Location, point: Point, cities: bool) -> Self {
        Self {
            place: Place::new(location, cities),
            point,
            estimated: !cities,
            observations: Vec::new(),
            active: 0,
            rates: None,
            bytes: Bytes::default(),
            partial: false,
            introduced: Duration::ZERO,
            regions: Vec::new(),
            location: location.clone(),
        }
    }

    fn add(&mut self, observation: &Observation, location: &Location) {
        self.observations.push(observation.id);
        self.bytes.received += observation.bytes.received;
        self.bytes.sent += observation.bytes.sent;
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
        } else {
            self.partial = true;
        }
    }

    pub fn name(&self) -> String {
        if !self.place.cities {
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
    pub rank: usize,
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
    pub traffic: Option<TrafficSample>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrafficSample {
    pub source: u64,
    pub window: Window,
    pub sampled: Instant,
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
            let country = countries.get(group.place.code.as_ref());
            if !group.estimated || country.is_none_or(|country| country.areas.is_empty()) {
                model
                    .destinations
                    .push(placement(index, group, group.point, 1.0, None, 0).into());
                continue;
            }
            group.regions = regions(&country.unwrap().areas, meridian, scale);
            let used = &group.regions[..reach(&group.regions, group.active.max(1))];
            let total: f64 = used.iter().map(|region| region.population).sum();
            for (rank, region) in used.iter().enumerate() {
                model.destinations.push(
                    placement(
                        index,
                        group,
                        region.point,
                        region.population / total,
                        Some(region.name.clone()),
                        rank,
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

    /// The bytes received and sent that a destination's arc shows, shared alike.
    pub fn bytes(&self, destination: &Destination) -> (f64, f64) {
        destination
            .members()
            .fold((0.0, 0.0), |(received, sent), member| {
                let bytes = self.groups[member.group].bytes;
                (
                    received + bytes.received as f64 * member.share,
                    sent + bytes.sent as f64 * member.share,
                )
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

    pub fn places(&self, destination: &Destination) -> Places {
        self.groups_of(destination)
            .map(|group| group.place.clone())
            .collect()
    }

    pub fn holds(&self, destination: &Destination, places: &[Place]) -> bool {
        destination
            .members()
            .any(|member| places.contains(&self.groups[member.group].place))
    }

    /// The first place's name, with the number of the others.
    pub fn name(&self, places: &[Place]) -> Option<String> {
        let name = self
            .groups
            .iter()
            .find(|group| Some(&group.place) == places.first())?
            .name();
        Some(match places.len() {
            1 => name,
            2 => format!("{name} and 1 more place"),
            count => format!("{name} and {} more places", count - 1),
        })
    }

    pub fn describe(&self, destination: &Destination) -> String {
        let mut connections = 0;
        let mut active = 0;
        let mut rates: Option<Rates> = None;
        let mut partial = false;
        let mut estimated = false;
        for group in self.groups_of(destination) {
            connections += group.observations.len();
            active += group.active;
            partial |= group.partial;
            estimated |= group.estimated;
            if let Some(measured) = group.rates {
                let total = rates.get_or_insert(Rates {
                    received: 0.0,
                    sent: 0.0,
                });
                total.received += measured.received;
                total.sent += measured.sent;
            }
        }
        let rates = rates.map_or_else(
            || "Receive: Unavailable\nSend: Unavailable".to_string(),
            |rates| {
                let partial = if partial {
                    "\nMeasurement: Partial traffic"
                } else {
                    ""
                };
                format!(
                    "Receive: {}\nSend: {}{partial}",
                    crate::units::rate(rates.received),
                    crate::units::rate(rates.sent)
                )
            },
        );
        let precision = match &destination.landing.area {
            // Only one region names where an estimate places its share.
            Some(area) if destination.others.is_empty() => format!(
                "Country estimate near {area}\nShare: {:.0}% of grouped traffic",
                destination.landing.share * 100.0
            ),
            _ if estimated => "Approximate country location".to_string(),
            _ => "Approximate city location".to_string(),
        };
        format!(
            "{}\nConnections: {connections} • Active: {active}\n{rates}\nAccuracy: {precision}",
            self.name(&self.places(destination)).unwrap_or_default(),
        )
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
    rank: usize,
) -> Placement {
    Placement {
        key: DestinationKey {
            code: group.place.code.clone(),
            coordinates: coordinates(point),
            estimated: group.estimated,
        },
        group: index,
        point,
        share,
        area,
        rank,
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
                .push(placement(index, &group, point, 1.0, None, 0).into());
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
            model.name(&model.places(busiest)).unwrap(),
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
                        process: (index != 0).then_some(ProcessId {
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
