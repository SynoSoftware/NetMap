use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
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
use crate::{
    connections::{
        Bytes, Coverage, Endpoint, Life, ObservationId, Process, ProcessId, Rates, Snapshot,
        TcpState,
    },
    geolocation::Location,
    map::model::{Model, Place},
};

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

#[derive(Debug)]
struct Row {
    id: ObservationId,
    cells: [Box<[u16]>; COLUMNS.len()],
    place: Option<Place>,
    process: Option<Target>,
    software: Option<Arc<(String, Box<str>)>>,
    tip: Box<[u16]>,
    rates: Option<Rates>,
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
    positions: Arc<[(ObservationId, usize)]>,
}

/// Prepared on the existing scene worker from the same snapshot and model.
/// Cell callbacks only copy ready text; they never locate or inspect a process.
#[derive(Debug)]
pub(crate) struct Rows {
    rows: Vec<Row>,
    places: HashMap<Place, Arc<[usize]>>,
    software: HashMap<Place, Vec<(String, Box<str>)>>,
    orders: HashMap<Option<Place>, [Order; 2]>,
    located: bool,
}

impl Rows {
    pub(crate) fn len(&self) -> usize {
        self.rows.len()
    }
    /// Retain only previously located identities while the new lookup is pending.
    /// This runs on the collector worker; it does not assign locations to new IDs.
    pub(crate) fn prepare_pending(
        snapshot: &Snapshot,
        processes: &HashMap<ProcessId, Process>,
        previous: Option<&Rows>,
    ) -> Self {
        let mut pending = Self::prepare(snapshot, None, processes, None);
        let Some(previous) = previous else {
            return pending;
        };
        let positions: HashMap<_, _> = pending
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| (row.id, index))
            .collect();
        for (place, indices) in &previous.places {
            let mut surviving: Vec<_> = indices
                .iter()
                .filter_map(|&index| positions.get(&previous.rows[index].id).copied())
                .collect();
            surviving.sort_unstable();
            if !surviving.is_empty() {
                pending.places.insert(place.clone(), Arc::from(surviving));
            }
        }
        for row in &mut pending.rows {
            row.place = previous.place(row.id);
        }
        pending.prepare_software();
        pending.prepare_orders();
        pending
    }

    pub(crate) fn prepare(
        snapshot: &Snapshot,
        model: Option<&Model>,
        processes: &HashMap<ProcessId, Process>,
        locations: Option<&HashMap<IpAddr, Option<Location>>>,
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
                for &id in &group.observations {
                    let entry = membership.entry(id).or_insert_with(|| group.place.clone());
                    if group.place.cities {
                        *entry = group.place.clone();
                    }
                }
            }
        }
        let mut rows: Vec<_> = snapshot
            .observations
            .iter()
            .map(|observation| {
                let place = membership.get(&observation.id).cloned();
                let location = locations.and_then(|locations| locations.get(&observation.tuple.remote.address())).and_then(Option::as_ref);
                let unavailable = super::work::scene::unplottable(observation.tuple.remote.address())
                    .map_or(if model.is_some() { "Unavailable" } else { "Updating…" }, super::work::scene::Unplottable::description);
                let country = location.map_or(unavailable, |location| location.country.as_ref()).to_string();
                let city = location.and_then(|location| location.city.as_deref()).unwrap_or("—").to_string();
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
                    |rates| format!("{}{:.0} B/s", if snapshot.coverage == Coverage::Complete { "" } else { "≥" }, rates.received),
                );
                let sent = observation.rates.map_or_else(
                    || "Unavailable".to_string(),
                    |rates| format!("{}{:.0} B/s", if snapshot.coverage == Coverage::Complete { "" } else { "≥" }, rates.sent),
                );
                let totals = |bytes: Bytes| {
                    if snapshot.coverage == Coverage::Complete || bytes.active() {
                        [format!("{} B", bytes.received), format!("{} B", bytes.sent)]
                    } else {
                        ["Unavailable".to_string(), "Unavailable".to_string()]
                    }
                };
                let [connection_received, connection_sent] = totals(observation.total_bytes);
                let process = observation.tuple.process;
                let [process_received, process_sent] = if process.is_some_and(|process| process.pid != 0) {
                    totals(observation.process_bytes)
                } else { ["Unavailable".to_string(), "Unavailable".to_string()] };
                let metadata = process.and_then(|process| processes.get(&process));
                let owner = if process.is_none() {
                    "Captured endpoint traffic; the owning process and connection lifetime are unproven."
                } else if process.is_some_and(|process| process.pid == 0) {
                    "Windows reported no owning PID for this entry. The original executable cannot be identified from the TCP table alone."
                } else if metadata.and_then(|metadata| metadata.name.as_ref()).is_none() {
                    "The process name is unavailable; the collected facts do not establish why."
                } else { "" };
                let detail = match observation.life {
                    Life::Tcp(state) => format!("TCP state: {}", tcp_state(state)),
                    Life::EndedTcp => "TCP connection ended".to_string(),
                    Life::Udp { last_seen } | Life::ExpiredUdp { last_seen } => format!(
                        "UDP {}flow; last observed at {:?} in capture (age {:?} at sample)",
                        if matches!(observation.life, Life::ExpiredUdp { .. }) { "expired " } else { "observed " },
                        last_seen, snapshot.interval.end.saturating_sub(last_seen)),
                    Life::ObservedTraffic { protocol, last_seen } => format!("{protocol:?} endpoint activity; last observed at {last_seen:?} in capture (age {:?} at sample); no TCP lifetime is established", snapshot.interval.end.saturating_sub(last_seen)),
                };
                let tip = format!("{detail}\nPID: {}. {owner}\nFirst displayed at {:.3} s in capture. Sample: {:.3}–{:.3} s.\nCountry: {country}; City: {city}.\nByte totals contain observed traffic during this capture only; process totals include retired connections. Rates and totals may be lower bounds when coverage is partial. Unattributed endpoint traffic never establishes a process or TCP lifetime.", process.map_or_else(|| "not reported".to_string(), |process| process.pid.to_string()), observation.introduced.as_secs_f64(), snapshot.interval.begin.as_secs_f64(), snapshot.interval.end.as_secs_f64());
                let tip = if let Some(path) = metadata.and_then(|process| process.path.as_deref()) {
                    format!("Executable: {path}\n{tip}")
                } else { tip };
                Row {
                    id: observation.id,
                    place,
                    software: process.and_then(|process| software.get(&process).cloned()),
                    process: process.filter(|process| process.pid != 0).and_then(|process| metadata.and_then(|metadata| metadata.created).map(|created| Target { process, created })),
                    tip: tip.encode_utf16().collect(),
                    rates: observation.rates,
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
        rows.sort_unstable_by_key(|row| row.id);
        let mut places = HashMap::new();
        if let Some(model) = model {
            let positions: HashMap<_, _> = rows
                .iter()
                .enumerate()
                .map(|(index, row)| (row.id, index))
                .collect();
            for group in &model.groups {
                let mut indices: Vec<_> = group
                    .observations
                    .iter()
                    .filter_map(|id| positions.get(id).copied())
                    .collect();
                indices.sort_unstable();
                indices.dedup();
                places.insert(group.place.clone(), Arc::from(indices));
            }
        }
        let mut prepared = Self {
            rows,
            places,
            software: HashMap::new(),
            orders: HashMap::new(),
            located: model.is_some(),
        };
        prepared.prepare_software();
        prepared.prepare_orders();
        prepared
    }

    pub(crate) fn place(&self, id: ObservationId) -> Option<Place> {
        self.rows
            .binary_search_by_key(&id, |row| row.id)
            .ok()
            .and_then(|index| self.rows[index].place.clone())
    }

    pub(crate) fn process(&self, id: ObservationId) -> Option<Target> {
        self.rows
            .binary_search_by_key(&id, |row| row.id)
            .ok()
            .and_then(|index| self.rows[index].process)
    }

    pub(crate) fn path(&self, id: ObservationId) -> Option<&str> {
        self.rows
            .binary_search_by_key(&id, |row| row.id)
            .ok()
            .and_then(|index| self.rows[index].software.as_ref())
            .map(|software| software.1.as_ref())
    }

    pub(crate) fn software(&self, place: &Place) -> Vec<(String, Box<str>)> {
        self.software.get(place).cloned().unwrap_or_default()
    }

    fn prepare_software(&mut self) {
        self.software = self
            .places
            .iter()
            .map(|(place, indices)| {
                let mut paths = Vec::new();
                let mut candidates = Vec::new();
                for &index in indices.iter() {
                    if let Some(software) = &self.rows[index].software
                        && !super::settings::excludes(&paths, &software.1)
                    {
                        paths.push(software.1.to_string());
                        candidates.push(software.as_ref().clone());
                    }
                }
                candidates.sort_unstable();
                (place.clone(), candidates)
            })
            .collect();
    }

    fn prepare_orders(&mut self) {
        self.orders = std::iter::once((None, (0..self.rows.len()).collect::<Vec<_>>()))
            .chain(
                self.places
                    .iter()
                    .map(|(place, indices)| (Some(place.clone()), indices.to_vec())),
            )
            .map(|(place, indices)| {
                let orders = std::array::from_fn(|direction| {
                    let mut indices = indices.clone();
                    indices.sort_unstable_by(|&left, &right| {
                        let rate = |index: usize| {
                            self.rows[index].rates.map(|rates| {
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
                            .then_with(|| self.rows[right].id.cmp(&self.rows[left].id))
                    });
                    let mut positions: Vec<_> = indices
                        .iter()
                        .enumerate()
                        .map(|(position, &index)| (self.rows[index].id, position))
                        .collect();
                    positions.sort_unstable_by_key(|&(id, _)| id);
                    Order {
                        indices: indices.into(),
                        positions: positions.into(),
                    }
                });
                (place, orders)
            })
            .collect();
    }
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
    place: Option<Place>,
    sort: Sort,
}

impl View {
    fn new(rows: Arc<Rows>, place: Option<&Place>) -> Self {
        Self {
            rows,
            place: place.cloned(),
            sort: Sort::default(),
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
        self.rows.rows.get(index)
    }

    fn position(&self, id: ObservationId) -> Option<usize> {
        let order = self.order()?;
        let index = order
            .positions
            .binary_search_by_key(&id, |&(id, _)| id)
            .ok()?;
        let position = order.positions[index].1;
        Some(if self.sort.descending {
            order.indices.len() - position - 1
        } else {
            position
        })
    }

    fn order(&self) -> Option<&Order> {
        self.rows
            .orders
            .get(&self.place)
            .map(|orders| &orders[self.sort.column - 8])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Selected(Option<ObservationId>),
    Inspect(ObservationId),
    ProcessAction(Action, Target),
    Exclude(Box<str>),
    Clear,
}

pub(crate) struct Exploration {
    window: HWND,
    view: RefCell<Option<View>>,
    selected: Cell<Option<ObservationId>>,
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
        }
        Ok(Self {
            window,
            view: RefCell::new(None),
            selected: Cell::new(None),
            updating: Cell::new(false),
            dpi: Cell::new(dpi),
            sort: Cell::new(Sort::default()),
        })
    }

    pub(crate) fn window(&self) -> HWND {
        self.window
    }

    pub(crate) fn selected(&self) -> Option<ObservationId> {
        self.selected.get()
    }

    #[cfg(test)]
    pub(crate) fn position(&self, id: ObservationId) -> Option<usize> {
        self.view.borrow().as_ref()?.position(id)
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
        let index = selected.and_then(|id| self.view.borrow().as_ref()?.position(id));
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
        place: Option<&Place>,
    ) -> (Option<ObservationId>, Option<Arc<Rows>>) {
        let rows = self
            .view
            .borrow()
            .as_ref()
            .map(|view| Arc::clone(&view.rows));
        if let Some(rows) = rows {
            self.set_rows(rows, place)
        } else {
            (self.selected(), None)
        }
    }

    pub(crate) fn set_rows(
        &self,
        rows: Arc<Rows>,
        place: Option<&Place>,
    ) -> (Option<ObservationId>, Option<Arc<Rows>>) {
        if self.view.borrow().as_ref().is_some_and(|view| {
            Arc::ptr_eq(&view.rows, &rows)
                && view.place.as_ref() == place
                && view.sort == self.sort.get()
        }) {
            return (self.selected(), None);
        }
        let mut next = View::new(rows, place);
        next.sort = self.sort.get();
        let selected = self.selected.get();
        let next_index = selected.and_then(|id| next.position(id));
        let old_index = selected.and_then(|id| self.view.borrow().as_ref()?.position(id));
        let count = next.len();
        self.updating.set(true);
        // Swap before native calls: notifications can synchronously request cells.
        let replaced = self.view.replace(Some(next));
        self.selected.set(next_index.and(selected));
        // SAFETY: Only this UI thread mutates the control. All borrows end before
        // calls which can synchronously deliver notifications to the parent.
        unsafe {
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

    /// Drain plain row ownership before the native host and control disappear.
    pub(crate) fn take_rows(&self) -> Option<Arc<Rows>> {
        self.selected.set(None);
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

    fn process_menu(&self, id: ObservationId, keyboard: bool) -> Option<Event> {
        let target = self.view.borrow().as_ref()?.rows.process(id);
        let path = self
            .view
            .borrow()
            .as_ref()?
            .rows
            .path(id)
            .map(Box::<str>::from);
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
                    .and_then(|view| view.position(id));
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
                    let current = self
                        .view
                        .borrow()
                        .as_ref()
                        .map(|view| (Arc::clone(&view.rows), view.place.clone()));
                    if let Some((rows, place)) = current {
                        self.set_rows(rows, place.as_ref());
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
                    Some(view) if view.place.is_some() && !view.rows.located => {
                        "Locations updating…"
                    }
                    Some(view) if view.place.is_some() => {
                        "No retained observations at this place. Use All connections to clear the filter."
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
                            .and_then(|view| view.row(index as usize).map(|row| row.id))
                    })
                    .flatten();
                let changed = self.selected.replace(selected) != selected;
                Some((LRESULT(0), changed.then_some(Event::Selected(selected))))
            }
            NM_DBLCLK => {
                // SAFETY: A list-view double click supplies NMITEMACTIVATE.
                let item = unsafe { &*header.cast::<NMITEMACTIVATE>() };
                let id = usize::try_from(item.iItem).ok().and_then(|index| {
                    self.view
                        .borrow()
                        .as_ref()
                        .and_then(|view| view.row(index).map(|row| row.id))
                });
                Some((LRESULT(0), id.map(Event::Inspect)))
            }
            NM_RCLICK => {
                // SAFETY: A list-view right click supplies NMITEMACTIVATE.
                let item = unsafe { &*header.cast::<NMITEMACTIVATE>() };
                let id = usize::try_from(item.iItem).ok().and_then(|index| {
                    self.view
                        .borrow()
                        .as_ref()
                        .and_then(|view| view.row(index).map(|row| row.id))
                });
                Some((LRESULT(0), id.and_then(|id| self.process_menu(id, false))))
            }
            LVN_KEYDOWN => {
                // SAFETY: Packed Win32 notification; read the key by value.
                let key = unsafe {
                    std::ptr::addr_of!((*header.cast::<NMLVKEYDOWN>()).wVKey).read_unaligned()
                };
                let event = match key {
                    0x0d => self.selected.get().map(Event::Inspect),
                    0x5d => self
                        .selected
                        .get()
                        .and_then(|id| self.process_menu(id, true)),
                    // SAFETY: Read-only keyboard state on the UI input thread.
                    0x79 if unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0 => self
                        .selected
                        .get()
                        .and_then(|id| self.process_menu(id, true)),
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
        assert_eq!(view.row(0).unwrap().id, ObservationId(2));
        assert_eq!(view.row(2).unwrap().id, ObservationId(3));
        assert_eq!(view.position(ObservationId(1)), Some(1));
        view.sort = Sort {
            column: 9,
            descending: true,
        };
        assert_eq!(view.row(0).unwrap().id, ObservationId(1));
        assert_eq!(view.position(ObservationId(2)), Some(1));
        view.sort.descending = false;
        assert_eq!(view.position(ObservationId(2)), Some(1));
        assert_eq!(view.row(0).unwrap().id, ObservationId(3));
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
                },
            ),
            (
                observations[2].tuple.process.unwrap(),
                Process {
                    name: Some("EXAMPLE.EXE".into()),
                    path: Some(r"c:\apps\EXAMPLE.EXE".into()),
                    created: None,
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
        let candidates = rows.software(&model.groups[0].place);
        assert_eq!(
            candidates,
            vec![(
                "example.exe".to_string(),
                Box::<str>::from(r"C:\Apps\example.exe")
            )]
        );
        let pending = Rows::prepare_pending(&facts, &processes, Some(&rows));
        assert_eq!(pending.software(&model.groups[0].place), candidates);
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
            view.row(view.position(ObservationId(3)).unwrap())
                .unwrap()
                .id,
            ObservationId(3)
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
        assert_eq!(next.position(ObservationId(3)), None);
        assert_eq!(next.row(0).unwrap().id, ObservationId(4));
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
        let filtered = View::new(Arc::clone(&rows), Some(&model.groups[0].place));
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered.row(0).unwrap().id, ObservationId(1));
        assert!(rows.place(ObservationId(2)).is_none());
        let pending = View::new(
            Arc::new(Rows::prepare(&facts, None, &HashMap::new(), None)),
            Some(&model.groups[0].place),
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
        let filtered = View::new(Arc::clone(&pending), Some(&model.groups[0].place));
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered.position(ObservationId(1)), Some(0));
        assert_eq!(filtered.position(ObservationId(3)), None);
        assert_eq!(
            pending.place(ObservationId(1)),
            Some(model.groups[0].place.clone())
        );
        assert_eq!(pending.place(ObservationId(3)), None);
        assert!(!pending.located);
        assert_eq!(View::new(pending, None).len(), 2);

        let retired = snapshot(vec![observation(3, Life::Tcp(TcpState::Established))]);
        let pending = Arc::new(Rows::prepare_pending(
            &retired,
            &HashMap::new(),
            Some(&rows),
        ));
        let filtered = View::new(Arc::clone(&pending), Some(&model.groups[0].place));
        assert_eq!(filtered.position(ObservationId(1)), None);
        assert_eq!(filtered.len(), 0);
        assert_eq!(View::new(pending, None).len(), 1);
    }
}
