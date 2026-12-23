use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    net::{IpAddr, SocketAddr, SocketAddrV6},
    sync::Arc,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{ClientToScreen, HFONT, InvalidateRect},
        UI::{
            Controls::*,
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT},
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, PWSTR, Result, w},
};

use super::work::process::{Action, Target};
mod query;
use crate::{
    connections::{
        Bytes, Coverage, Endpoint, Life, ObservationId, Process, ProcessId, Rates, Snapshot,
        TcpState,
    },
    geolocation::Location,
    map::model::{Model, Place, Places},
};
pub(crate) use query::{Activity, Grouping, Owner, ProcessNode, Query};

const COLUMNS: [(&str, i32); 14] = [
    ("Application", 150),
    ("PID", 65),
    ("Protocol", 65),
    ("Local endpoint", 190),
    ("Remote endpoint", 190),
    ("State / last seen", 110),
    ("Country", 145),
    ("City", 130),
    ("Receive rate", 110),
    ("Send rate", 110),
    ("Connection received", 145),
    ("Connection sent", 135),
    ("Process received", 135),
    ("Process sent", 125),
];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Identity {
    Connection(ObservationId),
    Program(Program),
}

impl Identity {
    fn connection(&self) -> Option<ObservationId> {
        match self {
            Self::Connection(id) => Some(*id),
            Self::Program(_) => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Program {
    Executable(Arc<[u16]>),
    Process(ProcessId),
    Unidentified,
}

impl PartialEq for Program {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Program {}

impl PartialOrd for Program {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Program {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self, other) {
            (Self::Executable(left), Self::Executable(right)) => {
                // SAFETY: Bounded local UTF-16 paths; no file access or locale rules.
                match unsafe {
                    windows::Win32::Globalization::CompareStringOrdinal(left, right, true)
                } {
                    windows::Win32::Globalization::CSTR_LESS_THAN => Ordering::Less,
                    windows::Win32::Globalization::CSTR_GREATER_THAN => Ordering::Greater,
                    _ => Ordering::Equal,
                }
            }
            (Self::Process(left), Self::Process(right)) => {
                (left.pid, left.generation).cmp(&(right.pid, right.generation))
            }
            (Self::Unidentified, Self::Unidentified) => Ordering::Equal,
            (Self::Executable(_), _) | (Self::Process(_), Self::Unidentified) => Ordering::Less,
            _ => Ordering::Greater,
        }
    }
}

#[derive(Debug)]
struct Row {
    id: Identity,
    cells: [Box<[u16]>; COLUMNS.len()],
    places: Option<Places>,
    process: Option<Target>,
    software: Option<Arc<(String, Box<str>)>>,
    tip: Box<[u16]>,
    rates: Option<Rates>,
    owner: Option<ProcessId>,
    total_bytes: Bytes,
    process_bytes: Bytes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sort {
    column: usize,
    descending: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self {
            column: 8,
            descending: true,
        }
    }
}

#[derive(Debug)]
struct Order {
    indices: Arc<[usize]>,
    positions: Arc<[(Identity, usize)]>,
}

#[derive(Debug)]
struct Programs {
    rows: Vec<Row>,
    orders: [Order; 2],
    connections: BTreeMap<Program, [Order; 2]>,
}

#[derive(Debug)]
struct Table {
    groups: Option<Programs>,
    connections: [Order; 2],
}

/// Prepared on the existing scene worker from the same snapshot and model.
/// Cell callbacks only copy ready text; they never locate or inspect a process.
#[derive(Debug)]
pub(crate) struct Rows {
    rows: Vec<Row>,
    // The rows of each place, and of each set of places a destination shows.
    places: HashMap<Places, Arc<[usize]>>,
    software: HashMap<Places, Vec<(String, Box<str>)>>,
    orders: [Order; 2],
    programs: HashMap<Places, Programs>,
    coverage: Coverage,
    located: bool,
    query: Query,
    table: Option<Table>,
    tree: Arc<[ProcessNode]>,
    countries: Vec<String>,
    matched: usize,
}

impl Rows {
    pub(crate) fn len(&self) -> usize {
        self.rows.len()
    }

    pub(crate) fn query(&self) -> &Query {
        &self.query
    }
    pub(crate) fn tree(&self) -> &[ProcessNode] {
        &self.tree
    }
    pub(crate) fn countries(&self) -> &[String] {
        &self.countries
    }
    pub(crate) fn matched(&self) -> usize {
        self.matched
    }
    /// Retain only previously located identities while the new lookup is pending.
    /// This runs on the collector worker; it does not assign locations to new IDs.
    pub(crate) fn prepare_pending(
        snapshot: &Snapshot,
        processes: &HashMap<ProcessId, Process>,
        previous: Option<&Rows>,
    ) -> Self {
        Self::prepare_pending_filtered(snapshot, processes, previous, &Query::default())
    }

    pub(crate) fn prepare_pending_filtered(
        snapshot: &Snapshot,
        processes: &HashMap<ProcessId, Process>,
        previous: Option<&Rows>,
        query: &Query,
    ) -> Self {
        let mut pending = Self::prepare_base(snapshot, None, processes, None, previous);
        let Some(previous) = previous else {
            pending.prepare_query(snapshot, processes, query);
            return pending;
        };
        let positions: BTreeMap<_, _> = pending
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| (row.id.clone(), index))
            .collect();
        for (places, indices) in &previous.places {
            let mut surviving: Vec<_> = indices
                .iter()
                .filter_map(|&index| positions.get(&previous.rows[index].id).copied())
                .collect();
            surviving.sort_unstable();
            if !surviving.is_empty() {
                pending.places.insert(places.clone(), Arc::from(surviving));
            }
        }
        for row in &mut pending.rows {
            row.places = row.id.connection().and_then(|id| previous.places(id));
        }
        pending.prepare_software();
        pending.prepare_programs();
        pending.prepare_query(snapshot, processes, query);
        pending
    }

    pub(crate) fn prepare(
        snapshot: &Snapshot,
        model: Option<&Model>,
        processes: &HashMap<ProcessId, Process>,
        locations: Option<&HashMap<IpAddr, Option<Location>>>,
    ) -> Self {
        Self::prepare_filtered(snapshot, model, processes, locations, &Query::default())
    }

    pub(crate) fn prepare_filtered(
        snapshot: &Snapshot,
        model: Option<&Model>,
        processes: &HashMap<ProcessId, Process>,
        locations: Option<&HashMap<IpAddr, Option<Location>>>,
        query: &Query,
    ) -> Self {
        let mut rows = Self::prepare_base(snapshot, model, processes, locations, None);
        rows.prepare_query(snapshot, processes, query);
        rows
    }

    fn prepare_base(
        snapshot: &Snapshot,
        model: Option<&Model>,
        processes: &HashMap<ProcessId, Process>,
        locations: Option<&HashMap<IpAddr, Option<Location>>>,
        previous: Option<&Rows>,
    ) -> Self {
        let software: HashMap<_, _> = processes
            .iter()
            .filter_map(|(&process, metadata)| {
                let path = metadata.path.as_ref()?;
                (process.pid != 0).then(|| {
                    (
                        process,
                        Arc::new((
                            metadata.name.as_deref().unwrap_or(path).to_string(),
                            path.clone(),
                        )),
                    )
                })
            })
            .collect();
        let mut membership = HashMap::new();
        if let Some(model) = model {
            for group in &model.groups {
                let places = Places::from([group.place.clone()]);
                for &id in &group.observations {
                    let entry = membership.entry(id).or_insert_with(|| places.clone());
                    if group.place.cities {
                        *entry = places.clone();
                    }
                }
            }
        }
        let mut rows: Vec<_> = snapshot
            .observations
            .iter()
            .map(|observation| {
                let places = membership.get(&observation.id).cloned();
                let location = locations.and_then(|locations| locations.get(&observation.tuple.remote.address())).and_then(Option::as_ref);
                let unavailable = super::work::scene::unplottable(observation.tuple.remote.address())
                    .map_or(if model.is_some() { "Unavailable" } else { "Updating…" }, super::work::scene::Unplottable::description);
                let retained = previous.and_then(|rows| rows.row(observation.id));
                let (country, city) = if let Some(retained) = retained {
                    (String::from_utf16_lossy(&retained.cells[6]), String::from_utf16_lossy(&retained.cells[7]))
                } else {
                    (location.map_or(unavailable, |location| location.country.as_ref()).to_string(),
                        location.and_then(|location| location.city.as_deref()).unwrap_or("—").to_string())
                };
                let (protocol, state) = match observation.life {
                    Life::Tcp(TcpState::Established) => ("TCP", "Open".to_string()),
                    Life::Tcp(state) => ("TCP", tcp_state(state).to_string()),
                    Life::EndedTcp => ("TCP", "Closed".to_string()),
                    Life::ObservedTraffic { protocol, last_seen } => (
                        if protocol == crate::connections::Protocol::Tcp { "TCP" } else { "UDP" },
                        format!("Observed · {:.0}s ago", snapshot.interval.end.saturating_sub(last_seen).as_secs_f64()),
                    ),
                    Life::Udp { last_seen } | Life::ExpiredUdp { last_seen } => (
                        "UDP",
                        format!(
                            "{}{:.0}s ago",
                            if matches!(observation.life, Life::ExpiredUdp { .. }) {
                                "Expired · "
                            } else {
                                ""
                            },
                            snapshot
                                .interval
                                .end
                                .saturating_sub(last_seen)
                                .as_secs_f64()
                        ),
                    ),
                };
                let received = observation.rates.map_or_else(
                    || "Unavailable".to_string(),
                    |rates| format!("{}{}", if snapshot.coverage == Coverage::Complete { "" } else { "≥" }, crate::units::rate(rates.received)),
                );
                let sent = observation.rates.map_or_else(
                    || "Unavailable".to_string(),
                    |rates| format!("{}{}", if snapshot.coverage == Coverage::Complete { "" } else { "≥" }, crate::units::rate(rates.sent)),
                );
                let totals = |bytes: Bytes, format: fn(u64) -> String| {
                    if snapshot.coverage == Coverage::Complete || bytes.active() {
                        [format(bytes.received), format(bytes.sent)]
                    } else {
                        ["Unavailable".to_string(), "Unavailable".to_string()]
                    }
                };
                let [connection_received, connection_sent] = totals(observation.total_bytes, crate::units::bytes);
                let process = observation.tuple.process;
                let [process_received, process_sent] = if process.is_some_and(|process| process.pid != 0) {
                    totals(observation.process_bytes, crate::units::bytes)
                } else { ["Unavailable".to_string(), "Unavailable".to_string()] };
                let metadata = process.and_then(|process| processes.get(&process));
                let owner = if process.is_none() {
                    "Owner: Not reported\nAttribution: Endpoint traffic only\nConnection lifetime: Unproven"
                } else if process.is_some_and(|process| process.pid == 0) {
                    "Owner: Not reported by Windows\nExecutable: Original identity unavailable"
                } else if metadata.and_then(|metadata| metadata.name.as_ref()).is_none() {
                    "Owner: Name unavailable\nReason: Not established by the collected facts"
                } else { "" };
                let detail = match observation.life {
                    Life::Tcp(state) => format!("Protocol: TCP\nState: {}", tcp_state(state)),
                    Life::EndedTcp => "Protocol: TCP\nState: Closed".to_string(),
                    Life::Udp { last_seen } | Life::ExpiredUdp { last_seen } => format!(
                        "Protocol: UDP\nState: {}\nLast seen: {:.0} s ago",
                        if matches!(observation.life, Life::ExpiredUdp { .. }) { "Expired" } else { "Observed" },
                        snapshot.interval.end.saturating_sub(last_seen).as_secs_f64()),
                    Life::ObservedTraffic { protocol, last_seen } => format!("Protocol: {protocol:?}\nState: Observed activity\nLast seen: {:.0} s ago", snapshot.interval.end.saturating_sub(last_seen).as_secs_f64()),
                };
                let [exact_received, exact_sent] = totals(observation.total_bytes, crate::units::exact);
                let mut tip = format!(
                    "{detail}\nPID: {}\nLocal: {}\nRemote: {}\nCountry: {country}\nCity: {city}\nReceive: {received}\nSend: {sent}\nConnection received: {}\nConnection sent: {}",
                    process.map_or_else(|| "not reported".to_string(), |process| process.pid.to_string()),
                    endpoint(observation.tuple.local), endpoint(observation.tuple.remote),
                    exact_received, exact_sent,
                );
                if process.is_some_and(|process| process.pid != 0) {
                    let [received, sent] = totals(observation.process_bytes, crate::units::exact);
                    tip.push_str(&format!("\nProcess received: {received}\nProcess sent: {sent}"));
                }
                if !owner.is_empty() { tip.push_str(&format!("\n{owner}")); }
                if retained.is_some() { tip.push_str("\nLocation: Previous accepted facts; refreshing"); }
                tip.push_str(&format!("\nFirst observed: {:.3} s\nSample: {:.3}–{:.3} s\nTotals: observed during this capture\nProcess totals: include retired connections", observation.introduced.as_secs_f64(), snapshot.interval.begin.as_secs_f64(), snapshot.interval.end.as_secs_f64()));
                if snapshot.coverage != Coverage::Complete {
                    tip.push_str("\nCoverage: partial; rates and totals are lower bounds");
                }
                let tip = if let Some(path) = metadata.and_then(|process| process.path.as_deref()) {
                    format!("Executable: {path}\n{tip}")
                } else { tip };
                Row {
                    id: Identity::Connection(observation.id),
                    places,
                    software: process.and_then(|process| software.get(&process).cloned()),
                    process: process.filter(|process| process.pid != 0).and_then(|process| metadata.and_then(|metadata| metadata.created).map(|created| Target { process, created })),
                    tip: tip.encode_utf16().collect(),
                    rates: observation.rates,
                    owner: process.filter(|process| process.pid != 0),
                    total_bytes: observation.total_bytes,
                    process_bytes: observation.process_bytes,
                    cells: [
                        metadata
                            .and_then(|metadata| metadata.name.as_deref())
                            .unwrap_or(if process.is_none_or(|process| process.pid == 0) { "Owner not reported" } else { "Name unavailable" })
                            .to_string(),
                        process.filter(|process| process.pid != 0).map_or_else(|| "—".to_string(), |process| process.pid.to_string()),
                        protocol.to_string(),
                        endpoint(observation.tuple.local),
                        endpoint(observation.tuple.remote),
                        state,
                        country,
                        city,
                        received,
                        sent,
                        connection_received,
                        connection_sent,
                        if process.is_some() { process_received } else { "Unavailable".to_string() },
                        if process.is_some() { process_sent } else { "Unavailable".to_string() },
                    ]
                    .map(|text| text.encode_utf16().collect::<Vec<_>>().into_boxed_slice()),
                }
            })
            .collect();
        rows.sort_unstable_by(|left, right| left.id.cmp(&right.id));
        let mut places: HashMap<Places, Arc<[usize]>> = HashMap::new();
        if let Some(model) = model {
            let positions: HashMap<_, _> = rows
                .iter()
                .enumerate()
                .filter_map(|(index, row)| row.id.connection().map(|id| (id, index)))
                .collect();
            for group in &model.groups {
                let mut indices: Vec<_> = group
                    .observations
                    .iter()
                    .filter_map(|id| positions.get(id).copied())
                    .collect();
                indices.sort_unstable();
                indices.dedup();
                places.insert(Places::from([group.place.clone()]), Arc::from(indices));
            }
            for destination in &model.destinations {
                let shown = model.places(destination);
                if shown.len() > 1 {
                    let indices = rows_at(&places, &shown);
                    places.insert(shown, indices);
                }
            }
        }
        let orders = orders(&rows, &(0..rows.len()).collect::<Vec<_>>());
        let mut prepared = Self {
            rows,
            places,
            software: HashMap::new(),
            orders,
            programs: HashMap::new(),
            coverage: snapshot.coverage,
            located: model.is_some(),
            query: Query::default(),
            table: None,
            tree: Arc::default(),
            countries: Vec::new(),
            matched: 0,
        };
        prepared.prepare_software();
        prepared.prepare_programs();
        prepared
    }

    /// Keeps the rows of `places` ready although no destination shows exactly
    /// these places, as after a zoom that merges them differently.
    pub(crate) fn include(&mut self, places: &Places) {
        if self.places.contains_key(places) {
            return;
        }
        let indices = rows_at(&self.places, places);
        let software = self.software_of(&indices);
        let programs = self.group(Some(places), &indices, Grouping::Programs);
        self.software.insert(places.clone(), software);
        self.programs.insert(places.clone(), programs);
        self.places.insert(places.clone(), indices);
    }

    pub(crate) fn places(&self, id: ObservationId) -> Option<Places> {
        self.row(id).and_then(|row| row.places.clone())
    }

    pub(crate) fn process(&self, id: ObservationId) -> Option<Target> {
        self.row(id).and_then(|row| row.process)
    }

    #[cfg(test)]
    pub(crate) fn path(&self, id: ObservationId) -> Option<&str> {
        self.row(id)
            .and_then(|row| row.software.as_ref())
            .map(|software| software.1.as_ref())
    }

    fn row(&self, id: ObservationId) -> Option<&Row> {
        self.rows
            .binary_search_by(|row| row.id.cmp(&Identity::Connection(id)))
            .ok()
            .map(|index| &self.rows[index])
    }

    pub(crate) fn software(&self, places: &Places) -> Vec<(String, Box<str>)> {
        self.software.get(places).cloned().unwrap_or_default()
    }

    fn software_of(&self, indices: &[usize]) -> Vec<(String, Box<str>)> {
        let mut paths = Vec::new();
        let mut candidates = Vec::new();
        for &index in indices {
            if let Some(software) = &self.rows[index].software
                && !super::settings::excludes(&paths, &software.1)
            {
                paths.push(software.1.to_string());
                candidates.push(software.as_ref().clone());
            }
        }
        candidates.sort_unstable();
        candidates
    }

    fn prepare_software(&mut self) {
        self.software = self
            .places
            .iter()
            .map(|(places, indices)| (places.clone(), self.software_of(indices)))
            .collect();
    }

    fn prepare_programs(&mut self) {
        self.programs = self
            .places
            .iter()
            .map(|(places, indices)| {
                (
                    places.clone(),
                    self.group(Some(places), indices, Grouping::Programs),
                )
            })
            .collect();
    }

    fn prepare_query(
        &mut self,
        snapshot: &Snapshot,
        processes: &HashMap<ProcessId, Process>,
        query: &Query,
    ) {
        let observations: HashMap<_, _> = snapshot
            .observations
            .iter()
            .map(|observation| (observation.id, observation))
            .collect();
        let indices: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let observation = observations.get(&row.id.connection()?)?;
                query.matches(observation, row, processes).then_some(index)
            })
            .collect();
        self.table = Some(Table {
            groups: (query.grouping != Grouping::Connections)
                .then(|| self.group(None, &indices, query.grouping)),
            connections: orders(&self.rows, &indices),
        });
        self.matched = indices.len();
        self.tree = query::tree(snapshot, processes, &query.tree_text);
        self.countries = self
            .rows
            .iter()
            .map(|row| String::from_utf16_lossy(&row.cells[6]))
            .collect();
        self.countries.sort_unstable();
        self.countries.dedup();
        self.query = query.clone();
    }

    fn group(&self, places: Option<&Places>, indices: &[usize], grouping: Grouping) -> Programs {
        let mut members: BTreeMap<Program, Vec<usize>> = BTreeMap::new();
        for &index in indices.iter() {
            let row = &self.rows[index];
            let key = if grouping == Grouping::Processes {
                row.owner.map_or(Program::Unidentified, Program::Process)
            } else {
                row.software.as_ref().map_or_else(
                    || row.owner.map_or(Program::Unidentified, Program::Process),
                    |software| {
                        Program::Executable(software.1.encode_utf16().collect::<Vec<_>>().into())
                    },
                )
            };
            members.entry(key).or_default().push(index);
        }
        let mut summaries = Vec::with_capacity(members.len());
        let mut connections = BTreeMap::new();
        for (program, indices) in members {
            let first = &self.rows[indices[0]];
            let mut owners = HashMap::new();
            let mut total = Bytes::default();
            let mut rates = None;
            let mut missing_rates = false;
            for &index in &indices {
                let row = &self.rows[index];
                missing_rates |= row.rates.is_none();
                total.received += row.total_bytes.received;
                total.sent += row.total_bytes.sent;
                if let Some(owner) = row.owner {
                    owners.entry(owner).or_insert(row.process_bytes);
                }
                if let Some(measured) = row.rates {
                    let combined = rates.get_or_insert(Rates {
                        received: 0.0,
                        sent: 0.0,
                    });
                    combined.received += measured.received;
                    combined.sent += measured.sent;
                }
            }
            let process_bytes = owners.values().fold(Bytes::default(), |mut total, bytes| {
                total.received += bytes.received;
                total.sent += bytes.sent;
                total
            });
            let byte_text = |bytes: Bytes, value: u64, format: fn(u64) -> String| {
                if self.coverage == Coverage::Complete || bytes.active() {
                    format(value)
                } else {
                    "Unavailable".into()
                }
            };
            let rate_text = |value: Option<f64>| {
                value.map_or_else(
                    || "Unavailable".into(),
                    |value| {
                        format!(
                            "{}{}",
                            if self.coverage == Coverage::Complete && !missing_rates {
                                ""
                            } else {
                                "≥"
                            },
                            crate::units::rate(value)
                        )
                    },
                )
            };
            let count = indices.len();
            let pid = if owners.len() == 1 {
                owners.keys().next().unwrap().pid.to_string()
            } else if owners.is_empty() {
                "—".into()
            } else {
                format!("{} instances", owners.len())
            };
            let process = if owners.len() == 1 {
                first.process
            } else {
                None
            };
            let common = |column: usize| {
                if indices
                    .iter()
                    .all(|&index| self.rows[index].cells[column] == first.cells[column])
                {
                    String::from_utf16_lossy(&first.cells[column])
                } else {
                    "Multiple".into()
                }
            };
            let name = if matches!(program, Program::Unidentified) {
                "Unidentified owners".into()
            } else {
                String::from_utf16_lossy(&first.cells[0])
            };
            let process_received = if owners.is_empty() {
                "Unavailable".into()
            } else {
                byte_text(process_bytes, process_bytes.received, crate::units::bytes)
            };
            let process_sent = if owners.is_empty() {
                "Unavailable".into()
            } else {
                byte_text(process_bytes, process_bytes.sent, crate::units::bytes)
            };
            let mut tip = format!(
                "Application: {name}\nPID: {pid}\nConnections at this place: {count}\nCombined received: {}\nCombined sent: {}\nProcess received: {}\nProcess sent: {}\nTotals: Current capture\nProcess scope: All destinations\nIncludes: Retired connections\nCounting: Each process once\nEndpoints and process actions: Show connections",
                byte_text(total, total.received, crate::units::exact),
                byte_text(total, total.sent, crate::units::exact),
                if owners.is_empty() {
                    "Unavailable".into()
                } else {
                    byte_text(process_bytes, process_bytes.received, crate::units::exact)
                },
                if owners.is_empty() {
                    "Unavailable".into()
                } else {
                    byte_text(process_bytes, process_bytes.sent, crate::units::exact)
                }
            );
            if let Some(software) = &first.software {
                tip.insert_str(0, &format!("Executable: {}\n", software.1));
            }
            if missing_rates {
                tip.push_str("\nRates: Partial; some member measurements unavailable");
            }
            if self.coverage != Coverage::Complete {
                tip.push_str("\nCoverage: partial; measured rates and totals are lower bounds.");
            }
            summaries.push(Row {
                id: Identity::Program(program.clone()),
                places: places.cloned().or_else(|| {
                    indices
                        .iter()
                        .all(|&index| self.rows[index].places == first.places)
                        .then(|| first.places.clone())
                        .flatten()
                }),
                process,
                software: first.software.clone(),
                tip: tip.encode_utf16().collect(),
                rates,
                owner: None,
                total_bytes: total,
                process_bytes,
                cells: [
                    name,
                    pid,
                    common(2),
                    "—".into(),
                    format!("{count} connections"),
                    "Summary".into(),
                    common(6),
                    common(7),
                    rate_text(rates.map(|rates| rates.received)),
                    rate_text(rates.map(|rates| rates.sent)),
                    byte_text(total, total.received, crate::units::bytes),
                    byte_text(total, total.sent, crate::units::bytes),
                    process_received,
                    process_sent,
                ]
                .map(|text| text.encode_utf16().collect::<Vec<_>>().into_boxed_slice()),
            });
            connections.insert(program, orders(&self.rows, &indices));
        }
        let orders = orders(&summaries, &(0..summaries.len()).collect::<Vec<_>>());
        Programs {
            rows: summaries,
            orders,
            connections,
        }
    }
}

fn rows_at(rows: &HashMap<Places, Arc<[usize]>>, places: &[Place]) -> Arc<[usize]> {
    let mut indices: Vec<_> = places
        .iter()
        .filter_map(|place| rows.get(std::slice::from_ref(place)))
        .flat_map(|indices| indices.iter().copied())
        .collect();
    indices.sort_unstable();
    indices.into()
}

fn orders(rows: &[Row], indices: &[usize]) -> [Order; 2] {
    std::array::from_fn(|direction| {
        let mut indices = indices.to_vec();
        indices.sort_unstable_by(|&left, &right| {
            let rate = |index: usize| {
                rows[index].rates.map(|rates| {
                    if direction == 0 {
                        rates.received
                    } else {
                        rates.sent
                    }
                })
            };
            rate(left)
                .partial_cmp(&rate(right))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| rows[right].id.cmp(&rows[left].id))
        });
        let mut positions: Vec<_> = indices
            .iter()
            .enumerate()
            .map(|(position, &index)| (rows[index].id.clone(), position))
            .collect();
        positions.sort_unstable_by(|left, right| left.0.cmp(&right.0));
        Order {
            indices: indices.into(),
            positions: positions.into(),
        }
    })
}

fn endpoint(endpoint: Endpoint) -> String {
    match endpoint.address() {
        IpAddr::V4(ip) => SocketAddr::new(IpAddr::V4(ip), endpoint.port()).to_string(),
        IpAddr::V6(ip) => SocketAddrV6::new(ip, endpoint.port(), 0, endpoint.scope()).to_string(),
    }
}

fn tcp_state(state: TcpState) -> &'static str {
    match state {
        TcpState::Closed => "Closed",
        TcpState::SynSent => "SYN sent",
        TcpState::SynReceived => "SYN received",
        TcpState::Established => "Established",
        TcpState::FinWait1 => "FIN wait 1",
        TcpState::FinWait2 => "FIN wait 2",
        TcpState::CloseWait => "Close wait",
        TcpState::Closing => "Closing",
        TcpState::LastAck => "Last ACK",
        TcpState::TimeWait => "Time wait",
        TcpState::DeleteTcb => "Delete TCB",
    }
}

struct View {
    rows: Arc<Rows>,
    places: Option<Places>,
    sort: Sort,
    program: Option<Program>,
    table_mode: bool,
}

impl View {
    fn new(rows: Arc<Rows>, places: Option<&Places>) -> Self {
        Self {
            rows,
            places: places.cloned(),
            sort: Sort::default(),
            program: None,
            table_mode: false,
        }
    }

    fn len(&self) -> usize {
        self.order().map_or(0, |order| order.indices.len())
    }

    fn row(&self, index: usize) -> Option<&Row> {
        let order = self.order()?;
        let index = if self.sort.descending {
            order.indices.len().checked_sub(index + 1)?
        } else {
            index
        };
        let index = *order.indices.get(index)?;
        if self.groups().is_some() && self.program.is_none() {
            self.groups()?.rows.get(index)
        } else {
            self.rows.rows.get(index)
        }
    }

    fn position(&self, id: &Identity) -> Option<usize> {
        let order = self.order()?;
        let index = order
            .positions
            .binary_search_by(|(key, _)| key.cmp(id))
            .ok()?;
        let position = order.positions[index].1;
        Some(if self.sort.descending {
            order.indices.len() - position - 1
        } else {
            position
        })
    }

    fn order(&self) -> Option<&Order> {
        if let Some(programs) = self.groups() {
            let orders = self
                .program
                .as_ref()
                .map_or(Some(&programs.orders), |program| {
                    programs.connections.get(program)
                })?;
            return Some(&orders[self.sort.column - 8]);
        }
        if !self.table_mode && self.places.is_some() {
            return None;
        }
        if self.table_mode {
            return Some(&self.rows.table.as_ref()?.connections[self.sort.column - 8]);
        }
        Some(&self.rows.orders[self.sort.column - 8])
    }

    fn groups(&self) -> Option<&Programs> {
        if self.table_mode {
            let table = self.rows.table.as_ref()?;
            return table.groups.as_ref();
        }
        self.rows.programs.get(self.places.as_ref()?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Selected(Option<Places>),
    Inspect(ObservationId),
    ProcessAction(Action, Target),
    Exclude(Box<str>),
    Clear,
    Connections(Program),
    Programs,
}

pub(crate) struct Exploration {
    window: HWND,
    view: RefCell<Option<View>>,
    selected: RefCell<Option<Identity>>,
    updating: Cell<bool>,
    dpi: Cell<u32>,
    sort: Cell<Sort>,
}

impl Exploration {
    pub(crate) fn create(parent: HWND, id: u16) -> Result<Self> {
        // SAFETY: A native UI-thread child; the parent owns HWND destruction.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                WC_LISTVIEWW,
                w!("Connections"),
                WS_CHILD
                    | WS_TABSTOP
                    | WINDOW_STYLE(LVS_REPORT | LVS_OWNERDATA | LVS_SINGLESEL | LVS_SHOWSELALWAYS),
                0,
                0,
                0,
                0,
                Some(parent),
                Some(HMENU(id as usize as *mut _)),
                None,
                None,
            )?
        };
        // SAFETY: DPI is read from the live child on its creating UI thread.
        let dpi = unsafe { GetDpiForWindow(window) }.max(96);
        // SAFETY: The control copies each column label during this call.
        unsafe {
            SendMessageW(window, LVM_SETUNICODEFORMAT, Some(WPARAM(1)), None);
            SendMessageW(
                window,
                LVM_SETEXTENDEDLISTVIEWSTYLE,
                Some(WPARAM(
                    (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_INFOTIP) as usize,
                )),
                Some(LPARAM(
                    (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_INFOTIP) as isize,
                )),
            );
            for (index, (label, width)) in COLUMNS.iter().enumerate() {
                let text = HSTRING::from(*label);
                let column = LVCOLUMNW {
                    mask: LVCF_TEXT | LVCF_WIDTH | LVCF_SUBITEM,
                    cx: *width * dpi as i32 / 96,
                    pszText: PWSTR(text.as_ptr() as *mut _),
                    iSubItem: index as i32,
                    ..Default::default()
                };
                SendMessageW(
                    window,
                    LVM_INSERTCOLUMNW,
                    Some(WPARAM(index)),
                    Some(LPARAM(&column as *const _ as isize)),
                );
            }
            let order = [0_i32, 8, 9, 4, 6, 7, 1, 2, 3, 5, 10, 11, 12, 13];
            SendMessageW(
                window,
                LVM_SETCOLUMNORDERARRAY,
                Some(WPARAM(order.len())),
                Some(LPARAM(order.as_ptr() as isize)),
            );
            let tooltip = HWND(SendMessageW(window, LVM_GETTOOLTIPS, None, None).0 as *mut _);
            if !tooltip.is_invalid() {
                SendMessageW(
                    tooltip,
                    TTM_SETMAXTIPWIDTH,
                    None,
                    Some(LPARAM(480 * dpi as isize / 96)),
                );
            }
        }
        Ok(Self {
            window,
            view: RefCell::new(None),
            selected: RefCell::new(None),
            updating: Cell::new(false),
            dpi: Cell::new(dpi),
            sort: Cell::new(Sort::default()),
        })
    }

    pub(crate) fn window(&self) -> HWND {
        self.window
    }

    pub(crate) fn selected(&self) -> Option<ObservationId> {
        self.selected
            .borrow()
            .as_ref()
            .and_then(Identity::connection)
    }

    pub(crate) fn has_selection(&self) -> bool {
        self.selected.borrow().is_some()
    }

    pub(crate) fn selected_places(&self) -> Option<Places> {
        let selected = self.selected.borrow();
        let view = self.view.borrow();
        let view = view.as_ref()?;
        view.row(view.position(selected.as_ref()?)?)?.places.clone()
    }

    #[cfg(test)]
    pub(crate) fn position(&self, id: ObservationId) -> Option<usize> {
        self.view
            .borrow()
            .as_ref()?
            .position(&Identity::Connection(id))
    }

    pub(crate) fn font(&self, font: HFONT) {
        // SAFETY: Font is retained by Host for the lifetime of this control.
        unsafe {
            let dpi = GetDpiForWindow(self.window).max(96);
            let previous = self.dpi.replace(dpi);
            if previous != dpi {
                for index in 0..COLUMNS.len() {
                    let width =
                        SendMessageW(self.window, LVM_GETCOLUMNWIDTH, Some(WPARAM(index)), None).0;
                    SendMessageW(
                        self.window,
                        LVM_SETCOLUMNWIDTH,
                        Some(WPARAM(index)),
                        Some(LPARAM(width * dpi as isize / previous as isize)),
                    );
                }
            }
            SendMessageW(
                self.window,
                WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(1)),
            );
        }
    }

    pub(crate) fn clear_selection(&self) {
        let selected = self.selected.take();
        let index = selected.and_then(|id| self.view.borrow().as_ref()?.position(&id));
        if let Some(index) = index {
            self.updating.set(true);
            // SAFETY: Explicit clear changes this UI-thread control's selection.
            unsafe {
                self.item_state(index, false);
            }
            self.updating.set(false);
        }
    }

    pub(crate) fn filter(
        &self,
        places: Option<&Places>,
    ) -> (Option<ObservationId>, Option<Arc<Rows>>) {
        let rows = self
            .view
            .borrow()
            .as_ref()
            .map(|view| Arc::clone(&view.rows));
        if let Some(rows) = rows {
            self.set_rows(rows, places)
        } else {
            (self.selected(), None)
        }
    }

    pub(crate) fn set_rows(
        &self,
        rows: Arc<Rows>,
        places: Option<&Places>,
    ) -> (Option<ObservationId>, Option<Arc<Rows>>) {
        self.set_rows_mode(rows, places, false)
    }

    pub(crate) fn set_rows_mode(
        &self,
        rows: Arc<Rows>,
        places: Option<&Places>,
        table_mode: bool,
    ) -> (Option<ObservationId>, Option<Arc<Rows>>) {
        if self.view.borrow().as_ref().is_some_and(|view| {
            Arc::ptr_eq(&view.rows, &rows)
                && view.places.as_ref() == places
                && view.sort == self.sort.get()
                && view.table_mode == table_mode
        }) {
            return (self.selected(), None);
        }
        let program = self
            .view
            .borrow()
            .as_ref()
            .filter(|view| {
                view.places.as_ref() == places
                    && view.table_mode == table_mode
                    && view.rows.query == rows.query
            })
            .and_then(|view| view.program.clone());
        let mut next = View::new(rows, places);
        next.program = program;
        next.table_mode = table_mode;
        next.sort = self.sort.get();
        self.set_view(next)
    }

    fn set_view(&self, next: View) -> (Option<ObservationId>, Option<Arc<Rows>>) {
        let summary = next.groups().is_some() && next.program.is_none();
        let selected = self.selected.borrow().clone();
        let next_index = selected.as_ref().and_then(|id| next.position(id));
        let old_index = selected
            .as_ref()
            .and_then(|id| self.view.borrow().as_ref()?.position(id));
        let count = next.len();
        self.updating.set(true);
        // Swap before native calls: notifications can synchronously request cells.
        let replaced = self.view.replace(Some(next));
        self.selected.replace(next_index.and(selected));
        // SAFETY: Only this UI thread mutates the control. All borrows end before
        // calls which can synchronously deliver notifications to the parent.
        unsafe {
            if replaced
                .as_ref()
                .is_none_or(|view| (view.groups().is_some() && view.program.is_none()) != summary)
            {
                for (index, label) in if summary {
                    [
                        (1, "PID / instances"),
                        (4, "Connections"),
                        (10, "Connections received"),
                        (11, "Connections sent"),
                        (12, "Program received"),
                        (13, "Program sent"),
                    ]
                } else {
                    [
                        (1, "PID"),
                        (4, "Remote endpoint"),
                        (10, "Connection received"),
                        (11, "Connection sent"),
                        (12, "Process received"),
                        (13, "Process sent"),
                    ]
                } {
                    let text = HSTRING::from(label);
                    let column = LVCOLUMNW {
                        mask: LVCF_TEXT,
                        pszText: PWSTR(text.as_ptr() as *mut _),
                        ..Default::default()
                    };
                    SendMessageW(
                        self.window,
                        LVM_SETCOLUMNW,
                        Some(WPARAM(index)),
                        Some(LPARAM(&column as *const _ as isize)),
                    );
                }
            }
            if let Some(index) = old_index {
                self.item_state(index, false);
            }
            SendMessageW(
                self.window,
                LVM_SETITEMCOUNT,
                Some(WPARAM(count)),
                Some(LPARAM(LVSICF_NOSCROLL as isize)),
            );
            if let Some(index) = next_index {
                self.item_state(index, true);
            }
            let _ = InvalidateRect(Some(self.window), None, false);
        }
        self.updating.set(false);
        (self.selected(), replaced.map(|view| view.rows))
    }

    pub(crate) fn show_connections(&self, program: Option<Program>) -> Option<Arc<Rows>> {
        let (rows, places, table_mode) = {
            let view = self.view.borrow();
            let view = view.as_ref()?;
            view.groups()?;
            (Arc::clone(&view.rows), view.places.clone(), view.table_mode)
        };
        let mut next = View::new(rows, places.as_ref());
        next.program = program;
        next.table_mode = table_mode;
        next.sort = self.sort.get();
        self.set_view(next).1
    }

    pub(crate) fn showing_connections(&self) -> bool {
        self.view
            .borrow()
            .as_ref()
            .is_some_and(|view| view.program.is_some())
    }

    fn activate(&self, id: Identity) -> Option<Event> {
        match id {
            Identity::Connection(id) => Some(Event::Inspect(id)),
            Identity::Program(_) => {
                let view = self.view.borrow();
                let view = view.as_ref()?;
                view.row(view.position(&id)?)?
                    .process
                    .map(|target| Event::ProcessAction(Action::Explore, target))
            }
        }
    }

    /// Drain plain row ownership before the native host and control disappear.
    pub(crate) fn take_rows(&self) -> Option<Arc<Rows>> {
        self.selected.take();
        self.view.take().map(|view| view.rows)
    }

    unsafe fn item_state(&self, index: usize, selected: bool) {
        let state = LVITEMW {
            stateMask: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0),
            state: if selected {
                LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0)
            } else {
                LIST_VIEW_ITEM_STATE_FLAGS(0)
            },
            ..Default::default()
        };
        // SAFETY: Synchronous state update on this live UI-thread control.
        unsafe {
            SendMessageW(
                self.window,
                LVM_SETITEMSTATE,
                Some(WPARAM(index)),
                Some(LPARAM(&state as *const _ as isize)),
            );
        }
    }

    fn process_menu(&self, id: Identity, keyboard: bool) -> Option<Event> {
        let (target, path, drilled) = {
            let view = self.view.borrow();
            let view = view.as_ref()?;
            let row = view.row(view.position(&id)?)?;
            (
                row.process,
                row.software.as_ref().map(|software| software.1.clone()),
                view.program.is_some(),
            )
        };
        let summary = matches!(id, Identity::Program(_));
        // SAFETY: Native popup is UI-thread-owned and destroyed after tracking;
        // row/model borrows end before the menu's nested message loop starts.
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            let availability = if target.is_some() {
                MF_ENABLED
            } else {
                MF_GRAYED
            };
            let appended = AppendMenuW(menu, MF_STRING | availability, 1, w!("Explore process"))
                .and_then(|()| {
                    AppendMenuW(menu, MF_STRING | availability, 2, w!("Terminate process"))
                })
                .and_then(|()| {
                    AppendMenuW(menu, MF_STRING | availability, 3, w!("View on VirusTotal"))
                })
                .and_then(|()| {
                    AppendMenuW(menu, MF_SEPARATOR, 0, w!(""))?;
                    AppendMenuW(
                        menu,
                        MF_STRING
                            | if path.is_some() {
                                MF_ENABLED
                            } else {
                                MF_GRAYED
                            },
                        4,
                        w!("Exclude software"),
                    )
                })
                .and_then(|()| {
                    if summary {
                        AppendMenuW(menu, MF_SEPARATOR, 0, w!(""))?;
                        AppendMenuW(menu, MF_STRING, 5, w!("Show connections"))?;
                        if target.is_none() {
                            AppendMenuW(
                                menu,
                                MF_STRING | MF_GRAYED,
                                0,
                                w!("Choose an identified process in Show connections"),
                            )?;
                        }
                    } else if drilled {
                        AppendMenuW(menu, MF_SEPARATOR, 0, w!(""))?;
                        AppendMenuW(menu, MF_STRING, 6, w!("Back to programs"))?;
                    }
                    Ok(())
                });
            if appended.is_err() {
                let _ = DestroyMenu(menu);
                return None;
            }
            let mut position = POINT::default();
            if GetCursorPos(&mut position).is_err() {
                let _ = DestroyMenu(menu);
                return None;
            }
            if keyboard {
                let index = self
                    .view
                    .borrow()
                    .as_ref()
                    .and_then(|view| view.position(&id));
                if let Some(index) = index {
                    let mut bounds = RECT::default();
                    if SendMessageW(
                        self.window,
                        LVM_GETITEMRECT,
                        Some(WPARAM(index)),
                        Some(LPARAM(&mut bounds as *mut _ as isize)),
                    )
                    .0 != 0
                    {
                        let mut anchor = POINT {
                            x: bounds.left,
                            y: bounds.bottom,
                        };
                        if ClientToScreen(self.window, &mut anchor).as_bool() {
                            position = anchor;
                        }
                    }
                }
            }
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                position.x,
                position.y,
                None,
                self.window,
                None,
            )
            .0;
            let _ = DestroyMenu(menu);
            if command == 4 {
                return path.map(Event::Exclude);
            }
            if command == 5 {
                return match id {
                    Identity::Program(program) => Some(Event::Connections(program)),
                    _ => None,
                };
            }
            if command == 6 {
                return Some(Event::Programs);
            }
            let action = match command {
                1 => Action::Explore,
                2 => Action::Terminate,
                3 => Action::VirusTotal,
                _ => return None,
            };
            // The native worker validates this captured instance again; a menu
            // never turns an application generation or a reused PID into authority.
            target.map(|target| Event::ProcessAction(action, target))
        }
    }

    /// Caller forwards WM_NOTIFY only while its lParam notification is live.
    pub(crate) unsafe fn notify(&self, header: *mut NMHDR) -> Option<(LRESULT, Option<Event>)> {
        if header.is_null() {
            return None;
        }
        // SAFETY: Caller guarantees a live WM_NOTIFY header and matching payload.
        let header_ref = unsafe { &*header };
        if header_ref.hwndFrom != self.window {
            return None;
        }
        match header_ref.code {
            LVN_COLUMNCLICK => {
                // SAFETY: The list-view column notification supplies NMLISTVIEW.
                let column = unsafe { (*header.cast::<NMLISTVIEW>()).iSubItem };
                if matches!(column, 8 | 9) {
                    let current = self.sort.get();
                    self.sort.set(Sort {
                        column: column as usize,
                        descending: current.column != column as usize || !current.descending,
                    });
                    let current =
                        self.view.borrow().as_ref().map(|view| {
                            (Arc::clone(&view.rows), view.places.clone(), view.table_mode)
                        });
                    if let Some((rows, places, table_mode)) = current {
                        self.set_rows_mode(rows, places.as_ref(), table_mode);
                    }
                }
                Some((LRESULT(0), None))
            }
            LVN_GETDISPINFOW => {
                // SAFETY: This notification code defines NMLVDISPINFOW.
                let info = unsafe { &mut *header.cast::<NMLVDISPINFOW>() };
                if info.item.mask.contains(LVIF_TEXT)
                    && info.item.cchTextMax > 0
                    && !info.item.pszText.is_null()
                {
                    let view = self.view.borrow();
                    let text = view
                        .as_ref()
                        .and_then(|view| view.row(info.item.iItem as usize))
                        .and_then(|row| row.cells.get(info.item.iSubItem as usize));
                    let text = text.map_or(&[][..], AsRef::as_ref);
                    let capacity = (info.item.cchTextMax as usize).min(text.len() + 1);
                    // SAFETY: The native control supplies cchTextMax writable
                    // units; borrow only the bounded prefix this cell can fill.
                    let output =
                        unsafe { std::slice::from_raw_parts_mut(info.item.pszText.0, capacity) };
                    copy_text(text, output);
                }
                Some((LRESULT(0), None))
            }
            LVN_GETINFOTIPW => {
                // SAFETY: This notification supplies NMLVGETINFOTIPW and its
                // writable bounded text buffer for the duration of this callback.
                let info = unsafe { &mut *header.cast::<NMLVGETINFOTIPW>() };
                if info.cchTextMax > 0 && !info.pszText.is_null() {
                    let view = self.view.borrow();
                    let tip = view
                        .as_ref()
                        .and_then(|view| view.row(info.iItem as usize))
                        .map_or(&[][..], |row| row.tip.as_ref());
                    let capacity = (info.cchTextMax as usize).min(tip.len() + 1);
                    // SAFETY: The native notification guarantees this writable
                    // buffer; capacity is bounded by its reported size.
                    let output =
                        unsafe { std::slice::from_raw_parts_mut(info.pszText.0, capacity) };
                    copy_text(tip, output);
                }
                Some((LRESULT(0), None))
            }
            LVN_GETEMPTYMARKUP => {
                // SAFETY: This notification code defines NMLVEMPTYMARKUP.
                let info = unsafe { &mut *header.cast::<NMLVEMPTYMARKUP>() };
                let view = self.view.borrow();
                let text = match view.as_ref() {
                    None => "Preparing connections…",
                    Some(view) if view.table_mode => {
                        "No observations match. Use Clear to remove temporary filters or Back to return to the summary."
                    }
                    Some(view) if view.places.is_some() && !view.rows.located => {
                        "Locations updating…"
                    }
                    Some(view) if view.places.is_some() => {
                        if view.program.is_some() {
                            "No retained connections for this program at this place. Use Back to programs or All connections."
                        } else {
                            "No retained observations at this place. Use All connections to clear the filter."
                        }
                    }
                    _ => "No observed connections.",
                };
                for (output, value) in info
                    .szMarkup
                    .iter_mut()
                    .zip(text.encode_utf16().chain(std::iter::once(0)))
                {
                    *output = value;
                }
                Some((LRESULT(1), None))
            }
            LVN_ITEMCHANGED if !self.updating.get() => {
                // SAFETY: Query bounded native interaction state, never the facts.
                let index = unsafe {
                    SendMessageW(
                        self.window,
                        LVM_GETNEXTITEM,
                        Some(WPARAM(usize::MAX)),
                        Some(LPARAM(LVNI_SELECTED as isize)),
                    )
                }
                .0;
                let selected = (index >= 0)
                    .then(|| {
                        self.view
                            .borrow()
                            .as_ref()
                            .and_then(|view| view.row(index as usize).map(|row| row.id.clone()))
                    })
                    .flatten();
                let changed = self.selected.replace(selected.clone()) != selected;
                let places = selected.and_then(|id| {
                    let view = self.view.borrow();
                    let view = view.as_ref()?;
                    view.row(view.position(&id)?)?.places.clone()
                });
                Some((LRESULT(0), changed.then_some(Event::Selected(places))))
            }
            NM_DBLCLK => {
                // SAFETY: A list-view double click supplies NMITEMACTIVATE.
                let item = unsafe { &*header.cast::<NMITEMACTIVATE>() };
                let id = usize::try_from(item.iItem).ok().and_then(|index| {
                    self.view
                        .borrow()
                        .as_ref()
                        .and_then(|view| view.row(index).map(|row| row.id.clone()))
                });
                Some((LRESULT(0), id.and_then(|id| self.activate(id))))
            }
            NM_RCLICK => {
                // SAFETY: A list-view right click supplies NMITEMACTIVATE.
                let item = unsafe { &*header.cast::<NMITEMACTIVATE>() };
                let id = usize::try_from(item.iItem).ok().and_then(|index| {
                    self.view
                        .borrow()
                        .as_ref()
                        .and_then(|view| view.row(index).map(|row| row.id.clone()))
                });
                Some((LRESULT(0), id.and_then(|id| self.process_menu(id, false))))
            }
            LVN_KEYDOWN => {
                // SAFETY: Packed Win32 notification; read the key by value.
                let key = unsafe {
                    std::ptr::addr_of!((*header.cast::<NMLVKEYDOWN>()).wVKey).read_unaligned()
                };
                let selected = self.selected.borrow().clone();
                let event = match key {
                    0x0d => selected.and_then(|id| self.activate(id)),
                    0x5d => selected.and_then(|id| self.process_menu(id, true)),
                    // SAFETY: Read-only keyboard state on the UI input thread.
                    0x79 if unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0 => {
                        selected.and_then(|id| self.process_menu(id, true))
                    }
                    0x1b => Some(Event::Clear),
                    _ => None,
                };
                Some((LRESULT(0), event))
            }
            _ => None,
        }
    }
}

fn copy_text(text: &[u16], output: &mut [u16]) {
    if output.is_empty() {
        return;
    }
    let mut length = text.len().min(output.len() - 1);
    if length > 0 && (0xd800..=0xdbff).contains(&text[length - 1]) {
        length -= 1;
    }
    output[..length].copy_from_slice(&text[..length]);
    output[length] = 0;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        connections::{Bytes, Counts, Coverage, Observation, Tuple, Window},
        geography::{Country, Point, World},
        geolocation::Location,
        map::model::Located,
    };
    use std::time::Duration;

    fn observation(id: u64, life: Life) -> Observation {
        Observation {
            id: ObservationId(id),
            tuple: Tuple {
                process: Some(ProcessId {
                    pid: 17,
                    generation: 2,
                }),
                local: Endpoint::new("127.0.0.1:1234".parse().unwrap()),
                remote: Endpoint::new("8.8.8.8:443".parse().unwrap()),
            },
            life,
            introduced: Duration::ZERO,
            bytes: Bytes::default(),
            total_bytes: Bytes::default(),
            process_bytes: Bytes::default(),
            rates: None,
        }
    }

    fn snapshot(observations: Vec<Observation>) -> Snapshot {
        Snapshot {
            observations: observations.into(),
            counts: Counts::default(),
            interval: Window {
                begin: Duration::ZERO,
                end: Duration::from_secs(3),
            },
            coverage: Coverage::Complete,
            bytes: Bytes::default(),
            unattributed: Bytes::default(),
            total_bytes: Bytes::default(),
            rates: None,
            ambiguous_events: 0,
        }
    }

    fn at_place(facts: &Snapshot, processes: &HashMap<ProcessId, Process>) -> (Arc<Rows>, Places) {
        let location = Location {
            code: "US".into(),
            country: "United States".into(),
            city: None,
            point: Some(Point {
                longitude: 10.0,
                latitude: 20.0,
            }),
        };
        let world = World {
            sections: Box::new([]),
            countries: Box::new([]),
        };
        let model = Model::arrange(
            &world,
            facts.observations.iter().map(|observation| Located {
                observation,
                location: Some(&location),
            }),
            true,
            0.0,
            1.0,
        );
        let place = model.places(&model.destinations[0]);
        (
            Arc::new(Rows::prepare(facts, Some(&model), processes, None)),
            place,
        )
    }

    #[test]
    fn table_query_combines_facts_without_filtering_map_membership_or_reusing_parent_pids() {
        let parent = ProcessId {
            pid: 16,
            generation: 1,
        };
        let child = ProcessId {
            pid: 17,
            generation: 2,
        };
        let mut observations = vec![
            observation(1, Life::Tcp(TcpState::Established)),
            observation(2, Life::EndedTcp),
            observation(3, Life::EndedTcp),
        ];
        observations[0].rates = Some(Rates {
            received: 1024.0,
            sent: 0.0,
        });
        observations[0].bytes.received = 2048;
        observations[2].tuple.process.as_mut().unwrap().generation = 3;
        let processes = HashMap::from([
            (
                parent,
                Process {
                    name: Some("parent.exe".into()),
                    ..Default::default()
                },
            ),
            (
                child,
                Process {
                    name: Some("browser.exe".into()),
                    path: Some(r"C:\Apps\browser.exe".into()),
                    parent: Some(parent),
                    ..Default::default()
                },
            ),
        ]);
        let location = Location {
            code: "US".into(),
            country: "United States".into(),
            city: None,
            point: None,
        };
        let locations = HashMap::from([(observations[0].tuple.remote.address(), Some(location))]);
        let facts = snapshot(observations);
        let mut query = Query {
            owner: Owner::Process(parent),
            activity: Activity::Traffic,
            protocol: Some(crate::connections::Protocol::Tcp),
            country: Some("United States".into()),
            text: "browser 8.8.8.8".into(),
            ..Default::default()
        };
        let rows = Arc::new(Rows::prepare_filtered(
            &facts,
            None,
            &processes,
            Some(&locations),
            &query,
        ));
        assert_eq!(rows.matched(), 1);
        assert_eq!(View::new(Arc::clone(&rows), None).len(), 3);
        let mut table = View::new(rows, None);
        table.table_mode = true;
        assert_eq!(table.len(), 1);
        query.descendants = false;
        assert_eq!(
            Rows::prepare_filtered(&facts, None, &processes, Some(&locations), &query).matched(),
            0
        );
        query.descendants = true;
        query.owner = Owner::Process(ProcessId {
            pid: 16,
            generation: 2,
        });
        assert_eq!(
            Rows::prepare_filtered(&facts, None, &processes, Some(&locations), &query).matched(),
            0
        );
    }

    #[test]
    fn pending_country_and_text_queries_keep_exact_observations_but_never_same_tuple_successors() {
        let original = observation(1, Life::EndedTcp);
        let location = Location {
            code: "US".into(),
            country: "United States".into(),
            city: Some("Accepted city".into()),
            point: None,
        };
        let locations = HashMap::from([(original.tuple.remote.address(), Some(location))]);
        let query = Query {
            country: Some("United States".into()),
            text: "Accepted city".into(),
            grouping: Grouping::Connections,
            ..Default::default()
        };
        let previous = Rows::prepare_filtered(
            &snapshot(vec![original.clone()]),
            None,
            &HashMap::new(),
            Some(&locations),
            &query,
        );
        let mut current = original.clone();
        current.total_bytes.received = 777;
        let mut successor = original;
        successor.id = ObservationId(2);
        let pending = Arc::new(Rows::prepare_pending_filtered(
            &snapshot(vec![current, successor.clone()]),
            &HashMap::new(),
            Some(&previous),
            &query,
        ));
        assert_eq!(pending.matched(), 1);
        let mut table = View::new(Arc::clone(&pending), None);
        table.table_mode = true;
        let row = table.row(0).unwrap();
        assert_eq!(row.id, Identity::Connection(ObservationId(1)));
        assert_eq!(row.total_bytes.received, 777);
        assert_eq!(String::from_utf16_lossy(&row.cells[6]), "United States");
        assert_eq!(String::from_utf16_lossy(&row.cells[7]), "Accepted city");
        assert!(String::from_utf16_lossy(&row.tip).contains("City: Accepted city"));
        assert_eq!(
            String::from_utf16_lossy(&pending.row(ObservationId(2)).unwrap().cells[6]),
            "Updating…"
        );
        let retired = Rows::prepare_pending_filtered(
            &snapshot(vec![successor]),
            &HashMap::new(),
            Some(&pending),
            &query,
        );
        assert_eq!(retired.matched(), 0);
    }

    #[test]
    fn measured_idle_filter_excludes_missing_rates_and_unknown_owner_is_a_separate_scope() {
        let mut observations = vec![
            observation(1, Life::EndedTcp),
            observation(2, Life::EndedTcp),
            observation(3, Life::EndedTcp),
        ];
        observations[1].rates = Some(Rates {
            received: 0.0,
            sent: 0.0,
        });
        observations[2].tuple.process = None;
        observations[2].bytes.received = 2;
        let facts = snapshot(observations);
        let mut query = Query {
            activity: Activity::Idle,
            grouping: Grouping::Connections,
            ..Default::default()
        };
        let rows = Arc::new(Rows::prepare_filtered(
            &facts,
            None,
            &HashMap::new(),
            None,
            &query,
        ));
        let mut table = View::new(rows, None);
        table.table_mode = true;
        assert_eq!(table.len(), 1);
        assert_eq!(
            table.row(0).unwrap().id,
            Identity::Connection(ObservationId(2))
        );
        query.activity = Activity::Traffic;
        query.owner = Owner::Unidentified;
        let rows = Arc::new(Rows::prepare_filtered(
            &facts,
            None,
            &HashMap::new(),
            None,
            &query,
        ));
        let mut table = View::new(rows, None);
        table.table_mode = true;
        assert_eq!(table.len(), 1);
        assert_eq!(
            table.row(0).unwrap().id,
            Identity::Connection(ObservationId(3))
        );
        assert!(table.row(0).unwrap().process.is_none());
    }

    #[test]
    fn process_search_keeps_verified_ancestors_and_excludes_unrelated_metadata() {
        let parent = ProcessId {
            pid: 16,
            generation: 1,
        };
        let child = ProcessId {
            pid: 17,
            generation: 2,
        };
        let processes = HashMap::from([
            (
                parent,
                Process {
                    name: Some("parent.exe".into()),
                    ..Default::default()
                },
            ),
            (
                child,
                Process {
                    name: Some("child.exe".into()),
                    parent: Some(parent),
                    ..Default::default()
                },
            ),
            (
                ProcessId {
                    pid: 99,
                    generation: 1,
                },
                Process {
                    name: Some("unrelated.exe".into()),
                    ..Default::default()
                },
            ),
        ]);
        let query = Query {
            tree_text: "child".into(),
            ..Default::default()
        };
        let rows = Rows::prepare_filtered(
            &snapshot(vec![observation(1, Life::EndedTcp)]),
            None,
            &processes,
            None,
            &query,
        );
        assert_eq!(rows.tree().len(), 3);
        assert_eq!(rows.tree()[1].owner, Owner::Process(parent));
        assert_eq!(rows.tree()[2].parent, Owner::Process(parent));
        assert_eq!(rows.tree()[2].owner, Owner::Process(child));
    }

    #[test]
    fn program_totals_combine_connections_and_count_each_process_once() {
        let mut observations = vec![
            observation(1, Life::EndedTcp),
            observation(2, Life::EndedTcp),
            observation(3, Life::EndedTcp),
        ];
        observations[2].tuple.process.as_mut().unwrap().pid = 18;
        for (index, observation) in observations.iter_mut().enumerate() {
            observation.total_bytes = Bytes {
                received: (index as u64 + 1) * 10,
                sent: 2,
            };
            observation.process_bytes = Bytes {
                received: if index == 2 { 700 } else { 500 },
                sent: 100,
            };
            observation.rates = Some(Rates {
                received: index as f64 + 1.0,
                sent: 2.0,
            });
        }
        let processes = HashMap::from([
            (
                observations[0].tuple.process.unwrap(),
                Process {
                    name: Some("browser.exe".into()),
                    path: Some(r"C:\Apps\browser.exe".into()),
                    created: Some(100),
                    parent: None,
                },
            ),
            (
                observations[2].tuple.process.unwrap(),
                Process {
                    name: Some("BROWSER.EXE".into()),
                    path: Some(r"c:\apps\BROWSER.EXE".into()),
                    created: Some(200),
                    parent: None,
                },
            ),
        ]);
        let (rows, place) = at_place(&snapshot(observations), &processes);
        let mut view = View::new(rows, Some(&place));
        assert_eq!(view.len(), 1);
        let summary = view.row(0).unwrap();
        assert_eq!(
            summary.total_bytes,
            Bytes {
                received: 60,
                sent: 6
            }
        );
        assert_eq!(
            summary.process_bytes,
            Bytes {
                received: 1200,
                sent: 200
            }
        );
        assert_eq!(
            summary.rates,
            Some(Rates {
                received: 6.0,
                sent: 6.0
            })
        );
        assert!(summary.process.is_none());
        let Identity::Program(program) = &summary.id else {
            panic!("summary requires program identity");
        };
        view.program = Some(program.clone());
        assert_eq!(view.len(), 3);
        assert!(view.row(0).unwrap().id.connection().is_some());
    }

    #[test]
    fn missing_member_measurements_keep_known_program_rates_as_lower_bounds() {
        let mut observations = vec![
            observation(1, Life::EndedTcp),
            observation(2, Life::EndedTcp),
        ];
        let measured = Rates {
            received: 1024.0 * 1024.0,
            sent: 2048.0,
        };
        observations[0].rates = Some(measured);
        let (rows, place) = at_place(&snapshot(observations), &HashMap::new());
        let view = View::new(rows, Some(&place));
        assert_eq!(view.len(), 1);
        let summary = view.row(0).unwrap();
        assert_eq!(summary.rates, Some(measured));
        assert!(String::from_utf16_lossy(&summary.cells[8]).starts_with('≥'));
        assert!(String::from_utf16_lossy(&summary.cells[9]).starts_with('≥'));
    }

    #[test]
    fn program_identity_survives_socket_retirement_without_merging_other_paths_or_unknown_owners() {
        let mut observations = vec![
            observation(1, Life::EndedTcp),
            observation(2, Life::EndedTcp),
            observation(3, Life::EndedTcp),
            observation(4, Life::EndedTcp),
            observation(5, Life::EndedTcp),
        ];
        observations[1].tuple.process.as_mut().unwrap().pid = 18;
        observations[2].tuple.process.as_mut().unwrap().generation += 1;
        observations[3].tuple.process = None;
        observations[4].tuple.process = None;
        let processes = HashMap::from([
            (
                observations[0].tuple.process.unwrap(),
                Process {
                    name: Some("browser.exe".into()),
                    path: Some(r"C:\Apps\browser.exe".into()),
                    created: Some(100),
                    parent: None,
                },
            ),
            (
                observations[1].tuple.process.unwrap(),
                Process {
                    name: Some("browser.exe".into()),
                    path: Some(r"D:\Apps\browser.exe".into()),
                    created: Some(200),
                    parent: None,
                },
            ),
        ]);
        let (rows, place) = at_place(&snapshot(observations.clone()), &processes);
        let view = View::new(rows, Some(&place));
        assert_eq!(view.len(), 4);
        let identity = Identity::Program(Program::Executable(
            r"c:\APPS\BROWSER.EXE"
                .encode_utf16()
                .collect::<Vec<_>>()
                .into(),
        ));
        let summary = view.row(view.position(&identity).unwrap()).unwrap();
        assert_eq!(
            summary.process.unwrap().process,
            observations[0].tuple.process.unwrap()
        );
        let unknown = Identity::Program(Program::Unidentified);
        let unknown = view.row(view.position(&unknown).unwrap()).unwrap();
        assert!(unknown.process.is_none());
        assert!(unknown.software.is_none());
        observations[0].id = ObservationId(9);
        let (rows, place) = at_place(&snapshot(observations), &processes);
        let next = View::new(rows, Some(&place));
        assert!(next.position(&identity).is_some());
        assert!(
            next.position(&Identity::Connection(ObservationId(1)))
                .is_none()
        );
        let fallback = Identity::Program(Program::Process(ProcessId {
            pid: 17,
            generation: 3,
        }));
        assert!(next.position(&fallback).is_some());
        assert!(
            next.position(&Identity::Program(Program::Process(ProcessId {
                pid: 17,
                generation: 4
            })))
            .is_none()
        );
    }

    #[test]
    fn numeric_rate_orders_preserve_exact_observation_positions_in_both_directions() {
        let mut observations = vec![
            observation(1, Life::EndedTcp),
            observation(2, Life::EndedTcp),
            observation(3, Life::EndedTcp),
        ];
        observations[0].rates = Some(Rates {
            received: 9.0,
            sent: 20.0,
        });
        observations[1].rates = Some(Rates {
            received: 10.0,
            sent: 2.0,
        });
        let rows = Arc::new(Rows::prepare(
            &snapshot(observations),
            None,
            &HashMap::new(),
            None,
        ));
        let mut view = View::new(rows, None);
        assert_eq!(
            view.row(0).unwrap().id,
            Identity::Connection(ObservationId(2))
        );
        assert_eq!(
            view.row(2).unwrap().id,
            Identity::Connection(ObservationId(3))
        );
        assert_eq!(
            view.position(&Identity::Connection(ObservationId(1))),
            Some(1)
        );
        view.sort = Sort {
            column: 9,
            descending: true,
        };
        assert_eq!(
            view.row(0).unwrap().id,
            Identity::Connection(ObservationId(1))
        );
        assert_eq!(
            view.position(&Identity::Connection(ObservationId(2))),
            Some(1)
        );
        view.sort.descending = false;
        assert_eq!(
            view.position(&Identity::Connection(ObservationId(2))),
            Some(1)
        );
        assert_eq!(
            view.row(0).unwrap().id,
            Identity::Connection(ObservationId(3))
        );
    }

    #[test]
    fn unmeasured_totals_stay_unavailable_while_partial_observed_bytes_remain_visible() {
        let mut facts = snapshot(vec![observation(1, Life::Tcp(TcpState::Established))]);
        facts.coverage = Coverage::Restricted;
        let rows = Rows::prepare(&facts, None, &HashMap::new(), None);
        assert!(
            rows.rows[0].cells[10..14]
                .iter()
                .all(|cell| String::from_utf16(cell).unwrap() == "Unavailable")
        );
        Arc::make_mut(&mut facts.observations)[0]
            .total_bytes
            .received = 12;
        Arc::make_mut(&mut facts.observations)[0]
            .process_bytes
            .received = 20;
        let rows = Rows::prepare(&facts, None, &HashMap::new(), None);
        assert_eq!(String::from_utf16(&rows.rows[0].cells[10]).unwrap(), "12 B");
        assert_eq!(String::from_utf16(&rows.rows[0].cells[11]).unwrap(), "0 B");
        assert_eq!(String::from_utf16(&rows.rows[0].cells[12]).unwrap(), "20 B");
    }

    #[test]
    fn software_candidates_deduplicate_paths_without_inheriting_a_reused_pid() {
        let mut observations = vec![
            observation(1, Life::EndedTcp),
            observation(2, Life::EndedTcp),
            observation(3, Life::EndedTcp),
            observation(4, Life::EndedTcp),
        ];
        observations[2].tuple.process.as_mut().unwrap().pid = 18;
        observations[3].tuple.process.as_mut().unwrap().generation += 1;
        let processes = HashMap::from([
            (
                observations[0].tuple.process.unwrap(),
                Process {
                    name: Some("example.exe".into()),
                    path: Some(r"C:\Apps\example.exe".into()),
                    created: None,
                    parent: None,
                },
            ),
            (
                observations[2].tuple.process.unwrap(),
                Process {
                    name: Some("EXAMPLE.EXE".into()),
                    path: Some(r"c:\apps\EXAMPLE.EXE".into()),
                    created: None,
                    parent: None,
                },
            ),
        ]);
        let facts = snapshot(observations);
        let location = Location {
            code: "US".into(),
            country: "United States".into(),
            city: None,
            point: Some(Point {
                longitude: 10.0,
                latitude: 20.0,
            }),
        };
        let world = World {
            sections: Box::new([]),
            countries: Box::new([]),
        };
        let model = Model::arrange(
            &world,
            facts.observations.iter().map(|observation| Located {
                observation,
                location: Some(&location),
            }),
            true,
            0.0,
            1.0,
        );
        let rows = Rows::prepare(&facts, Some(&model), &processes, None);
        assert_eq!(rows.path(ObservationId(1)), Some(r"C:\Apps\example.exe"));
        assert_eq!(rows.process(ObservationId(1)), None);
        assert_eq!(rows.path(ObservationId(4)), None);
        let place = model.places(&model.destinations[0]);
        let candidates = rows.software(&place);
        assert_eq!(
            candidates,
            vec![(
                "example.exe".to_string(),
                Box::<str>::from(r"C:\Apps\example.exe")
            )]
        );
        let pending = Rows::prepare_pending(&facts, &processes, Some(&rows));
        assert_eq!(pending.software(&place), candidates);
    }

    #[test]
    fn cells_use_supplied_city_and_missing_owner_never_becomes_a_process_target() {
        let mut row = observation(1, Life::Tcp(TcpState::TimeWait));
        row.tuple.process.as_mut().unwrap().pid = 0;
        let facts = snapshot(vec![row.clone()]);
        let processes = HashMap::from([(
            row.tuple.process.unwrap(),
            Process {
                name: None,
                path: None,
                created: Some(123),
                parent: None,
            },
        )]);
        let mut locations = HashMap::from([(
            row.tuple.remote.address(),
            Some(Location {
                code: "US".into(),
                country: "United States".into(),
                city: Some("Supplied city".into()),
                point: None,
            }),
        )]);
        let rows = Rows::prepare(&facts, None, &processes, Some(&locations));
        let cell =
            |rows: &Rows, column: usize| String::from_utf16(&rows.rows[0].cells[column]).unwrap();
        assert_eq!(cell(&rows, 0), "Owner not reported");
        assert_eq!(cell(&rows, 6), "United States");
        assert_eq!(cell(&rows, 7), "Supplied city");
        assert_eq!(rows.process(row.id), None);
        assert!(
            String::from_utf16(&rows.rows[0].tip)
                .unwrap()
                .contains("PID: 0")
        );
        locations
            .get_mut(&row.tuple.remote.address())
            .unwrap()
            .as_mut()
            .unwrap()
            .city = None;
        let estimated = Rows::prepare(&facts, None, &processes, Some(&locations));
        assert_eq!(cell(&estimated, 7), "—");
    }

    #[test]
    fn ended_selection_never_moves_to_a_same_tuple_reconnect() {
        let rows = Arc::new(Rows::prepare(
            &snapshot(vec![
                observation(4, Life::Tcp(TcpState::Established)),
                observation(3, Life::EndedTcp),
            ]),
            None,
            &HashMap::new(),
            None,
        ));
        let view = View::new(rows, None);
        assert_eq!(
            view.row(
                view.position(&Identity::Connection(ObservationId(3)))
                    .unwrap()
            )
            .unwrap()
            .id,
            Identity::Connection(ObservationId(3))
        );
        let next = View::new(
            Arc::new(Rows::prepare(
                &snapshot(vec![observation(4, Life::Tcp(TcpState::Established))]),
                None,
                &HashMap::new(),
                None,
            )),
            None,
        );
        assert_eq!(next.position(&Identity::Connection(ObservationId(3))), None);
        assert_eq!(
            next.row(0).unwrap().id,
            Identity::Connection(ObservationId(4))
        );
    }

    #[test]
    fn place_filters_use_authoritative_membership_and_all_keeps_unplottable_rows() {
        let facts = snapshot(vec![
            observation(1, Life::EndedTcp),
            observation(2, Life::Tcp(TcpState::Established)),
        ]);
        let point = Point {
            longitude: 10.0,
            latitude: 20.0,
        };
        let world = World {
            sections: Box::new([]),
            countries: vec![Country {
                code: "US".into(),
                anchor: point,
                rings: Box::new([]),
                areas: Box::new([]),
            }]
            .into_boxed_slice(),
        };
        let location = Location {
            code: "US".into(),
            country: "United States".into(),
            city: None,
            point: None,
        };
        let model = Model::arrange(
            &world,
            facts
                .observations
                .iter()
                .enumerate()
                .map(|(index, observation)| Located {
                    observation,
                    location: (index == 0).then_some(&location),
                }),
            false,
            0.0,
            1.0,
        );
        let rows = Arc::new(Rows::prepare(&facts, Some(&model), &HashMap::new(), None));
        assert_eq!(View::new(Arc::clone(&rows), None).len(), 2);
        let place = model.places(&model.destinations[0]);
        let mut filtered = View::new(Arc::clone(&rows), Some(&place));
        filtered.program = Some(Program::Process(ProcessId {
            pid: 17,
            generation: 2,
        }));
        assert_eq!(filtered.len(), 1);
        assert_eq!(
            filtered.row(0).unwrap().id,
            Identity::Connection(ObservationId(1))
        );
        assert!(rows.places(ObservationId(2)).is_none());
        let pending = View::new(
            Arc::new(Rows::prepare(&facts, None, &HashMap::new(), None)),
            Some(&place),
        );
        assert_eq!(pending.len(), 0);
        assert!(!pending.rows.located);

        // A location refresh keeps a surviving selected identity's membership,
        // but never assigns the same-tuple successor to the old place.
        let updated = snapshot(vec![
            observation(1, Life::EndedTcp),
            observation(3, Life::Tcp(TcpState::Established)),
        ]);
        let pending = Arc::new(Rows::prepare_pending(
            &updated,
            &HashMap::new(),
            Some(&rows),
        ));
        let mut filtered = View::new(Arc::clone(&pending), Some(&place));
        filtered.program = Some(Program::Process(ProcessId {
            pid: 17,
            generation: 2,
        }));
        assert_eq!(filtered.len(), 1);
        assert_eq!(
            filtered.position(&Identity::Connection(ObservationId(1))),
            Some(0)
        );
        assert_eq!(
            filtered.position(&Identity::Connection(ObservationId(3))),
            None
        );
        assert_eq!(pending.places(ObservationId(1)), Some(place.clone()));
        assert_eq!(pending.places(ObservationId(3)), None);
        assert!(!pending.located);
        assert_eq!(View::new(pending, None).len(), 2);

        let retired = snapshot(vec![observation(3, Life::Tcp(TcpState::Established))]);
        let pending = Arc::new(Rows::prepare_pending(
            &retired,
            &HashMap::new(),
            Some(&rows),
        ));
        let filtered = View::new(Arc::clone(&pending), Some(&place));
        assert_eq!(
            filtered.position(&Identity::Connection(ObservationId(1))),
            None
        );
        assert_eq!(filtered.len(), 0);
        assert_eq!(View::new(pending, None).len(), 1);
    }
}
