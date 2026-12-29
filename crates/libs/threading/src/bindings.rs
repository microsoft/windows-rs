windows_link::link!("kernel32.dll" "system" fn CloseHandle(hobject : HANDLE) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn CloseThreadpool(ptpp : PTP_POOL));
windows_link::link!("kernel32.dll" "system" fn CloseThreadpoolCleanupGroup(ptpcg : PTP_CLEANUP_GROUP));
windows_link::link!("kernel32.dll" "system" fn CloseThreadpoolCleanupGroupMembers(ptpcg : PTP_CLEANUP_GROUP, fcancelpendingcallbacks : BOOL, pvcleanupcontext : PVOID));
windows_link::link!("kernel32.dll" "system" fn CloseThreadpoolTimer(pti : PTP_TIMER));
windows_link::link!("kernel32.dll" "system" fn CloseThreadpoolWait(pwa : PTP_WAIT));
windows_link::link!("kernel32.dll" "system" fn CloseThreadpoolWork(pwk : PTP_WORK));
windows_link::link!("kernel32.dll" "system" fn CreateThreadpool(reserved : PVOID) -> PTP_POOL);
windows_link::link!("kernel32.dll" "system" fn CreateThreadpoolCleanupGroup() -> PTP_CLEANUP_GROUP);
windows_link::link!("kernel32.dll" "system" fn CreateThreadpoolTimer(pfnti : PTP_TIMER_CALLBACK, pv : PVOID, pcbe : PTP_CALLBACK_ENVIRON) -> PTP_TIMER);
windows_link::link!("kernel32.dll" "system" fn CreateThreadpoolWait(pfnwa : PTP_WAIT_CALLBACK, pv : PVOID, pcbe : PTP_CALLBACK_ENVIRON) -> PTP_WAIT);
windows_link::link!("kernel32.dll" "system" fn CreateThreadpoolWork(pfnwk : PTP_WORK_CALLBACK, pv : PVOID, pcbe : PTP_CALLBACK_ENVIRON) -> PTP_WORK);
windows_link::link!("kernel32.dll" "system" fn GetActiveProcessorCount(groupnumber : WORD) -> DWORD);
windows_link::link!("kernel32.dll" "system" fn GetCurrentProcess() -> HANDLE);
windows_link::link!("kernel32.dll" "system" fn GetCurrentThreadId() -> DWORD);
windows_link::link!("kernel32.dll" "system" fn GetLastError() -> DWORD);
windows_link::link!("kernel32.dll" "system" fn GetProcessAffinityMask(hprocess : HANDLE, lpprocessaffinitymask : PDWORD_PTR, lpsystemaffinitymask : PDWORD_PTR) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn QueryPerformanceCounter(lpperformancecount : *mut LARGE_INTEGER) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn QueryPerformanceFrequency(lpfrequency : *mut LARGE_INTEGER) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn SetThreadpoolThreadMaximum(ptpp : PTP_POOL, cthrdmost : DWORD));
windows_link::link!("kernel32.dll" "system" fn SetThreadpoolThreadMinimum(ptpp : PTP_POOL, cthrdmic : DWORD) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn SetThreadpoolTimer(pti : PTP_TIMER, pftduetime : PFILETIME, msperiod : DWORD, mswindowlength : DWORD));
windows_link::link!("kernel32.dll" "system" fn SetThreadpoolWait(pwa : PTP_WAIT, h : HANDLE, pfttimeout : PFILETIME));
windows_link::link!("kernel32.dll" "system" fn Sleep(dwmilliseconds : DWORD));
windows_link::link!("kernel32.dll" "system" fn SubmitThreadpoolWork(pwk : PTP_WORK));
windows_link::link!("kernel32.dll" "system" fn TrySubmitThreadpoolCallback(pfns : PTP_SIMPLE_CALLBACK, pv : PVOID, pcbe : PTP_CALLBACK_ENVIRON) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn WaitForSingleObject(hhandle : HANDLE, dwmilliseconds : DWORD) -> DWORD);
windows_link::link!("kernel32.dll" "system" fn WaitForThreadpoolWaitCallbacks(pwa : PTP_WAIT, fcancelpendingcallbacks : BOOL));
windows_link::link!("kernel32.dll" "system" fn WaitForThreadpoolWorkCallbacks(pwk : PTP_WORK, fcancelpendingcallbacks : BOOL));
pub const ALL_PROCESSOR_GROUPS: i32 = 65535;
pub type BOOL = i32;
pub type DWORD = u32;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FILETIME {
    pub dwLowDateTime: DWORD,
    pub dwHighDateTime: DWORD,
}
pub type HANDLE = *mut core::ffi::c_void;
#[repr(C)]
#[derive(Clone, Copy)]
pub union LARGE_INTEGER {
    pub Anonymous: LARGE_INTEGER_0,
    pub u: LARGE_INTEGER_1,
    pub QuadPart: LONGLONG,
}
impl Default for LARGE_INTEGER {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LARGE_INTEGER_0 {
    pub LowPart: DWORD,
    pub HighPart: LONG,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LARGE_INTEGER_1 {
    pub LowPart: DWORD,
    pub HighPart: LONG,
}
pub type LONG = i32;
pub type LONGLONG = i64;
pub type NTSTATUS = i32;
pub type PDWORD_PTR = *mut ULONG_PTR;
pub type PFILETIME = *mut FILETIME;
pub type PTP_CALLBACK_ENVIRON = *mut TP_CALLBACK_ENVIRON_V3;
pub type PTP_CALLBACK_INSTANCE = *mut _TP_CALLBACK_INSTANCE;
pub type PTP_CLEANUP_GROUP = *mut _TP_CLEANUP_GROUP;
pub type PTP_CLEANUP_GROUP_CANCEL_CALLBACK =
    Option<unsafe extern "system" fn(objectcontext: PVOID, cleanupcontext: PVOID)>;
pub type PTP_POOL = *mut _TP_POOL;
pub type PTP_SIMPLE_CALLBACK =
    Option<unsafe extern "system" fn(instance: PTP_CALLBACK_INSTANCE, context: PVOID)>;
pub type PTP_TIMER = *mut _TP_TIMER;
pub type PTP_TIMER_CALLBACK = Option<
    unsafe extern "system" fn(instance: PTP_CALLBACK_INSTANCE, context: PVOID, timer: PTP_TIMER),
>;
pub type PTP_WAIT = *mut _TP_WAIT;
pub type PTP_WAIT_CALLBACK = Option<
    unsafe extern "system" fn(
        instance: PTP_CALLBACK_INSTANCE,
        context: PVOID,
        wait: PTP_WAIT,
        waitresult: TP_WAIT_RESULT,
    ),
>;
pub type PTP_WORK = *mut _TP_WORK;
pub type PTP_WORK_CALLBACK = Option<
    unsafe extern "system" fn(instance: PTP_CALLBACK_INSTANCE, context: PVOID, work: PTP_WORK),
>;
pub type PVOID = *mut core::ffi::c_void;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TP_CALLBACK_ENVIRON_V3 {
    pub Version: TP_VERSION,
    pub Pool: PTP_POOL,
    pub CleanupGroup: PTP_CLEANUP_GROUP,
    pub CleanupGroupCancelCallback: PTP_CLEANUP_GROUP_CANCEL_CALLBACK,
    pub RaceDll: PVOID,
    pub ActivationContext: *mut _ACTIVATION_CONTEXT,
    pub FinalizationCallback: PTP_SIMPLE_CALLBACK,
    pub u: TP_CALLBACK_ENVIRON_V3_0,
    pub CallbackPriority: TP_CALLBACK_PRIORITY,
    pub Size: DWORD,
}
impl Default for TP_CALLBACK_ENVIRON_V3 {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union TP_CALLBACK_ENVIRON_V3_0 {
    pub Flags: DWORD,
    pub s: TP_CALLBACK_ENVIRON_V3_0_0,
}
impl Default for TP_CALLBACK_ENVIRON_V3_0 {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TP_CALLBACK_ENVIRON_V3_0_0 {
    pub _bitfield: u32,
}
pub type TP_CALLBACK_PRIORITY = i32;
pub const TP_CALLBACK_PRIORITY_HIGH: TP_CALLBACK_PRIORITY = 0;
pub const TP_CALLBACK_PRIORITY_LOW: TP_CALLBACK_PRIORITY = 2;
pub const TP_CALLBACK_PRIORITY_NORMAL: TP_CALLBACK_PRIORITY = 1;
pub type TP_VERSION = u32;
pub type TP_WAIT_RESULT = u32;
pub type ULONG_PTR = usize;
pub const WAIT_OBJECT_0: NTSTATUS = 0x0_u32 as _;
pub const WAIT_TIMEOUT: i32 = 258;
pub type WORD = u16;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct _ACTIVATION_CONTEXT(pub u8);
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct _TP_CALLBACK_INSTANCE(pub u8);
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct _TP_CLEANUP_GROUP(pub u8);
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct _TP_POOL(pub u8);
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct _TP_TIMER(pub u8);
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct _TP_WAIT(pub u8);
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct _TP_WORK(pub u8);
