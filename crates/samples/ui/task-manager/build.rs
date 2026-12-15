fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    windows_bindgen::builder()
        .filters([
            "ALL_PROCESSOR_GROUPS",
            "GetActiveProcessorCount",
            "GlobalMemoryStatusEx",
            "PDH_CSTATUS_NEW_DATA",
            "PDH_CSTATUS_VALID_DATA",
            "PDH_FMT_DOUBLE",
            "PDH_MORE_DATA",
            "PdhAddEnglishCounterW",
            "PdhCloseQuery",
            "PdhCollectQueryData",
            "PdhGetFormattedCounterArrayW",
            "PdhGetFormattedCounterValue",
            "PdhOpenQueryW",
        ])
        .write();
}
