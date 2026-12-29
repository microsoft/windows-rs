use crate::bindings::*;
use crate::model::{
    Counters, DiskRates, LogicalCpuObservation, MemoryObservation, NetworkRates, Observation,
    ProcessorCore, ProcessorId, Reading, SECOND, Snapshot, SystemObservation,
};
use std::collections::BTreeMap;
use std::io;
use std::time::{Duration, Instant};
use windows_core::Interface;

/// Samples processes and system resource usage.
pub struct Sampler {
    started: Instant,
    sequence: u64,
    process_words: usize,
    cpu: Option<Result<CpuSampler, String>>,
    disk: Option<Result<DiskSampler, String>>,
    network: Option<(Instant, Octets)>,
    gpu: Option<GpuSampler>,
    last_system: Option<Instant>,
}

impl Sampler {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            sequence: 0,
            process_words: 0,
            cpu: None,
            disk: None,
            network: None,
            gpu: None,
            last_system: None,
        }
    }

    pub fn snapshot(&mut self) -> io::Result<Snapshot> {
        // Open counters before timestamping the processes, not between the two readings.
        self.cpu.get_or_insert_with(CpuSampler::new);
        self.disk.get_or_insert_with(DiskSampler::new);
        let mut snapshot = self.process_snapshot()?;
        snapshot.system = self.system(snapshot.processors);
        Ok(snapshot)
    }

    pub fn process_snapshot(&mut self) -> io::Result<Snapshot> {
        let processors = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS as u16) };
        if processors == 0 {
            return Err(io::Error::last_os_error());
        }
        // Start with the last successful size to avoid a second system query on most samples.
        let buffer = system_processes(self.process_words)?;
        self.process_words = buffer.len();
        let sampled_at = self.elapsed();
        self.sequence = self.sequence.checked_add(1).unwrap();
        Ok(Snapshot {
            sequence: self.sequence,
            processors,
            processes: processes(&buffer, sampled_at),
            system: None,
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

    fn system(&mut self, processors: u32) -> Option<Box<SystemObservation>> {
        // PDH rate counters need a second between collections. Faster process updates
        // leave the last system observation and its timestamp intact.
        if self
            .last_system
            .is_some_and(|last| last.elapsed() < crate::SAMPLE_INTERVAL)
        {
            return None;
        }
        let cpu = match self.cpu.as_mut().unwrap() {
            Ok(cpu) => cpu.collect(),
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
        let topology = logical_cpus
            .as_deref()
            .map(|cpus| processor_topology(cpus).map_or_else(Reading::Unavailable, Reading::Value));
        let (memory, memory_error) = match memory {
            Ok(value) => (Some(value), None),
            Err(error) => (None, Some(error)),
        };
        let disk = match self.disk.as_mut().unwrap() {
            Ok(disk) => disk.collect().unwrap_or_else(Reading::Unavailable),
            Err(error) => Reading::Unavailable(error.clone()),
        };
        let network = sample_network(&mut self.network);
        let gpu = match GpuSampler::sample(&mut self.gpu) {
            Ok(value) => value,
            Err(error) => {
                self.gpu = None;
                Reading::Unavailable(error)
            }
        };
        self.last_system = Some(Instant::now());
        Some(Box::new(SystemObservation {
            sampled_at: self.elapsed(),
            cpu_percent,
            cpu_error,
            logical_cpus,
            logical_cpu_error,
            topology,
            memory,
            memory_error,
            disk,
            network,
            gpu,
        }))
    }
}

/// Returns the `SystemProcessInformation` entries in a u64-aligned buffer.
fn system_processes(words: usize) -> io::Result<Vec<u64>> {
    let mut buffer = vec![0u64; words];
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
                // Reserved7 contains three operation counts followed by read, write and
                // other transfer counts. Process I/O includes more than disk traffic.
                io_bytes: unsafe {
                    entry.Reserved7[3]
                        .QuadPart
                        .checked_add(entry.Reserved7[4].QuadPart)
                        .and_then(|bytes| bytes.try_into().ok())
                },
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

struct Query(PDH_HQUERY);

impl Query {
    fn new() -> Result<Self, String> {
        let mut query = std::ptr::null_mut();
        pdh_status("PdhOpenQuery", unsafe {
            PdhOpenQueryW(windows_core::PCWSTR::null(), 0, &mut query)
        })?;
        Ok(Self(query))
    }

    fn add(&self, path: windows_core::PCWSTR) -> Result<PDH_HCOUNTER, String> {
        let mut counter = std::ptr::null_mut();
        pdh_status("PdhAddEnglishCounter", unsafe {
            PdhAddEnglishCounterW(self.0, path, 0, &mut counter)
        })?;
        Ok(counter)
    }

    fn collect(&self) -> Result<(), String> {
        pdh_status("PdhCollectQueryData", unsafe {
            PdhCollectQueryData(self.0)
        })
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        assert_eq!(unsafe { PdhCloseQuery(self.0) }, 0);
    }
}

type Octets = BTreeMap<u64, (u64, u64)>;

fn network_octets() -> Result<Octets, String> {
    let mut table = std::ptr::null_mut();
    // Query statistics only for active hardware, not every virtual interface and filter.
    let status = unsafe { GetIfTable2Ex(MibIfTableNormalWithoutStatistics, &mut table) };
    if status.0 != 0 {
        return Err(io::Error::from_raw_os_error(status.0).to_string());
    }
    // The table ends in NumEntries rows and remains valid until FreeMibTable.
    let rows = unsafe {
        std::slice::from_raw_parts(
            (&raw const (*table).Table).cast::<MIB_IF_ROW2>(),
            (*table).NumEntries as usize,
        )
    };
    let result = hardware_octets(rows);
    unsafe { FreeMibTable(table.cast()) };
    result
}

fn hardware_octets(rows: &[MIB_IF_ROW2]) -> Result<Octets, String> {
    let mut totals = Octets::new();
    for row in rows {
        let flags = &row.InterfaceAndOperStatusFlags;
        if row.OperStatus == IfOperStatusUp
            && flags.HardwareInterface() != 0
            && flags.FilterInterface() == 0
            && flags.EndPointInterface() == 0
        {
            let mut row = *row;
            let status = unsafe { GetIfEntry2(&mut row) };
            if status.0 != 0 {
                return Err(io::Error::from_raw_os_error(status.0).to_string());
            }
            if row.OperStatus != IfOperStatusUp {
                continue;
            }
            totals.insert(
                unsafe { row.InterfaceLuid.Value },
                (row.InOctets, row.OutOctets),
            );
        }
    }
    if totals.is_empty() {
        return Err("No active hardware network interfaces".into());
    }
    Ok(totals)
}

fn network_rates(previous: &Octets, next: &Octets, elapsed: Duration) -> Option<NetworkRates> {
    if previous.len() != next.len() || elapsed.is_zero() {
        return None;
    }
    let (mut received, mut sent) = (0u64, 0u64);
    for (id, &(rx, tx)) in next {
        let &(old_rx, old_tx) = previous.get(id)?;
        received = received.checked_add(rx.checked_sub(old_rx)?)?;
        sent = sent.checked_add(tx.checked_sub(old_tx)?)?;
    }
    let rate = |n: u64| (n as f64 / elapsed.as_secs_f64()).round() as u64;
    Some(NetworkRates {
        received_bytes_per_second: rate(received),
        sent_bytes_per_second: rate(sent),
    })
}

fn sample_network(previous: &mut Option<(Instant, Octets)>) -> Reading<NetworkRates> {
    let last = previous.take();
    let next = match network_octets() {
        Ok(next) => next,
        Err(error) => return Reading::Unavailable(error),
    };
    let now = Instant::now();
    let rates = last.and_then(|(time, old)| network_rates(&old, &next, now - time));
    *previous = Some((now, next));
    rates.map_or(Reading::Pending, Reading::Value)
}

struct GpuSampler {
    factory: IDXGIFactory1,
    nodes: Vec<(LUID, u32)>,
    previous: Vec<i64>,
    time: Instant,
}

// DXGI factories are free-threaded. Only the sampling worker uses this factory.
unsafe impl Send for GpuSampler {}

impl GpuSampler {
    fn new() -> Result<Self, String> {
        let mut raw = std::ptr::null_mut();
        let factory = unsafe {
            CreateDXGIFactory1(&IDXGIFactory1::IID, &mut raw)
                .ok()
                .map_err(|e| e.to_string())?;
            IDXGIFactory1::from_raw(raw)
        };
        let mut nodes = Vec::new();
        for index in 0.. {
            let adapter = match unsafe { factory.EnumAdapters1(index) } {
                Ok(adapter) => adapter,
                Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                Err(e) => return Err(e.to_string()),
            };
            let mut desc = DXGI_ADAPTER_DESC1::default();
            unsafe { adapter.GetDesc1(&mut desc) }
                .ok()
                .map_err(|e| e.to_string())?;
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE as u32 != 0 {
                continue;
            }
            let info = gpu_statistics(desc.AdapterLuid, None)?;
            let count = unsafe { info.AdapterInformation.NodeCount };
            nodes.extend((0..count).map(|id| (desc.AdapterLuid, id)));
        }
        if nodes.is_empty() {
            return Err("No hardware GPU engines".into());
        }
        Ok(Self {
            factory,
            nodes,
            previous: Vec::new(),
            time: Instant::now(),
        })
    }

    fn sample(state: &mut Option<Self>) -> Result<Reading<f64>, String> {
        if state
            .as_ref()
            .is_none_or(|s| !unsafe { s.factory.IsCurrent() }.as_bool())
        {
            *state = Some(Self::new()?);
        }
        let sampler = state.as_mut().unwrap();
        let mut next = Vec::with_capacity(sampler.nodes.len());
        for &(adapter, id) in &sampler.nodes {
            // Global node time includes work by processes that exited between samples.
            let info = gpu_statistics(adapter, Some(id))?;
            next.push(unsafe { info.NodeInformation.GlobalInformation.RunningTime.QuadPart });
        }
        let now = Instant::now();
        let value = busiest_engine(&sampler.previous, &next, now - sampler.time);
        sampler.previous = next;
        sampler.time = now;
        Ok(value.map_or(Reading::Pending, Reading::Value))
    }
}

fn gpu_statistics(
    adapter: LUID,
    node: Option<u32>,
) -> Result<D3DKMT_QUERYSTATISTICS_RESULT, String> {
    let mut query = D3DKMT_QUERYSTATISTICS {
        AdapterLuid: adapter,
        Type: D3DKMT_QUERYSTATISTICS_ADAPTER,
        ..Default::default()
    };
    if let Some(id) = node {
        query.Type = D3DKMT_QUERYSTATISTICS_NODE;
        query.Anonymous.QueryNode = D3DKMT_QUERYSTATISTICS_QUERY_NODE { NodeId: id };
    }
    let status = unsafe { D3DKMTQueryStatistics(&raw mut query) };
    if status.0 != 0 {
        return Err(format!("D3DKMTQueryStatistics: {:#010x}", status.0));
    }
    Ok(query.QueryResult)
}

fn busiest_engine(previous: &[i64], next: &[i64], elapsed: Duration) -> Option<f64> {
    if previous.len() != next.len() || next.is_empty() || elapsed.is_zero() {
        return None;
    }
    let mut peak = 0;
    for (&old, &new) in previous.iter().zip(next) {
        // A node's running time can have a negative baseline. Only the delta measures work.
        let delta = new.checked_sub(old)?;
        if delta < 0 {
            return None;
        }
        peak = peak.max(delta);
    }
    // Global running time advances by 10 million ticks per second at saturation.
    Some((peak as f64 * 100.0 / (elapsed.as_secs_f64() * SECOND as f64)).min(100.0))
}

// A disk provider failure must not interrupt CPU collection.
struct DiskSampler {
    query: Query,
    read: PDH_HCOUNTER,
    write: PDH_HCOUNTER,
    primed: bool,
}

// PDH queries are not thread-affine. Only this sampler accesses its counters, through &mut self.
unsafe impl Send for DiskSampler {}

impl DiskSampler {
    fn new() -> Result<Self, String> {
        let query = Query::new()?;
        let read = query.add(windows_core::w!(
            "\\PhysicalDisk(_Total)\\Disk Read Bytes/sec"
        ))?;
        let write = query.add(windows_core::w!(
            "\\PhysicalDisk(_Total)\\Disk Write Bytes/sec"
        ))?;
        Ok(Self {
            query,
            read,
            write,
            primed: false,
        })
    }

    fn collect(&mut self) -> Result<Reading<DiskRates>, String> {
        // Rate counters need two consecutive collections. A formatting error does not
        // discard the raw reading that PDH will use for the next interval.
        let result = self.query.collect();
        let primed = self.primed;
        self.primed = result.is_ok();
        result?;
        if !primed {
            return Ok(Reading::Pending);
        }
        Ok(Reading::Value(DiskRates {
            read_bytes_per_second: Self::rate(self.read)?,
            write_bytes_per_second: Self::rate(self.write)?,
        }))
    }

    fn rate(counter: PDH_HCOUNTER) -> Result<u64, String> {
        let mut value = PDH_FMT_COUNTERVALUE::default();
        pdh_status("PdhGetFormattedCounterValue", unsafe {
            PdhGetFormattedCounterValue(counter, PDH_FMT_LARGE, std::ptr::null_mut(), &mut value)
        })?;
        Self::formatted_rate(value)
    }

    fn formatted_rate(value: PDH_FMT_COUNTERVALUE) -> Result<u64, String> {
        if value.CStatus != PDH_CSTATUS_VALID_DATA as u32
            && value.CStatus != PDH_CSTATUS_NEW_DATA as u32
        {
            return Err(format!("Disk counter status: {:#010x}", value.CStatus));
        }
        // PDH_FMT_LARGE selects the signed 64-bit member.
        u64::try_from(unsafe { value.Anonymous.largeValue })
            .map_err(|_| "Negative disk rate".into())
    }
}

struct CpuSampler {
    query: Query,
    counter: PDH_HCOUNTER,
    logical_counter: Result<PDH_HCOUNTER, String>,
    previous: Option<RawSample>,
}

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

// PDH handles are not thread-affine. Only the owning sampler accesses this query, through
// `&mut self`.
unsafe impl Send for CpuSampler {}

impl CpuSampler {
    fn new() -> Result<Self, String> {
        let query = Query::new()?;
        let counter = query.add(windows_core::w!(
            "\\Processor Information(_Total)\\% Processor Time"
        ))?;
        let logical_counter = query.add(windows_core::w!(
            "\\Processor Information(*)\\% Processor Time"
        ));
        Ok(Self {
            query,
            counter,
            logical_counter,
            previous: None,
        })
    }

    fn collect(&mut self) -> CpuSample {
        if let Err(error) = self.query.collect() {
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

// PDH uses NUMA node and processor number. CPU sets use group-relative indices.
// Only join the two when both enumerate the same dense range on node 0 in group 0.
fn processor_topology(cpus: &[LogicalCpuObservation]) -> Result<Vec<ProcessorCore>, String> {
    if cpus.len() > 64
        || cpus
            .iter()
            .enumerate()
            .any(|(i, cpu)| cpu.id.node != 0 || cpu.id.number as usize != i)
    {
        return Err("Cannot match processor counters to a single node and group".into());
    }
    let mut records = vec![_SYSTEM_CPU_SET_INFORMATION::default(); cpus.len()];
    let bytes = size_of_val(records.as_slice()) as u32;
    let mut written = 0;
    if !unsafe {
        GetSystemCpuSetInformation(
            records.as_mut_ptr(),
            bytes,
            &mut written,
            std::ptr::null_mut(),
            0,
        )
    }
    .as_bool()
    {
        return Err(io::Error::last_os_error().to_string());
    }
    // A topology change or an unfamiliar record layout must not shift the mapping.
    if written != bytes {
        return Err("CPU set count changed during collection".into());
    }
    map_cpu_sets(&records)
}

fn map_cpu_sets(records: &[_SYSTEM_CPU_SET_INFORMATION]) -> Result<Vec<ProcessorCore>, String> {
    let mut cores = vec![None; records.len()];
    for record in records {
        if record.Size as usize != size_of_val(record) || record.Type != CpuSetInformation {
            return Err("Unsupported CPU set record".into());
        }
        let cpu = unsafe { record.Anonymous.CpuSet };
        if cpu.Group != 0 || cpu.NumaNodeIndex != 0 {
            return Err("Multiple processor groups or NUMA nodes".into());
        }
        let core = ProcessorCore {
            core: cpu.CoreIndex,
            class: cpu.EfficiencyClass,
        };
        let Some(slot @ None) = cores.get_mut(cpu.LogicalProcessorIndex as usize) else {
            return Err("Unexpected CPU set index".into());
        };
        *slot = Some(core);
    }
    let cores: Vec<_> = cores.into_iter().map(Option::unwrap).collect();
    ProcessorCore::validate(&cores)?;
    Ok(cores)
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
    fn throttled_snapshots_do_not_repeat_previous_rates() {
        let mut sampler = Sampler::new();
        sampler.last_system = Some(Instant::now());
        assert!(sampler.system(1).is_none());
    }

    #[test]
    fn network_rates_require_matching_interfaces_and_monotonic_counters() {
        let previous = [(1, (100, 500)), (2, (300, 200))].into();
        let mut next = [(2, (350, 220)), (1, (150, 500))].into();
        let rates = |next: &Octets| network_rates(&previous, next, Duration::from_millis(500));
        assert_eq!(
            rates(&next),
            Some(NetworkRates {
                received_bytes_per_second: 200,
                sent_bytes_per_second: 40,
            })
        );
        next.insert(1, (99, 500));
        assert_eq!(rates(&next), None);
        next.remove(&1);
        assert_eq!(rates(&next), None);
        next.insert(3, (150, 500));
        assert_eq!(rates(&next), None);
    }

    #[test]
    fn gpu_usage_takes_the_largest_node_delta_and_restarts_after_reset() {
        let usage =
            |old: &[i64], next: &[i64]| busiest_engine(old, next, Duration::from_millis(500));
        assert_eq!(usage(&[], &[10, 20]), None);
        assert_eq!(usage(&[10, 20], &[10, 20]), Some(0.0));
        assert_eq!(usage(&[10, 20], &[2_000_010, 3_500_020]), Some(70.0));
        assert_eq!(usage(&[-4_000_000, 0], &[-500_000, 0]), Some(70.0));
        assert_eq!(usage(&[-10], &[-11]), None);
        assert_eq!(usage(&[i64::MIN], &[i64::MAX]), None);
        assert_eq!(usage(&[10, 20], &[5_000_011, 20]), Some(100.0));
        assert_eq!(usage(&[10, 20], &[9, 3_500_020]), None);
        assert_eq!(usage(&[10, 20], &[10]), None);
    }

    #[test]
    fn disk_rates_keep_large_values_and_reject_invalid_readings() {
        let rate = |status: i32, bytes| {
            DiskSampler::formatted_rate(PDH_FMT_COUNTERVALUE {
                CStatus: status as u32,
                Anonymous: PDH_FMT_COUNTERVALUE_0 { largeValue: bytes },
            })
        };
        assert_eq!(rate(PDH_CSTATUS_VALID_DATA, 0).unwrap(), 0);
        assert_eq!(rate(PDH_CSTATUS_NEW_DATA, 1 << 33).unwrap(), 1 << 33);
        assert!(rate(PDH_CSTATUS_VALID_DATA, -1).is_err());
        assert!(rate(0xC000_0BBA_u32 as i32, 0).is_err());
    }

    #[test]
    fn system_processes_match_process_times_and_io() {
        let io = || {
            let mut counters = IO_COUNTERS::default();
            unsafe { GetProcessIoCounters(GetCurrentProcess(), &mut counters) }
                .ok()
                .unwrap();
            counters.ReadTransferCount + counters.WriteTransferCount
        };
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
        let start_bytes = io();
        let buffer = system_processes(0).unwrap();
        let end_bytes = io();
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
        assert!((start_bytes..=end_bytes).contains(&current.io_bytes.unwrap()));
        let exe = std::env::current_exe().unwrap();
        assert_eq!(current.name, exe.file_name().unwrap().to_str().unwrap());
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
    fn cpu_sets_match_by_logical_index_not_order_or_core_number() {
        let record = |index, core, class| {
            let mut record = _SYSTEM_CPU_SET_INFORMATION::default();
            record.Size = size_of_val(&record) as u32;
            record.Type = CpuSetInformation;
            record.Anonymous.CpuSet.LogicalProcessorIndex = index;
            record.Anonymous.CpuSet.CoreIndex = core;
            record.Anonymous.CpuSet.EfficiencyClass = class;
            record
        };
        let mut records = [record(1, 7, 0), record(2, 4, 2), record(0, 4, 2)];
        let cores = map_cpu_sets(&records).unwrap();
        assert_eq!(cores[0], cores[2]);
        assert_eq!(cores[1], ProcessorCore { core: 7, class: 0 });
        records[0].Anonymous.CpuSet.Group = 1;
        assert!(map_cpu_sets(&records).is_err());
        records[0] = record(1, 7, 0);
        records[0].Anonymous.CpuSet.NumaNodeIndex = 1;
        assert!(map_cpu_sets(&records).is_err());
        records[0] = record(0, 7, 0);
        assert!(map_cpu_sets(&records).is_err());
        records[0] = record(1, 4, 0);
        assert!(map_cpu_sets(&records).is_err());
    }

    #[test]
    fn logical_counters_cover_active_processors() {
        let mut sampler = CpuSampler::new().unwrap();
        assert!(sampler.collect().logical.unwrap().is_none());
        std::thread::sleep(Duration::from_millis(1100));
        let cpus = sampler.collect().logical.unwrap().unwrap();
        assert_eq!(
            cpus.len(),
            unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS as u16) } as usize
        );
        assert!(cpus.windows(2).all(|pair| pair[0].id < pair[1].id));
        assert!(cpus.iter().any(|cpu| cpu.percent.is_some()));
    }
}
