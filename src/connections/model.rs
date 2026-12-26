use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};

const UDP_IDLE: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObservationId(pub u64);

/// An application-owned process episode, never a PID treated as durable identity.
/// Native collection allocates a new generation when instance continuity is lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProcessId {
    pub pid: u32,
    pub generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Endpoint {
    address: IpAddr,
    port: u16,
    scope: u32,
}

impl Endpoint {
    pub fn new(socket: SocketAddr) -> Self {
        let (address, scope) = match socket {
            SocketAddr::V4(address) => (IpAddr::V4(*address.ip()), 0),
            SocketAddr::V6(address) => match address.ip().to_ipv4_mapped() {
                Some(ip) => (IpAddr::V4(ip), 0),
                None => (IpAddr::V6(*address.ip()), address.scope_id()),
            },
        };
        Self {
            address,
            port: socket.port(),
            scope,
        }
    }

    pub fn address(self) -> IpAddr {
        self.address
    }
    pub fn port(self) -> u16 {
        self.port
    }
    pub fn scope(self) -> u32 {
        self.scope
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tuple {
    pub process: Option<ProcessId>,
    pub local: Endpoint,
    pub remote: Endpoint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Protocol {
    Tcp,
    Udp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TcpState {
    Closed,
    SynSent,
    SynReceived,
    Established,
    FinWait1,
    FinWait2,
    CloseWait,
    Closing,
    LastAck,
    TimeWait,
    DeleteTcb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    Tcp(TcpState),
    EndedTcp,
    Udp {
        last_seen: Duration,
    },
    ExpiredUdp {
        last_seen: Duration,
    },
    ObservedTraffic {
        protocol: Protocol,
        last_seen: Duration,
    },
}

impl Life {
    fn ended(self) -> bool {
        matches!(self, Self::EndedTcp | Self::ExpiredUdp { .. })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bytes {
    pub received: u64,
    pub sent: u64,
}

impl Bytes {
    fn add(&mut self, other: Self) {
        self.received += other.received;
        self.sent += other.sent;
    }

    pub fn active(self) -> bool {
        self.received != 0 || self.sent != 0
    }

    pub fn rates(self, elapsed: Duration) -> Option<Rates> {
        (!elapsed.is_zero()).then(|| Rates {
            received: self.received as f64 / elapsed.as_secs_f64(),
            sent: self.sent as f64 / elapsed.as_secs_f64(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    pub received: f64,
    pub sent: f64,
}

impl Rates {
    pub fn total(self) -> f64 {
        self.received + self.sent
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub begin: Duration,
    pub end: Duration,
}

impl Window {
    fn point(at: Duration) -> Self {
        Self { begin: at, end: at }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    TcpOpened {
        tuple: Tuple,
        at: Duration,
    },
    TcpClosed {
        tuple: Tuple,
        at: Duration,
    },
    Transfer {
        tuple: Tuple,
        protocol: Protocol,
        at: Duration,
        bytes: Bytes,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct TcpRow {
    pub tuple: Tuple,
    pub state: TcpState,
}

/// Encloses all native table reads contributing to this pass. A partial pass
/// supplies positive rows but cannot establish absence in the unread tables.
pub struct Table {
    pub capture: Window,
    pub complete: bool,
    pub rows: Vec<TcpRow>,
}

/// From best to worst, so the coverage of an interval is its greatest one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Coverage {
    Complete,
    WarmingUp,
    Restricted,
    Lost,
}

#[derive(Clone, Copy, Debug)]
pub struct Highlight {
    pub bright: Duration,
    pub fade: Duration,
}

impl Highlight {
    pub fn duration(self) -> Duration {
        self.bright.saturating_add(self.fade)
    }

    pub fn opacity(self, introduced: Duration, now: Duration, static_marks: bool) -> f32 {
        let age = now.saturating_sub(introduced);
        if age >= self.duration() {
            return 0.0;
        }
        if static_marks || age < self.bright {
            return 1.0;
        }
        1.0 - (age - self.bright).as_secs_f32() / self.fade.as_secs_f32()
    }

    pub fn deadline(
        self,
        introduced: Duration,
        now: Duration,
        static_marks: bool,
    ) -> Option<Duration> {
        let bright = introduced.saturating_add(self.bright);
        let end = introduced.saturating_add(self.duration());
        if !static_marks && now < bright {
            Some(bright)
        } else if now < end {
            Some(end)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Observation {
    pub id: ObservationId,
    pub tuple: Tuple,
    pub life: Life,
    pub introduced: Duration,
    pub bytes: Bytes,
    pub rates: Option<Rates>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub observations: Arc<[Observation]>,
    pub interval: Window,
    pub coverage: Coverage,
    pub bytes: Bytes,
    pub rates: Option<Rates>,
    /// How many observations have a measured rate above zero.
    pub transferring: usize,
}

#[derive(Clone, Copy, Debug)]
enum Birth {
    Opened(Duration),
    Observed {
        window: Window,
        after: Option<Window>,
    },
}

impl Birth {
    fn observed(window: Window) -> Self {
        Self::Observed {
            window,
            after: None,
        }
    }

    fn upper(self) -> Duration {
        match self {
            Self::Opened(at) => at,
            Self::Observed { window, .. } => window.end,
        }
    }

    fn lower(self) -> Option<Duration> {
        match self {
            Self::Opened(at) => Some(at),
            Self::Observed { after, .. } => after.map(|window| window.begin),
        }
    }

    fn successor_to(self, at: Duration) -> Option<Duration> {
        match self {
            Self::Opened(birth) if birth > at => Some(birth),
            Self::Observed {
                after: Some(window),
                ..
            } if at <= window.begin => Some(window.end),
            _ => None,
        }
    }
}

enum State {
    Tcp(TcpState),
    EndedTcp,
    Udp,
    ObservedTraffic(Protocol),
}

struct Record {
    id: ObservationId,
    birth: Birth,
    end: Option<Window>,
    evidence: Duration,
    state: State,
    introduced: Option<Duration>,
    pending: Bytes,
    uncertain: bool,
    /// Through when lost evidence can hide that another connection replaced
    /// this one. Until a later capture shows the connection, none of its
    /// traffic is certain.
    gap: Option<Duration>,
}

impl Record {
    fn contains(&self, at: Duration) -> bool {
        self.gap.is_none() && at > self.birth.upper() && self.end.is_none_or(|end| at <= end.begin)
    }

    fn can_close(&self, at: Duration) -> bool {
        self.gap.is_none()
            && self.birth.lower().is_none_or(|birth| at > birth)
            && at >= self.evidence
            && self
                .end
                .is_none_or(|end| at <= end.end && (end.begin != end.end || at == end.end))
    }

    fn overlaps(&self, window: Window) -> bool {
        self.birth.lower().is_none_or(|birth| birth <= window.end)
            && self.end.is_none_or(|end| end.end >= window.begin)
    }

    fn end_tcp(&mut self, window: Window) {
        self.end = Some(window);
        self.state = State::EndedTcp;
    }

    fn life(&self, now: Duration) -> Life {
        match self.state {
            State::Tcp(state) => Life::Tcp(state),
            State::EndedTcp => Life::EndedTcp,
            State::Udp if self.end.is_some() || now >= self.evidence.saturating_add(UDP_IDLE) => {
                Life::ExpiredUdp {
                    last_seen: self.evidence,
                }
            }
            State::Udp => Life::Udp {
                last_seen: self.evidence,
            },
            State::ObservedTraffic(protocol) => Life::ObservedTraffic {
                protocol,
                last_seen: self.evidence,
            },
        }
    }
}

#[derive(Default)]
struct History {
    records: Vec<Record>,
    // Keep retired source bounds only while this tuple still has observations.
    retired_through: Option<Duration>,
}

impl History {
    /// Evidence at this tuple can belong to more than one record, so none of
    /// them has a rate in this interval.
    fn mark_uncertain(&mut self) {
        for record in &mut self.records {
            record.uncertain = true;
        }
    }
}

/// Owns observation identity, measured-byte intervals and publication retention.
/// Source timestamps and publication times share the collector's monotonic epoch.
pub struct Model {
    histories: HashMap<(Protocol, Tuple), History>,
    endpoints: HashMap<(Protocol, Endpoint, Endpoint), HashSet<ProcessId>>,
    table: Option<(Window, HashSet<(Protocol, Tuple)>)>,
    next_id: u64,
    published: Duration,
    pending: Bytes,
}

impl Model {
    pub fn new(at: Duration) -> Self {
        Self {
            histories: HashMap::new(),
            endpoints: HashMap::new(),
            table: None,
            next_id: 0,
            published: at,
            pending: Bytes::default(),
        }
    }

    fn record(&mut self, key: (Protocol, Tuple), mut birth: Birth, state: State) -> Record {
        if let Some(process) = key.1.process {
            self.endpoints
                .entry((key.0, key.1.local, key.1.remote))
                .or_default()
                .insert(process);
        }
        let absence = self
            .table
            .as_ref()
            .filter(|(_, present)| {
                key.0 == Protocol::Tcp && key.1.process.is_some() && !present.contains(&key)
            })
            .map(|(capture, _)| *capture);
        let evidence = match &mut birth {
            Birth::Opened(at) => *at,
            Birth::Observed { window, after } => {
                *after = absence.filter(|capture| capture.end <= window.begin);
                window.begin
            }
        };
        self.next_id += 1;
        let mut record = Record {
            id: ObservationId(self.next_id),
            birth,
            end: None,
            evidence,
            state,
            introduced: None,
            pending: Bytes::default(),
            uncertain: false,
            gap: None,
        };
        if let Some(capture) = absence.filter(|capture| capture.begin > birth.upper()) {
            record.end_tcp(Window {
                begin: evidence,
                end: capture.end,
            });
        }
        record
    }

    pub fn event(&mut self, event: Event) {
        match event {
            Event::TcpOpened { tuple, at } => self.open(tuple, at),
            Event::TcpClosed { tuple, at } => self.close(tuple, at),
            Event::Transfer {
                tuple,
                protocol,
                at,
                bytes,
            } => self.transfer(tuple, protocol, at, bytes),
        }
    }

    /// Native evidence without an unambiguous process or endpoint identity
    /// still contributes exactly once to the measured byte totals.
    pub fn unattributed(
        &mut self,
        protocol: Protocol,
        local: Endpoint,
        remote: Endpoint,
        at: Duration,
        bytes: Bytes,
    ) {
        self.transfer(
            Tuple {
                process: None,
                local,
                remote,
            },
            protocol,
            at,
            bytes,
        );
        if let Some(processes) = self.endpoints.get(&(protocol, local, remote)) {
            for &process in processes {
                let tuple = Tuple {
                    process: Some(process),
                    local,
                    remote,
                };
                let Some(history) = self.histories.get_mut(&(protocol, tuple)) else {
                    continue;
                };
                for record in &mut history.records {
                    if record.overlaps(Window::point(at)) {
                        record.uncertain = true;
                    }
                }
            }
        }
    }

    /// A System-context event does not establish socket ownership. Resolve it
    /// only inside one known TCP lifetime, including retained ended lifetimes.
    /// The index narrows the search; histories remain the authority for time,
    /// reuse and loss. A boundary or a competing possible lifetime is ambiguous.
    pub(super) fn tcp_owner(
        &self,
        local: Endpoint,
        remote: Endpoint,
        at: Duration,
    ) -> Option<ProcessId> {
        let processes = self.endpoints.get(&(Protocol::Tcp, local, remote))?;
        let mut owner = None;
        for &process in processes {
            let tuple = Tuple {
                process: Some(process),
                local,
                remote,
            };
            let history = self.histories.get(&(Protocol::Tcp, tuple))?;
            if history.retired_through.is_some_and(|end| at <= end) {
                return None;
            }
            for record in &history.records {
                if record.overlaps(Window::point(at)) {
                    if !record.contains(at) || owner.is_some() {
                        return None;
                    }
                    owner = Some(process);
                }
            }
        }
        owner
    }

    /// Lost lifecycle evidence can conceal a same-tuple TCP replacement.
    /// Preserve published identities without attaching later traffic to them
    /// until a later capture lists the connection; new, independently
    /// established incarnations have their own records.
    pub fn gap(&mut self, through: Duration) {
        for ((protocol, tuple), history) in &mut self.histories {
            if *protocol == Protocol::Tcp && tuple.process.is_some() {
                for record in &mut history.records {
                    if record.birth.upper() <= through {
                        record.gap = Some(through);
                    }
                }
            }
        }
    }

    fn open(&mut self, tuple: Tuple, at: Duration) {
        let key = (Protocol::Tcp, tuple);
        let history = self.histories.entry(key).or_default();
        if history.retired_through.is_some_and(|end| at <= end) {
            return;
        }
        let records = &mut history.records;
        if records
            .iter()
            .any(|record| matches!(record.birth, Birth::Opened(birth) if birth == at))
        {
            return;
        }
        // A delayed unique opening may explain a provisional startup row. It
        // must precede that capture and all other known lifetimes at this tuple.
        let provisional: Vec<_> = records
            .iter()
            .enumerate()
            .filter_map(|(index, record)| match record.birth {
                Birth::Observed { window, after }
                    if at <= window.begin
                        && after.is_none_or(|absence| at > absence.begin)
                        && record.end.is_none_or(|end| at < end.begin) =>
                {
                    Some(index)
                }
                _ => None,
            })
            .collect();
        let conflict = records.iter().any(|record| {
            matches!(record.birth, Birth::Opened(birth) if birth <= at)
                && record.end.is_none_or(|end| at <= end.end)
        });
        if provisional.len() == 1 && !conflict {
            records[provisional[0]].birth = Birth::Opened(at);
            return;
        }
        if !provisional.is_empty() {
            history.mark_uncertain();
            return;
        }
        for record in records.iter_mut() {
            if record.end.is_none() && record.birth.upper() < at {
                record.end_tcp(Window {
                    begin: record.evidence,
                    end: at,
                });
            }
        }
        let successor = records
            .iter()
            .filter_map(|record| record.birth.successor_to(at))
            .min();
        let mut record = self.record(key, Birth::Opened(at), State::Tcp(TcpState::Established));
        if let Some(end) = successor {
            if record.end.is_none_or(|known| end < known.end) {
                record.end_tcp(Window { begin: at, end });
            }
            record.uncertain = true;
        }
        self.histories.entry(key).or_default().records.push(record);
    }

    fn close(&mut self, tuple: Tuple, at: Duration) {
        let key = (Protocol::Tcp, tuple);
        if !self.histories.contains_key(&key) {
            let mut record = self.record(key, Birth::observed(Window::point(at)), State::EndedTcp);
            record.end = Some(Window::point(at));
            self.histories.entry(key).or_default().records.push(record);
            return;
        }
        let history = self.histories.get_mut(&key).unwrap();
        if history.retired_through.is_some_and(|end| at <= end) {
            return;
        }
        let records = &mut history.records;
        let boundary = records
            .iter()
            .any(|record| record.birth.lower() == Some(at));
        let matching: Vec<_> = records
            .iter()
            .enumerate()
            .filter(|(_, record)| record.can_close(at))
            .map(|(index, _)| index)
            .collect();
        if matching.is_empty()
            && records
                .iter()
                .any(|record| record.gap.is_some() && record.overlaps(Window::point(at)))
        {
            // The gap can hide which connection this one closes.
            return;
        }
        if !boundary && matching.len() == 1 {
            let record = &mut records[matching[0]];
            record.end_tcp(Window::point(at));
            return;
        }
        if !boundary
            && matching.is_empty()
            && records
                .iter()
                .all(|record| record.birth.lower().is_some_and(|birth| at < birth))
        {
            let mut record = self.record(key, Birth::observed(Window::point(at)), State::EndedTcp);
            record.end = Some(Window::point(at));
            self.histories.entry(key).or_default().records.push(record);
            return;
        }
        history.mark_uncertain();
    }

    fn transfer(&mut self, tuple: Tuple, protocol: Protocol, at: Duration, bytes: Bytes) {
        if !bytes.active() {
            return;
        }
        self.pending.add(bytes);
        let key = (protocol, tuple);
        if tuple.process.is_none() {
            self.traffic(tuple, protocol, at, bytes);
            return;
        }
        if protocol == Protocol::Udp {
            self.udp(tuple, at, bytes);
            return;
        }
        if !self.histories.contains_key(&key) {
            // Existing traffic can precede the first endpoint pass. Its opening
            // remains unknown; the first event itself is direct activity evidence.
            let mut record = self.record(
                key,
                Birth::observed(Window::point(at)),
                State::Tcp(TcpState::Established),
            );
            record.pending.add(bytes);
            self.histories.entry(key).or_default().records.push(record);
            return;
        }
        let history = self.histories.get_mut(&key).unwrap();
        if history.retired_through.is_some_and(|end| at <= end) {
            self.unowned(key, at, bytes);
            return;
        }
        let records = &mut history.records;
        let boundary = records
            .iter()
            .any(|record| record.birth.lower() == Some(at));
        let matching: Vec<_> = records
            .iter()
            .enumerate()
            .filter(|(_, record)| record.contains(at))
            .map(|(index, _)| index)
            .collect();
        if matching.is_empty()
            && records
                .iter()
                .any(|record| record.gap.is_some() && record.overlaps(Window::point(at)))
        {
            self.unowned(key, at, bytes);
            return;
        }
        if !boundary && matching.len() == 1 {
            let record = &mut records[matching[0]];
            record.pending.add(bytes);
            record.evidence = record.evidence.max(at);
        } else {
            history.mark_uncertain();
            self.unowned(key, at, bytes);
        }
    }

    fn unowned(&mut self, key: (Protocol, Tuple), at: Duration, bytes: Bytes) {
        self.traffic(
            Tuple {
                process: None,
                ..key.1
            },
            key.0,
            at,
            bytes,
        );
    }

    fn traffic(&mut self, tuple: Tuple, protocol: Protocol, at: Duration, bytes: Bytes) {
        let key = (protocol, tuple);
        if let Some(record) = self.histories.get_mut(&key).and_then(|history| {
            history
                .records
                .iter_mut()
                .find(|record| matches!(record.state, State::ObservedTraffic(_)))
        }) {
            record.pending.add(bytes);
            record.evidence = record.evidence.max(at);
            return;
        }
        let mut record = self.record(
            key,
            Birth::observed(Window::point(at)),
            State::ObservedTraffic(protocol),
        );
        record.pending.add(bytes);
        self.histories.entry(key).or_default().records.push(record);
    }

    fn udp(&mut self, tuple: Tuple, at: Duration, bytes: Bytes) {
        let key = (Protocol::Udp, tuple);
        let history = self.histories.entry(key).or_default();
        if history.retired_through.is_some_and(|end| at <= end) {
            self.unowned(key, at, bytes);
            return;
        }
        let records = &mut history.records;
        let matching: Vec<_> = records
            .iter()
            .enumerate()
            .filter(|(_, record)| {
                at >= record.birth.upper()
                    && at < record.evidence.saturating_add(UDP_IDLE)
                    && record.end.is_none_or(|end| at < end.end)
            })
            .map(|(index, _)| index)
            .collect();
        if matching.len() == 1 {
            let record = &mut records[matching[0]];
            record.pending.add(bytes);
            record.evidence = record.evidence.max(at);
            if record
                .end
                .is_some_and(|end| record.evidence.saturating_add(UDP_IDLE) > end.end)
            {
                // Late evidence bridges what previously looked like inactivity.
                // Keep published identities, but leave the overlap unattributed.
                record.end = None;
                history.mark_uncertain();
            }
            return;
        }
        if matching.len() > 1 || records.iter().any(|record| at < record.birth.upper()) {
            history.mark_uncertain();
            self.unowned(key, at, bytes);
            return;
        }
        for record in records.iter_mut().filter(|record| record.end.is_none()) {
            record.end = Some(Window::point(at));
        }
        let mut record = self.record(key, Birth::observed(Window::point(at)), State::Udp);
        record.pending.add(bytes);
        self.histories.entry(key).or_default().records.push(record);
    }

    pub fn reconcile(&mut self, table: Table) {
        let mut present = HashSet::new();
        for row in table.rows {
            let key = (Protocol::Tcp, row.tuple);
            present.insert(key);
            let history = self.histories.entry(key).or_default();
            let records = &mut history.records;
            let matching: Vec<_> = records
                .iter()
                .enumerate()
                .filter(|(_, record)| {
                    !matches!(record.state, State::ObservedTraffic(_))
                        && record.overlaps(table.capture)
                })
                .map(|(index, _)| index)
                .collect();
            if matching.len() == 1 {
                let record = &mut records[matching[0]];
                if !matches!(record.state, State::EndedTcp) {
                    record.evidence = record.evidence.max(table.capture.begin);
                    record.state = State::Tcp(row.state);
                    if record
                        .gap
                        .is_some_and(|through| through < table.capture.begin)
                    {
                        // Its traffic is certain again, but only from here on.
                        record.birth = Birth::observed(table.capture);
                        record.gap = None;
                        record.uncertain = true;
                    }
                }
            } else if matching.is_empty() {
                let record =
                    self.record(key, Birth::observed(table.capture), State::Tcp(row.state));
                self.histories.entry(key).or_default().records.push(record);
            } else {
                history.mark_uncertain();
            }
        }
        if !table.complete {
            return;
        }
        for (&key, history) in &mut self.histories {
            if key.0 != Protocol::Tcp || present.contains(&key) {
                continue;
            }
            for record in history
                .records
                .iter_mut()
                .filter(|record| matches!(record.state, State::Tcp(_)))
            {
                if record.birth.upper() < table.capture.begin
                    && record.evidence < table.capture.begin
                {
                    record.end_tcp(Window {
                        begin: record.evidence,
                        end: table.capture.end,
                    });
                }
            }
        }
        if self
            .table
            .as_ref()
            .is_none_or(|(capture, _)| table.capture.end >= capture.end)
        {
            self.table = Some((table.capture, present));
        }
    }

    pub fn publish(&mut self, now: Duration, highlight: Highlight, coverage: Coverage) -> Snapshot {
        let interval = Window {
            begin: self.published,
            end: now,
        };
        let elapsed = now.saturating_sub(self.published);
        let complete = coverage == Coverage::Complete;
        let mut observations = Vec::new();
        let mut transferring = 0;
        self.histories.retain(|&(protocol, tuple), history| {
            history.records.retain_mut(|record| {
                let life = record.life(now);
                let ended = match record.state {
                    State::ObservedTraffic(_) => now >= record.evidence.saturating_add(UDP_IDLE),
                    _ => life.ended(),
                };
                if ended
                    && !record.pending.active()
                    && record
                        .introduced
                        .is_some_and(|at| now >= at.saturating_add(highlight.duration()))
                {
                    let end = record.end.map_or_else(
                        || record.evidence.saturating_add(UDP_IDLE),
                        |window| window.end,
                    );
                    history.retired_through = Some(
                        history
                            .retired_through
                            .map_or(end, |previous| previous.max(end)),
                    );
                    return false;
                }
                let introduced = *record.introduced.get_or_insert(now);
                let bytes = std::mem::take(&mut record.pending);
                let rates =
                    ((complete || bytes.active()) && !record.uncertain && record.gap.is_none())
                        .then(|| bytes.rates(elapsed))
                        .flatten();
                if rates.is_some_and(|rates| rates.received > 0.0 || rates.sent > 0.0) {
                    transferring += 1;
                }
                observations.push(Observation {
                    id: record.id,
                    tuple,
                    life,
                    introduced,
                    bytes,
                    rates,
                });
                record.uncertain = false;
                true
            });
            if history.records.is_empty() {
                let key = (protocol, tuple.local, tuple.remote);
                if let Some(processes) = self.endpoints.get_mut(&key) {
                    if let Some(process) = tuple.process {
                        processes.remove(&process);
                    }
                    if processes.is_empty() {
                        self.endpoints.remove(&key);
                    }
                }
                false
            } else {
                true
            }
        });
        observations.sort_unstable_by_key(|observation| observation.id);
        self.published = now;
        let bytes = std::mem::take(&mut self.pending);
        Snapshot {
            observations: observations.into(),
            interval,
            coverage,
            bytes,
            rates: (complete || bytes.active())
                .then(|| bytes.rates(elapsed))
                .flatten(),
            transferring,
        }
    }
}

#[cfg(test)]
impl Snapshot {
    /// The bytes of the rows without a process.
    pub(crate) fn unattributed(&self) -> Bytes {
        let mut bytes = Bytes::default();
        for row in self.observations.iter() {
            if row.tuple.process.is_none() {
                bytes.add(row.bytes);
            }
        }
        bytes
    }
}

#[cfg(test)]
mod tests;
