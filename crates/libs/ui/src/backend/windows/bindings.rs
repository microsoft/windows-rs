windows_core::link!("user32.dll" "system" fn AdjustWindowRectExForDpi(lprect : LPRECT, dwstyle : DWORD, bmenu : windows_core::BOOL, dwexstyle : DWORD, dpi : UINT) -> windows_core::BOOL);
windows_core::link!("kernel32.dll" "system" fn CancelWaitableTimer(htimer : HANDLE) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn ClientToScreen(hwnd : HWND, lppoint : LPPOINT) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn CloseClipboard() -> windows_core::BOOL);
windows_core::link!("kernel32.dll" "system" fn CloseHandle(hobject : HANDLE) -> windows_core::BOOL);
windows_core::link!("kernel32.dll" "system" fn CloseThreadpoolWait(pwa : PTP_WAIT));
windows_core::link!("kernel32.dll" "system" fn CreateThreadpoolWait(pfnwa : PTP_WAIT_CALLBACK, pv : PVOID, pcbe : PTP_CALLBACK_ENVIRON) -> PTP_WAIT);
windows_core::link!("kernel32.dll" "system" fn CreateWaitableTimerExW(lptimerattributes : LPSECURITY_ATTRIBUTES, lptimername : windows_core::PCWSTR, dwflags : DWORD, dwdesiredaccess : DWORD) -> HANDLE);
windows_core::link!("user32.dll" "system" fn CreateWindowExW(dwexstyle : DWORD, lpclassname : windows_core::PCWSTR, lpwindowname : windows_core::PCWSTR, dwstyle : DWORD, x : i32, y : i32, nwidth : i32, nheight : i32, hwndparent : HWND, hmenu : HMENU, hinstance : HINSTANCE, lpparam : LPVOID) -> HWND);
windows_core::link!("user32.dll" "system" fn DefWindowProcW(hwnd : HWND, msg : UINT, wparam : WPARAM, lparam : LPARAM) -> LRESULT);
windows_core::link!("user32.dll" "system" fn DestroyWindow(hwnd : HWND) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn DispatchMessageW(lpmsg : *const MSG) -> LRESULT);
windows_core::link!("dwmapi.dll" "system" fn DwmDefWindowProc(hwnd : HWND, msg : UINT, wparam : WPARAM, lparam : LPARAM, plresult : *mut LRESULT) -> windows_core::BOOL);
windows_core::link!("dwmapi.dll" "system" fn DwmExtendFrameIntoClientArea(hwnd : HWND, pmarinset : *const MARGINS) -> windows_core::HRESULT);
windows_core::link!("dwmapi.dll" "system" fn DwmGetWindowAttribute(hwnd : HWND, dwattribute : DWORD, pvattribute : PVOID, cbattribute : DWORD) -> windows_core::HRESULT);
windows_core::link!("dwmapi.dll" "system" fn DwmSetWindowAttribute(hwnd : HWND, dwattribute : DWORD, pvattribute : LPCVOID, cbattribute : DWORD) -> windows_core::HRESULT);
windows_core::link!("user32.dll" "system" fn EmptyClipboard() -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn EnableMenuItem(hmenu : HMENU, uidenableitem : UINT, uenable : UINT) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn GetActiveWindow() -> HWND);
windows_core::link!("user32.dll" "system" fn GetCapture() -> HWND);
windows_core::link!("user32.dll" "system" fn GetCaretBlinkTime() -> UINT);
windows_core::link!("user32.dll" "system" fn GetClientRect(hwnd : HWND, lprect : LPRECT) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn GetClipboardData(uformat : UINT) -> HANDLE);
windows_core::link!("user32.dll" "system" fn GetDoubleClickTime() -> UINT);
windows_core::link!("user32.dll" "system" fn GetDpiForWindow(hwnd : HWND) -> UINT);
windows_core::link!("user32.dll" "system" fn GetKeyState(nvirtkey : i32) -> SHORT);
windows_core::link!("user32.dll" "system" fn GetMessageTime() -> LONG);
windows_core::link!("user32.dll" "system" fn GetSysColor(nindex : i32) -> DWORD);
windows_core::link!("user32.dll" "system" fn GetSystemMenu(hwnd : HWND, brevert : windows_core::BOOL) -> HMENU);
windows_core::link!("user32.dll" "system" fn GetSystemMetrics(nindex : i32) -> i32);
windows_core::link!("user32.dll" "system" fn GetSystemMetricsForDpi(nindex : i32, dpi : UINT) -> i32);
#[cfg(target_arch = "x86")]
windows_core::link!("user32.dll" "system" "GetWindowLongW" fn GetWindowLongPtrW(hwnd : HWND, nindex : i32) -> LONG);
#[cfg(any(
    target_arch = "aarch64",
    target_arch = "arm64ec",
    target_arch = "x86_64"
))]
windows_core::link!("user32.dll" "system" fn GetWindowLongPtrW(hwnd : HWND, nindex : i32) -> LONG_PTR);
windows_core::link!("user32.dll" "system" fn GetWindowPlacement(hwnd : HWND, lpwndpl : *mut WINDOWPLACEMENT) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn GetWindowRect(hwnd : HWND, lprect : LPRECT) -> windows_core::BOOL);
windows_core::link!("kernel32.dll" "system" fn GlobalAlloc(uflags : UINT, dwbytes : SIZE_T) -> HGLOBAL);
windows_core::link!("kernel32.dll" "system" fn GlobalFree(hmem : HGLOBAL) -> HGLOBAL);
windows_core::link!("kernel32.dll" "system" fn GlobalLock(hmem : HGLOBAL) -> LPVOID);
windows_core::link!("kernel32.dll" "system" fn GlobalSize(hmem : HGLOBAL) -> SIZE_T);
windows_core::link!("kernel32.dll" "system" fn GlobalUnlock(hmem : HGLOBAL) -> windows_core::BOOL);
windows_core::link!("imm32.dll" "system" fn ImmAssociateContextEx(param0 : HWND, param1 : HIMC, param2 : DWORD) -> windows_core::BOOL);
windows_core::link!("imm32.dll" "system" fn ImmCreateContext() -> HIMC);
windows_core::link!("imm32.dll" "system" fn ImmDestroyContext(param0 : HIMC) -> windows_core::BOOL);
windows_core::link!("imm32.dll" "system" fn ImmGetCompositionStringW(param0 : HIMC, param1 : DWORD, lpbuf : LPVOID, dwbuflen : DWORD) -> LONG);
windows_core::link!("imm32.dll" "system" fn ImmGetContext(param0 : HWND) -> HIMC);
windows_core::link!("imm32.dll" "system" fn ImmNotifyIME(param0 : HIMC, dwaction : DWORD, dwindex : DWORD, dwvalue : DWORD) -> windows_core::BOOL);
windows_core::link!("imm32.dll" "system" fn ImmReleaseContext(param0 : HWND, param1 : HIMC) -> windows_core::BOOL);
windows_core::link!("imm32.dll" "system" fn ImmSetCandidateWindow(param0 : HIMC, lpcandidate : LPCANDIDATEFORM) -> windows_core::BOOL);
windows_core::link!("imm32.dll" "system" fn ImmSetCompositionWindow(param0 : HIMC, lpcompform : LPCOMPOSITIONFORM) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn IsClipboardFormatAvailable(format : UINT) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn IsIconic(hwnd : HWND) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn IsZoomed(hwnd : HWND) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn KillTimer(hwnd : HWND, uidevent : UINT_PTR) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn LoadCursorW(hinstance : HINSTANCE, lpcursorname : windows_core::PCWSTR) -> HCURSOR);
windows_core::link!("user32.dll" "system" fn MsgWaitForMultipleObjectsEx(ncount : DWORD, phandles : *const HANDLE, dwmilliseconds : DWORD, dwwakemask : DWORD, dwflags : DWORD) -> DWORD);
windows_core::link!("user32.dll" "system" fn OpenClipboard(hwndnewowner : HWND) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn PeekMessageW(lpmsg : LPMSG, hwnd : HWND, wmsgfiltermin : UINT, wmsgfiltermax : UINT, wremovemsg : UINT) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn PostMessageW(hwnd : HWND, msg : UINT, wparam : WPARAM, lparam : LPARAM) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn PostQuitMessage(nexitcode : i32));
windows_core::link!("advapi32.dll" "system" fn RegGetValueW(hkey : HKEY, lpsubkey : windows_core::PCWSTR, lpvalue : windows_core::PCWSTR, dwflags : DWORD, pdwtype : LPDWORD, pvdata : PVOID, pcbdata : LPDWORD) -> LSTATUS);
windows_core::link!("user32.dll" "system" fn RegisterClassW(lpwndclass : *const WNDCLASSW) -> ATOM);
windows_core::link!("user32.dll" "system" fn ReleaseCapture() -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn ScreenToClient(hwnd : HWND, lppoint : LPPOINT) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn SendMessageW(hwnd : HWND, msg : UINT, wparam : WPARAM, lparam : LPARAM) -> LRESULT);
windows_core::link!("user32.dll" "system" fn SetCapture(hwnd : HWND) -> HWND);
windows_core::link!("user32.dll" "system" fn SetClipboardData(uformat : UINT, hmem : HANDLE) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetCursor(hcursor : HCURSOR) -> HCURSOR);
windows_core::link!("user32.dll" "system" fn SetForegroundWindow(hwnd : HWND) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn SetProcessDpiAwarenessContext(value : DPI_AWARENESS_CONTEXT) -> windows_core::BOOL);
windows_core::link!("kernel32.dll" "system" fn SetThreadpoolWait(pwa : PTP_WAIT, h : HANDLE, pfttimeout : PFILETIME));
windows_core::link!("user32.dll" "system" fn SetTimer(hwnd : HWND, nidevent : UINT_PTR, uelapse : UINT, lptimerfunc : TIMERPROC) -> UINT_PTR);
windows_core::link!("kernel32.dll" "system" fn SetWaitableTimer(htimer : HANDLE, lpduetime : *const LARGE_INTEGER, lperiod : LONG, pfncompletionroutine : PTIMERAPCROUTINE, lpargtocompletionroutine : LPVOID, fresume : windows_core::BOOL) -> windows_core::BOOL);
#[cfg(target_arch = "x86")]
windows_core::link!("user32.dll" "system" "SetWindowLongW" fn SetWindowLongPtrW(hwnd : HWND, nindex : i32, dwnewlong : LONG) -> LONG);
#[cfg(any(
    target_arch = "aarch64",
    target_arch = "arm64ec",
    target_arch = "x86_64"
))]
windows_core::link!("user32.dll" "system" fn SetWindowLongPtrW(hwnd : HWND, nindex : i32, dwnewlong : LONG_PTR) -> LONG_PTR);
windows_core::link!("user32.dll" "system" fn SetWindowPlacement(hwnd : HWND, lpwndpl : *const WINDOWPLACEMENT) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn SetWindowPos(hwnd : HWND, hwndinsertafter : HWND, x : i32, y : i32, cx : i32, cy : i32, uflags : UINT) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn SetWindowTextW(hwnd : HWND, lpstring : windows_core::PCWSTR) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn ShowWindow(hwnd : HWND, ncmdshow : i32) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn SystemParametersInfoW(uiaction : UINT, uiparam : UINT, pvparam : PVOID, fwinini : UINT) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn TrackMouseEvent(lpeventtrack : LPTRACKMOUSEEVENT) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn TrackPopupMenu(hmenu : HMENU, uflags : UINT, x : i32, y : i32, nreserved : i32, hwnd : HWND, prcrect : *const RECT) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn TranslateMessage(lpmsg : *const MSG) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn ValidateRect(hwnd : HWND, lprect : *const RECT) -> windows_core::BOOL);
windows_core::link!("kernel32.dll" "system" fn WaitForSingleObject(hhandle : HANDLE, dwmilliseconds : DWORD) -> DWORD);
windows_core::link!("kernel32.dll" "system" fn WaitForThreadpoolWaitCallbacks(pwa : PTP_WAIT, fcancelpendingcallbacks : windows_core::BOOL));
windows_core::link!("icuuc.dll" "C" fn ubrk_close(bi : *mut UBreakIterator));
windows_core::link!("icuuc.dll" "C" fn ubrk_first(bi : *mut UBreakIterator) -> int32_t);
windows_core::link!("icuuc.dll" "C" fn ubrk_next(bi : *mut UBreakIterator) -> int32_t);
windows_core::link!("icuuc.dll" "C" fn ubrk_open(r#type : UBreakIteratorType, locale : *const i8, text : *const UChar, textlength : int32_t, status : *mut UErrorCode) -> *mut UBreakIterator);
pub type ATOM = u16;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CANDIDATEFORM {
    pub dwIndex: DWORD,
    pub dwStyle: DWORD,
    pub ptCurrentPos: POINT,
    pub rcArea: RECT,
}
pub const CFS_EXCLUDE: i32 = 128;
pub const CFS_POINT: i32 = 2;
pub const CF_UNICODETEXT: i32 = 13;
pub const COLOR_GRAYTEXT: i32 = 17;
pub const COLOR_HIGHLIGHT: i32 = 13;
pub const COLOR_HIGHLIGHTTEXT: i32 = 14;
pub const COLOR_HOTLIGHT: i32 = 26;
pub const COLOR_WINDOW: i32 = 5;
pub const COLOR_WINDOWTEXT: i32 = 8;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct COMPOSITIONFORM {
    pub dwStyle: DWORD,
    pub ptCurrentPos: POINT,
    pub rcArea: RECT,
}
pub const CPS_CANCEL: i32 = 4;
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CREATESTRUCTW {
    pub lpCreateParams: LPVOID,
    pub hInstance: HINSTANCE,
    pub hMenu: HMENU,
    pub hwndParent: HWND,
    pub cy: i32,
    pub cx: i32,
    pub y: i32,
    pub x: i32,
    pub style: LONG,
    pub lpszName: windows_core::PCWSTR,
    pub lpszClass: windows_core::PCWSTR,
    pub dwExStyle: DWORD,
}
impl Default for CREATESTRUCTW {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
pub const CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: i32 = 2;
pub const CS_HREDRAW: i32 = 2;
pub const CS_VREDRAW: i32 = 1;
pub const CW_USEDEFAULT: i32 = -2147483648;
pub type DPI_AWARENESS_CONTEXT = *mut DPI_AWARENESS_CONTEXT__;
pub const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: DPI_AWARENESS_CONTEXT = -4 as _;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DPI_AWARENESS_CONTEXT__ {
    pub unused: i32,
}
pub const DWMWA_CAPTION_BUTTON_BOUNDS: DWMWINDOWATTRIBUTE = 5;
pub const DWMWA_CAPTION_COLOR: DWMWINDOWATTRIBUTE = 35;
pub const DWMWA_COLOR_DEFAULT: u32 = 4294967295;
pub const DWMWA_USE_IMMERSIVE_DARK_MODE: DWMWINDOWATTRIBUTE = 20;
pub type DWMWINDOWATTRIBUTE = i32;
pub type DWORD = u32;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FILETIME {
    pub dwLowDateTime: DWORD,
    pub dwHighDateTime: DWORD,
}
pub const GCS_COMPSTR: i32 = 8;
pub const GCS_CURSORPOS: i32 = 128;
pub const GCS_RESULTSTR: i32 = 2048;
pub const GMEM_MOVEABLE: i32 = 2;
pub const GWLP_USERDATA: i32 = -21;
pub const GWL_EXSTYLE: i32 = -20;
pub const GWL_STYLE: i32 = -16;
pub type HANDLE = *mut core::ffi::c_void;
pub type HBRUSH = *mut HBRUSH__;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HBRUSH__ {
    pub unused: i32,
}
pub const HCF_HIGHCONTRASTON: i32 = 1;
pub type HCURSOR = *mut HICON__;
pub type HGLOBAL = *mut core::ffi::c_void;
pub type HICON = *mut HICON__;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HICON__ {
    pub unused: i32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HIGHCONTRASTW {
    pub cbSize: UINT,
    pub dwFlags: DWORD,
    pub lpszDefaultScheme: windows_core::PWSTR,
}
pub type HIMC = *mut HIMC__;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HIMC__ {
    pub unused: i32,
}
pub type HINSTANCE = *mut HINSTANCE__;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HINSTANCE__ {
    pub unused: i32,
}
pub type HKEY = *mut HKEY__;
pub const HKEY_CURRENT_USER: HKEY = -2147483647 as _;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HKEY__ {
    pub unused: i32,
}
pub type HMENU = *mut HMENU__;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HMENU__ {
    pub unused: i32,
}
pub const HTCAPTION: i32 = 2;
pub const HTCLIENT: i32 = 1;
pub const HTTOP: i32 = 12;
pub type HWND = *mut HWND__;
pub const HWND_MESSAGE: HWND = -3 as _;
pub const HWND_NOTOPMOST: HWND = -2 as _;
pub const HWND_TOPMOST: HWND = -1 as _;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HWND__ {
    pub unused: i32,
}
pub const IDC_ARROW: windows_core::PCWSTR = windows_core::PCWSTR(32512 as _);
pub const IDC_CROSS: windows_core::PCWSTR = windows_core::PCWSTR(32515 as _);
pub const IDC_HAND: windows_core::PCWSTR = windows_core::PCWSTR(32649 as _);
pub const IDC_IBEAM: windows_core::PCWSTR = windows_core::PCWSTR(32513 as _);
pub const IDC_SIZEWE: windows_core::PCWSTR = windows_core::PCWSTR(32644 as _);
pub const ISC_SHOWUICOMPOSITIONWINDOW: u32 = 2147483648;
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
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LARGE_INTEGER_0 {
    pub LowPart: DWORD,
    pub HighPart: LONG,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LARGE_INTEGER_1 {
    pub LowPart: DWORD,
    pub HighPart: LONG,
}
pub type LONG = i32;
pub type LONGLONG = i64;
#[cfg_attr(target_arch = "x86", allow(dead_code))]
pub type LONG_PTR = isize;
pub type LPARAM = isize;
pub type LPCANDIDATEFORM = *mut CANDIDATEFORM;
pub type LPCOMPOSITIONFORM = *mut COMPOSITIONFORM;
pub type LPCVOID = *const core::ffi::c_void;
pub type LPDWORD = *mut u32;
pub type LPMSG = *mut MSG;
pub type LPPOINT = *mut POINT;
pub type LPRECT = *mut RECT;
pub type LPSECURITY_ATTRIBUTES = *mut SECURITY_ATTRIBUTES;
pub type LPTRACKMOUSEEVENT = *mut TRACKMOUSEEVENT;
pub type LPVOID = *mut core::ffi::c_void;
pub type LRESULT = isize;
pub type LSTATUS = i32;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MARGINS {
    pub cxLeftWidth: i32,
    pub cxRightWidth: i32,
    pub cyTopHeight: i32,
    pub cyBottomHeight: i32,
}
pub const MF_BYCOMMAND: i32 = 0;
pub const MF_ENABLED: i32 = 0;
pub const MF_GRAYED: i32 = 1;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MINMAXINFO {
    pub ptReserved: POINT,
    pub ptMaxSize: POINT,
    pub ptMaxPosition: POINT,
    pub ptMinTrackSize: POINT,
    pub ptMaxTrackSize: POINT,
}
pub const MK_CONTROL: i32 = 8;
pub const MK_SHIFT: i32 = 4;
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: UINT,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: DWORD,
    pub pt: POINT,
}
impl Default for MSG {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
pub const MWMO_INPUTAVAILABLE: i32 = 4;
pub const NI_COMPOSITIONSTR: i32 = 21;
pub type PFILETIME = *mut FILETIME;
pub const PM_REMOVE: i32 = 1;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct POINT {
    pub x: LONG,
    pub y: LONG,
}
pub type PTIMERAPCROUTINE = Option<
    unsafe extern "system" fn(
        lpargtocompletionroutine: LPVOID,
        dwtimerlowvalue: DWORD,
        dwtimerhighvalue: DWORD,
    ),
>;
pub type PTP_CALLBACK_ENVIRON = *mut TP_CALLBACK_ENVIRON_V3;
pub type PTP_CALLBACK_INSTANCE = *mut _TP_CALLBACK_INSTANCE;
pub type PTP_CLEANUP_GROUP = *mut _TP_CLEANUP_GROUP;
pub type PTP_CLEANUP_GROUP_CANCEL_CALLBACK =
    Option<unsafe extern "system" fn(objectcontext: PVOID, cleanupcontext: PVOID)>;
pub type PTP_POOL = *mut _TP_POOL;
pub type PTP_SIMPLE_CALLBACK =
    Option<unsafe extern "system" fn(instance: PTP_CALLBACK_INSTANCE, context: PVOID)>;
pub type PTP_WAIT = *mut _TP_WAIT;
pub type PTP_WAIT_CALLBACK = Option<
    unsafe extern "system" fn(
        instance: PTP_CALLBACK_INSTANCE,
        context: PVOID,
        wait: PTP_WAIT,
        waitresult: TP_WAIT_RESULT,
    ),
>;
pub type PVOID = *mut core::ffi::c_void;
pub const QS_ALLINPUT: i32 = 7423;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RECT {
    pub left: LONG,
    pub top: LONG,
    pub right: LONG,
    pub bottom: LONG,
}
pub const RRF_RT_REG_DWORD: i32 = 16;
pub const SC_MAXIMIZE: i32 = 61488;
pub const SC_MINIMIZE: i32 = 61472;
pub const SC_MOVE: i32 = 61456;
pub const SC_RESTORE: i32 = 61728;
pub const SC_SIZE: i32 = 61440;
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SECURITY_ATTRIBUTES {
    pub nLength: DWORD,
    pub lpSecurityDescriptor: LPVOID,
    pub bInheritHandle: windows_core::BOOL,
}
impl Default for SECURITY_ATTRIBUTES {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
pub type SHORT = i16;
pub type SIZE_T = usize;
pub const SM_CXDOUBLECLK: i32 = 36;
pub const SM_CXDRAG: i32 = 68;
pub const SM_CXPADDEDBORDER: i32 = 92;
pub const SM_CYCAPTION: i32 = 4;
pub const SM_CYDOUBLECLK: i32 = 37;
pub const SM_CYDRAG: i32 = 69;
pub const SM_CYSIZEFRAME: i32 = 33;
pub const SPI_GETCARETTIMEOUT: i32 = 8226;
pub const SPI_GETCLIENTAREAANIMATION: i32 = 4162;
pub const SPI_GETHIGHCONTRAST: i32 = 66;
pub const SPI_GETWHEELSCROLLCHARS: i32 = 108;
pub const SPI_GETWHEELSCROLLLINES: i32 = 104;
pub const SWP_FRAMECHANGED: i32 = 32;
pub const SWP_NOACTIVATE: i32 = 16;
pub const SWP_NOMOVE: i32 = 2;
pub const SWP_NOSIZE: i32 = 1;
pub const SWP_NOZORDER: i32 = 4;
pub const SW_HIDE: i32 = 0;
pub const SW_RESTORE: i32 = 9;
pub const SW_SHOWMAXIMIZED: i32 = 3;
pub const SW_SHOWMINIMIZED: i32 = 2;
pub const SW_SHOWNORMAL: i32 = 1;
pub const SYNCHRONIZE: i32 = 1048576;
pub type TIMERPROC =
    Option<unsafe extern "system" fn(param0: HWND, param1: UINT, param2: UINT_PTR, param3: DWORD)>;
pub const TIMER_MODIFY_STATE: i32 = 2;
pub const TME_LEAVE: i32 = 2;
pub const TPM_RETURNCMD: i32 = 256;
pub const TPM_RIGHTBUTTON: i32 = 2;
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
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TP_CALLBACK_ENVIRON_V3_0_0 {
    pub _bitfield: u32,
}
impl TP_CALLBACK_ENVIRON_V3_0_0 {
    pub fn LongFunction(&self) -> DWORD {
        (self._bitfield) & 1
    }
    pub fn set_LongFunction(&mut self, value: DWORD) {
        self._bitfield = (self._bitfield & !1) | (value & 1);
    }
    pub fn Persistent(&self) -> DWORD {
        (self._bitfield >> 1) & 1
    }
    pub fn set_Persistent(&mut self, value: DWORD) {
        self._bitfield = (self._bitfield & !(1 << 1)) | ((value & 1) << 1);
    }
    pub fn Private(&self) -> DWORD {
        self._bitfield >> 2
    }
    pub fn set_Private(&mut self, value: DWORD) {
        self._bitfield = (self._bitfield & !(1073741823 << 2)) | ((value & 1073741823) << 2);
    }
}
pub type TP_CALLBACK_PRIORITY = i32;
pub type TP_VERSION = u32;
pub type TP_WAIT_RESULT = u32;
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TRACKMOUSEEVENT {
    pub cbSize: DWORD,
    pub dwFlags: DWORD,
    pub hwndTrack: HWND,
    pub dwHoverTime: DWORD,
}
impl Default for TRACKMOUSEEVENT {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
pub const UBRK_CHARACTER: UBreakIteratorType = 0;
pub const UBRK_DONE: int32_t = 0xFFFFFFFF_u32 as _;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct UBreakIterator(pub u8);
pub type UBreakIteratorType = i32;
pub type UChar = u16;
pub type UErrorCode = i32;
pub type UINT = u32;
pub type UINT_PTR = usize;
pub const USER_TIMER_MINIMUM: i32 = 10;
pub const U_ZERO_ERROR: UErrorCode = 0;
pub const VK_BACK: i32 = 8;
pub const VK_CONTROL: i32 = 17;
pub const VK_DELETE: i32 = 46;
pub const VK_DOWN: i32 = 40;
pub const VK_END: i32 = 35;
pub const VK_ESCAPE: i32 = 27;
pub const VK_F10: i32 = 121;
pub const VK_HOME: i32 = 36;
pub const VK_LEFT: i32 = 37;
pub const VK_MENU: i32 = 18;
pub const VK_NEXT: i32 = 34;
pub const VK_PRIOR: i32 = 33;
pub const VK_RETURN: i32 = 13;
pub const VK_RIGHT: i32 = 39;
pub const VK_SHIFT: i32 = 16;
pub const VK_SPACE: i32 = 32;
pub const VK_TAB: i32 = 9;
pub const VK_UP: i32 = 38;
pub const WAIT_FAILED: DWORD = 4294967295;
pub const WAIT_OBJECT_0: windows_core::NTSTATUS = windows_core::NTSTATUS(0x0_u32 as _);
pub const WAIT_TIMEOUT: i32 = 258;
pub const WHEEL_DELTA: i32 = 120;
pub const WHEEL_PAGESCROLL: u32 = 4294967295;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WINDOWPLACEMENT {
    pub length: UINT,
    pub flags: UINT,
    pub showCmd: UINT,
    pub ptMinPosition: POINT,
    pub ptMaxPosition: POINT,
    pub rcNormalPosition: RECT,
}
pub const WM_APP: i32 = 32768;
pub const WM_CAPTURECHANGED: i32 = 533;
pub const WM_CHAR: i32 = 258;
pub const WM_CLOSE: i32 = 16;
pub const WM_CONTEXTMENU: i32 = 123;
pub const WM_CREATE: i32 = 1;
pub const WM_DESTROY: i32 = 2;
pub const WM_DPICHANGED: i32 = 736;
pub const WM_ENDSESSION: i32 = 22;
pub const WM_ENTERMENULOOP: i32 = 529;
pub const WM_ENTERSIZEMOVE: i32 = 561;
pub const WM_ERASEBKGND: i32 = 20;
pub const WM_EXITMENULOOP: i32 = 530;
pub const WM_EXITSIZEMOVE: i32 = 562;
pub const WM_GETMINMAXINFO: i32 = 36;
pub const WM_GETOBJECT: i32 = 61;
pub const WM_IME_COMPOSITION: i32 = 271;
pub const WM_IME_ENDCOMPOSITION: i32 = 270;
pub const WM_IME_SETCONTEXT: i32 = 641;
pub const WM_IME_STARTCOMPOSITION: i32 = 269;
pub const WM_KEYDOWN: i32 = 256;
pub const WM_KEYUP: i32 = 257;
pub const WM_KILLFOCUS: i32 = 8;
pub const WM_LBUTTONDOWN: i32 = 513;
pub const WM_LBUTTONUP: i32 = 514;
pub const WM_MOUSEHWHEEL: i32 = 526;
pub const WM_MOUSELEAVE: i32 = 675;
pub const WM_MOUSEMOVE: i32 = 512;
pub const WM_MOUSEWHEEL: i32 = 522;
pub const WM_NCCALCSIZE: i32 = 131;
pub const WM_NCCREATE: i32 = 129;
pub const WM_NCDESTROY: i32 = 130;
pub const WM_NCHITTEST: i32 = 132;
pub const WM_NCLBUTTONDOWN: i32 = 161;
pub const WM_NCMBUTTONDOWN: i32 = 167;
pub const WM_NCRBUTTONDOWN: i32 = 164;
pub const WM_NCRBUTTONUP: i32 = 165;
pub const WM_PAINT: i32 = 15;
pub const WM_QUIT: i32 = 18;
pub const WM_SETCURSOR: i32 = 32;
pub const WM_SETFOCUS: i32 = 7;
pub const WM_SETTINGCHANGE: i32 = 26;
pub const WM_SIZE: i32 = 5;
pub const WM_SYSCHAR: i32 = 262;
pub const WM_SYSCOLORCHANGE: i32 = 21;
pub const WM_SYSCOMMAND: i32 = 274;
pub const WM_SYSKEYDOWN: i32 = 260;
pub const WM_SYSKEYUP: i32 = 261;
pub const WM_TIMER: i32 = 275;
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct WNDCLASSW {
    pub style: UINT,
    pub lpfnWndProc: WNDPROC,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: windows_core::PCWSTR,
    pub lpszClassName: windows_core::PCWSTR,
}
impl Default for WNDCLASSW {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
pub type WNDPROC = Option<
    unsafe extern "system" fn(
        param0: HWND,
        param1: UINT,
        param2: WPARAM,
        param3: LPARAM,
    ) -> LRESULT,
>;
pub type WPARAM = usize;
pub const WPF_RESTORETOMAXIMIZED: i32 = 2;
pub const WS_EX_NOREDIRECTIONBITMAP: i32 = 2097152;
pub const WS_EX_TOPMOST: i32 = 8;
pub const WS_MAXIMIZE: i32 = 16777216;
pub const WS_MINIMIZEBOX: i32 = 131072;
pub const WS_OVERLAPPEDWINDOW: i32 = 13565952;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct _ACTIVATION_CONTEXT(pub u8);
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct _TP_CALLBACK_INSTANCE(pub u8);
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct _TP_CLEANUP_GROUP(pub u8);
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct _TP_POOL(pub u8);
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct _TP_WAIT(pub u8);
pub type int32_t = i32;
