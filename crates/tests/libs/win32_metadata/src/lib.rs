#![allow(
    dead_code,
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    clippy::upper_case_acronyms
)]

// Compile-check the bindings generated from the in-house `metadata/win32` RDL.
// The module is produced by `build.rs` from `expected/slice.rs`, which the
// `tests/win32.rs` harness regenerates.
include!(concat!(env!("OUT_DIR"), "/compile_fixtures.rs"));

// Layouts measured from the pinned SDK's ProcessSnapshot.h on each parsing target.
#[cfg(target_pointer_width = "64")]
const _: () = {
    use slice::PSS_THREAD_ENTRY;
    assert!(size_of::<PSS_THREAD_ENTRY>() == 120);
    assert!(align_of::<PSS_THREAD_ENTRY>() == 8);
    assert!(core::mem::offset_of!(PSS_THREAD_ENTRY, ThreadId) == 20);
    assert!(core::mem::offset_of!(PSS_THREAD_ENTRY, SuspendCount) == 108);
    assert!(core::mem::offset_of!(PSS_THREAD_ENTRY, ContextRecord) == 112);
};
#[cfg(target_pointer_width = "32")]
const _: () = {
    use slice::PSS_THREAD_ENTRY;
    assert!(size_of::<PSS_THREAD_ENTRY>() == 92);
    assert!(align_of::<PSS_THREAD_ENTRY>() == 4);
    assert!(core::mem::offset_of!(PSS_THREAD_ENTRY, ThreadId) == 12);
    assert!(core::mem::offset_of!(PSS_THREAD_ENTRY, SuspendCount) == 84);
    assert!(core::mem::offset_of!(PSS_THREAD_ENTRY, ContextRecord) == 88);
};

#[cfg(all(test, windows))]
#[test]
fn capture_thread_snapshot() {
    use slice::*;

    unsafe {
        let process = GetCurrentProcess();
        let mut snapshot = core::ptr::null_mut();
        assert_eq!(
            PssCaptureSnapshot(process, PSS_CAPTURE_THREADS, 0, &mut snapshot),
            0
        );
        let mut info = PSS_THREAD_INFORMATION::default();
        let query = PssQuerySnapshot(
            snapshot,
            PSS_QUERY_THREAD_INFORMATION,
            core::ptr::from_mut(&mut info).cast(),
            size_of::<PSS_THREAD_INFORMATION>() as u32,
        );
        let free = PssFreeSnapshot(process, snapshot);
        assert_eq!(query, 0);
        assert_eq!(free, 0);
        assert!(info.ThreadsCaptured > 0);
    }
}

const _: () = {
    assert!(size_of::<slice::DispatcherQueueOptions>() == 12);
    assert!(align_of::<slice::DispatcherQueueOptions>() == 4);
};

// #3761 / win32metadata#1044: CONTEXT layout + alignment correctness across every
// architecture. The generated slice arch-gates CONTEXT three ways; these asserts
// fail to compile if a scrape regression drops an alignment or mis-sizes a union.
// The expected sizes/alignments are clang ground truth from the pinned SDK headers
// (x64 1232/16, x86 716/4, arm64 912/16; arm64 CONTEXT is ARM64_NT_CONTEXT). The
// Alignment requests and aligned member storage must survive metadata generation.
#[cfg(target_arch = "x86_64")]
const _: () = {
    assert!(size_of::<slice::CONTEXT>() == 1232);
    assert!(align_of::<slice::CONTEXT>() == 16);
    assert!(align_of::<slice::M128A>() == 16);
};
#[cfg(target_arch = "x86")]
const _: () = {
    assert!(size_of::<slice::CONTEXT>() == 716);
    assert!(align_of::<slice::CONTEXT>() == 4);
    assert!(size_of::<slice::M128A>() == 16);
    assert!(align_of::<slice::M128A>() == 16);
};
#[cfg(target_arch = "aarch64")]
const _: () = {
    assert!(size_of::<slice::CONTEXT>() == 912);
    assert!(align_of::<slice::CONTEXT>() == 16);
    assert!(size_of::<slice::ARM64_NT_CONTEXT>() == 912);
    assert!(align_of::<slice::ARM64_NT_CONTEXT>() == 16);
};
