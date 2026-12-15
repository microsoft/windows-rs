use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};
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

/// The system history built from validated snapshots.
#[derive(Default)]
pub struct Model {
    sequence: u64,
    pub history: Rc<History>,
}

impl Model {
    /// Adds a snapshot's system observation. An invalid snapshot leaves the model unchanged.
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
        if let Some(system) = snapshot.system {
            Rc::make_mut(&mut self.history).push(system);
        } else if self.history.latest.is_some() {
            self.history = Rc::default();
        }
        self.sequence = snapshot.sequence;
        Ok(())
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
}
