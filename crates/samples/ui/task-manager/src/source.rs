use crate::Options;
use crate::model::{
    LogicalCpuObservation, MemoryObservation, ProcessorId, SECOND, Snapshot, SystemObservation,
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
/// in groups of 64.
pub fn demo(sequence: u64, processors: u32) -> Snapshot {
    let phase = sequence as f64 / 4.0;
    Snapshot {
        version: 3,
        sequence,
        processors,
        processes: Vec::new(),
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
