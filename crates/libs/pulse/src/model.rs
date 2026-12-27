//! Observed system data, its history, and the process rows the Processes page shows.
//!
//! Processes are grouped by name, arranged as a tree of verified parents (a parent must have
//! started before its child, so a reused PID is not ancestry; a process without a creation time
//! is neither child nor parent), or listed flat. A filter matches the folded name or PID and also
//! shows the matches' tree ancestors; nothing collapses while filtering. A hidden selection moves
//! to the collapsed row holding it, is kept while only the filter hides it, and is dropped once
//! the process is gone.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub pid: u32,
    pub parent_pid: u32,
    pub created: Option<u64>,
    pub name: String,
    pub threads: u32,
    pub sampled_at: u64,
    pub cpu_ticks: Option<u64>,
    pub working_set: Option<u64>,
    pub private_bytes: Option<u64>,
    pub unavailable: Option<String>,
    #[serde(default)]
    pub counters: Counters,
}

/// Optional per-process values. Recordings made before these were captured leave them unset.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Counters {
    pub session: Option<u32>,
    pub priority: Option<u32>,
    pub handles: Option<u32>,
    pub peak_working_set: Option<u64>,
    pub virtual_size: Option<u64>,
    pub paged_pool: Option<u64>,
    pub nonpaged_pool: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub version: u32,
    pub sequence: u64,
    pub processors: u32,
    pub processes: Vec<Observation>,
    #[serde(default)]
    pub system: Option<Box<SystemObservation>>,
}

impl Snapshot {
    pub fn validate(&self) -> Result<(), String> {
        if self.processors == 0 || self.sequence == 0 {
            return Err("Invalid snapshot sequence or processor count".into());
        }
        match (self.version, &self.system) {
            (1 | 6 | 7, None) => {}
            (2..=7, Some(system))
                if (self.version >= 3
                    || (system.logical_cpus.is_none() && system.logical_cpu_error.is_none()))
                    && (self.version >= 7 || system.topology.is_none())
                    && system.disk.is_some() == (self.version >= 4)
                    && system.network.is_some() == (self.version >= 5)
                    && system.gpu.is_some() == (self.version >= 5) =>
            {
                system.validate(self.processors)?;
            }
            _ => return Err("System metrics do not match the snapshot version".into()),
        }
        let mut pids = HashSet::new();
        for process in &self.processes {
            if !pids.insert(process.pid) {
                return Err(format!("Duplicate PID {} in snapshot", process.pid));
            }
            if process.created.is_none()
                && (process.cpu_ticks.is_some() || process.unavailable.is_none())
            {
                return Err("Unverified process identity requires an unavailable reason".into());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryObservation {
    pub total: u64,
    pub available: u64,
}

impl MemoryObservation {
    pub fn percent(&self) -> f64 {
        (self.total - self.available) as f64 / self.total as f64 * 100.0
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LogicalCpuObservation {
    pub id: ProcessorId,
    pub percent: Option<f64>,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessorId {
    pub node: u32,
    pub number: u32,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessorCore {
    pub core: u8,
    pub class: u8,
}

impl ProcessorCore {
    pub fn validate(cores: &[Self]) -> Result<(), String> {
        let mut classes = [None; 256];
        for cpu in cores {
            if classes[cpu.core as usize]
                .replace(cpu.class)
                .is_some_and(|old| old != cpu.class)
            {
                return Err("Conflicting classes for one core".into());
            }
        }
        Ok(())
    }
}

/// Aggregate physical disk throughput, not process I/O (which includes devices and pipes).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DiskRates {
    pub read_bytes_per_second: u64,
    pub write_bytes_per_second: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reading<T> {
    Pending,
    // Disk readings in early version 4 and 5 recordings used "rates".
    #[serde(alias = "rates")]
    Value(T),
    Unavailable(String),
}

impl<T> Reading<T> {
    fn value(&self) -> Option<&T> {
        match self {
            Self::Value(value) => Some(value),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkRates {
    pub received_bytes_per_second: u64,
    pub sent_bytes_per_second: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SystemObservation {
    pub sampled_at: u64,
    pub cpu_percent: Option<f64>,
    pub cpu_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logical_cpus: Option<Vec<LogicalCpuObservation>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logical_cpu_error: Option<String>,
    /// Indexed by logical processor number on a single node in a single group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topology: Option<Reading<Vec<ProcessorCore>>>,
    pub memory: Option<MemoryObservation>,
    pub memory_error: Option<String>,
    /// Absent in recordings through version 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk: Option<Reading<DiskRates>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<Reading<NetworkRates>>,
    /// Busiest engine across all adapters, in percent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu: Option<Reading<f64>>,
}

impl SystemObservation {
    fn validate(&self, processors: u32) -> Result<(), String> {
        if let Some(Reading::Value(value)) = &self.gpu
            && !(0.0..=100.0).contains(value)
        {
            return Err("Invalid GPU utilization".into());
        }
        if self
            .cpu_percent
            .is_some_and(|p| !p.is_finite() || !(0.0..=100.0).contains(&p))
            || (self.cpu_percent.is_some() && self.cpu_error.is_some())
        {
            return Err("Invalid system CPU observation".into());
        }
        if let Some(Reading::Value(cores)) = &self.topology {
            if cores.len() != processors as usize
                || cores.len() > 64
                || self.logical_cpus.as_ref().is_none_or(|cpus| {
                    cpus.iter()
                        .any(|cpu| cpu.id.node != 0 || cpu.id.number >= processors)
                })
            {
                return Err("Invalid processor topology".into());
            }
            ProcessorCore::validate(cores)?;
        }
        if let Some(logical) = &self.logical_cpus {
            if logical.len() != processors as usize || self.logical_cpu_error.is_some() {
                return Err("Invalid logical processor count or error".into());
            }
            let mut ids = std::collections::BTreeSet::new();
            for cpu in logical {
                if !ids.insert(cpu.id)
                    || cpu
                        .percent
                        .is_some_and(|p| !p.is_finite() || !(0.0..=100.0).contains(&p))
                    || (cpu.percent.is_some() && cpu.error.is_some())
                {
                    return Err(format!("Invalid logical CPU observation: {:?}", cpu.id));
                }
            }
        }
        if self
            .memory
            .as_ref()
            .is_some_and(|m| m.total == 0 || m.available > m.total)
            || self.memory.is_some() == self.memory_error.is_some()
        {
            return Err("Invalid system memory observation".into());
        }
        Ok(())
    }
}

pub const SECOND: u64 = 10_000_000;
const HISTORY_CAPACITY: usize = 60;

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryPoint {
    pub sampled_at: u64,
    pub cpu: Option<f64>,
    pub memory: Option<f64>,
    pub disk_read: Option<u64>,
    pub disk_write: Option<u64>,
    pub received: Option<u64>,
    pub sent: Option<u64>,
    pub gpu: Option<f64>,
    pub logical_cpus: Vec<(ProcessorId, Option<f64>)>,
    pub topology: Vec<ProcessorCore>,
}

impl HistoryPoint {
    pub fn class_usage(&self, topology: &[ProcessorCore], class: u8) -> Option<f64> {
        if self.topology != topology {
            return None;
        }
        let mut total = 0.0;
        let mut count = 0;
        for (cpu, (_, value)) in topology.iter().zip(&self.logical_cpus) {
            if cpu.class == class {
                total += (*value)?;
                count += 1;
            }
        }
        (count != 0).then(|| total / f64::from(count))
    }

    pub fn logical_cpu(&self, id: ProcessorId) -> Option<f64> {
        self.logical_cpus
            .binary_search_by_key(&id, |(id, _)| *id)
            .ok()
            .and_then(|index| self.logical_cpus[index].1)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    pub latest: Option<SystemObservation>,
    pub points: VecDeque<HistoryPoint>,
    pub groups: Vec<CoreGroup>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CoreGroup {
    pub class: u8,
    pub cores: usize,
    pub threads: Vec<ProcessorId>,
}

fn core_groups(topology: &[ProcessorCore]) -> Vec<CoreGroup> {
    if !topology
        .windows(2)
        .any(|pair| pair[0].class != pair[1].class)
    {
        return Vec::new();
    }
    let mut groups = BTreeMap::new();
    let mut seen = [false; 256];
    for (number, &ProcessorCore { core, class }) in topology.iter().enumerate() {
        let group = groups.entry(class).or_insert_with(|| CoreGroup {
            class,
            cores: 0,
            threads: Vec::new(),
        });
        if !seen[core as usize] {
            seen[core as usize] = true;
            group.cores += 1;
        }
        group.threads.push(ProcessorId {
            node: 0,
            number: number as u32,
        });
    }
    groups.into_values().rev().collect()
}

impl History {
    pub fn topology(&self) -> &[ProcessorCore] {
        self.points
            .iter()
            .rev()
            .find(|p| !p.logical_cpus.is_empty())
            .map_or(&[], |p| &p.topology)
    }

    pub fn logical_ids(&self) -> impl ExactSizeIterator<Item = ProcessorId> + '_ {
        self.points
            .iter()
            .rev()
            .find(|point| !point.logical_cpus.is_empty())
            .map_or(&[][..], |point| point.logical_cpus.as_slice())
            .iter()
            .map(|(id, _)| *id)
    }

    fn push(&mut self, sample: SystemObservation) {
        let mut logical_cpus: Vec<_> = sample
            .logical_cpus
            .iter()
            .flatten()
            .map(|cpu| (cpu.id, cpu.percent))
            .collect();
        logical_cpus.sort_unstable_by_key(|(id, _)| *id);
        let disk = sample.disk.as_ref().and_then(Reading::value);
        let network = sample.network.as_ref().and_then(Reading::value);
        let point = HistoryPoint {
            sampled_at: sample.sampled_at,
            cpu: sample.cpu_percent,
            memory: sample.memory.as_ref().map(MemoryObservation::percent),
            disk_read: disk.map(|r| r.read_bytes_per_second),
            disk_write: disk.map(|r| r.write_bytes_per_second),
            received: network.map(|r| r.received_bytes_per_second),
            sent: network.map(|r| r.sent_bytes_per_second),
            gpu: sample.gpu.as_ref().and_then(Reading::value).copied(),
            logical_cpus,
            topology: sample
                .topology
                .as_ref()
                .and_then(Reading::value)
                .cloned()
                .unwrap_or_default(),
        };
        if self.points.len() == HISTORY_CAPACITY {
            self.points.pop_front();
        }
        self.points.push_back(point);
        // Keep the groups through missing samples, but not past the end of their history.
        self.groups = core_groups(self.topology());
        self.latest = Some(sample);
    }
}

/// A process instance. A PID can be reused, so its creation time is part of its identity; a
/// process whose creation time is unavailable is a new instance in every snapshot.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ProcessId {
    pub pid: u32,
    pub created: Option<u64>,
    pub observation: u64,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Process {
    pub id: ProcessId,
    /// Identifies the process's row while it exists.
    pub key: u64,
    pub parent_pid: u32,
    pub name: String,
    /// The name in lowercase, for sorting and filtering without regard to case.
    folded: Rc<str>,
    pub threads: u32,
    pub cpu_tenths: Option<u32>,
    pub working_set: Option<u64>,
    pub private_bytes: Option<u64>,
    /// Why some of the process's values could not be read.
    pub unavailable: Option<String>,
    pub counters: Counters,
}

/// Lowercases each character on its own, so that names and filters fold the same way.
fn fold(text: &str) -> String {
    if text.is_ascii() {
        text.to_ascii_lowercase()
    } else {
        text.chars().flat_map(char::to_lowercase).collect()
    }
}

/// A value in the process table or inspector.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Column {
    Name,
    Pid,
    #[default]
    Cpu,
    Threads,
    Handles,
    WorkingSet,
    PeakWorkingSet,
    Private,
}

impl Column {
    const ALL: [Self; 8] = [
        Self::Name,
        Self::Pid,
        Self::Cpu,
        Self::Threads,
        Self::Handles,
        Self::WorkingSet,
        Self::PeakWorkingSet,
        Self::Private,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Pid => "PID",
            Self::Cpu => "CPU",
            Self::Threads => "Threads",
            Self::Handles => "Handles",
            Self::WorkingSet => "Working set",
            Self::PeakWorkingSet => "Peak working set",
            Self::Private => "Private",
        }
    }

    /// The value shown and sorted for every column except `Name`.
    pub fn value(self, process: &Process) -> Option<u64> {
        let counters = &process.counters;
        match self {
            Self::Name => None,
            Self::Pid => Some(process.id.pid.into()),
            Self::Cpu => process.cpu_tenths.map(u64::from),
            Self::Threads => Some(process.threads.into()),
            Self::Handles => counters.handles.map(u64::from),
            Self::WorkingSet => process.working_set,
            Self::PeakWorkingSet => counters.peak_working_set,
            Self::Private => process.private_bytes,
        }
    }
}

/// Processes that share a name, shown as one row with their totals.
#[derive(Debug)]
pub struct Group {
    pub name: String,
    lowest_id: ProcessId,
    /// Identifies the group's row while more than one process has its name.
    pub key: u64,
    /// The members shown, in the sort order.
    pub members: Vec<Rc<Process>>,
    /// Each column's total; none for the name and PID.
    values: [Option<u64>; Column::ALL.len()],
}

impl Group {
    fn new(name: &str, key: u64, members: Vec<Rc<Process>>) -> Self {
        let values = Column::ALL.map(|column| match column {
            Column::Name | Column::Pid => None,
            _ => total(members.iter().map(|member| column.value(member))),
        });
        Self {
            name: name.to_string(),
            lowest_id: members.iter().map(|member| member.id).min().unwrap(),
            key,
            members,
            values,
        }
    }
}

/// What a row of the process table shows.
#[derive(Clone, Debug)]
pub enum Item {
    Group(Rc<Group>),
    Process(Rc<Process>),
}

impl Item {
    pub fn key(&self) -> u64 {
        match self {
            Self::Group(group) => group.key,
            Self::Process(process) => process.key,
        }
    }

    pub fn selection(&self) -> Selection {
        match self {
            Self::Group(group) => Selection::Group(group.name.clone()),
            Self::Process(process) => Selection::Process(process.id),
        }
    }

    fn is(&self, selection: &Selection) -> bool {
        match (self, selection) {
            (Self::Group(group), Selection::Group(name)) => group.name == *name,
            (Self::Process(process), Selection::Process(id)) => process.id == *id,
            _ => false,
        }
    }

    /// The value shown in a column; none for the name.
    pub fn value(&self, column: Column) -> Option<u64> {
        match self {
            Self::Group(group) => group.values[column as usize],
            Self::Process(process) => column.value(process),
        }
    }

    /// A group sorts by its lowest PID even when its members are sorted in descending order.
    fn sort_value(&self, column: Column) -> Option<u64> {
        match (self, column) {
            (Self::Group(_), Column::Pid) => Some(self.id().pid.into()),
            _ => self.value(column),
        }
    }

    fn folded(&self) -> &str {
        match self {
            Self::Group(group) => &group.members[0].folded,
            Self::Process(process) => &process.folded,
        }
    }

    /// Orders rows with equal values by the lowest process identity.
    fn id(&self) -> ProcessId {
        match self {
            Self::Group(group) => group.lowest_id,
            Self::Process(process) => process.id,
        }
    }
}

/// A row of the process table.
#[derive(Clone, Debug)]
pub struct Row {
    pub item: Item,
    /// Members of a group and children in the process tree are one level deeper.
    pub depth: usize,
    /// Whether the rows under this one are shown, or none if it has none or they cannot be
    /// hidden, as while filtering.
    pub expanded: Option<bool>,
}

/// The selected row: a process instance, or a group by name.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum Selection {
    Process(ProcessId),
    Group(String),
}

/// How the process table arranges processes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Arrangement {
    /// Processes that share a name are grouped under one row with their totals.
    #[default]
    Groups,
    /// Each process is shown under the process that started it, if that is still running.
    Tree,
    /// Each process is shown on its own row.
    Flat,
}

impl Arrangement {
    pub const ALL: [Self; 3] = [Self::Groups, Self::Tree, Self::Flat];
}

/// The sum of the known values, or None if none is known or the total overflows.
fn total(values: impl Iterator<Item = Option<u64>>) -> Option<u64> {
    let mut values = values.flatten();
    let first = values.next()?;
    values.try_fold(first, u64::checked_add)
}

struct GroupState {
    key: u64,
    expanded: bool,
}

/// The system history and processes built from validated snapshots.
pub struct Model {
    sequence: u64,
    pub history: History,
    pub processes: BTreeMap<ProcessId, Rc<Process>>,
    /// The rows of the process table, in the sort order within each level, filtered and
    /// arranged.
    pub rows: Rc<Vec<Row>>,
    pub sort: Column,
    /// Whether the sort is ascending; the default sort is CPU usage, highest first.
    pub ascending: bool,
    pub arrangement: Arrangement,
    /// The filter as typed.
    pub filter: String,
    folded_filter: String,
    /// Additional matches for the current filter, such as executable descriptions.
    additional_matches: HashSet<ProcessId>,
    pub selected: Option<Selection>,
    /// The collapsed processes of the tree; the tree starts expanded.
    collapsed: HashSet<ProcessId>,
    groups: HashMap<String, GroupState>,
    /// The sample time and CPU ticks of each process in the previous snapshot.
    previous: HashMap<ProcessId, (u64, u64)>,
    next_key: u64,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            sequence: 0,
            history: History::default(),
            processes: BTreeMap::new(),
            rows: Rc::default(),
            sort: Column::Cpu,
            ascending: false,
            arrangement: Arrangement::Groups,
            filter: String::new(),
            folded_filter: String::new(),
            additional_matches: HashSet::new(),
            selected: None,
            collapsed: HashSet::new(),
            groups: HashMap::new(),
            previous: HashMap::new(),
            next_key: 0,
        }
    }
}

impl Model {
    /// Adds a snapshot's system observation and processes. An invalid snapshot leaves the model
    /// unchanged.
    pub fn apply(&mut self, snapshot: Snapshot) -> Result<(), String> {
        snapshot.validate()?;
        if snapshot.sequence <= self.sequence {
            return Err("Snapshot sequence did not advance".into());
        }
        if let (Some(next), Some(previous)) = (&snapshot.system, &self.history.latest)
            && next.sampled_at <= previous.sampled_at
        {
            return Err("System sample time did not advance".into());
        }
        let mut next_key = self.next_key;
        let mut processes = BTreeMap::new();
        let mut counters = HashMap::new();
        for item in snapshot.processes {
            let id = ProcessId {
                pid: item.pid,
                created: item.created,
                observation: if item.created.is_some() {
                    0
                } else {
                    snapshot.sequence
                },
            };
            let mut cpu_tenths = None;
            if let Some(ticks) = item.cpu_ticks {
                if let Some(&(previous_time, previous_ticks)) = self.previous.get(&id) {
                    let elapsed = item
                        .sampled_at
                        .checked_sub(previous_time)
                        .filter(|elapsed| *elapsed > 0);
                    let (Some(elapsed), Some(delta)) = (elapsed, ticks.checked_sub(previous_ticks))
                    else {
                        return Err(format!("Invalid counter interval for PID {}", id.pid));
                    };
                    cpu_tenths = Some(
                        (delta as f64 / elapsed as f64 / f64::from(snapshot.processors) * 1000.0)
                            .round() as u32,
                    );
                }
                counters.insert(id, (item.sampled_at, ticks));
            }
            let old = self.processes.get(&id);
            let process = Process {
                id,
                key: old.map_or_else(
                    || {
                        next_key += 1;
                        next_key
                    },
                    |old| old.key,
                ),
                parent_pid: item.parent_pid,
                folded: match old {
                    Some(old) if old.name == item.name => Rc::clone(&old.folded),
                    _ => fold(&item.name).into(),
                },
                name: item.name,
                threads: item.threads,
                cpu_tenths,
                working_set: item.working_set,
                private_bytes: item.private_bytes,
                unavailable: item.unavailable,
                counters: item.counters,
            };
            let process = match old {
                Some(old) if **old == process => Rc::clone(old),
                _ => Rc::new(process),
            };
            processes.insert(id, process);
        }
        if let Some(system) = snapshot.system {
            self.history.push(*system);
        } else if snapshot.version == 1 && self.history.latest.is_some() {
            self.history = History::default();
        }
        self.sequence = snapshot.sequence;
        self.next_key = next_key;
        self.previous = counters;
        self.processes = processes;
        self.update_groups();
        self.additional_matches
            .retain(|id| self.processes.contains_key(id));
        self.collapsed.retain(|id| self.processes.contains_key(id));
        self.order();
        Ok(())
    }

    /// Sorts by `column`, reversing the order if it is already the sort column.
    pub fn sort_by(&mut self, column: Column) {
        self.ascending = if self.sort == column {
            !self.ascending
        } else {
            matches!(column, Column::Name | Column::Pid)
        };
        self.sort = column;
        self.order();
    }

    pub fn arrange(&mut self, arrangement: Arrangement) {
        self.arrangement = arrangement;
        self.order();
    }

    /// Shows the processes whose name or PID contains the text, ignoring case, and their
    /// ancestors in the process tree. Every row under a shown row is shown while filtering.
    /// Also matches alternative names, without changing executable grouping or sort order.
    pub fn set_filter_with<'a>(
        &mut self,
        text: String,
        names: impl Iterator<Item = (ProcessId, &'a str)>,
    ) {
        self.folded_filter = fold(text.trim());
        self.filter = text;
        self.additional_matches.clear();
        if !self.folded_filter.is_empty() {
            self.additional_matches.extend(
                names.filter_map(|(id, name)| {
                    fold(name).contains(&self.folded_filter).then_some(id)
                }),
            );
        }
        self.order();
    }

    /// Whether the process itself matches, rather than an ancestor shown for context.
    pub fn matches(&self, process: &Process) -> bool {
        process.folded.contains(&self.folded_filter)
            || (self.folded_filter.bytes().all(|b| b.is_ascii_digit())
                && process.id.pid.to_string().contains(&self.folded_filter))
            || self.additional_matches.contains(&process.id)
    }

    /// Reveal a window owner without changing the arrangement or unrelated branches.
    pub fn locate(&mut self, id: ProcessId) -> bool {
        let Some(process) = self.processes.get(&id) else {
            return false;
        };
        self.selected = Some(Selection::Process(id));
        if self.selected_row().is_some() {
            return true;
        }
        match self.arrangement {
            Arrangement::Groups => {
                if let Some(group) = self.groups.get_mut(&process.name) {
                    group.expanded = true;
                }
            }
            Arrangement::Tree => {
                let parents = self.parents();
                let mut current = id;
                while let Some(&parent) = parents.get(&current) {
                    self.collapsed.remove(&parent);
                    current = parent;
                }
            }
            Arrangement::Flat => {}
        }
        self.set_filter_with(String::new(), std::iter::empty());
        true
    }

    /// Shows or hides the rows under a group or a process in the tree.
    pub fn expand(&mut self, row: &Selection, open: bool) {
        match row {
            Selection::Group(name) => {
                let Some(group) = self.groups.get_mut(name) else {
                    return;
                };
                group.expanded = open;
            }
            Selection::Process(id) if open => _ = self.collapsed.remove(id),
            Selection::Process(id) => _ = self.collapsed.insert(*id),
        }
        self.order();
    }

    fn compare(&self, a: &Item, b: &Item) -> std::cmp::Ordering {
        let ascending = self.ascending;
        match self.sort {
            Column::Name => {
                let order = a.folded().cmp(b.folded());
                if ascending { order } else { order.reverse() }
            }
            column => compare(a.sort_value(column), b.sort_value(column), ascending),
        }
        .then_with(|| a.id().cmp(&b.id()))
    }

    /// Each process's parent, by identity.
    fn parents(&self) -> HashMap<ProcessId, ProcessId> {
        let by_pid: HashMap<_, _> = self.processes.keys().map(|id| (id.pid, *id)).collect();
        self.processes
            .values()
            .filter_map(|process| Some((process.id, parent(&by_pid, process)?)))
            .collect()
    }

    /// A group keeps its key and expansion while its name is shared, whatever is shown.
    fn update_groups(&mut self) {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for process in self.processes.values() {
            *counts.entry(&process.name).or_default() += 1;
        }
        counts.retain(|_, count| *count > 1);
        // Keep existing groups, leaving only new ones in counts.
        self.groups
            .retain(|name, _| counts.remove(name.as_str()).is_some());
        for name in counts.into_keys() {
            self.next_key += 1;
            self.groups.insert(
                name.to_string(),
                GroupState {
                    key: self.next_key,
                    expanded: false,
                },
            );
        }
    }

    /// Filters, sorts, and arranges the processes into rows. The selection stays on a shown row
    /// while what it selected exists: a process hidden under a collapsed row, including a group
    /// that just formed, selects that row, and a group that is not shown selects its first shown
    /// process. A filter hides the selection without clearing it. A group's last member takes
    /// its selection even when hidden.
    fn order(&mut self) {
        let filtering = !self.folded_filter.is_empty();
        let parents = if self.arrangement == Arrangement::Tree {
            self.parents()
        } else {
            HashMap::new()
        };
        let matches = self.processes.values().filter(|p| self.matches(p));
        let mut items: Vec<_> = if filtering && self.arrangement == Arrangement::Tree {
            let mut included = HashSet::new();
            for process in matches {
                let mut id = process.id;
                while included.insert(id)
                    && let Some(parent) = parents.get(&id)
                {
                    id = *parent;
                }
            }
            included
                .into_iter()
                .map(|id| Item::Process(Rc::clone(&self.processes[&id])))
                .collect()
        } else {
            matches.cloned().map(Item::Process).collect()
        };
        items.sort_by(|a, b| self.compare(a, b));

        let mut rows = Vec::with_capacity(items.len());
        match self.arrangement {
            Arrangement::Flat => rows.extend(items.into_iter().map(|item| Row {
                item,
                depth: 0,
                expanded: None,
            })),
            Arrangement::Groups => {
                let mut names: HashMap<_, Vec<_>> = HashMap::new();
                items.retain(|item| {
                    let Item::Process(process) = item else {
                        unreachable!()
                    };
                    let Some((name, _)) = self.groups.get_key_value(&process.name) else {
                        return true;
                    };
                    names.entry(name).or_default().push(Rc::clone(process));
                    false
                });
                // Filtering can leave just one visible member of a group.
                for (name, members) in names {
                    items.push(match &members[..] {
                        [process] => Item::Process(Rc::clone(process)),
                        _ => Item::Group(Rc::new(Group::new(name, self.groups[name].key, members))),
                    });
                }
                items.sort_by(|a, b| self.compare(a, b));
                for item in items {
                    let Item::Group(group) = &item else {
                        rows.push(Row {
                            item,
                            depth: 0,
                            expanded: None,
                        });
                        continue;
                    };
                    let group = Rc::clone(group);
                    let open = filtering || self.groups[&group.name].expanded;
                    rows.push(Row {
                        item,
                        depth: 0,
                        expanded: (!filtering).then_some(open),
                    });
                    if open {
                        rows.extend(group.members.iter().map(|member| Row {
                            item: Item::Process(Rc::clone(member)),
                            depth: 1,
                            expanded: None,
                        }));
                    }
                }
            }
            Arrangement::Tree => {
                let mut children: HashMap<Option<ProcessId>, Vec<Item>> = HashMap::new();
                for item in items {
                    let parent = parents.get(&item.id()).copied();
                    children.entry(parent).or_default().push(item);
                }
                let mut pending: Vec<_> = children
                    .remove(&None)
                    .unwrap_or_default()
                    .into_iter()
                    .rev()
                    .map(|item| (item, 0))
                    .collect();
                while let Some((item, depth)) = pending.pop() {
                    let id = item.id();
                    let mut expanded = None;
                    if let Some(under) = children.remove(&Some(id)) {
                        let open = filtering || !self.collapsed.contains(&id);
                        expanded = (!filtering).then_some(open);
                        if open {
                            pending.extend(under.into_iter().rev().map(|item| (item, depth + 1)));
                        }
                    }
                    rows.push(Row {
                        item,
                        depth,
                        expanded,
                    });
                }
            }
        }

        self.rows = Rc::new(rows);
        self.selected = self.reconcile_selection(&parents, filtering);
    }

    fn reconcile_selection(
        &self,
        parents: &HashMap<ProcessId, ProcessId>,
        filtering: bool,
    ) -> Option<Selection> {
        let process = match self.selected.as_ref()? {
            Selection::Process(id) => self.processes.get(id)?,
            Selection::Group(name) => {
                // The group precedes its members. In other arrangements take the first shown
                // member, or follow a hidden member to its collapsed parent.
                if let Some(row) = self.rows.iter().find(|row| match &row.item {
                    Item::Group(group) => group.name == *name,
                    Item::Process(process) => process.name == *name,
                }) {
                    return Some(row.item.selection());
                }
                if filtering && self.groups.contains_key(name) {
                    return self.selected.clone();
                }
                self.processes.values().find(|p| p.name == *name)?
            }
        };
        if filtering {
            return Some(Selection::Process(process.id));
        }
        if self.arrangement == Arrangement::Groups
            && self
                .groups
                .get(&process.name)
                .is_some_and(|group| !group.expanded)
        {
            return Some(Selection::Group(process.name.clone()));
        }

        // Only the tree has parents. Of the collapsed ancestors, only the outermost is shown.
        let mut selected = process.id;
        let mut id = process.id;
        while let Some(&parent) = parents.get(&id) {
            if self.collapsed.contains(&parent) {
                selected = parent;
            }
            id = parent;
        }
        Some(Selection::Process(selected))
    }

    /// The row of the selection, if it is shown.
    pub fn selected_row(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.rows.iter().position(|row| row.item.is(selected))
    }
}

/// The process that started this one, if it is still running. A parent PID that was reused, or
/// whose process has no verified creation time, is not evidence of ancestry.
fn parent(by_pid: &HashMap<u32, ProcessId>, process: &Process) -> Option<ProcessId> {
    if process.parent_pid == 0 {
        return None;
    }
    let parent = *by_pid.get(&process.parent_pid)?;
    (parent.created? < process.id.created? && parent.pid != process.id.pid).then_some(parent)
}

/// Orders known values in the given direction, with unknown values last either way.
fn compare<T: Ord>(a: Option<T>, b: Option<T>, ascending: bool) -> std::cmp::Ordering {
    match (a, b) {
        (Some(a), Some(b)) if ascending => a.cmp(&b),
        (Some(a), Some(b)) => b.cmp(&a),
        (a, b) => b.is_some().cmp(&a.is_some()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::demo;

    #[test]
    fn group_keys_and_expansion_follow_snapshots_not_search_results() {
        let mut model = Model::default();
        model.apply(demo(1, 8)).unwrap();
        let key = group(&model, "msedge.exe").0.key;
        model.expand(&Selection::Group("msedge.exe".into()), true);
        model.set_filter_with("104".into(), std::iter::empty());
        let member = id(&model, 104);
        assert!(model.rows.iter().any(|row| {
            row.item.is(&Selection::Process(member)) && row.depth == 0 && row.expanded.is_none()
        }));
        model.arrange(Arrangement::Flat);
        model.apply(demo(2, 8)).unwrap();
        model.sort_by(Column::Name);
        model.set_filter_with(String::new(), std::iter::empty());
        model.arrange(Arrangement::Groups);
        let (edge, expanded) = group(&model, "msedge.exe");
        assert_eq!((edge.key, expanded), (key, Some(true)));

        // An expand message queued before the group disappeared cannot open a later group.
        let mut next = demo(3, 8);
        next.processes.retain(|p| p.name != "msedge.exe");
        model.apply(next).unwrap();
        model.expand(&Selection::Group("msedge.exe".into()), true);
        model.apply(demo(4, 8)).unwrap();
        let (edge, expanded) = group(&model, "msedge.exe");
        assert_ne!(edge.key, key);
        assert_eq!(expanded, Some(false));
    }

    #[test]
    fn history_keeps_the_last_sixty_observations_at_any_sample_rate() {
        let mut history = History::default();
        let mut sample = *demo(1, 8).system.unwrap();
        for tick in 1..=120 {
            sample.sampled_at = tick * SECOND / 10;
            sample.cpu_percent = Some(25.0);
            history.push(sample.clone());
        }
        assert_eq!(history.points.len(), 60);
        assert_eq!(history.points.front().unwrap().sampled_at, 61 * SECOND / 10);
        sample.sampled_at += 90 * SECOND;
        sample.cpu_percent = None;
        sample.cpu_error = Some("Counter unavailable".into());
        history.push(sample);
        assert_eq!(history.points.back().unwrap().cpu, None);
        assert_eq!(history.points.len(), 60);
        assert_eq!(history.points.front().unwrap().sampled_at, 62 * SECOND / 10);
    }

    #[test]
    fn missing_counters_keep_the_groups_but_a_new_topology_starts_a_new_average() {
        let mut model = Model::default();
        model.apply(demo(2, 24)).unwrap();
        let mut missing = demo(3, 24);
        let sample = missing.system.as_mut().unwrap();
        sample.logical_cpus = None;
        sample.topology = None;
        sample.logical_cpu_error = Some("Unavailable".into());
        model.apply(missing).unwrap();
        assert_eq!(model.history.groups.len(), 2);
        assert_eq!(
            model.history.points[1].class_usage(model.history.topology(), 3),
            None
        );

        let mut changed = demo(4, 24);
        let Some(Reading::Value(cores)) = &mut changed.system.as_mut().unwrap().topology else {
            unreachable!()
        };
        cores[16].class = 3;
        model.apply(changed).unwrap();
        let history = &model.history;
        assert_eq!(history.groups[0].threads.len(), 17);
        assert_eq!(history.points[0].class_usage(history.topology(), 3), None);
        assert!(
            history.points[2]
                .class_usage(history.topology(), 3)
                .is_some()
        );

        let mut unknown = demo(5, 24);
        unknown.system.as_mut().unwrap().topology = Some(Reading::Unavailable("Unknown".into()));
        model.apply(unknown).unwrap();
        assert!(model.history.groups.is_empty());
        assert_eq!(model.history.logical_ids().len(), 24);
        model.apply(demo(6, 24)).unwrap();
        assert_eq!(model.history.groups[0].threads.len(), 16);
    }

    #[test]
    fn logical_history_preserves_identity_gaps_and_topology_changes() {
        let first = ProcessorId { node: 0, number: 0 };
        let second = ProcessorId { node: 0, number: 4 };
        let added = ProcessorId {
            node: 2,
            number: 127,
        };
        let mut model = Model::default();
        let mut frame = demo(2, 8);
        let cpus = frame
            .system
            .as_mut()
            .unwrap()
            .logical_cpus
            .as_mut()
            .unwrap();
        cpus[0].percent = Some(10.0);
        cpus[4].percent = Some(90.0);
        cpus.reverse();
        model.apply(frame).unwrap();
        let point = model.history.points.back().unwrap();
        assert_eq!(point.logical_cpu(first), Some(10.0));
        assert_eq!(point.logical_cpu(second), Some(90.0));
        assert_eq!(point.logical_cpu(added), None);

        let mut frame = demo(3, 8);
        let cpus = frame
            .system
            .as_mut()
            .unwrap()
            .logical_cpus
            .as_mut()
            .unwrap();
        cpus[0].percent = None;
        cpus[0].error = Some("Counter unavailable".into());
        model.apply(frame).unwrap();
        let point = model.history.points.back().unwrap();
        assert_eq!(point.logical_cpu(first), None);
        assert!(point.logical_cpu(second).is_some());

        let mut frame = demo(4, 8);
        let system = frame.system.as_mut().unwrap();
        system.logical_cpus = None;
        system.logical_cpu_error = Some("Collection failed".into());
        model.apply(frame).unwrap();
        assert_eq!(model.history.logical_ids().len(), 8);
        assert_eq!(
            model.history.points.back().unwrap().logical_cpu(second),
            None
        );

        let mut frame = demo(5, 8);
        frame.processors = 2;
        frame.system.as_mut().unwrap().logical_cpus = Some(vec![
            LogicalCpuObservation {
                id: added,
                percent: None,
                error: None,
            },
            LogicalCpuObservation {
                id: second,
                percent: Some(50.0),
                error: None,
            },
        ]);
        model.apply(frame).unwrap();
        assert_eq!(
            model.history.logical_ids().collect::<Vec<_>>(),
            [second, added]
        );
        assert_eq!(
            model.history.points.front().unwrap().logical_cpu(added),
            None
        );
    }

    #[test]
    fn invalid_samples_leave_history_unchanged() {
        let mut model = Model::default();
        model.apply(demo(1, 8)).unwrap();
        let history = model.history.clone();
        for case in 0..7 {
            let mut frame = demo(2, 8);
            let system = frame.system.as_mut().unwrap();
            let cpus = system.logical_cpus.as_mut().unwrap();
            match case {
                0 => cpus[1].id = cpus[0].id,
                1 => {
                    cpus.pop();
                }
                2 => cpus[0].percent = Some(f64::NAN),
                3 => cpus[0].error = Some("Cannot also have a value".into()),
                4 => system.sampled_at = SECOND,
                5 => system.cpu_percent = Some(f64::NAN),
                6 => {
                    let memory = system.memory.as_mut().unwrap();
                    memory.available = memory.total + 1;
                }
                _ => unreachable!(),
            }
            assert!(model.apply(frame).is_err());
            assert_eq!(history, model.history);
        }
        assert!(model.apply(demo(1, 8)).is_err());
        model.apply(demo(2, 8)).unwrap();
        assert_eq!(model.history.points.len(), 2);
    }

    /// The processes in the order shown, with the members of collapsed groups in place.
    fn flat(model: &Model) -> Vec<Rc<Process>> {
        let mut processes = Vec::new();
        for row in model.rows.iter() {
            match &row.item {
                Item::Group(group) if row.expanded == Some(false) => {
                    processes.extend(group.members.iter().cloned());
                }
                Item::Group(_) => {}
                Item::Process(process) => processes.push(Rc::clone(process)),
            }
        }
        processes
    }

    /// Whether each row is ordered after the previous row at its level under the same parent,
    /// with unknown values last.
    fn ordered(model: &Model, column: Column, ascending: bool) -> bool {
        let rows = &model.rows;
        (0..rows.len()).all(|i| {
            let next = rows[i + 1..]
                .iter()
                .find(|row| row.depth <= rows[i].depth)
                .filter(|row| row.depth == rows[i].depth);
            next.is_none_or(|next| {
                let (a, b) = (
                    rows[i].item.sort_value(column),
                    next.item.sort_value(column),
                );
                compare(a, b, ascending) != std::cmp::Ordering::Greater
            })
        })
    }

    fn group(model: &Model, name: &str) -> (Rc<Group>, Option<bool>) {
        model
            .rows
            .iter()
            .find_map(|row| match &row.item {
                Item::Group(group) if group.name == name => Some((Rc::clone(group), row.expanded)),
                _ => None,
            })
            .unwrap()
    }

    fn row_of(model: &Model, pid: u32) -> Option<&Row> {
        model
            .rows
            .iter()
            .find(|row| matches!(&row.item, Item::Process(p) if p.id.pid == pid))
    }

    fn id(model: &Model, pid: u32) -> ProcessId {
        *model.processes.keys().find(|id| id.pid == pid).unwrap()
    }

    #[test]
    fn processes_sort_by_cpu_and_keep_keys_and_selection_by_instance() {
        let mut model = Model::default();
        model.apply(demo(1, 8)).unwrap();
        // Without a previous sample there is no CPU usage, so processes are in identity order.
        assert!(flat(&model).iter().all(|p| p.cpu_tenths.is_none()));
        assert!(flat(&model).is_sorted_by_key(|p| p.id));
        let kept = flat(&model)[12].id;
        let reused = id(&model, 100 + 245 * 4);
        model.selected = Some(Selection::Process(kept));
        let keys: HashMap<_, _> = model
            .rows
            .iter()
            .map(|row| (row.item.selection(), row.item.key()))
            .collect();

        let mut orders = HashSet::new();
        for sequence in 2..=12 {
            model.apply(demo(sequence, 8)).unwrap();
            assert!(ordered(&model, Column::Cpu, false));
            orders.insert(flat(&model).iter().map(|p| p.id).collect::<Vec<_>>());
            assert_eq!(model.selected, Some(Selection::Process(kept)));
            let row = &model.rows[model.selected_row().unwrap()];
            assert_eq!(row.item.selection(), Selection::Process(kept));
            for row in model.rows.iter() {
                if let Some(key) = keys.get(&row.item.selection()) {
                    assert_eq!(*key, row.item.key());
                }
            }
        }
        // The order changed between samples.
        assert!(orders.len() > 5);
        // The restarted process has the same PID but a new creation time, identity, and key.
        let restarted = flat(&model)
            .into_iter()
            .find(|p| p.id.pid == reused.pid)
            .unwrap();
        assert_ne!(restarted.id, reused);
        assert!(keys.values().all(|key| *key != restarted.key));
        // A selected process that exits is no longer selected.
        model.selected = Some(Selection::Process(restarted.id));
        let mut gone = demo(13, 8);
        gone.processes.retain(|p| p.pid != reused.pid);
        model.apply(gone).unwrap();
        assert_eq!(model.selected, None);
    }

    #[test]
    fn overflowing_group_total_is_unavailable() {
        let mut frame = demo(1, 8);
        frame.processes.truncate(2);
        frame.processes[0].working_set = Some(u64::MAX);
        frame.processes[1].working_set = Some(1);
        let mut model = Model::default();
        model.apply(frame).unwrap();
        let row = Item::Group(group(&model, "msedge.exe").0);
        assert_eq!(row.value(Column::WorkingSet), None);
        assert!(row.value(Column::Threads).is_some());
    }

    #[test]
    fn processes_that_share_a_name_are_grouped_with_their_totals() {
        let mut model = Model::default();
        model.apply(demo(1, 8)).unwrap();
        model.apply(demo(2, 8)).unwrap();
        let (edge, expanded) = group(&model, "msedge.exe");
        assert_eq!(expanded, Some(false));
        assert_eq!(edge.members.len(), 6);
        let edge_row = Item::Group(Rc::clone(&edge));
        let sum = |column: Column| {
            edge.members
                .iter()
                .map(|member| column.value(member).unwrap())
                .sum::<u64>()
        };
        for column in [
            Column::Cpu,
            Column::WorkingSet,
            Column::Private,
            Column::Handles,
        ] {
            assert_eq!(edge_row.value(column), Some(sum(column)));
        }
        assert_eq!(edge_row.value(Column::Pid), None);
        assert_eq!(group(&model, "svchost.exe").0.members.len(), 3);
        // Nine processes collapse into two group rows.
        assert_eq!(model.rows.len(), flat(&model).len() - 7);

        // Expanding shows the members after the group, in the sort order.
        let edge_selection = Selection::Group("msedge.exe".into());
        model.expand(&edge_selection, true);
        let at = model
            .rows
            .iter()
            .position(|row| row.item.key() == edge.key)
            .unwrap();
        assert_eq!(model.rows[at].expanded, Some(true));
        let members: Vec<_> = model.rows[at + 1..at + 7]
            .iter()
            .map(|row| match (&row.item, row.depth) {
                (Item::Process(process), 1) => process.cpu_tenths,
                _ => panic!(),
            })
            .collect();
        assert!(members.is_sorted_by(|a, b| a >= b));
        assert_eq!(model.rows[at + 7].depth, 0);
        assert!(ordered(&model, Column::Cpu, false));

        // The group keeps its key and expansion across samples; collapsing it with a member
        // selected selects the group.
        let member = model.rows[at + 3].item.selection();
        model.selected = Some(member.clone());
        model.apply(demo(3, 8)).unwrap();
        let (again, expanded) = group(&model, "msedge.exe");
        assert_eq!((again.key, expanded), (edge.key, Some(true)));
        assert_eq!(model.selected, Some(member));
        model.expand(&edge_selection, false);
        assert_eq!(model.selected, Some(edge_selection.clone()));
        assert_eq!(model.rows.len(), flat(&model).len() - 7);

        // A group whose other members exit becomes a process row, which takes its selection.
        let mut next = demo(4, 8);
        next.processes
            .retain(|p| p.name != "msedge.exe" || p.pid == 100);
        model.apply(next).unwrap();
        assert!(
            model
                .rows
                .iter()
                .all(|row| !matches!(&row.item, Item::Group(group) if group.name == "msedge.exe"))
        );
        assert_eq!(model.selected, Some(Selection::Process(id(&model, 100))));
        assert!(model.selected_row().is_some());

        // A selected process that gains a peer is hidden in a new collapsed group, which takes
        // the selection; expanding the group does not move it back.
        let mut next = demo(5, 8);
        next.processes
            .retain(|p| p.name != "msedge.exe" || p.pid == 100);
        let mut peer = next
            .processes
            .iter()
            .find(|p| p.pid == 100)
            .unwrap()
            .clone();
        peer.pid = 99_999;
        next.processes.push(peer);
        model.apply(next).unwrap();
        assert_eq!(model.selected, Some(edge_selection));
        assert_eq!(
            model.rows[model.selected_row().unwrap()].expanded,
            Some(false)
        );
    }

    #[test]
    fn a_renamed_member_sorts_separately_from_the_group_by_name_and_pid() {
        let mut model = Model::default();
        model.apply(demo(1, 8)).unwrap();
        let mut next = demo(2, 8);
        next.processes[1].name = "Browser.exe".into();
        model.apply(next).unwrap();

        model.sort_by(Column::Name);
        assert!(model.rows[0].item.is(&Selection::Process(id(&model, 104))));

        // The group contains PIDs 100 and 108-120, so it follows 104 in descending order.
        model.sort_by(Column::Pid);
        model.sort_by(Column::Pid);
        let last = &model.rows[model.rows.len() - 2..];
        assert!(last[0].item.is(&Selection::Process(id(&model, 104))));
        assert!(last[1].item.is(&Selection::Group("msedge.exe".into())));
    }

    #[test]
    fn sorting_reverses_the_sort_column_and_keeps_unknown_values_last() {
        let mut model = Model::default();
        model.apply(demo(1, 8)).unwrap();
        let mut next = demo(2, 8);
        next.processes[0].name = "beta.exe".into();
        next.processes[1].name = "Alpha.exe".into();
        next.processes[20].working_set = None;
        let unknown = next.processes[20].pid;
        model.apply(next).unwrap();
        let pids = |model: &Model| flat(model).iter().map(|p| p.id.pid).collect::<Vec<_>>();
        let name = |row: &Row| match &row.item {
            Item::Group(group) => group.name.clone(),
            Item::Process(process) => process.name.clone(),
        };

        // A new column starts in its natural direction and reorders without a new sample.
        model.sort_by(Column::Name);
        assert!(model.ascending);
        assert_eq!(name(&model.rows[0]), "Alpha.exe");
        assert_eq!(name(&model.rows[1]), "beta.exe");
        model.sort_by(Column::Name);
        assert!(!model.ascending);
        assert_eq!(name(model.rows.last().unwrap()), "Alpha.exe");

        model.sort_by(Column::WorkingSet);
        assert!(!model.ascending);
        assert!(ordered(&model, Column::WorkingSet, false));
        assert_eq!(*pids(&model).last().unwrap(), unknown);
        model.sort_by(Column::WorkingSet);
        assert!(model.ascending);
        assert!(ordered(&model, Column::WorkingSet, true));
        assert_eq!(*pids(&model).last().unwrap(), unknown);

        model.sort_by(Column::Pid);
        assert!(model.ascending);
        assert!(pids(&model).is_sorted());

        // Every column sorts, including ones not shown.
        model.sort_by(Column::Handles);
        assert!(!model.ascending);
        assert!(ordered(&model, Column::Handles, false));

        // The sort holds across samples.
        model.apply(demo(3, 8)).unwrap();
        assert_eq!(model.sort, Column::Handles);
        assert!(ordered(&model, Column::Handles, false));
    }

    #[test]
    fn the_tree_nests_children_under_verified_parents() {
        let mut model = Model::default();
        model.sort_by(Column::Pid);
        model.arrange(Arrangement::Tree);
        let mut frame = demo(1, 8);
        // A parent PID reused by a later process, and a parent without a creation time, are not
        // ancestry.
        let later = frame.processes.iter_mut().find(|p| p.pid == 104).unwrap();
        later.created = Some(5_000);
        let unverified = frame.processes.iter_mut().find(|p| p.pid == 108).unwrap();
        unverified.created = None;
        unverified.cpu_ticks = None;
        unverified.unavailable = Some("Access denied".into());
        model.apply(frame).unwrap();

        // 100 started 104 to 116, but 104's children, 120 to 132, predate it, so they are roots.
        // 108 has no creation time, so it is neither a verified child nor a verified parent,
        // and its children, 136 to 148, are roots. 112 started 152 to 164, 152 started 312 to
        // 324, and 312 started 952 to 964.
        let depth = |model: &Model, pid| row_of(model, pid).map(|row| (row.depth, row.expanded));
        assert_eq!(depth(&model, 100), Some((0, Some(true))));
        assert_eq!(depth(&model, 104), Some((1, None)));
        assert_eq!(depth(&model, 108), Some((0, None)));
        assert_eq!(depth(&model, 112), Some((1, Some(true))));
        assert_eq!(depth(&model, 120), Some((0, Some(true))));
        assert_eq!(depth(&model, 136), Some((0, Some(true))));
        assert_eq!(depth(&model, 148), Some((0, Some(true))));
        assert_eq!(depth(&model, 312), Some((3, Some(true))));
        assert_eq!(depth(&model, 952), Some((4, None)));
        assert!(ordered(&model, Column::Pid, true));
        assert_eq!(model.rows.len(), model.processes.len());

        // Collapsing a process hides its descendants and takes a hidden selection.
        let descendants = model
            .rows
            .iter()
            .skip(1)
            .take_while(|row| row.depth > 0)
            .count();
        model.selected = Some(Selection::Process(id(&model, 952)));
        let root = Selection::Process(id(&model, 100));
        model.expand(&root, false);
        assert_eq!(model.rows.len(), model.processes.len() - descendants);
        assert_eq!(model.rows[0].expanded, Some(false));
        assert_eq!(model.selected, Some(root.clone()));
        model.expand(&root, true);
        assert_eq!(model.selected, Some(root));
        assert_eq!(model.rows.len(), model.processes.len());
    }

    #[test]
    fn filtering_shows_matches_with_their_ancestors_and_keeps_hidden_selections() {
        let mut model = Model::default();
        model.apply(demo(1, 8)).unwrap();
        model.arrange(Arrangement::Tree);
        let target = 100 + 4 * 21;
        let hidden = id(&model, 100 + 4 * 30);
        model.selected = Some(Selection::Process(hidden));
        model.set_filter_with(" WORKER-021 ".into(), std::iter::empty());
        // 21 was started by 5, which was started by 1, which was started by 0.
        let pids: Vec<_> = flat(&model).iter().map(|p| p.id.pid).collect();
        assert_eq!(pids, [100, 104, 120, target]);
        assert!(model.rows.iter().all(|row| row.expanded.is_none()));
        assert_eq!(model.rows.last().unwrap().depth, 3);
        assert_eq!(model.selected, Some(Selection::Process(hidden)));
        assert_eq!(model.selected_row(), None);

        // A filter matches PIDs; grouping shows each matching member under its group.
        model.arrange(Arrangement::Groups);
        model.set_filter_with("10".into(), std::iter::empty());
        let pids: Vec<_> = flat(&model).iter().map(|p| p.id.pid).collect();
        assert!(
            flat(&model)
                .iter()
                .all(|p| p.name.contains("10") || p.id.pid.to_string().contains("10"))
        );
        assert!(pids.contains(&100) && !pids.contains(&112));
        let (edge, expanded) = group(&model, "msedge.exe");
        assert_eq!((edge.members.len(), expanded), (3, None));
        // The totals are of the members shown: 100, 104, and 108 have 1, 2, and 3 threads.
        assert_eq!(Item::Group(edge).value(Column::Threads), Some(6));

        model.set_filter_with(String::new(), std::iter::empty());
        assert_eq!(group(&model, "msedge.exe").1, Some(false));
        assert_eq!(model.selected, Some(Selection::Process(hidden)));
        assert!(model.selected_row().is_some());
    }

    #[test]
    fn a_filtered_group_follows_its_last_member_but_not_a_reused_pid() {
        let mut model = Model::default();
        model.apply(demo(1, 8)).unwrap();
        let survivor = id(&model, 100);
        let group = Selection::Group("msedge.exe".into());
        model.selected = Some(group.clone());
        model.set_filter_with("worker-021".into(), std::iter::empty());
        assert_eq!(model.selected, Some(group));

        let mut next = demo(2, 8);
        next.processes
            .retain(|p| p.name != "msedge.exe" || p.pid == 100);
        model.apply(next).unwrap();
        assert_eq!(model.selected, Some(Selection::Process(survivor)));
        assert_eq!(model.selected_row(), None);

        let mut next = demo(3, 8);
        for process in &mut next.processes {
            if process.name == "msedge.exe" {
                process.created = Some(9000 + u64::from(process.pid));
            }
        }
        model.apply(next).unwrap();
        model.set_filter_with(String::new(), std::iter::empty());
        assert_eq!(model.selected, None);
    }

    #[test]
    fn the_outermost_collapsed_parent_takes_the_selection() {
        let mut model = Model::default();
        model.apply(demo(1, 8)).unwrap();
        model.arrange(Arrangement::Tree);
        let root = Selection::Process(id(&model, 100));
        model.expand(&Selection::Process(id(&model, 104)), false);
        model.expand(&root, false);
        model.set_filter_with("worker-021".into(), std::iter::empty());
        let child = Selection::Process(id(&model, 184));
        model.selected = Some(child.clone());
        model.sort_by(Column::Pid);
        assert_eq!(model.selected, Some(child));
        model.set_filter_with(String::new(), std::iter::empty());
        assert_eq!(model.selected, Some(root));
    }

    #[test]
    fn changing_the_arrangement_keeps_the_selection_on_a_shown_row() {
        let mut model = Model::default();
        model.apply(demo(1, 8)).unwrap();
        model.selected = Some(Selection::Group("msedge.exe".into()));
        model.sort_by(Column::Pid);
        // Without groups, a group selects its first shown process.
        model.arrange(Arrangement::Flat);
        assert_eq!(model.selected, Some(Selection::Process(id(&model, 100))));
        assert!(model.rows.iter().all(|row| row.depth == 0));
        // A process hidden in a collapsed group selects the group.
        model.selected = Some(Selection::Process(id(&model, 104)));
        model.arrange(Arrangement::Groups);
        assert_eq!(model.selected, Some(Selection::Group("msedge.exe".into())));
        // A group whose members are all under a collapsed process selects that process.
        model.arrange(Arrangement::Tree);
        model.expand(&Selection::Process(id(&model, 100)), false);
        model.selected = Some(Selection::Group("svchost.exe".into()));
        model.arrange(Arrangement::Tree);
        assert_eq!(model.selected, Some(Selection::Process(id(&model, 100))));
    }
}
