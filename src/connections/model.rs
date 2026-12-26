use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};

const UDP_IDLE: Duration = Duration::from_secs(30);
/// The last events of a connection arrive within this time after it ended.
/// Windows delivers them up to one second late.
const LATE_EVENTS: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObservationId(pub u64);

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

/// The two ends of a connection or a UDP flow. Another one can use them later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tuple {
    pub local: Endpoint,
    pub remote: Endpoint,
}

impl Tuple {
    /// Whether an address needs an IPv6 scope and has none, as in the trace,
    /// which gives none. It then does not identify its endpoint.
    fn lacks_scope(self) -> bool {
        [self.local, self.remote].iter().any(|endpoint| {
            matches!(endpoint.address, IpAddr::V6(ip)
                if endpoint.scope == 0 && (ip.is_unicast_link_local() || ip.is_multicast()))
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Protocol {
    Tcp,
    Udp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    Tcp,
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
    /// Adds them to a sum that is none until something was measured.
    pub fn add_to(self, sum: &mut Option<Self>) {
        let sum = sum.get_or_insert(Self {
            received: 0.0,
            sent: 0.0,
        });
        sum.received += self.received;
        sum.sent += self.sent;
    }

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TcpRow {
    pub tuple: Tuple,
    pub phase: Phase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The other side has not answered yet, so the opening event comes later.
    Opening,
    Open,
    /// This PC has closed its side. Windows lists such a connection for up to
    /// some minutes more, also after its close event.
    Closing,
}

/// Encloses all native table reads contributing to this pass. A partial pass
/// supplies positive rows but cannot establish absence in the unread tables.
pub(super) struct Table {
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

#[derive(Clone, Copy, Debug, PartialEq)]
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

struct Record {
    id: ObservationId,
    birth: Birth,
    /// The last capture listed it as opening.
    opening: bool,
    end: Option<Window>,
    evidence: Duration,
    introduced: Option<Duration>,
    pending: Bytes,
    /// Evidence in this interval can belong to another record, so this one
    /// can't claim that it carried nothing.
    uncertain: bool,
}

impl Record {
    /// Whether the events lost through this time can hide that another
    /// connection replaced this one. Until a later capture shows the
    /// connection, none of its traffic is certain.
    fn hidden(&self, lost_through: Option<Duration>) -> bool {
        lost_through.is_some_and(|through| self.birth.upper() <= through)
    }

    fn contains(&self, at: Duration) -> bool {
        at > self.birth.upper() && self.end.is_none_or(|end| at <= end.begin)
    }

    fn can_close(&self, at: Duration) -> bool {
        self.birth.lower().is_none_or(|birth| at > birth)
            && at >= self.evidence
            && self
                .end
                .is_none_or(|end| at <= end.end && (end.begin != end.end || at == end.end))
    }

    fn overlaps(&self, window: Window) -> bool {
        self.birth.lower().is_none_or(|birth| birth <= window.end)
            && self.end.is_none_or(|end| end.end >= window.begin)
    }

    fn life(&self, protocol: Protocol, now: Duration) -> Life {
        let last_seen = self.evidence;
        match protocol {
            Protocol::Tcp if self.end.is_some() => Life::EndedTcp,
            Protocol::Tcp => Life::Tcp,
            Protocol::Udp if self.end.is_some() || idle(last_seen, now) => {
                Life::ExpiredUdp { last_seen }
            }
            Protocol::Udp => Life::Udp { last_seen },
        }
    }
}

/// Whether traffic without a close event counts as over.
fn idle(last_seen: Duration, now: Duration) -> bool {
    now >= last_seen.saturating_add(UDP_IDLE)
}

/// Traffic between known endpoints that belongs to no certain record. The
/// newest record there shows its bytes, and without a record it has a row of its
/// own.
struct Unassigned {
    id: ObservationId,
    introduced: Option<Duration>,
    last_seen: Duration,
    pending: Bytes,
}

/// What is known about one protocol between two endpoints.
#[derive(Default)]
struct History {
    records: Vec<Record>,
    unassigned: Option<Unassigned>,
    // Keep retired source bounds only while this tuple still has observations.
    retired_through: Option<Duration>,
}

impl History {
    /// Evidence at this tuple can belong to more than one record.
    fn mark_uncertain(&mut self) {
        for record in &mut self.records {
            record.uncertain = true;
        }
    }
}

/// Owns observation identity, measured-byte intervals and publication retention.
/// Source timestamps and publication times share the collector's monotonic epoch.
pub(super) struct Model {
    histories: HashMap<(Protocol, Tuple), History>,
    /// The last complete capture and the connections that it listed.
    table: Option<(Window, HashSet<Tuple>)>,
    /// Some events before this time were lost.
    lost_through: Option<Duration>,
    next_id: u64,
    published: Duration,
    pending: Bytes,
}

impl Model {
    pub fn new(at: Duration) -> Self {
        Self {
            histories: HashMap::new(),
            table: None,
            lost_through: None,
            next_id: 0,
            published: at,
            pending: Bytes::default(),
        }
    }

    fn next_id(&mut self) -> ObservationId {
        self.next_id += 1;
        ObservationId(self.next_id)
    }

    /// Adds a record for evidence that no known record explains.
    fn add(&mut self, key: (Protocol, Tuple), mut birth: Birth) -> &mut Record {
        let id = self.next_id();
        let absence = self
            .table
            .as_ref()
            .filter(|(_, present)| key.0 == Protocol::Tcp && !present.contains(&key.1))
            .map(|(capture, _)| *capture);
        let evidence = match &mut birth {
            Birth::Opened(at) => *at,
            Birth::Observed { window, after } => {
                *after = absence.filter(|capture| capture.end <= window.begin);
                window.begin
            }
        };
        let end = absence
            .filter(|capture| capture.begin > birth.upper())
            .map(|capture| Window {
                begin: evidence,
                end: capture.end,
            });
        let history = self.histories.entry(key).or_default();
        // Only an opening makes a connection new where traffic already had a row.
        let introduced = history
            .unassigned
            .as_ref()
            .filter(|_| history.records.is_empty() && matches!(birth, Birth::Observed { .. }))
            .and_then(|traffic| traffic.introduced);
        history.records.push(Record {
            id,
            birth,
            opening: false,
            end,
            evidence,
            introduced,
            pending: Bytes::default(),
            uncertain: false,
        });
        history
            .records
            .last_mut()
            .expect("The record was just added")
    }

    /// Lost lifecycle evidence can conceal a same-tuple TCP replacement.
    /// Preserve published identities without attaching later traffic to them
    /// until a later capture lists the connection; new, independently
    /// established incarnations have their own records.
    pub(super) fn gap(&mut self, through: Duration) {
        self.lost_through = self.lost_through.max(Some(through));
    }

    pub(super) fn open(&mut self, tuple: Tuple, at: Duration) {
        if tuple.lacks_scope() {
            return;
        }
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
        let conflict = records.iter().any(|record| {
            matches!(record.birth, Birth::Opened(birth) if birth <= at)
                && record.end.is_none_or(|end| at <= end.end)
        });
        // A delayed unique opening may explain a provisional startup row. It
        // must not follow the capture that first listed it as open, and it must
        // precede all other known lifetimes at this tuple.
        let mut provisional = (0..records.len()).filter(|&index| {
            let record = &records[index];
            matches!(record.birth, Birth::Observed { window, after }
                if (at <= window.end || record.opening)
                    && after.is_none_or(|absence| at > absence.begin))
                && record.end.is_none_or(|end| at < end.begin)
        });
        match (provisional.next(), provisional.next()) {
            (None, _) => {}
            (Some(index), None) if !conflict => {
                records[index].birth = Birth::Opened(at);
                records[index].opening = false;
                return;
            }
            _ => {
                history.mark_uncertain();
                return;
            }
        }
        for record in records.iter_mut() {
            if record.end.is_none() && record.birth.upper() < at {
                record.end = Some(Window {
                    begin: record.evidence,
                    end: at,
                });
            }
        }
        let successor = records
            .iter()
            .filter_map(|record| record.birth.successor_to(at))
            .min();
        let record = self.add(key, Birth::Opened(at));
        if let Some(end) = successor {
            if record.end.is_none_or(|known| end < known.end) {
                record.end = Some(Window { begin: at, end });
            }
            record.uncertain = true;
        }
    }

    pub(super) fn close(&mut self, tuple: Tuple, at: Duration) {
        if tuple.lacks_scope() {
            return;
        }
        let key = (Protocol::Tcp, tuple);
        let lost_through = self.lost_through;
        let history = self.histories.entry(key).or_default();
        if history.retired_through.is_some_and(|end| at <= end) {
            return;
        }
        let records = &mut history.records;
        let boundary = records
            .iter()
            .any(|record| record.birth.lower() == Some(at));
        let mut matching = (0..records.len()).filter(|&index| {
            let record = &records[index];
            !record.hidden(lost_through) && record.can_close(at)
        });
        match (matching.next(), matching.next()) {
            (Some(index), None) if !boundary => {
                records[index].end = Some(Window::point(at));
            }
            // No known connection opened before this end, so it gets its own record.
            (None, _)
                if !boundary
                    && records
                        .iter()
                        .all(|record| record.birth.lower().is_some_and(|birth| at < birth)) =>
            {
                let end = Window::point(at);
                self.add(key, Birth::observed(end)).end = Some(end);
            }
            _ => history.mark_uncertain(),
        }
    }

    pub(super) fn transfer(
        &mut self,
        tuple: Tuple,
        protocol: Protocol,
        at: Duration,
        bytes: Bytes,
    ) {
        if !bytes.active() {
            return;
        }
        self.pending.add(bytes);
        let key = (protocol, tuple);
        if tuple.lacks_scope() {
            return self.unassign(key, at, bytes);
        }
        if protocol == Protocol::Udp {
            return self.udp(key, at, bytes);
        }
        let lost_through = self.lost_through;
        if lost_through.is_some_and(|through| at <= through) {
            return self.unassign(key, at, bytes);
        }
        let Some(history) = self.histories.get_mut(&key) else {
            // Existing traffic can precede the first endpoint pass. Its opening
            // remains unknown; the first event itself is direct activity evidence.
            // Later traffic here starts no other record, because Windows does not
            // list every connection, and each would then light its place again.
            self.add(key, Birth::observed(Window::point(at))).pending = bytes;
            return;
        };
        if history.retired_through.is_some_and(|end| at <= end) {
            return self.unassign(key, at, bytes);
        }
        let records = &mut history.records;
        let boundary = records
            .iter()
            .any(|record| record.birth.lower() == Some(at));
        let mut matching = (0..records.len()).filter(|&index| {
            let record = &records[index];
            !record.hidden(lost_through) && record.contains(at)
        });
        if let (Some(index), None) = (matching.next(), matching.next())
            && !boundary
        {
            let record = &mut records[index];
            record.pending.add(bytes);
            record.evidence = record.evidence.max(at);
        } else {
            history.mark_uncertain();
            self.unassign(key, at, bytes);
        }
    }

    /// Keeps the bytes of a transfer without one certain owner at its endpoints.
    fn unassign(&mut self, key: (Protocol, Tuple), at: Duration, bytes: Bytes) {
        let id = self.next_id();
        let history = self.histories.entry(key).or_default();
        let traffic = history.unassigned.get_or_insert(Unassigned {
            id,
            introduced: None,
            last_seen: at,
            pending: Bytes::default(),
        });
        traffic.pending.add(bytes);
        traffic.last_seen = traffic.last_seen.max(at);
    }

    fn udp(&mut self, key: (Protocol, Tuple), at: Duration, bytes: Bytes) {
        let history = self.histories.entry(key).or_default();
        if history.retired_through.is_some_and(|end| at <= end) {
            return self.unassign(key, at, bytes);
        }
        let records = &mut history.records;
        let mut matching = (0..records.len()).filter(|&index| {
            let record = &records[index];
            at >= record.birth.upper()
                && !idle(record.evidence, at)
                && record.end.is_none_or(|end| at < end.end)
        });
        match (matching.next(), matching.next()) {
            (Some(index), None) => {
                let record = &mut records[index];
                record.pending.add(bytes);
                record.evidence = record.evidence.max(at);
                if record
                    .end
                    .is_some_and(|end| record.evidence.saturating_add(UDP_IDLE) > end.end)
                {
                    // Late evidence bridges what previously looked like inactivity.
                    // Keep published identities, but leave the overlap unassigned.
                    record.end = None;
                    history.mark_uncertain();
                }
            }
            (None, _) if records.iter().all(|record| at >= record.birth.upper()) => {
                for record in records.iter_mut().filter(|record| record.end.is_none()) {
                    record.end = Some(Window::point(at));
                }
                self.add(key, Birth::observed(Window::point(at))).pending = bytes;
            }
            _ => {
                history.mark_uncertain();
                self.unassign(key, at, bytes);
            }
        }
    }

    pub(super) fn reconcile(&mut self, table: Table) {
        let lost_through = self.lost_through;
        let mut present = HashSet::with_capacity(table.rows.len());
        for TcpRow { tuple, phase } in table.rows {
            present.insert(tuple);
            let key = (Protocol::Tcp, tuple);
            // What is left of a closed connection is not a new one.
            if phase == Phase::Closing && !self.histories.contains_key(&key) {
                continue;
            }
            let history = self.histories.entry(key).or_default();
            let records = &mut history.records;
            let mut matching =
                (0..records.len()).filter(|&index| records[index].overlaps(table.capture));
            match (matching.next(), matching.next()) {
                (Some(index), None) => {
                    let record = &mut records[index];
                    if record.end.is_none() {
                        // The close event of a closing connection can still come,
                        // with an earlier time.
                        if phase != Phase::Closing {
                            record.evidence = record.evidence.max(table.capture.begin);
                        }
                        if record.opening
                            && let Birth::Observed { window, .. } = &mut record.birth
                        {
                            window.end = table.capture.end;
                        }
                        record.opening &= phase == Phase::Opening;
                        if record.hidden(lost_through) && lost_through < Some(table.capture.begin) {
                            // Its traffic is certain again, but only from here on.
                            record.birth = Birth::observed(table.capture);
                            record.uncertain = true;
                        }
                    }
                }
                (None, _) if phase == Phase::Closing => {}
                (None, _) => {
                    let record = self.add(key, Birth::observed(table.capture));
                    record.opening = phase == Phase::Opening;
                }
                _ => history.mark_uncertain(),
            }
        }
        if !table.complete {
            return;
        }
        for (&(protocol, tuple), history) in &mut self.histories {
            if protocol != Protocol::Tcp || present.contains(&tuple) {
                continue;
            }
            for record in history
                .records
                .iter_mut()
                .filter(|record| record.end.is_none())
            {
                if record.birth.upper() < table.capture.begin
                    && record.evidence < table.capture.begin
                {
                    record.end = Some(Window {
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
        // Bytes that were measured always count. Only complete evidence shows
        // that there were none.
        let rates = |bytes: Bytes, certain: bool| {
            (bytes.active() || (complete && certain))
                .then(|| bytes.rates(elapsed))
                .flatten()
        };
        let faded = |introduced: Duration| now >= introduced.saturating_add(highlight.duration());
        let lost_through = self.lost_through;
        let mut observations = Vec::with_capacity(self.histories.len());
        self.histories.retain(|&(protocol, tuple), history| {
            let first = observations.len();
            history.records.retain_mut(|record| {
                let life = record.life(protocol, now);
                // Without the record, a late event would show a new connection.
                let settled = record
                    .end
                    .is_none_or(|window| now >= window.end.saturating_add(LATE_EVENTS));
                if life.ended()
                    && settled
                    && !record.pending.active()
                    && record.introduced.is_some_and(faded)
                {
                    let end = record.end.map_or_else(
                        || record.evidence.saturating_add(UDP_IDLE),
                        |window| window.end,
                    );
                    history.retired_through = history.retired_through.max(Some(end));
                    if let Some(traffic) = &mut history.unassigned {
                        traffic.introduced = record.introduced;
                    }
                    return false;
                }
                let bytes = std::mem::take(&mut record.pending);
                let uncertain = std::mem::take(&mut record.uncertain)
                    || (protocol == Protocol::Tcp && record.hidden(lost_through));
                observations.push(Observation {
                    id: record.id,
                    tuple,
                    life,
                    introduced: *record.introduced.get_or_insert(now),
                    bytes,
                    rates: rates(bytes, !uncertain),
                });
                true
            });
            let rows = &mut observations[first..];
            let newest = rows
                .iter()
                .rposition(|row| !row.life.ended())
                .or(rows.len().checked_sub(1));
            // Traffic with a row of its own also stays until its highlight ends.
            history.unassigned.take_if(|traffic| {
                !traffic.pending.active()
                    && idle(traffic.last_seen, now)
                    && (newest.is_some() || traffic.introduced.is_none_or(faded))
            });
            if let Some(traffic) = &mut history.unassigned {
                let bytes = std::mem::take(&mut traffic.pending);
                if let Some(index) = newest {
                    let row = &mut rows[index];
                    if bytes.active() {
                        row.bytes.add(bytes);
                        row.rates = rates(row.bytes, false);
                    }
                } else {
                    observations.push(Observation {
                        id: traffic.id,
                        tuple,
                        life: Life::ObservedTraffic {
                            protocol,
                            last_seen: traffic.last_seen,
                        },
                        introduced: *traffic.introduced.get_or_insert(now),
                        bytes,
                        rates: rates(bytes, true),
                    });
                }
            }
            !history.records.is_empty() || history.unassigned.is_some()
        });
        observations.sort_unstable_by_key(|observation| observation.id);
        let transferring = observations
            .iter()
            .filter(|row| row.rates.is_some_and(|rates| rates.total() > 0.0))
            .count();
        self.published = now;
        let bytes = std::mem::take(&mut self.pending);
        Snapshot {
            observations: observations.into(),
            interval,
            coverage,
            bytes,
            rates: rates(bytes, true),
            transferring,
        }
    }
}

#[cfg(test)]
impl Model {
    /// The bytes since the last publication that belong to no certain record.
    fn unassigned(&self) -> Bytes {
        let mut bytes = Bytes::default();
        for traffic in self
            .histories
            .values()
            .filter_map(|history| history.unassigned.as_ref())
        {
            bytes.add(traffic.pending);
        }
        bytes
    }
}

#[cfg(test)]
mod tests;
