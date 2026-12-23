//! Drives the fixture through UI Automation from another process, as screen readers do.

#![expect(non_snake_case, non_camel_case_types, non_upper_case_globals)]

use std::process::{Child, Command};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};
use windows_core::*;

#[expect(clippy::upper_case_acronyms, clippy::useless_transmute)]
mod bindings {
    include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
}
use bindings::*;

const UIA_E_ELEMENTNOTENABLED: HRESULT = HRESULT(0x80040200u32 as i32);
const UIA_E_ELEMENTNOTAVAILABLE: HRESULT = HRESULT(0x80040201u32 as i32);
const E_INVALIDARG: HRESULT = HRESULT(0x80070057u32 as i32);
const E_INVALIDOPERATION: HRESULT = HRESULT(0x80131509u32 as i32);
const TIMEOUT: Duration = Duration::from_secs(10);

mod access;
mod lifecycle;
mod posted;
mod system;
mod title_bar;

/// One fixture process at a time, so each finds only its own window.
static SERIAL: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq)]
enum Observed {
    Property(String, PROPERTYID, String),
    Structure(StructureChangeType),
    Event(String, i32),
}

#[derive(Default)]
struct Log {
    events: Mutex<Vec<Observed>>,
    changed: Condvar,
}

impl Log {
    /// Records an event. It runs in a COM callback, where a panic aborts the process, so it
    /// also records after a test thread panicked with the lock held.
    fn push(&self, event: Observed) {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
        self.changed.notify_all();
    }

    /// Waits for an event the client receives, failing with what arrived instead.
    fn wait(&self, expected: &Observed) {
        self.wait_for(&format!("{expected:?}"), |event| event == expected);
    }

    /// Waits for an event that matches `matches`, failing with what arrived instead.
    fn wait_for(&self, expected: &str, matches: impl Fn(&Observed) -> bool) {
        if let Err(got) = self.wait_matching(matches) {
            panic!("{expected} not raised; got {got:?}");
        }
    }

    fn wait_matching(
        &self,
        matches: impl Fn(&Observed) -> bool,
    ) -> std::result::Result<(), Vec<Observed>> {
        let deadline = Instant::now() + TIMEOUT;
        let mut events = self.events.lock().unwrap();
        while !events.iter().any(&matches) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(events.clone());
            }
            events = self.changed.wait_timeout(events, left).unwrap().0;
        }
        Ok(())
    }

    /// Forgets the events received so far, so that waits observe only later ones.
    fn clear(&self) {
        self.events.lock().unwrap().clear();
    }
}

struct Handler(Arc<Log>);

implement_decl! {
    impl Handler as Handler_Impl: [
        IUIAutomationPropertyChangedEventHandler,
        IUIAutomationStructureChangedEventHandler,
        IUIAutomationEventHandler,
    ]
}

/// Identifies the sender by its automation id, or its name if it has none.
fn automation_id(sender: Ref<IUIAutomationElement>) -> Option<String> {
    let sender = sender.ok().ok()?;
    let mut id = unsafe { sender.CurrentAutomationId().ok()? };
    if id.is_empty() {
        id = unsafe { sender.CurrentName().ok()? };
    }
    Some(String::from_utf16_lossy(&id))
}

fn text(value: &VARIANT) -> String {
    unsafe {
        let inner = &value.Anonymous.Anonymous;
        match inner.vt as VARENUM {
            VT_BSTR => String::from_utf16_lossy(&inner.Anonymous.bstrVal),
            VT_I4 => inner.Anonymous.lVal.to_string(),
            VT_R8 => inner.Anonymous.dblVal.to_string(),
            VT_BOOL => (inner.Anonymous.boolVal != 0).to_string(),
            vt => format!("vt {vt}"),
        }
    }
}

impl IUIAutomationPropertyChangedEventHandler_Impl for Handler_Impl {
    fn HandlePropertyChangedEvent(
        &self,
        sender: Ref<IUIAutomationElement>,
        property: PROPERTYID,
        value: &VARIANT,
    ) -> HRESULT {
        if let Some(id) = automation_id(sender) {
            self.0.push(Observed::Property(id, property, text(value)));
        }
        HRESULT(0)
    }
}

impl IUIAutomationEventHandler_Impl for Handler_Impl {
    fn HandleAutomationEvent(&self, sender: Ref<IUIAutomationElement>, event: i32) -> HRESULT {
        if let Some(id) = automation_id(sender) {
            self.0.push(Observed::Event(id, event));
        }
        HRESULT(0)
    }
}

impl IUIAutomationStructureChangedEventHandler_Impl for Handler_Impl {
    fn HandleStructureChangedEvent(
        &self,
        _: Ref<IUIAutomationElement>,
        change: StructureChangeType,
        _: *mut SAFEARRAY,
    ) -> HRESULT {
        self.0.push(Observed::Structure(change));
        HRESULT(0)
    }
}

fn int(value: i32) -> VARIANT {
    VARIANT {
        Anonymous: tagVARIANT_0 {
            Anonymous: core::mem::ManuallyDrop::new(tagVARIANT_0_0 {
                vt: VT_I4 as u16,
                Anonymous: tagVARIANT_0_0_0 { lVal: value },
                ..Default::default()
            }),
        },
    }
}

fn string(value: &str) -> VARIANT {
    VARIANT {
        Anonymous: tagVARIANT_0 {
            Anonymous: core::mem::ManuallyDrop::new(tagVARIANT_0_0 {
                vt: VT_BSTR as u16,
                Anonymous: tagVARIANT_0_0_0 {
                    bstrVal: core::mem::ManuallyDrop::new(BSTR::from(value)),
                },
                ..Default::default()
            }),
        },
    }
}

/// Whether Teams is running. UI Automation's event thread connects to each top-level window as it
/// is shown; Teams shows windows that it destroys within milliseconds without answering, and the
/// connection then blocks the client for its 60 s timeout.
fn teams_is_running() -> bool {
    static RUNNING: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *RUNNING.get_or_init(|| unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS as u32, 0);
        if snapshot as isize == -1 {
            return false;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        let mut more = Process32FirstW(snapshot, &mut entry).as_bool();
        while more && !found {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(260);
            found = String::from_utf16_lossy(&entry.szExeFile[..len])
                .eq_ignore_ascii_case("ms-teams.exe");
            more = Process32NextW(snapshot, &mut entry).as_bool();
        }
        CloseHandle(snapshot).unwrap();
        found
    })
}

/// A running fixture and a UI Automation client attached to its window.
struct Fixture {
    child: Process,
    client: IUIAutomation,
    window: IUIAutomationElement,
    log: Arc<Log>,
    _serial: MutexGuard<'static, ()>,
}

use std::sync::MutexGuard;

impl Fixture {
    fn start() -> Self {
        Self::start_args(&[])
    }

    /// Starts a fixture executable and attaches to the first window it shows.
    fn start_with(path: &str) -> Self {
        let serial = Self::prepare();
        let child = Process(Command::new(path).spawn().unwrap());
        Self::attach(child, serial)
    }

    /// Starts the fixture with command-line arguments and its standard input and output piped.
    fn start_args(args: &[&str]) -> Self {
        let serial = Self::prepare();
        let child = Process(
            Command::new(env!("CARGO_BIN_EXE_test-ui"))
                .args(args)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap(),
        );
        Self::attach(child, serial)
    }

    /// Serializes fixtures and prepares this process to be their client.
    fn prepare() -> MutexGuard<'static, ()> {
        let serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
        // Captured output is shown only for failing tests, which is when this matters.
        if teams_is_running() {
            eprintln!(
                "ms-teams.exe is running: its transient windows can stall UI Automation clients \
                 for 60 s and fail this test (see crates/tests/libs/ui/readme.md)"
            );
        }
        unsafe {
            // Screen readers are DPI aware and see physical coordinates. Fails after the first
            // fixture, once the process already has this awareness.
            _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            CoInitializeEx(core::ptr::null_mut(), COINIT_MULTITHREADED as u32)
                .ok()
                .unwrap();
        }
        serial
    }

    fn client() -> IUIAutomation {
        unsafe {
            let mut raw = core::ptr::null_mut();
            CoCreateInstance(
                &CUIAutomation,
                core::ptr::null_mut(),
                CLSCTX_INPROC_SERVER as u32,
                &IUIAutomation::IID,
                &mut raw,
            )
            .ok()
            .unwrap();
            IUIAutomation::from_raw(raw)
        }
    }

    /// Attaches a UI Automation client to the first window `child` shows.
    fn attach(child: Process, serial: MutexGuard<'static, ()>) -> Self {
        let client = Self::client();
        // The window appears when the fixture shows it; there is no earlier signal to wait on.
        let condition = unsafe {
            client
                .CreatePropertyCondition(UIA_ProcessIdPropertyId, &int(child.id() as i32))
                .unwrap()
        };
        let root = unsafe { client.GetRootElement().unwrap() };
        let deadline = Instant::now() + TIMEOUT;
        let window = loop {
            if let Ok(window) = unsafe { root.FindFirst(TreeScope_Children, &condition) } {
                break window;
            }
            assert!(Instant::now() < deadline, "fixture window not found");
            std::thread::sleep(Duration::from_millis(20));
        };
        let log = Arc::new(Log::default());
        let handler = ComObject::new(Handler(log.clone()));
        let mut properties = [
            UIA_ToggleToggleStatePropertyId,
            UIA_RangeValueValuePropertyId,
            UIA_NamePropertyId,
            UIA_ValueValuePropertyId,
            UIA_ExpandCollapseExpandCollapseStatePropertyId,
            UIA_ScrollVerticalScrollPercentPropertyId,
        ];
        unsafe {
            client
                .AddPropertyChangedEventHandlerNativeArray(
                    &window,
                    TreeScope_Subtree,
                    None,
                    handler.as_interface::<IUIAutomationPropertyChangedEventHandler>(),
                    properties.as_mut_ptr(),
                    properties.len() as i32,
                )
                .ok()
                .unwrap();
            client
                .AddStructureChangedEventHandler(
                    &window,
                    TreeScope_Subtree,
                    None,
                    handler.as_interface::<IUIAutomationStructureChangedEventHandler>(),
                )
                .ok()
                .unwrap();
            for event in [
                UIA_Text_TextChangedEventId,
                UIA_Text_TextSelectionChangedEventId,
                UIA_SelectionItem_ElementSelectedEventId,
            ] {
                client
                    .AddAutomationEventHandler(
                        event,
                        &window,
                        TreeScope_Subtree,
                        None,
                        handler.as_interface::<IUIAutomationEventHandler>(),
                    )
                    .ok()
                    .unwrap();
            }
        }
        Self {
            child,
            client,
            window,
            log,
            _serial: serial,
        }
    }

    /// Records name changes in another of the fixture's windows, such as one it opened later, in
    /// the same log as the main window's events.
    fn watch_names(&self, window: &IUIAutomationElement) {
        let handler = ComObject::new(Handler(self.log.clone()));
        let mut properties = [UIA_NamePropertyId];
        unsafe {
            self.client
                .AddPropertyChangedEventHandlerNativeArray(
                    window,
                    TreeScope_Subtree,
                    None,
                    handler.as_interface::<IUIAutomationPropertyChangedEventHandler>(),
                    properties.as_mut_ptr(),
                    properties.len() as i32,
                )
                .ok()
                .unwrap();
        }
    }

    fn search(&self, property: PROPERTYID, value: &str) -> Option<IUIAutomationElement> {
        unsafe {
            let condition = self
                .client
                .CreatePropertyCondition(property, &string(value))
                .unwrap();
            self.window
                .FindFirst(TreeScope_Descendants, &condition)
                .ok()
        }
    }

    fn find(&self, id: &str) -> IUIAutomationElement {
        self.search(UIA_AutomationIdPropertyId, id)
            .unwrap_or_else(|| panic!("{id} not found"))
    }

    fn try_find(&self, id: &str) -> bool {
        self.search(UIA_AutomationIdPropertyId, id).is_some()
    }

    fn hwnd(&self) -> HWND {
        unsafe { self.window.CurrentNativeWindowHandle().unwrap().cast() }
    }

    /// Posts a message to the main window, as the system queues input to it.
    fn post(&self, message: i32, wparam: usize, lparam: isize) {
        let posted = unsafe { PostMessageW(self.hwnd(), message as u32, wparam, lparam) };
        assert!(posted.as_bool(), "posting {message:#x}");
    }

    /// The center of `element` in client coordinates, packed as mouse messages carry them.
    fn client_point(&self, element: &IUIAutomationElement) -> isize {
        let mut point = center(element);
        unsafe { ScreenToClient(self.hwnd(), &mut point).ok().unwrap() };
        pack(point)
    }

    fn press(&self, element: &IUIAutomationElement) {
        let point = self.client_point(element);
        self.post(WM_MOUSEMOVE, 0, point);
        self.post(WM_LBUTTONDOWN, MK_LBUTTON as usize, point);
    }

    fn release(&self, element: &IUIAutomationElement) {
        self.post(WM_LBUTTONUP, 0, self.client_point(element));
    }

    fn click(&self, element: &IUIAutomationElement) {
        self.press(element);
        self.release(element);
    }

    /// Posts one wheel notch toward the user over `element`, with `keys` such as `MK_SHIFT`.
    fn wheel(&self, message: i32, element: &IUIAutomationElement, keys: i32) {
        let delta = -120i16 as u16 as usize;
        self.post(message, delta << 16 | keys as usize, pack(center(element)));
    }

    /// Posts a key press and release, with the character the system translates it to.
    fn key(&self, key: i32, ch: Option<char>) {
        self.post(WM_KEYDOWN, key as usize, 0);
        if let Some(ch) = ch {
            self.post(WM_CHAR, ch as usize, 0);
        }
        self.post(WM_KEYUP, key as usize, 0);
    }

    /// Posts the UTF-16 code units of `text`, as the system delivers typed characters.
    fn type_text(&self, text: &str) {
        for unit in text.encode_utf16() {
            self.post(WM_CHAR, unit as usize, 0);
        }
    }

    /// The name of an element, read again.
    fn name(&self, id: &str) -> String {
        unsafe { String::from_utf16_lossy(&self.find(id).CurrentName().unwrap()) }
    }

    /// Waits until the input posted so far is applied and published. UIA actions are posted to
    /// the window and applied in order with input, so once invoking the site link shows in the
    /// visits label, the earlier input is done and its frame is published. Not for use while a
    /// popup or modal is open, which takes UIA requests.
    fn sync(&self) {
        let before = self.name("visits");
        let count: u32 = before.rsplit(' ').next().unwrap().parse().unwrap();
        let after = format!("Visit the site, visited {}", count + 1);
        unsafe {
            self.search(UIA_NamePropertyId, "site")
                .unwrap()
                .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                .unwrap()
                .Invoke()
                .unwrap();
        }
        self.log.wait(&Observed::Property(
            "visits".into(),
            UIA_NamePropertyId,
            after,
        ));
    }
    /// Asks the window to close as a user would.
    fn request_close(&self) {
        unsafe {
            let hwnd = self.window.CurrentNativeWindowHandle().unwrap();
            assert!(PostMessageW(hwnd.cast(), WM_CLOSE as u32, 0, 0).as_bool());
        }
    }

    /// Closes the window as a user would and expects a clean exit.
    fn close(mut self) {
        unsafe { self.client.RemoveAllEventHandlers().ok().unwrap() };
        self.request_close();
        self.exited();
    }

    /// Expects the fixture to exit cleanly.
    fn exited(&mut self) {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(status.success(), "{status}");
                return;
            }
            assert!(Instant::now() < deadline, "fixture did not exit");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// The center of an element in screen pixels.
fn center(element: &IUIAutomationElement) -> POINT {
    let bounds = unsafe { element.CurrentBoundingRectangle().unwrap() };
    POINT {
        x: (bounds.left + bounds.right) / 2,
        y: (bounds.top + bounds.bottom) / 2,
    }
}

/// Packs a point as the low and high words of a mouse message's `lparam`.
fn pack(point: POINT) -> isize {
    (point.y as u16 as isize) << 16 | point.x as u16 as isize
}

/// A fixture process, killed when dropped so a failed test does not leave it running.
struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        _ = self.0.kill();
        _ = self.0.wait();
    }
}

impl core::ops::Deref for Process {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.0
    }
}

impl core::ops::DerefMut for Process {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}

fn invoke_element(element: &IUIAutomationElement) {
    unsafe {
        let pattern: IUIAutomationInvokePattern =
            element.GetCurrentPatternAs(UIA_InvokePatternId).unwrap();
        pattern.Invoke().ok().unwrap();
    }
}

fn wait_until(what: &str, done: &dyn Fn() -> bool) {
    let deadline = Instant::now() + TIMEOUT;
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}
