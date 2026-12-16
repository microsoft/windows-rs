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
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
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
    pub system: Option<SystemObservation>,
}

impl Snapshot {
    pub fn validate(&self) -> Result<(), String> {
        if !matches!(self.version, 1..=3) || self.processors == 0 || self.sequence == 0 {
            return Err("Invalid snapshot version, sequence, or processor count".into());
        }
        match (self.version, &self.system) {
            (1, None) => {}
            (2, Some(system))
                if system.logical_cpus.is_none() && system.logical_cpu_error.is_none() =>
            {
                system.validate(self.processors)?;
            }
            (3, Some(system)) => system.validate(self.processors)?,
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

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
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
    pub memory: Option<MemoryObservation>,
    pub memory_error: Option<String>,
}

impl SystemObservation {
    fn validate(&self, processors: u32) -> Result<(), String> {
        if self
            .cpu_percent
            .is_some_and(|p| !p.is_finite() || !(0.0..=100.0).contains(&p))
            || (self.cpu_percent.is_some() && self.cpu_error.is_some())
        {
            return Err("Invalid system CPU observation".into());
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
pub const HISTORY_SECONDS: u64 = 60;

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryPoint {
    pub sampled_at: u64,
    pub cpu: Option<f64>,
    pub memory: Option<f64>,
    pub logical_cpus: Vec<(ProcessorId, Option<f64>)>,
}

impl HistoryPoint {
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
}

impl History {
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
        let point = HistoryPoint {
            sampled_at: sample.sampled_at,
            cpu: sample.cpu_percent,
            memory: sample.memory.as_ref().map(MemoryObservation::percent),
            logical_cpus,
        };
        // Keep the latest observation in each second, including unavailable values.
        if self
            .points
            .back()
            .is_some_and(|p| p.sampled_at / SECOND == point.sampled_at / SECOND)
        {
            self.points.pop_back();
        }
        while self
            .points
            .front()
            .is_some_and(|p| point.sampled_at - p.sampled_at > HISTORY_SECONDS * SECOND)
        {
            self.points.pop_front();
        }
        self.points.push_back(point);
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

#[derive(Debug, PartialEq)]
pub struct Process {
    pub id: ProcessId,
    /// Identifies the process's row while it exists.
    pub key: u64,
    pub name: String,
    pub cpu_tenths: Option<u32>,
    pub working_set: Option<u64>,
    pub private_bytes: Option<u64>,
}

/// Processes that share a name, shown as one row with their totals.
#[derive(Debug)]
pub struct Group {
    pub name: String,
    /// Identifies the group's row while it has more than one member.
    pub key: u64,
    /// The members in the sort order.
    pub members: Vec<Rc<Process>>,
    pub cpu_tenths: Option<u32>,
    pub working_set: Option<u64>,
    pub private_bytes: Option<u64>,
}

/// A row of the process table.
#[derive(Clone, Debug)]
pub enum Row {
    /// A group, and whether its members are shown after it.
    Group(Rc<Group>, bool),
    /// A process, and whether it is a member of the group before it.
    Process(Rc<Process>, bool),
}

impl Row {
    pub fn key(&self) -> u64 {
        match self {
            Self::Group(group, _) => group.key,
            Self::Process(process, _) => process.key,
        }
    }

    fn sort_key(&self) -> SortKey<'_> {
        match self {
            Self::Group(group, _) => SortKey::group(group),
            Self::Process(process, _) => SortKey::process(process),
        }
    }

    pub fn selection(&self) -> Selection {
        match self {
            Self::Group(group, _) => Selection::Group(group.name.clone()),
            Self::Process(process, _) => Selection::Process(process.id),
        }
    }
}

/// The selected row: a process instance, or a group by name.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum Selection {
    Process(ProcessId),
    Group(String),
}

/// The values a row is sorted by.
struct SortKey<'a> {
    name: &'a str,
    pid: u32,
    cpu_tenths: Option<u32>,
    working_set: Option<u64>,
    private_bytes: Option<u64>,
    /// Orders rows with equal values.
    id: ProcessId,
}

impl<'a> SortKey<'a> {
    fn process(process: &'a Process) -> Self {
        Self {
            name: &process.name,
            pid: process.id.pid,
            cpu_tenths: process.cpu_tenths,
            working_set: process.working_set,
            private_bytes: process.private_bytes,
            id: process.id,
        }
    }

    /// A group sorts by its totals, and by its first member's PID.
    fn group(group: &'a Group) -> Self {
        let first = group.members.iter().min_by_key(|member| member.id).unwrap();
        Self {
            name: &group.name,
            pid: first.id.pid,
            cpu_tenths: group.cpu_tenths,
            working_set: group.working_set,
            private_bytes: group.private_bytes,
            id: first.id,
        }
    }
}

/// The sum of the known values, or None if none is known.
fn total<T: std::iter::Sum<T>>(values: impl Iterator<Item = Option<T>>) -> Option<T> {
    let mut values = values.flatten().peekable();
    values.peek()?;
    Some(values.sum())
}

/// A column the processes can be sorted by.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SortColumn {
    Name,
    Pid,
    #[default]
    Cpu,
    WorkingSet,
    Private,
}

impl SortColumn {
    /// The columns in the order the table shows them.
    pub const ALL: [Self; 5] = [
        Self::Name,
        Self::Pid,
        Self::Cpu,
        Self::WorkingSet,
        Self::Private,
    ];

    /// Resource columns sort largest first; identity columns sort ascending.
    fn descending_first(self) -> bool {
        matches!(self, Self::Cpu | Self::WorkingSet | Self::Private)
    }
}

/// The system history and processes built from validated snapshots.
#[derive(Default)]
pub struct Model {
    sequence: u64,
    pub history: Rc<History>,
    pub processes: BTreeMap<ProcessId, Rc<Process>>,
    /// The rows of the process table in the sort order: processes with unique names, and groups
    /// of processes that share one, each followed by its members if it is expanded.
    pub rows: Rc<Vec<Row>>,
    pub sort: SortColumn,
    /// Whether the sort is ascending; the default sort is CPU usage, highest first.
    pub ascending: bool,
    pub selected: Option<Selection>,
    /// The names of the expanded groups.
    expanded: HashSet<String>,
    /// The key of each group's row, by name.
    groups: HashMap<String, u64>,
    /// The sample time and CPU ticks of each process in the previous snapshot.
    previous: HashMap<ProcessId, (u64, u64)>,
    next_key: u64,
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
                name: item.name,
                cpu_tenths,
                working_set: item.working_set,
                private_bytes: item.private_bytes,
            };
            let process = match old {
                Some(old) if **old == process => Rc::clone(old),
                _ => Rc::new(process),
            };
            processes.insert(id, process);
        }
        if let Some(system) = snapshot.system {
            Rc::make_mut(&mut self.history).push(system);
        } else if self.history.latest.is_some() {
            self.history = Rc::default();
        }
        self.sequence = snapshot.sequence;
        self.next_key = next_key;
        self.previous = counters;
        self.processes = processes;
        self.order();
        Ok(())
    }

    /// Sorts by `column`, reversing the order if it is already the sort column.
    pub fn sort_by(&mut self, column: SortColumn) {
        self.ascending = if self.sort == column {
            !self.ascending
        } else {
            !column.descending_first()
        };
        self.sort = column;
        self.order();
    }

    /// Shows or hides the members of the group with this name. Collapsing a group that holds
    /// the selected process selects the group.
    pub fn expand(&mut self, name: &str, open: bool) {
        if open {
            self.expanded.insert(name.to_string());
        } else {
            self.expanded.remove(name);
        }
        self.order();
    }

    fn compare(&self, a: &SortKey, b: &SortKey) -> std::cmp::Ordering {
        let ascending = self.ascending;
        match self.sort {
            SortColumn::Name => {
                let order = a
                    .name
                    .chars()
                    .flat_map(char::to_lowercase)
                    .cmp(b.name.chars().flat_map(char::to_lowercase));
                if ascending { order } else { order.reverse() }
            }
            SortColumn::Pid => compare(Some(a.pid), Some(b.pid), ascending),
            SortColumn::Cpu => compare(a.cpu_tenths, b.cpu_tenths, ascending),
            SortColumn::WorkingSet => compare(a.working_set, b.working_set, ascending),
            SortColumn::Private => compare(a.private_bytes, b.private_bytes, ascending),
        }
        .then_with(|| a.id.cmp(&b.id))
    }

    /// Groups processes by name, sorts the groups and the remaining processes together and the
    /// members of each group, and drops the expansion of groups that are gone. The selection
    /// stays on a shown row while what it selected exists: a process hidden in a collapsed group,
    /// including one that just formed, selects the group, and a group reduced to one process
    /// selects that process.
    fn order(&mut self) {
        let mut names: BTreeMap<&str, Vec<Rc<Process>>> = BTreeMap::new();
        for process in self.processes.values() {
            names
                .entry(&process.name)
                .or_default()
                .push(Rc::clone(process));
        }
        let mut next_key = self.next_key;
        let mut groups = HashMap::new();
        let mut top = Vec::new();
        for (name, mut members) in names {
            if let [process] = &members[..] {
                top.push(Row::Process(Rc::clone(process), false));
                continue;
            }
            members.sort_by(|a, b| self.compare(&SortKey::process(a), &SortKey::process(b)));
            let key = self.groups.get(name).copied().unwrap_or_else(|| {
                next_key += 1;
                next_key
            });
            groups.insert(name.to_string(), key);
            let group = Group {
                name: name.to_string(),
                key,
                cpu_tenths: total(members.iter().map(|member| member.cpu_tenths)),
                working_set: total(members.iter().map(|member| member.working_set)),
                private_bytes: total(members.iter().map(|member| member.private_bytes)),
                members,
            };
            top.push(Row::Group(Rc::new(group), self.expanded.contains(name)));
        }
        top.sort_by(|a, b| self.compare(&a.sort_key(), &b.sort_key()));
        let mut rows = Vec::with_capacity(self.processes.len() + groups.len());
        for row in top {
            let members = match &row {
                Row::Group(group, true) => Some(Rc::clone(group)),
                _ => None,
            };
            rows.push(row);
            if let Some(group) = members {
                let members = group.members.iter();
                rows.extend(members.map(|member| Row::Process(Rc::clone(member), true)));
            }
        }
        self.next_key = next_key;
        self.expanded.retain(|name| groups.contains_key(name));
        self.selected = match self.selected.take() {
            Some(Selection::Process(id)) => self.processes.get(&id).map(|process| {
                if groups.contains_key(&process.name) && !self.expanded.contains(&process.name) {
                    Selection::Group(process.name.clone())
                } else {
                    Selection::Process(id)
                }
            }),
            Some(Selection::Group(name)) if groups.contains_key(&name) => {
                Some(Selection::Group(name))
            }
            Some(Selection::Group(name)) => self
                .processes
                .values()
                .find(|process| process.name == name)
                .map(|process| Selection::Process(process.id)),
            None => None,
        };
        self.groups = groups;
        self.rows = Rc::new(rows);
    }

    /// The row of the selection, if it is shown.
    pub fn selected_row(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.rows.iter().position(|row| match (row, selected) {
            (Row::Group(group, _), Selection::Group(name)) => group.name == *name,
            (Row::Process(process, _), Selection::Process(id)) => process.id == *id,
            _ => false,
        })
    }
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
    fn history_retains_one_observation_per_second_for_sixty_seconds() {
        let mut history = History::default();
        let mut sample = demo(1, 8).system.unwrap();
        for tick in 1..=1800 {
            sample.sampled_at = tick * SECOND / 10;
            sample.cpu_percent = Some(25.0);
            history.push(sample.clone());
            assert!(history.points.len() <= HISTORY_SECONDS as usize + 1);
        }
        assert!(history.points.front().unwrap().sampled_at >= 120 * SECOND);
        sample.sampled_at += SECOND / 10;
        sample.cpu_percent = None;
        sample.cpu_error = Some("Counter unavailable".into());
        history.push(sample);
        assert_eq!(history.points.back().unwrap().cpu, None);
        assert_eq!(
            history.points.back().unwrap().sampled_at,
            180 * SECOND + SECOND / 10
        );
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
        let history = Rc::clone(&model.history);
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
            assert!(Rc::ptr_eq(&history, &model.history));
        }
        assert!(model.apply(demo(1, 8)).is_err());
        model.apply(demo(2, 8)).unwrap();
        assert_eq!(model.history.points.len(), 2);
    }

    /// The processes in the order shown with every group expanded.
    fn flat(model: &Model) -> Vec<Rc<Process>> {
        let mut processes = Vec::new();
        for row in model.rows.iter() {
            match row {
                Row::Group(group, false) => processes.extend(group.members.iter().cloned()),
                Row::Group(_, true) => {}
                Row::Process(process, _) => processes.push(Rc::clone(process)),
            }
        }
        processes
    }

    /// The rows shown at the top level and within each expanded group.
    fn levels(model: &Model) -> Vec<Vec<&Row>> {
        let mut levels = vec![Vec::new()];
        for row in model.rows.iter() {
            if let Row::Process(_, true) = row {
                levels.last_mut().unwrap().push(row);
            } else {
                levels[0].push(row);
                if let Row::Group(_, true) = row {
                    levels.push(Vec::new());
                }
            }
        }
        levels
    }

    /// Whether each level is ordered by a value, with unknown values last.
    fn ordered<T: Ord>(
        model: &Model,
        value: impl Fn(&SortKey) -> Option<T>,
        ascending: bool,
    ) -> bool {
        levels(model).iter().all(|level| {
            level.windows(2).all(|w| {
                let (a, b) = (value(&w[0].sort_key()), value(&w[1].sort_key()));
                compare(a, b, ascending) != std::cmp::Ordering::Greater
            })
        })
    }

    #[test]
    fn processes_sort_by_cpu_and_keep_keys_and_selection_by_instance() {
        let mut model = Model::default();
        model.apply(demo(1, 8)).unwrap();
        // Without a previous sample there is no CPU usage, so processes are in identity order.
        assert!(flat(&model).iter().all(|p| p.cpu_tenths.is_none()));
        assert!(flat(&model).is_sorted_by_key(|p| p.id));
        let kept = flat(&model)[12].id;
        let reused = flat(&model)
            .iter()
            .find(|p| p.id.pid == 100 + 245 * 4)
            .unwrap()
            .id;
        model.selected = Some(Selection::Process(kept));
        let keys: HashMap<_, _> = model
            .rows
            .iter()
            .map(|row| (row.selection(), row.key()))
            .collect();

        let mut orders = HashSet::new();
        for sequence in 2..=12 {
            model.apply(demo(sequence, 8)).unwrap();
            assert!(ordered(&model, |key| key.cpu_tenths, false));
            orders.insert(flat(&model).iter().map(|p| p.id).collect::<Vec<_>>());
            assert_eq!(model.selected, Some(Selection::Process(kept)));
            let row = &model.rows[model.selected_row().unwrap()];
            assert_eq!(row.selection(), Selection::Process(kept));
            for row in model.rows.iter() {
                if let Some(key) = keys.get(&row.selection()) {
                    assert_eq!(*key, row.key());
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
    fn processes_that_share_a_name_are_grouped_with_their_totals() {
        let mut model = Model::default();
        model.apply(demo(1, 8)).unwrap();
        model.apply(demo(2, 8)).unwrap();
        let group = |model: &Model, name: &str| {
            model
                .rows
                .iter()
                .find_map(|row| match row {
                    Row::Group(group, expanded) if group.name == name => {
                        Some((Rc::clone(group), *expanded))
                    }
                    _ => None,
                })
                .unwrap()
        };
        let (edge, expanded) = group(&model, "msedge.exe");
        assert!(!expanded);
        assert_eq!(edge.members.len(), 6);
        let sum = |value: fn(&Process) -> Option<u64>| {
            edge.members
                .iter()
                .map(|member| value(member).unwrap())
                .sum::<u64>()
        };
        assert_eq!(edge.working_set, Some(sum(|p| p.working_set)));
        assert_eq!(edge.private_bytes, Some(sum(|p| p.private_bytes)));
        assert_eq!(
            edge.cpu_tenths,
            Some(edge.members.iter().map(|p| p.cpu_tenths.unwrap()).sum())
        );
        assert_eq!(group(&model, "svchost.exe").0.members.len(), 3);
        // Nine processes collapse into two group rows.
        assert_eq!(model.rows.len(), flat(&model).len() - 7);

        // Expanding shows the members after the group, in the sort order.
        model.expand("msedge.exe", true);
        let at = model
            .rows
            .iter()
            .position(|row| row.key() == edge.key)
            .unwrap();
        let members: Vec<_> = model.rows[at + 1..at + 7]
            .iter()
            .map(|row| match row {
                Row::Process(process, true) => process.cpu_tenths,
                _ => panic!(),
            })
            .collect();
        assert!(members.is_sorted_by(|a, b| a >= b));
        assert!(!matches!(model.rows[at + 7], Row::Process(_, true)));
        assert!(ordered(&model, |key| key.cpu_tenths, false));

        // The group keeps its key and expansion across samples; collapsing it with a member
        // selected selects the group.
        let member = model.rows[at + 3].selection();
        model.selected = Some(member.clone());
        model.apply(demo(3, 8)).unwrap();
        let (again, expanded) = group(&model, "msedge.exe");
        assert_eq!((again.key, expanded), (edge.key, true));
        assert_eq!(model.selected, Some(member));
        model.expand("msedge.exe", false);
        assert_eq!(model.selected, Some(Selection::Group("msedge.exe".into())));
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
                .all(|row| !matches!(row, Row::Group(group, _) if group.name == "msedge.exe"))
        );
        let survivor = flat(&model)
            .into_iter()
            .find(|p| p.name == "msedge.exe")
            .unwrap();
        assert_eq!(model.selected, Some(Selection::Process(survivor.id)));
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
        assert_eq!(model.selected, Some(Selection::Group("msedge.exe".into())));
        assert!(matches!(
            model.rows[model.selected_row().unwrap()],
            Row::Group(_, false)
        ));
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
        let name = |row: &Row| row.sort_key().name.to_string();

        // A new column starts in its natural direction and reorders without a new sample.
        model.sort_by(SortColumn::Name);
        assert!(model.ascending);
        assert_eq!(name(&model.rows[0]), "Alpha.exe");
        assert_eq!(name(&model.rows[1]), "beta.exe");
        model.sort_by(SortColumn::Name);
        assert!(!model.ascending);
        assert_eq!(name(model.rows.last().unwrap()), "Alpha.exe");

        model.sort_by(SortColumn::WorkingSet);
        assert!(!model.ascending);
        assert!(ordered(&model, |key| key.working_set, false));
        assert_eq!(*pids(&model).last().unwrap(), unknown);
        model.sort_by(SortColumn::WorkingSet);
        assert!(model.ascending);
        assert!(ordered(&model, |key| key.working_set, true));
        assert_eq!(*pids(&model).last().unwrap(), unknown);

        model.sort_by(SortColumn::Pid);
        assert!(model.ascending);
        assert!(pids(&model).is_sorted());

        // The sort holds across samples.
        model.apply(demo(3, 8)).unwrap();
        assert_eq!(model.sort, SortColumn::Pid);
        assert!(pids(&model).is_sorted());
    }
}
