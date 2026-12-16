fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    windows_bindgen::builder()
        .filters([
            "ALL_PROCESSOR_GROUPS",
            "GetActiveProcessorCount",
            "GetCurrentProcess",
            "GetProcessTimes",
            "GlobalMemoryStatusEx",
            "NtQuerySystemInformation",
            "PDH_CSTATUS_NEW_DATA",
            "PDH_CSTATUS_VALID_DATA",
            "PDH_MORE_DATA",
            "PdhAddEnglishCounterW",
            "PdhCloseQuery",
            "PdhCollectQueryData",
            "PdhGetRawCounterArrayW",
            "PdhGetRawCounterValue",
            "PdhOpenQueryW",
            "PERF_100NSEC_TIMER_INV",
            "STATUS_INFO_LENGTH_MISMATCH",
            "SYSTEM_PROCESS_INFORMATION",
            "SystemProcessInformation",
        ])
        .write();
}
