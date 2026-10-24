use super::*;
use crate::connections::{Observation, Protocol};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Owner {
    #[default]
    All,
    Process(ProcessId),
    Unidentified,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Activity {
    #[default]
    Any,
    Traffic,
    Idle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Grouping {
    #[default]
    Programs,
    Processes,
    Connections,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Query {
    pub text: String,
    pub owner: Owner,
    pub descendants: bool,
    pub tree_text: String,
    pub activity: Activity,
    pub protocol: Option<Protocol>,
    pub country: Option<String>,
    pub grouping: Grouping,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            text: String::new(),
            owner: Owner::All,
            descendants: true,
            tree_text: String::new(),
            activity: Activity::Any,
            protocol: None,
            country: None,
            grouping: Grouping::Programs,
        }
    }
}

impl Query {
    pub(crate) fn has_filters(&self) -> bool {
        !self.text.trim().is_empty()
            || self.owner != Owner::All
            || self.activity != Activity::Any
            || self.protocol.is_some()
            || self.country.is_some()
    }

    pub(crate) fn clear_filters(&mut self) {
        self.text.clear();
        self.owner = Owner::All;
        self.activity = Activity::Any;
        self.protocol = None;
        self.country = None;
    }

    pub(crate) fn description(&self) -> String {
        let mut criteria = Vec::new();
        if !self.text.trim().is_empty() {
            criteria.push(format!("Search: {}", self.text.trim()));
        }
        match self.owner {
            Owner::All => {}
            Owner::Process(process) => criteria.push(format!(
                "PID {}{}",
                process.pid,
                if self.descendants {
                    " + descendants"
                } else {
                    ""
                }
            )),
            Owner::Unidentified => criteria.push("Unidentified owners".into()),
        }
        match self.activity {
            Activity::Any => {}
            Activity::Traffic => criteria.push("Traffic now".into()),
            Activity::Idle => criteria.push("Measured idle".into()),
        }
        if let Some(protocol) = self.protocol {
            criteria.push(format!("{protocol:?}"));
        }
        if let Some(country) = &self.country {
            criteria.push(country.clone());
        }
        criteria.join(" · ")
    }

    pub(super) fn matches(
        &self,
        observation: &Observation,
        row: &Row,
        processes: &HashMap<ProcessId, Process>,
    ) -> bool {
        let owner = observation.tuple.process.filter(|owner| owner.pid != 0);
        let owner_matches = match self.owner {
            Owner::All => true,
            Owner::Unidentified => owner.is_none(),
            Owner::Process(selected) => owner.is_some_and(|owner| {
                owner == selected
                    || self.descendants && ancestors(owner, processes).contains(&selected)
            }),
        };
        if !owner_matches {
            return false;
        }
        let protocol = match observation.life {
            Life::Tcp(_) | Life::EndedTcp => Protocol::Tcp,
            Life::Udp { .. } | Life::ExpiredUdp { .. } => Protocol::Udp,
            Life::ObservedTraffic { protocol, .. } => protocol,
        };
        if self.protocol.is_some_and(|selected| selected != protocol) {
            return false;
        }
        if self
            .country
            .as_ref()
            .is_some_and(|country| String::from_utf16_lossy(&row.cells[6]) != *country)
        {
            return false;
        }
        match self.activity {
            Activity::Any => {}
            Activity::Traffic
                if observation
                    .rates
                    .is_none_or(|rates| rates.received <= 0.0 && rates.sent <= 0.0) =>
            {
                return false;
            }
            Activity::Idle
                if observation
                    .rates
                    .is_none_or(|rates| rates.received != 0.0 || rates.sent != 0.0) =>
            {
                return false;
            }
            _ => {}
        }
        if self.text.trim().is_empty() {
            return true;
        }
        let mut haystack = row
            .cells
            .iter()
            .map(|cell| String::from_utf16_lossy(cell))
            .collect::<Vec<_>>()
            .join(" ");
        if let Some(software) = &row.software {
            haystack.push_str(&software.1);
        }
        let haystack = haystack.to_lowercase();
        self.text
            .to_lowercase()
            .split_whitespace()
            .all(|word| haystack.contains(word))
    }
}

fn ancestors(process: ProcessId, processes: &HashMap<ProcessId, Process>) -> Vec<ProcessId> {
    let mut ancestors = Vec::new();
    let mut current = process;
    while let Some(parent) = processes.get(&current).and_then(|metadata| metadata.parent) {
        if parent == process || ancestors.contains(&parent) {
            break;
        }
        ancestors.push(parent);
        current = parent;
    }
    ancestors
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProcessNode {
    pub owner: Owner,
    pub parent: Owner,
    pub label: Box<[u16]>,
    pub target: Option<Target>,
}

pub(super) fn tree(
    snapshot: &Snapshot,
    processes: &HashMap<ProcessId, Process>,
    text: &str,
) -> Arc<[ProcessNode]> {
    let mut counts: HashMap<ProcessId, usize> = HashMap::new();
    let mut unknown = 0;
    for observation in snapshot.observations.iter() {
        if let Some(owner) = observation.tuple.process.filter(|owner| owner.pid != 0) {
            *counts.entry(owner).or_default() += 1;
            for parent in ancestors(owner, processes) {
                *counts.entry(parent).or_default() += 1;
            }
        } else {
            unknown += 1;
        }
    }
    let words = text.to_lowercase();
    let mut included = HashSet::new();
    for &owner in counts.keys() {
        let metadata = processes.get(&owner);
        let haystack = format!(
            "{} {} {}",
            metadata
                .and_then(|metadata| metadata.name.as_deref())
                .unwrap_or("Name unavailable"),
            owner.pid,
            metadata
                .and_then(|metadata| metadata.path.as_deref())
                .unwrap_or("")
        )
        .to_lowercase();
        if words.split_whitespace().all(|word| haystack.contains(word)) {
            included.insert(owner);
            included.extend(ancestors(owner, processes));
        }
    }
    let mut nodes = vec![ProcessNode {
        owner: Owner::All,
        parent: Owner::All,
        label: format!("All processes ({})", snapshot.observations.len())
            .encode_utf16()
            .collect(),
        target: None,
    }];
    let mut pending: Vec<_> = included.into_iter().collect();
    pending.sort_unstable_by_key(|owner| (owner.pid, owner.generation));
    let mut inserted = HashSet::new();
    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|&owner| {
            let metadata = processes.get(&owner);
            let parent = metadata
                .and_then(|metadata| metadata.parent)
                .filter(|parent| counts.contains_key(parent));
            if parent.is_some_and(|parent| !inserted.contains(&parent)) {
                return true;
            }
            nodes.push(ProcessNode {
                owner: Owner::Process(owner),
                parent: parent.map_or(Owner::All, Owner::Process),
                label: format!(
                    "{} · {} ({})",
                    metadata
                        .and_then(|metadata| metadata.name.as_deref())
                        .unwrap_or("Name unavailable"),
                    owner.pid,
                    counts.get(&owner).copied().unwrap_or(0)
                )
                .encode_utf16()
                .collect(),
                target: metadata
                    .and_then(|metadata| metadata.created)
                    .map(|created| Target {
                        process: owner,
                        created,
                    }),
            });
            inserted.insert(owner);
            false
        });
        if pending.len() == before {
            break;
        }
    }
    if unknown != 0
        && words
            .split_whitespace()
            .all(|word| "unidentified owners".contains(word))
    {
        nodes.push(ProcessNode {
            owner: Owner::Unidentified,
            parent: Owner::All,
            label: format!("Unidentified owners ({unknown})")
                .encode_utf16()
                .collect(),
            target: None,
        });
    }
    nodes.into()
}
