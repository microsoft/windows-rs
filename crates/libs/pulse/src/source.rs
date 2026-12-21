use crate::model::{
    Counters, DiskRates, LogicalCpuObservation, MemoryObservation, NetworkRates, Observation,
    ProcessorCore, ProcessorId, Reading, SECOND, Snapshot, SystemObservation,
};
use crate::system::Sampler;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Write};

#[derive(Default)]
pub struct Options {
    /// Synthetic data for this many logical processors.
    pub demo: Option<u32>,
    pub replay: Option<String>,
    pub record: Option<String>,
    /// Stops sampling after this many snapshots.
    pub frames: Option<u64>,
}

enum Input {
    Live(Box<Sampler>),
    Replay(BufReader<File>),
    Demo { sequence: u64, processors: u32 },
}

/// Produces snapshots from the live system, a recording, or a synthetic demo, optionally
/// recording each one.
pub struct Source {
    input: Input,
    recording: Option<BufWriter<File>>,
    remaining: Option<u64>,
}

impl Source {
    pub fn open(options: &Options) -> Result<Self, String> {
        let input = if let Some(path) = &options.replay {
            Input::Replay(BufReader::new(File::open(path).map_err(|e| e.to_string())?))
        } else if let Some(processors) = options.demo {
            Input::Demo {
                sequence: 0,
                processors,
            }
        } else {
            Input::Live(Box::new(Sampler::new()))
        };
        let recording = options
            .record
            .as_ref()
            .map(|path| {
                OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path)
                    .map(BufWriter::new)
            })
            .transpose()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            input,
            recording,
            remaining: options.frames,
        })
    }

    /// For an unbounded live view, show processes before opening system counters. Recordings
    /// and bounded runs keep their usual first frame.
    pub fn first_snapshot(&mut self) -> Result<Option<Snapshot>, String> {
        if let Input::Live(sampler) = &mut self.input
            && self.recording.is_none()
            && self.remaining.is_none()
        {
            let snapshot = sampler.process_snapshot().map_err(|e| e.to_string())?;
            snapshot.validate()?;
            return Ok(Some(snapshot));
        }
        self.next_snapshot()
    }

    /// Returns the next snapshot, or `None` at the end of a recording or frame limit.
    pub fn next_snapshot(&mut self) -> Result<Option<Snapshot>, String> {
        if let Some(remaining) = &mut self.remaining {
            if *remaining == 0 {
                return Ok(None);
            }
            *remaining -= 1;
        }
        let snapshot = match &mut self.input {
            Input::Live(sampler) => sampler.snapshot().map_err(|e| e.to_string())?,
            Input::Replay(reader) => return replay(reader, self.recording.as_mut()),
            Input::Demo {
                sequence,
                processors,
            } => {
                *sequence += 1;
                demo(*sequence, *processors)
            }
        };
        snapshot.validate()?;
        if let Some(recording) = &mut self.recording {
            serde_json::to_writer(&mut *recording, &snapshot).map_err(|e| e.to_string())?;
            recording.write_all(b"\n").map_err(|e| e.to_string())?;
            recording.flush().map_err(|e| e.to_string())?;
        }
        Ok(Some(snapshot))
    }
}

fn replay(
    reader: &mut impl BufRead,
    recording: Option<&mut impl Write>,
) -> Result<Option<Snapshot>, String> {
    let mut line = String::new();
    if reader.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
        return Ok(None);
    }
    let snapshot: Snapshot = serde_json::from_str(&line).map_err(|e| e.to_string())?;
    snapshot.validate()?;
    // Keep the original encoding, including the disk "rates" tag in versions 4 and 5.
    if let Some(recording) = recording {
        writeln!(recording, "{}", line.trim_end()).map_err(|e| e.to_string())?;
        recording.flush().map_err(|e| e.to_string())?;
    }
    Ok(Some(snapshot))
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
        version: 7,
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
            network: Some(if sequence == 1 {
                Reading::Pending
            } else {
                Reading::Value(NetworkRates {
                    received_bytes_per_second: (sequence * 17 % 256) * 8192,
                    sent_bytes_per_second: (sequence * 7 % 128) * 1024,
                })
            }),
            gpu: Some(if sequence == 1 {
                Reading::Pending
            } else {
                Reading::Value((sequence * 13 % 100) as f64)
            }),
            disk: Some(if sequence == 1 {
                Reading::Pending
            } else {
                Reading::Value(DiskRates {
                    read_bytes_per_second: (sequence * 37 % 256) * 131_072,
                    write_bytes_per_second: (sequence * 11 % 128) * 65_536,
                })
            }),
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;

    fn read_snapshot(reader: &mut impl BufRead) -> Result<Option<Snapshot>, String> {
        replay(reader, None::<&mut Vec<u8>>)
    }

    #[test]
    fn live_preview_does_not_consume_a_bounded_run() {
        let mut live = Source::open(&Options::default()).unwrap();
        let preview = live.first_snapshot().unwrap().unwrap();
        assert!(!preview.processes.is_empty());
        assert!(preview.system.is_none());

        let mut bounded = Source::open(&Options {
            frames: Some(1),
            ..Default::default()
        })
        .unwrap();
        assert!(bounded.first_snapshot().unwrap().unwrap().system.is_some());
        assert!(bounded.next_snapshot().unwrap().is_none());
    }

    #[test]
    fn rerecording_preserves_legacy_disk_rates() {
        for version in [4, 5] {
            let mut frame = demo(2, 8);
            frame.version = version;
            let system = frame.system.as_mut().unwrap();
            if version == 4 {
                system.network = None;
                system.gpu = None;
            }
            let mut value = serde_json::to_value(&frame).unwrap();
            let disk = &mut value["system"]["disk"];
            *disk = serde_json::json!({"rates": disk["value"]});
            let line = format!("{value}\n");
            let mut recorded = Vec::new();
            let snapshot = replay(&mut line.as_bytes(), Some(&mut recorded))
                .unwrap()
                .unwrap();
            assert_eq!(snapshot.system.unwrap().disk, frame.system.unwrap().disk);
            assert_eq!(recorded, line.as_bytes());
        }
    }

    #[test]
    fn replay_uses_the_recorded_topology_and_rejects_ambiguous_owners() {
        let mut frame = demo(2, 24);
        frame
            .system
            .as_mut()
            .unwrap()
            .logical_cpus
            .as_mut()
            .unwrap()
            .reverse();
        let bytes = serde_json::to_vec(&frame).unwrap();
        let mut model = Model::default();
        model
            .apply(read_snapshot(&mut &bytes[..]).unwrap().unwrap())
            .unwrap();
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
        frame.version = 6;
        assert!(frame.validate().is_err());
        frame.version = 7;
        let system = frame.system.as_mut().unwrap();
        system.logical_cpus.as_mut().unwrap()[0].id.node = 1;
        assert!(frame.validate().is_err());
        let mut legacy = demo(3, 24);
        legacy.version = 6;
        legacy.system.as_mut().unwrap().topology = None;
        model.apply(legacy).unwrap();
        assert!(model.history.topology().is_empty());
    }

    #[test]
    fn replay_round_trip_preserves_data_and_end_of_stream() {
        let mut bytes = Vec::new();
        for sequence in 1..=15 {
            serde_json::to_writer(&mut bytes, &demo(sequence, 128)).unwrap();
            bytes.push(b'\n');
        }
        let mut reader = &bytes[..];
        let mut replayed = Model::default();
        let mut direct = Model::default();
        for sequence in 1..=15 {
            let frame = read_snapshot(&mut reader).unwrap().unwrap();
            assert_eq!(frame.sequence, sequence);
            replayed.apply(frame).unwrap();
            direct.apply(demo(sequence, 128)).unwrap();
            assert_eq!(replayed.history, direct.history);
        }
        assert!(read_snapshot(&mut reader).unwrap().is_none());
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
        let bytes = serde_json::to_vec(&frame).unwrap();
        model
            .apply(read_snapshot(&mut &bytes[..]).unwrap().unwrap())
            .unwrap();
        assert_eq!(model.processes.len(), count);
        assert_eq!(model.history, previous);
        frame.version = 5;
        assert!(frame.validate().is_err());
        model.apply(demo(4, 8)).unwrap();
        assert_eq!(model.history.points.len(), 2);
    }

    #[test]
    fn disk_readings_require_version_four_and_survive_replay() {
        let mut frame = demo(2, 8);
        frame.system.as_mut().unwrap().gpu = Some(Reading::Value(101.0));
        assert!(frame.validate().is_err());
        frame.system.as_mut().unwrap().gpu = None;
        assert!(frame.validate().is_err());
        frame.version = 4;
        assert!(frame.validate().is_err());
        frame.system.as_mut().unwrap().network = None;
        let disk = frame.system.as_ref().unwrap().disk.clone().unwrap();
        let bytes = serde_json::to_vec(&frame).unwrap();
        let replay = read_snapshot(&mut &bytes[..]).unwrap().unwrap();
        assert_eq!(replay.system.unwrap().disk, Some(disk));
        frame.version = 3;
        assert!(frame.validate().is_err());
        frame.system.as_mut().unwrap().disk = None;
        let bytes = serde_json::to_vec(&frame).unwrap();
        let replay = read_snapshot(&mut &bytes[..]).unwrap().unwrap();
        assert!(replay.system.unwrap().disk.is_none());
        frame.version = 4;
        assert!(frame.validate().is_err());
    }

    #[test]
    fn version_two_replays_without_invented_logical_data() {
        let mut value = serde_json::to_value(demo(2, 8)).unwrap();
        value["version"] = 2.into();
        value["system"].as_object_mut().unwrap().remove("network");
        value["system"].as_object_mut().unwrap().remove("gpu");
        value["system"].as_object_mut().unwrap().remove("disk");
        value["system"]
            .as_object_mut()
            .unwrap()
            .remove("logical_cpus");
        let bytes = serde_json::to_vec(&value).unwrap();
        let frame = read_snapshot(&mut &bytes[..]).unwrap().unwrap();
        let mut model = Model::default();
        model.apply(frame).unwrap();
        assert!(model.history.points.back().unwrap().cpu.is_some());
        assert_eq!(model.history.logical_ids().len(), 0);
    }

    #[test]
    fn malformed_replay_is_not_an_empty_success() {
        assert!(read_snapshot(&mut &b"{broken\n"[..]).is_err());
        let mut sample = demo(1, 8);
        sample.processors = 0;
        let bytes = serde_json::to_vec(&sample).unwrap();
        assert!(read_snapshot(&mut &bytes[..]).is_err());
    }
}
