use crate::Options;
use crate::model::{
    Counters, LogicalCpuObservation, MemoryObservation, Observation, ProcessorId, SECOND, Snapshot,
    SystemObservation,
};
use crate::system::Sampler;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Write};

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

    /// Returns the next snapshot, or `None` at the end of a recording or frame limit.
    pub fn next(&mut self) -> Result<Option<Snapshot>, String> {
        if let Some(remaining) = &mut self.remaining {
            if *remaining == 0 {
                return Ok(None);
            }
            *remaining -= 1;
        }
        let snapshot = match &mut self.input {
            Input::Live(sampler) => Some(sampler.snapshot().map_err(|e| e.to_string())?),
            Input::Replay(reader) => read_snapshot(reader)?,
            Input::Demo {
                sequence,
                processors,
            } => {
                *sequence += 1;
                Some(demo(*sequence, *processors))
            }
        };
        if let Some(snapshot) = &snapshot {
            snapshot.validate()?;
            if let Some(recording) = &mut self.recording {
                serde_json::to_writer(&mut *recording, snapshot).map_err(|e| e.to_string())?;
                recording.write_all(b"\n").map_err(|e| e.to_string())?;
                recording.flush().map_err(|e| e.to_string())?;
            }
        }
        Ok(snapshot)
    }
}

fn read_snapshot(reader: &mut impl BufRead) -> Result<Option<Snapshot>, String> {
    let mut line = String::new();
    if reader.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
        return Ok(None);
    }
    let snapshot: Snapshot = serde_json::from_str(&line).map_err(|e| e.to_string())?;
    snapshot.validate()?;
    Ok(Some(snapshot))
}

/// A synthetic snapshot one second after the previous one, with `processors` logical processors
/// in groups of 64 and 256 processes. Process CPU usage varies, so the order by CPU changes in
/// every snapshot, and the last 16 processes exit and start again. The first six processes share
/// a name, and so do the next three. Each process after the first was started by an earlier one,
/// four to a parent.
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
    Snapshot {
        version: 3,
        sequence,
        processors,
        processes,
        system: Some(SystemObservation {
            sampled_at: sequence * SECOND,
            cpu_percent: (sequence > 1).then(|| 15.0 + (phase.sin() + 1.0) * 25.0),
            cpu_error: None,
            logical_cpus: Some(
                (0..processors)
                    .map(|index| LogicalCpuObservation {
                        id: ProcessorId {
                            node: index / 64,
                            number: index % 64,
                        },
                        percent: (sequence > 1)
                            .then(|| 10.0 + ((phase + f64::from(index)).sin() + 1.0) * 40.0),
                        error: None,
                    })
                    .collect(),
            ),
            logical_cpu_error: None,
            memory: Some(MemoryObservation {
                total: 32 * 1024 * 1024 * 1024,
                available: (12 * 1024 + (sequence * 37) % 4096) * 1024 * 1024,
            }),
            memory_error: None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;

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
    fn version_two_replays_without_invented_logical_data() {
        let mut value = serde_json::to_value(demo(2, 8)).unwrap();
        value["version"] = 2.into();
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
