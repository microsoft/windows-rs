use crate::bindings::*;
use crate::model::{
    Counters, LogicalCpuObservation, MemoryObservation, Observation, ProcessorId, Snapshot,
    SystemObservation,
};
use std::io;
use std::time::{Duration, Instant};

/// Samples processes, system CPU, and memory.
pub struct Sampler {
    started: Instant,
    sequence: u64,
    cpu: Result<CpuSampler, String>,
}

impl Sampler {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            sequence: 0,
            cpu: CpuSampler::new(),
        }
    }

    pub fn snapshot(&mut self) -> io::Result<Snapshot> {
        let processors = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS as u16) };
        if processors == 0 {
            return Err(io::Error::last_os_error());
        }
        let buffer = system_processes()?;
        let sampled_at = self.elapsed();
        self.sequence = self.sequence.checked_add(1).unwrap();
        Ok(Snapshot {
            version: 3,
            sequence: self.sequence,
            processors,
            processes: processes(&buffer, sampled_at),
            system: Some(self.system(processors)),
        })
    }

    fn elapsed(&self) -> u64 {
        self.started
            .elapsed()
            .as_nanos()
            .div_euclid(100)
            .try_into()
            .unwrap()
    }

    fn system(&mut self, processors: u32) -> SystemObservation {
        let cpu = match &mut self.cpu {
            Ok(cpu) => cpu.sample(),
            Err(error) => CpuSample::failed(error.clone()),
        };
        let mut memory = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        let memory = if unsafe { GlobalMemoryStatusEx(&mut memory) }.as_bool() {
            Ok(MemoryObservation {
                total: memory.ullTotalPhys,
                available: memory.ullAvailPhys,
            })
        } else {
            Err(io::Error::last_os_error().to_string())
        };
        let (cpu_percent, cpu_error) = match cpu.total {
            Ok(value) => (value, None),
            Err(error) => (None, Some(error)),
        };
        let (logical_cpus, logical_cpu_error) = match cpu.logical {
            Ok(Some(values)) if values.len() != processors as usize => (
                None,
                Some(format!(
                    "Expected {processors} logical processors, received {}",
                    values.len()
                )),
            ),
            Ok(values) => (values, None),
            Err(error) => (None, Some(error)),
        };
        let (memory, memory_error) = match memory {
            Ok(value) => (Some(value), None),
            Err(error) => (None, Some(error)),
        };
        SystemObservation {
            sampled_at: self.elapsed(),
            cpu_percent,
            cpu_error,
            logical_cpus,
            logical_cpu_error,
            memory,
            memory_error,
        }
    }
}

/// Returns the `SystemProcessInformation` entries in a u64-aligned buffer.
fn system_processes() -> io::Result<Vec<u64>> {
    let mut buffer = Vec::<u64>::new();
    loop {
        let capacity = u32::try_from(buffer.len() * size_of::<u64>()).unwrap();
        let mut length = 0;
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                buffer.as_mut_ptr().cast(),
                capacity,
                &mut length,
            )
        };
        if status == STATUS_INFO_LENGTH_MISMATCH {
            // Processes can start between the size query and the next attempt.
            buffer = vec![0; (length as usize + 16 * 1024).div_ceil(size_of::<u64>())];
            continue;
        }
        status.ok().map_err(io::Error::other)?;
        return Ok(buffer);
    }
}

/// The `SYSTEM_PROCESS_INFORMATION` entries in a buffer from `system_processes`.
fn entries(buffer: &[u64]) -> impl Iterator<Item = &SYSTEM_PROCESS_INFORMATION> {
    let bytes = buffer.as_ptr().cast::<u8>();
    let mut offset = Some(0);
    std::iter::from_fn(move || {
        // Entries are aligned for SYSTEM_PROCESS_INFORMATION within the u64-aligned buffer.
        let entry = unsafe { &*bytes.add(offset?).cast::<SYSTEM_PROCESS_INFORMATION>() };
        offset = match entry.NextEntryOffset {
            0 => None,
            next => Some(offset? + next as usize),
        };
        Some(entry)
    })
}

fn processes(buffer: &[u64], sampled_at: u64) -> Vec<Observation> {
    entries(buffer)
        .map(|entry| {
            let times = ProcessTimes::from(entry);
            let name = if entry.ImageName.Buffer.is_null() {
                "System Idle Process".into()
            } else {
                String::from_utf16_lossy(unsafe {
                    std::slice::from_raw_parts(
                        entry.ImageName.Buffer.0,
                        usize::from(entry.ImageName.Length) / 2,
                    )
                })
            };
            Observation {
                pid: entry.UniqueProcessId as usize as u32,
                parent_pid: entry.InheritedFromUniqueProcessId as usize as u32,
                created: Some(times.created),
                name,
                threads: entry.NumberOfThreads,
                sampled_at,
                cpu_ticks: Some(times.cpu),
                working_set: Some(entry.WorkingSetSize as u64),
                private_bytes: Some(entry.PrivatePageCount as u64),
                unavailable: None,
                counters: Counters {
                    session: Some(entry.SessionId),
                    priority: u32::try_from(entry.BasePriority).ok(),
                    handles: Some(entry.HandleCount),
                    peak_working_set: Some(entry.PeakWorkingSetSize as u64),
                    virtual_size: Some(entry.VirtualSize as u64),
                    paged_pool: Some(entry.QuotaPagedPoolUsage as u64),
                    nonpaged_pool: Some(entry.QuotaNonPagedPoolUsage as u64),
                },
            }
        })
        .collect()
}

/// Process times from `SYSTEM_PROCESS_INFORMATION::Reserved1`, which the SDK leaves opaque. The
/// native layout is `WorkingSetPrivateSize`, `HardFaultCount`, `NumberOfThreadsHighWatermark`,
/// `CycleTime`, `CreateTime`, `UserTime`, and `KernelTime`.
struct ProcessTimes {
    created: u64,
    cpu: u64,
}

impl From<&SYSTEM_PROCESS_INFORMATION> for ProcessTimes {
    fn from(entry: &SYSTEM_PROCESS_INFORMATION) -> Self {
        let field = |offset: usize| {
            u64::from_le_bytes(entry.Reserved1[offset..offset + 8].try_into().unwrap())
        };
        Self {
            created: field(24),
            cpu: field(32).checked_add(field(40)).unwrap(),
        }
    }
}

struct CpuSampler {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    logical_counter: Result<PDH_HCOUNTER, String>,
    last_collect: Option<Instant>,
    previous: Option<RawSample>,
    current: CpuSample,
}

#[derive(Clone)]
struct CpuSample {
    total: Result<Option<f64>, String>,
    logical: Result<Option<Vec<LogicalCpuObservation>>, String>,
}

impl CpuSample {
    fn pending() -> Self {
        Self {
            total: Ok(None),
            logical: Ok(None),
        }
    }

    fn failed(error: String) -> Self {
        Self {
            total: Err(error.clone()),
            logical: Err(error),
        }
    }
}

/// Raw `% Processor Time` values from one collection, with logical processors sorted by id.
struct RawSample {
    total: Result<PDH_RAW_COUNTER, String>,
    logical: Result<Vec<(ProcessorId, PDH_RAW_COUNTER)>, String>,
}

// PDH handles are not thread-affine. Only the owning sampler accesses this query, through &mut self.
unsafe impl Send for CpuSampler {}

impl CpuSampler {
    fn new() -> Result<Self, String> {
        let mut query = std::ptr::null_mut();
        pdh_status("PdhOpenQuery", unsafe {
            PdhOpenQueryW(windows_core::PCWSTR::null(), 0, &mut query)
        })?;
        let mut sampler = Self {
            query,
            counter: std::ptr::null_mut(),
            logical_counter: Ok(std::ptr::null_mut()),
            last_collect: None,
            previous: None,
            current: CpuSample::pending(),
        };
        pdh_status("PdhAddEnglishCounter", unsafe {
            PdhAddEnglishCounterW(
                query,
                windows_core::w!("\\Processor Information(_Total)\\% Processor Time"),
                0,
                &mut sampler.counter,
            )
        })?;
        let mut logical = std::ptr::null_mut();
        sampler.logical_counter = pdh_status("PdhAddEnglishCounter (logical processors)", unsafe {
            PdhAddEnglishCounterW(
                query,
                windows_core::w!("\\Processor Information(*)\\% Processor Time"),
                0,
                &mut logical,
            )
        })
        .map(|()| logical);
        Ok(sampler)
    }

    fn sample(&mut self) -> CpuSample {
        // PDH rate counters need two samples at least a second apart.
        if self
            .last_collect
            .is_none_or(|last| last.elapsed() >= Duration::from_secs(1))
        {
            self.current = self.collect();
            self.last_collect = Some(Instant::now());
        }
        self.current.clone()
    }

    fn collect(&mut self) -> CpuSample {
        if let Err(error) = pdh_status("PdhCollectQueryData", unsafe {
            PdhCollectQueryData(self.query)
        }) {
            self.previous = None;
            return CpuSample::failed(error);
        }
        let current = RawSample {
            total: self.read_total(),
            logical: self.read_logical(),
        };
        let Some(previous) = self.previous.replace(current) else {
            return CpuSample::pending();
        };
        let current = self.previous.as_ref().unwrap();
        CpuSample {
            total: match (&previous.total, &current.total) {
                (Ok(previous), Ok(current)) => usage(previous, current).map(Some),
                (Err(error), _) | (_, Err(error)) => Err(error.clone()),
            },
            logical: match (&previous.logical, &current.logical) {
                (Ok(previous), Ok(current)) => Ok(Some(logical_usage(previous, current))),
                (Err(error), _) | (_, Err(error)) => Err(error.clone()),
            },
        }
    }

    fn read_total(&self) -> Result<PDH_RAW_COUNTER, String> {
        let mut kind = 0;
        let mut value = PDH_RAW_COUNTER::default();
        pdh_status("PdhGetRawCounterValue", unsafe {
            PdhGetRawCounterValue(self.counter, &mut kind, &mut value)
        })?;
        // `usage` assumes this counter type. The logical processors use the same counter.
        if kind != PERF_100NSEC_TIMER_INV as u32 {
            return Err(format!("Unexpected CPU counter type: {kind:#010x}"));
        }
        Ok(value)
    }

    fn read_logical(&self) -> Result<Vec<(ProcessorId, PDH_RAW_COUNTER)>, String> {
        let counter = *self.logical_counter.as_ref().map_err(Clone::clone)?;
        let mut bytes = 0;
        let mut count = 0;
        let status = unsafe {
            PdhGetRawCounterArrayW(counter, &mut bytes, &mut count, std::ptr::null_mut())
        };
        if status as u32 != PDH_MORE_DATA {
            pdh_status("PdhGetRawCounterArray size", status)?;
            return Err("No logical CPU counters were returned".into());
        }
        // The API writes aligned items followed by their UTF-16 names into the same allocation.
        let mut buffer = vec![
            PDH_RAW_COUNTER_ITEM_W::default();
            (bytes as usize).div_ceil(size_of::<PDH_RAW_COUNTER_ITEM_W>())
        ];
        pdh_status("PdhGetRawCounterArray", unsafe {
            PdhGetRawCounterArrayW(counter, &mut bytes, &mut count, buffer.as_mut_ptr())
        })?;
        let mut values = Vec::new();
        for item in &buffer[..count as usize] {
            let name = unsafe { item.szName.to_string() }.map_err(|error| error.to_string())?;
            if let Some(id) = processor_id(&name)? {
                values.push((id, item.RawValue));
            }
        }
        values.sort_unstable_by_key(|(id, _)| *id);
        if values.is_empty() || values.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err("Missing or duplicate logical CPU counter identities".into());
        }
        Ok(values)
    }
}

fn logical_usage(
    previous: &[(ProcessorId, PDH_RAW_COUNTER)],
    current: &[(ProcessorId, PDH_RAW_COUNTER)],
) -> Vec<LogicalCpuObservation> {
    current
        .iter()
        .map(|(id, current)| {
            let result = previous
                .binary_search_by_key(id, |(id, _)| *id)
                .map_err(|_| "No previous CPU counter sample".to_string())
                .and_then(|index| usage(&previous[index].1, current));
            let (percent, error) = match result {
                Ok(value) => (Some(value), None),
                Err(error) => (None, Some(error)),
            };
            LogicalCpuObservation {
                id: *id,
                percent,
                error,
            }
        })
        .collect()
}

fn processor_id(name: &str) -> Result<Option<ProcessorId>, String> {
    if name == "_Total" {
        return Ok(None);
    }
    let invalid = || format!("Invalid logical CPU instance: {name}");
    // PDH numbers processors within NUMA nodes, not Windows processor-affinity groups.
    let (node, number) = name.split_once(',').ok_or_else(invalid)?;
    let node: u32 = node.parse().map_err(|_| invalid())?;
    if number == "_Total" {
        return Ok(None);
    }
    let number: u32 = number.parse().map_err(|_| invalid())?;
    Ok(Some(ProcessorId { node, number }))
}

/// Processor usage between two raw `PERF_100NSEC_TIMER_INV` values: the first value is idle time
/// and the second the timebase, both in 100 ns units.
///
/// Over an interval, idle time can advance more than the timebase (by up to a quarter of a second
/// per second has been observed), which PDH's formatter reports as invalid data. That reading is
/// 0%, as PDH caps readings above 100%.
fn usage(previous: &PDH_RAW_COUNTER, current: &PDH_RAW_COUNTER) -> Result<f64, String> {
    for value in [previous, current] {
        if value.CStatus != PDH_CSTATUS_VALID_DATA as u32
            && value.CStatus != PDH_CSTATUS_NEW_DATA as u32
        {
            return Err(format!("CPU counter status: {:#010x}", value.CStatus));
        }
    }
    let idle = current.FirstValue - previous.FirstValue;
    let elapsed = current.SecondValue - previous.SecondValue;
    if idle < 0 || elapsed <= 0 {
        return Err(format!(
            "CPU counter did not advance: idle {idle}, elapsed {elapsed}"
        ));
    }
    Ok((100.0 * (1.0 - idle as f64 / elapsed as f64)).clamp(0.0, 100.0))
}
impl Drop for CpuSampler {
    fn drop(&mut self) {
        assert_eq!(unsafe { PdhCloseQuery(self.query) }, 0);
    }
}

fn pdh_status(operation: &str, status: i32) -> Result<(), String> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("{operation} failed: {status:#010x}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_processes_match_process_times() {
        let times = || {
            let [mut created, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
            unsafe {
                GetProcessTimes(
                    GetCurrentProcess(),
                    &mut created,
                    &mut exit,
                    &mut kernel,
                    &mut user,
                )
            }
            .ok()
            .unwrap();
            let value = |time: FILETIME| {
                u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
            };
            (value(created), value(kernel) + value(user))
        };
        let before = times();
        let buffer = system_processes().unwrap();
        let after = times();
        let pid = std::process::id();
        let current = entries(&buffer)
            .find(|entry| entry.UniqueProcessId as usize as u32 == pid)
            .unwrap();
        let times = ProcessTimes::from(current);
        assert_eq!(times.created, before.0);
        assert!((before.1..=after.1).contains(&times.cpu));
        let observed = processes(&buffer, 0);
        assert_eq!(observed.len(), entries(&buffer).count());
        assert!(
            observed
                .iter()
                .any(|process| process.pid == 0 && process.name == "System Idle Process")
        );
        let current = observed.iter().find(|process| process.pid == pid).unwrap();
        assert!(current.name.starts_with("sample_ui_task_manager"));
        assert!(current.threads > 0 && current.working_set.is_some_and(|bytes| bytes > 0));
    }

    #[test]
    fn live_snapshots_fill_the_model_and_group_shared_names() {
        let mut sampler = Sampler::new();
        let mut model = crate::model::Model::default();
        model.apply(sampler.snapshot().unwrap()).unwrap();
        model.apply(sampler.snapshot().unwrap()).unwrap();
        assert!(model.processes.len() > 10);
        assert!(model.rows.len() < model.processes.len());
        assert!(model.rows.iter().any(|row| matches!(
            (&row.item, row.expanded),
            (crate::model::Item::Group(group), Some(false)) if group.name == "svchost.exe"
        )));
    }

    #[test]
    fn usage_is_the_busy_share_of_the_timebase_and_idle_overruns_are_idle() {
        let raw = |idle: i64, time: i64| PDH_RAW_COUNTER {
            CStatus: PDH_CSTATUS_VALID_DATA as u32,
            FirstValue: idle,
            SecondValue: time,
            ..Default::default()
        };
        let start = raw(1_000, 10_000);
        assert_eq!(usage(&start, &raw(1_750, 11_000)).unwrap(), 25.0);
        assert_eq!(usage(&start, &raw(1_000, 11_000)).unwrap(), 100.0);
        // The counters measured in the PDH_CSTATUS_INVALID_DATA case.
        let previous = raw(4_426_314_062_500, 134_418_528_911_143_967);
        let current = raw(4_426_325_312_500, 134_418_528_921_260_471);
        assert_eq!(usage(&previous, &current).unwrap(), 0.0);
        // A timebase that did not advance, or idle time that went back, has no reading.
        assert!(usage(&start, &raw(1_000, 10_000)).is_err());
        assert!(usage(&start, &raw(900, 11_000)).is_err());
        let invalid = PDH_RAW_COUNTER {
            CStatus: 0xC000_0BBA,
            ..raw(1_750, 11_000)
        };
        assert!(usage(&start, &invalid).is_err());
        assert!(usage(&invalid, &start).is_err());
    }

    #[test]
    fn logical_usage_matches_processors_by_id() {
        let raw = |idle: i64, time: i64| PDH_RAW_COUNTER {
            CStatus: PDH_CSTATUS_VALID_DATA as u32,
            FirstValue: idle,
            SecondValue: time,
            ..Default::default()
        };
        let id = |number| ProcessorId { node: 0, number };
        let previous = [(id(0), raw(0, 0)), (id(2), raw(0, 0))];
        let current = [
            (id(0), raw(500, 1_000)),
            (id(1), raw(0, 1_000)),
            (id(2), raw(250, 1_000)),
        ];
        let observed = logical_usage(&previous, &current);
        let percents: Vec<_> = observed.iter().map(|cpu| (cpu.id, cpu.percent)).collect();
        assert_eq!(
            percents,
            [(id(0), Some(50.0)), (id(1), None), (id(2), Some(75.0))]
        );
        assert!(observed[1].error.is_some());
    }
    #[test]
    fn logical_counter_names_preserve_nodes_and_exclude_totals() {
        assert_eq!(processor_id("_Total").unwrap(), None);
        assert_eq!(processor_id("2,_Total").unwrap(), None);
        assert_eq!(
            processor_id("2,127").unwrap(),
            Some(ProcessorId {
                node: 2,
                number: 127
            })
        );
        for invalid in ["0", "0,-1", "-1,0", "0,0,1", "other", "0,4294967296"] {
            assert!(processor_id(invalid).is_err());
        }
    }

    #[test]
    fn logical_counters_cover_active_processors() {
        let mut sampler = CpuSampler::new().unwrap();
        assert!(sampler.sample().logical.unwrap().is_none());
        std::thread::sleep(Duration::from_millis(1100));
        let cpus = sampler.sample().logical.unwrap().unwrap();
        assert_eq!(
            cpus.len(),
            unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS as u16) } as usize
        );
        assert!(cpus.windows(2).all(|pair| pair[0].id < pair[1].id));
        assert!(cpus.iter().any(|cpu| cpu.percent.is_some()));
    }
}
