use crate::model::{
    Counters, DiskRates, LogicalCpuObservation, MemoryObservation, NetworkRates, Observation,
    ProcessorCore, ProcessorId, Reading, SECOND, Snapshot, SystemObservation,
};
use crate::system::Sampler;

#[derive(Default)]
pub struct Options {
    /// Synthetic data for this many logical processors.
    pub demo: Option<u32>,
    /// Stops sampling after this many snapshots.
    pub frames: Option<u64>,
}

enum Input {
    Live(Box<Sampler>),
    Demo { sequence: u64, processors: u32 },
}

pub struct Source {
    input: Input,
    remaining: Option<u64>,
}

impl Source {
    pub fn new(options: &Options) -> Self {
        let input = if let Some(processors) = options.demo {
            Input::Demo {
                sequence: 0,
                processors,
            }
        } else {
            Input::Live(Box::new(Sampler::new()))
        };
        Self {
            input,
            remaining: options.frames,
        }
    }

    /// For an unbounded live view, show processes before opening system counters.
    pub fn first_snapshot(&mut self) -> Result<Option<Snapshot>, String> {
        if let Input::Live(sampler) = &mut self.input
            && self.remaining.is_none()
        {
            let snapshot = sampler.process_snapshot().map_err(|e| e.to_string())?;
            return Ok(Some(snapshot));
        }
        self.next_snapshot()
    }

    /// Returns the next snapshot, or `None` at the frame limit.
    pub fn next_snapshot(&mut self) -> Result<Option<Snapshot>, String> {
        if let Some(remaining) = &mut self.remaining {
            if *remaining == 0 {
                return Ok(None);
            }
            *remaining -= 1;
        }
        let snapshot = match &mut self.input {
            Input::Live(sampler) => sampler.snapshot().map_err(|e| e.to_string())?,
            Input::Demo {
                sequence,
                processors,
            } => {
                *sequence += 1;
                demo(*sequence, *processors)
            }
        };
        Ok(Some(snapshot))
    }
}

/// A synthetic snapshot one second after the previous one, with `processors` logical processors
/// in groups of 64 and 256 processes. Process CPU usage varies, so the order by CPU changes in
/// every snapshot, and the last 16 processes exit and start again. The first six processes share
/// a name, and so do the next three. Each process after the first was started by an earlier one,
/// four to a parent. The 24-thread demo models eight SMT performance cores and eight
/// single-threaded efficiency cores.
pub fn demo(sequence: u64, processors: u32) -> Snapshot {
    let phase = sequence as f64 / 4.0;
    let processes = (0..256u32)
        .filter(|index| *index < 240 || !(sequence / 5 + u64::from(*index)).is_multiple_of(3))
        .map(|index| {
            let generation = if index >= 240 { sequence / 10 } else { 0 };
            let pid = u64::from(index);
            // Each interval adds at least 220,000 ticks, so the counter never decreases.
            let ticks = sequence * (1_100_000 + (pid % 8) * 100_000)
                + (sequence * 7 + pid * 13) % 23 * 40_000;
            Observation {
                pid: index * 4 + 100,
                parent_pid: if index == 0 {
                    0
                } else {
                    (index - 1) / 4 * 4 + 100
                },
                created: Some(1000 + pid + generation * 10_000),
                name: match index {
                    0..6 => "msedge.exe".into(),
                    6..9 => "svchost.exe".into(),
                    _ => format!("worker-{index:03}.exe"),
                },
                threads: 1 + index % 8,
                sampled_at: sequence * SECOND,
                cpu_ticks: Some(ticks),
                io_bytes: Some(sequence * (pid + 1) * 1024),
                working_set: Some((20 + (pid * 7 + sequence) % 400) * 1_048_576),
                private_bytes: Some((30 + pid * 3) * 1_048_576),
                unavailable: None,
                counters: Counters {
                    session: Some(u32::from(index != 0)),
                    priority: Some(8),
                    handles: Some(50 + index * 5),
                    peak_working_set: Some((420 + pid * 7) * 1_048_576),
                    virtual_size: Some((2048 + pid * 16) * 1_048_576),
                    paged_pool: Some((64 + pid) * 1024),
                    nonpaged_pool: Some((8 + pid % 16) * 1024),
                },
            }
        })
        .collect();
    let topology = (processors == 24).then(|| {
        Reading::Value(
            (0..24)
                .map(|i| {
                    if i < 16 {
                        ProcessorCore {
                            core: i / 2,
                            class: 3,
                        }
                    } else {
                        ProcessorCore { core: i, class: 0 }
                    }
                })
                .collect(),
        )
    });
    let usage = |index| {
        if processors == 24 {
            let wave = (phase + f64::from(index) * 0.15).sin();
            if index < 16 {
                55.0 + wave * 35.0
            } else {
                22.0 + wave * 18.0
            }
        } else {
            10.0 + ((phase + f64::from(index)).sin() + 1.0) * 40.0
        }
    };
    Snapshot {
        sequence,
        processors,
        processes,
        system: Some(Box::new(SystemObservation {
            sampled_at: sequence * SECOND,
            cpu_percent: (sequence > 1).then(|| {
                if processors == 24 {
                    (0..processors).map(usage).sum::<f64>() / f64::from(processors)
                } else {
                    15.0 + (phase.sin() + 1.0) * 25.0
                }
            }),
            cpu_error: None,
            logical_cpus: Some(
                (0..processors)
                    .map(|index| LogicalCpuObservation {
                        id: ProcessorId {
                            node: index / 64,
                            number: index % 64,
                        },
                        percent: (sequence > 1).then(|| usage(index)),
                        error: None,
                    })
                    .collect(),
            ),
            logical_cpu_error: None,
            topology,
            memory: Some(MemoryObservation {
                total: 32 * 1024 * 1024 * 1024,
                available: (12 * 1024 + (sequence * 37) % 4096) * 1024 * 1024,
            }),
            memory_error: None,
            network: if sequence == 1 {
                Reading::Pending
            } else {
                Reading::Value(NetworkRates {
                    received_bytes_per_second: (sequence * 17 % 256) * 8192,
                    sent_bytes_per_second: (sequence * 7 % 128) * 1024,
                })
            },
            gpu: if sequence == 1 {
                Reading::Pending
            } else {
                Reading::Value((sequence * 13 % 100) as f64)
            },
            disk: if sequence == 1 {
                Reading::Pending
            } else {
                Reading::Value(DiskRates {
                    read_bytes_per_second: (sequence * 37 % 256) * 131_072,
                    write_bytes_per_second: (sequence * 11 % 128) * 65_536,
                })
            },
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;

    #[test]
    fn live_preview_does_not_consume_a_bounded_run() {
        let mut live = Source::new(&Options::default());
        let preview = live.first_snapshot().unwrap().unwrap();
        assert!(!preview.processes.is_empty());
        assert!(preview.system.is_none());

        let mut bounded = Source::new(&Options {
            frames: Some(1),
            ..Default::default()
        });
        assert!(bounded.first_snapshot().unwrap().unwrap().system.is_some());
        assert!(bounded.next_snapshot().unwrap().is_none());
    }

    #[test]
    fn bounded_demo_matches_the_same_workload_across_processor_groups() {
        let mut source = Source::new(&Options {
            demo: Some(128),
            frames: Some(15),
        });
        let mut sampled = Model::default();
        let mut direct = Model::default();
        for sequence in 1..=15 {
            let frame = if sequence == 1 {
                source.first_snapshot()
            } else {
                source.next_snapshot()
            }
            .unwrap()
            .unwrap();
            assert_eq!(frame.sequence, sequence);
            sampled.apply(frame).unwrap();
            direct.apply(demo(sequence, 128)).unwrap();
            assert_eq!(sampled.history, direct.history);
            assert_eq!(sampled.processes, direct.processes);
        }
        assert!(source.next_snapshot().unwrap().is_none());
    }

    #[test]
    fn topology_follows_logical_ids_and_rejects_ambiguous_owners() {
        let mut frame = demo(2, 24);
        frame
            .system
            .as_mut()
            .unwrap()
            .logical_cpus
            .as_mut()
            .unwrap()
            .reverse();
        let mut model = Model::default();
        model.apply(frame.clone()).unwrap();
        let cores = model.history.topology();
        assert_eq!(cores[0], ProcessorCore { core: 0, class: 3 });
        assert_eq!(cores[16], ProcessorCore { core: 16, class: 0 });
        let point = model.history.points.back().unwrap();
        let expected = point.logical_cpus[..16]
            .iter()
            .map(|cpu| cpu.1.unwrap())
            .sum::<f64>()
            / 16.0;
        assert_eq!(point.class_usage(cores, 3), Some(expected));
        let system = frame.system.as_mut().unwrap();
        system.logical_cpus.as_mut().unwrap()[0].id.node = 1;
        assert!(frame.validate().is_err());
        let mut unknown = demo(3, 24);
        unknown.system.as_mut().unwrap().topology = None;
        model.apply(unknown).unwrap();
        assert!(model.history.topology().is_empty());
    }

    #[test]
    fn process_only_updates_preserve_the_last_system_sample_at_its_original_time() {
        let mut model = Model::default();
        model.apply(demo(2, 8)).unwrap();
        let previous = model.history.clone();
        let mut frame = demo(3, 8);
        frame.system = None;
        frame.processes.pop();
        let count = frame.processes.len();
        model.apply(frame).unwrap();
        assert_eq!(model.processes.len(), count);
        assert_eq!(model.history, previous);
        model.apply(demo(4, 8)).unwrap();
        assert_eq!(model.history.points.len(), 2);
    }

    #[test]
    fn invalid_gpu_readings_do_not_replace_the_last_sample() {
        let mut model = Model::default();
        model.apply(demo(1, 8)).unwrap();
        let previous = model.history.clone();
        let mut frame = demo(2, 8);
        frame.system.as_mut().unwrap().gpu = Reading::Value(101.0);
        assert!(model.apply(frame).is_err());
        assert_eq!(model.history, previous);
    }

    #[test]
    fn aggregate_cpu_does_not_imply_logical_readings() {
        let mut frame = demo(2, 8);
        frame.system.as_mut().unwrap().logical_cpus = None;
        let mut model = Model::default();
        model.apply(frame).unwrap();
        assert!(model.history.points.back().unwrap().cpu.is_some());
        assert_eq!(model.history.logical_ids().len(), 0);
    }

    #[test]
    fn zero_processors_is_not_an_empty_success() {
        let mut sample = demo(1, 8);
        sample.processors = 0;
        assert!(Model::default().apply(sample).is_err());
    }
}
