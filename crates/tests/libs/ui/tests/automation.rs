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
        let deadline = Instant::now() + TIMEOUT;
        let mut events = self.events.lock().unwrap();
        while !events.iter().any(&matches) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                let got = events.clone();
                drop(events);
                panic!("{expected} not raised; got {got:?}");
            }
            events = self.changed.wait_timeout(events, left).unwrap().0;
        }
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
        Self::start_with(env!("CARGO_BIN_EXE_test-ui"))
    }

    /// Starts a fixture executable and attaches to the first window it shows.
    fn start_with(path: &str) -> Self {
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
        let client: IUIAutomation = unsafe {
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
        };
        let child = Process(Command::new(path).spawn().unwrap());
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

#[test]
fn controls_expose_types_names_and_state() {
    let fixture = Fixture::start();
    unsafe {
        let check = fixture.find("check");
        assert_eq!(
            check.CurrentControlType().unwrap(),
            UIA_CheckBoxControlTypeId
        );
        assert_eq!(check.CurrentName().unwrap(), "Remember me");
        let toggle: IUIAutomationTogglePattern =
            check.GetCurrentPatternAs(UIA_TogglePatternId).unwrap();
        assert_eq!(toggle.CurrentToggleState().unwrap(), 0);

        let disabled = fixture.find("disabled");
        assert_eq!(
            disabled.CurrentControlType().unwrap(),
            UIA_ButtonControlTypeId
        );
        assert!(!disabled.CurrentIsEnabled().unwrap().as_bool());

        let volume = fixture.find("volume");
        assert_eq!(
            volume.CurrentControlType().unwrap(),
            UIA_SliderControlTypeId
        );
        assert_eq!(volume.CurrentName().unwrap(), "Volume");
        let range: IUIAutomationRangeValuePattern =
            volume.GetCurrentPatternAs(UIA_RangeValuePatternId).unwrap();
        assert_eq!(
            (
                range.CurrentMinimum().unwrap(),
                range.CurrentMaximum().unwrap()
            ),
            (0.0, 100.0)
        );

        let label = fixture.find("volume-label");
        assert_eq!(label.CurrentControlType().unwrap(), UIA_TextControlTypeId);
        assert!(!label.CurrentIsOffscreen().unwrap().as_bool());
    }
    fixture.close();
}

#[test]
fn patterns_reach_the_app_and_changes_raise_events() {
    let fixture = Fixture::start();
    unsafe {
        let toggle: IUIAutomationTogglePattern = fixture
            .find("check")
            .GetCurrentPatternAs(UIA_TogglePatternId)
            .unwrap();
        toggle.Toggle().ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "check".into(),
            UIA_ToggleToggleStatePropertyId,
            ToggleState_On.to_string(),
        ));
        // Events follow the published snapshot, so reads agree with them.
        assert_eq!(toggle.CurrentToggleState().unwrap(), ToggleState_On);

        let range: IUIAutomationRangeValuePattern = fixture
            .find("volume")
            .GetCurrentPatternAs(UIA_RangeValuePatternId)
            .unwrap();
        range.SetValue(40.0).ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "volume".into(),
            UIA_RangeValueValuePropertyId,
            "40".into(),
        ));
        fixture.log.wait(&Observed::Property(
            "volume-label".into(),
            UIA_NamePropertyId,
            "Volume 40".into(),
        ));
        assert_eq!(range.SetValue(1000.0), E_INVALIDARG);

        // The new label is a child of the window itself, whose runtime id UIA owns.
        assert!(!fixture.try_find("extra"));
        let add: IUIAutomationInvokePattern = fixture
            .find("add")
            .GetCurrentPatternAs(UIA_InvokePatternId)
            .unwrap();
        add.Invoke().ok().unwrap();
        fixture.log.wait(&Observed::Structure(
            StructureChangeType_ChildrenInvalidated,
        ));
        assert!(fixture.try_find("extra"));

        let disabled: IUIAutomationInvokePattern = fixture
            .find("disabled")
            .GetCurrentPatternAs(UIA_InvokePatternId)
            .unwrap();
        assert_eq!(disabled.Invoke(), UIA_E_ELEMENTNOTENABLED);
    }
    fixture.close();
}

#[test]
fn bounds_are_on_screen_and_points_find_elements() {
    let fixture = Fixture::start();
    unsafe {
        let window = fixture.window.CurrentBoundingRectangle().unwrap();
        let check = fixture.find("check").CurrentBoundingRectangle().unwrap();
        assert!(
            check.left > window.left
                && check.top > window.top
                && check.right < window.right
                && check.bottom < window.bottom
                && check.right > check.left
                && check.bottom > check.top,
            "{check:?} not inside {window:?}"
        );
        // Needs the fixture window on top at that point; another window there fails the test.
        let center = POINT {
            x: (check.left + check.right) / 2,
            y: (check.top + check.bottom) / 2,
        };
        let found = fixture.client.ElementFromPoint(center).unwrap();
        assert_eq!(
            found.CurrentAutomationId().unwrap(),
            "check",
            "{center:?} found {:?} ({:?}) in window {:?}",
            found.CurrentName().unwrap(),
            found.CurrentControlType().unwrap(),
            found.CurrentNativeWindowHandle().unwrap(),
        );
    }
    fixture.close();
}

/// The rectangles of a text range, from left, top, width, height quadruples.
fn rects(array: *mut SAFEARRAY) -> Vec<[f64; 4]> {
    unsafe {
        let mut last = 0;
        SafeArrayGetUBound(array, 1, &mut last).ok().unwrap();
        let mut values = Vec::new();
        for mut index in 0..=last {
            let mut value = 0.0f64;
            SafeArrayGetElement(array, &mut index, (&mut value as *mut f64).cast())
                .ok()
                .unwrap();
            values.push(value);
        }
        SafeArrayDestroy(array).ok().unwrap();
        let (rects, rest) = values.as_chunks::<4>();
        assert!(rest.is_empty());
        rects.to_vec()
    }
}

#[test]
fn text_fields_expose_their_value_and_text() {
    let fixture = Fixture::start();
    unsafe {
        let name = fixture.find("name");
        assert_eq!(name.CurrentControlType().unwrap(), UIA_EditControlTypeId);
        assert_eq!(name.CurrentName().unwrap(), "Name");
        let value: IUIAutomationValuePattern =
            name.GetCurrentPatternAs(UIA_ValuePatternId).unwrap();
        assert_eq!(value.CurrentValue().unwrap(), "");
        assert!(!value.CurrentIsReadOnly().unwrap().as_bool());

        // Setting the value is an edit the application accepts, then reports.
        value.SetValue(&BSTR::from("Ada Lovelace")).ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "name".into(),
            UIA_ValueValuePropertyId,
            "Ada Lovelace".into(),
        ));
        fixture
            .log
            .wait(&Observed::Event("name".into(), UIA_Text_TextChangedEventId));
        fixture.log.wait(&Observed::Property(
            "greeting".into(),
            UIA_NamePropertyId,
            "Hello Ada Lovelace".into(),
        ));
        // The edit also moved the caret.
        fixture.log.wait(&Observed::Event(
            "name".into(),
            UIA_Text_TextSelectionChangedEventId,
        ));
        fixture.log.clear();
        assert_eq!(value.CurrentValue().unwrap(), "Ada Lovelace");

        let text: IUIAutomationTextPattern = name.GetCurrentPatternAs(UIA_TextPatternId).unwrap();
        let document = text.DocumentRange().unwrap();
        assert_eq!(document.GetText(-1).unwrap(), "Ada Lovelace");
        assert_eq!(document.Move(TextUnit_Word, 1).unwrap(), 1);
        assert_eq!(document.GetText(-1).unwrap(), "Lovelace");

        // Selecting a range selects it in the field.
        let found = text
            .DocumentRange()
            .unwrap()
            .FindText(&BSTR::from("love"), false, true)
            .unwrap();
        assert_eq!(found.GetText(-1).unwrap(), "Love");
        found.Select().ok().unwrap();
        fixture.log.wait(&Observed::Event(
            "name".into(),
            UIA_Text_TextSelectionChangedEventId,
        ));
        let selection = text.GetSelection().unwrap();
        assert_eq!(selection.Length().unwrap(), 1);
        assert_eq!(
            selection.GetElement(0).unwrap().GetText(-1).unwrap(),
            "Love"
        );

        // The range is drawn inside the field, and a point on it finds its word.
        let field = name.CurrentBoundingRectangle().unwrap();
        let bounds = rects(found.GetBoundingRectangles().unwrap());
        assert_eq!(bounds.len(), 1);
        let [left, top, width, height] = bounds[0];
        assert!(
            left > field.left as f64
                && top >= field.top as f64
                && left + width < field.right as f64
                && top + height <= field.bottom as f64
                && width > 0.0,
            "{bounds:?} not inside {field:?}"
        );
        let point = POINT {
            x: (left + width / 2.0) as i32,
            y: (top + height / 2.0) as i32,
        };
        let word = text.RangeFromPoint(point).unwrap();
        word.ExpandToEnclosingUnit(TextUnit_Word).ok().unwrap();
        assert_eq!(word.GetText(-1).unwrap(), "Lovelace");

        // Without a change handler, a field is read-only.
        let fixed: IUIAutomationValuePattern = fixture
            .find("fixed")
            .GetCurrentPatternAs(UIA_ValuePatternId)
            .unwrap();
        assert!(fixed.CurrentIsReadOnly().unwrap().as_bool());
        assert_eq!(fixed.SetValue(&BSTR::from("other")), E_INVALIDOPERATION);
        assert_eq!(fixed.CurrentValue().unwrap(), "Read only");
    }
    fixture.close();
}
#[test]
fn text_ranges_compare_move_and_scroll_into_view() {
    let fixture = Fixture::start();
    unsafe {
        let notes = fixture.find("notes");
        let text: IUIAutomationTextPattern = notes.GetCurrentPatternAs(UIA_TextPatternId).unwrap();
        let last = text
            .DocumentRange()
            .unwrap()
            .FindText(&BSTR::from("last"), true, false)
            .unwrap();
        assert_eq!(
            last.GetEnclosingElement()
                .unwrap()
                .CurrentAutomationId()
                .unwrap(),
            "notes"
        );

        // Clones are equal until one moves, and endpoints compare by offset.
        let line = last.Clone().unwrap();
        assert!(line.Compare(&last).unwrap().as_bool());
        line.ExpandToEnclosingUnit(TextUnit_Line).ok().unwrap();
        assert!(line.Compare(&last).unwrap().as_bool());
        let moved = last.Clone().unwrap();
        assert_eq!(
            moved
                .MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -3)
                .unwrap(),
            -3
        );
        assert!(!moved.Compare(&last).unwrap().as_bool());
        assert_eq!(moved.GetText(-1).unwrap(), "20\nlast");
        let start = TextPatternRangeEndpoint_Start;
        let end = TextPatternRangeEndpoint_End;
        assert_eq!(moved.CompareEndpoints(start, &last, start).unwrap(), -3);
        assert_eq!(moved.CompareEndpoints(end, &last, end).unwrap(), 0);
        moved.MoveEndpointByRange(end, &last, start).ok().unwrap();
        assert_eq!(moved.GetText(-1).unwrap(), "20\n");

        // Ranges from another element are rejected.
        let other: IUIAutomationTextPattern = fixture
            .find("name")
            .GetCurrentPatternAs(UIA_TextPatternId)
            .unwrap();
        let other = other.DocumentRange().unwrap();
        assert_eq!(
            last.CompareEndpoints(start, &other, start)
                .unwrap_err()
                .code(),
            E_INVALIDARG
        );
        assert!(!last.Compare(&other).unwrap().as_bool());

        // The last line starts out of view, and scrolling it into view gives it bounds inside
        // the area, without selecting it.
        let visible = |text: &IUIAutomationTextPattern| {
            let ranges = text.GetVisibleRanges().unwrap();
            assert_eq!(ranges.Length().unwrap(), 1);
            String::from_utf16_lossy(&ranges.GetElement(0).unwrap().GetText(-1).unwrap())
        };
        let before = visible(&text);
        assert!(
            before.starts_with("line 1\n") && !before.contains("last"),
            "{before:?}"
        );
        let area = notes.CurrentBoundingRectangle().unwrap();
        assert!(rects(last.GetBoundingRectangles().unwrap()).is_empty());
        last.ScrollIntoView(true).ok().unwrap();
        let deadline = Instant::now() + TIMEOUT;
        let bounds = loop {
            let bounds = rects(last.GetBoundingRectangles().unwrap());
            if !bounds.is_empty() {
                break bounds;
            }
            assert!(Instant::now() < deadline, "range not scrolled into view");
            std::thread::sleep(Duration::from_millis(20));
        };
        let [left, top, width, height] = bounds[0];
        assert!(
            left >= area.left as f64
                && top >= area.top as f64
                && left + width <= area.right as f64
                && top + height <= area.bottom as f64,
            "{bounds:?} not inside {area:?}"
        );
        let after = visible(&text);
        assert!(
            after.ends_with("last") && !after.starts_with("line 1\n"),
            "{after:?}"
        );
        let selection = text.GetSelection().unwrap().GetElement(0).unwrap();
        assert_eq!(selection.GetText(-1).unwrap(), "");
    }
    fixture.close();
}

#[test]
fn combo_boxes_and_expanders_expand_and_collapse() {
    let fixture = Fixture::start();
    let state = |id: &str, state: ExpandCollapseState| {
        Observed::Property(
            id.into(),
            UIA_ExpandCollapseExpandCollapseStatePropertyId,
            state.to_string(),
        )
    };
    unsafe {
        let fruit = fixture.find("fruit");
        assert_eq!(
            fruit.CurrentControlType().unwrap(),
            UIA_ComboBoxControlTypeId
        );
        assert_eq!(fruit.CurrentName().unwrap(), "Fruit");
        let value: IUIAutomationValuePattern =
            fruit.GetCurrentPatternAs(UIA_ValuePatternId).unwrap();
        assert_eq!(value.CurrentValue().unwrap(), "");
        assert!(value.CurrentIsReadOnly().unwrap().as_bool());
        assert_eq!(value.SetValue(&BSTR::from("Pear")), E_INVALIDOPERATION);
        let expand: IUIAutomationExpandCollapsePattern = fruit
            .GetCurrentPatternAs(UIA_ExpandCollapsePatternId)
            .unwrap();
        assert_eq!(
            expand.CurrentExpandCollapseState().unwrap(),
            ExpandCollapseState_Collapsed
        );

        // The items appear inside the combo box while it is expanded.
        expand.Expand().ok().unwrap();
        fixture
            .log
            .wait(&state("fruit", ExpandCollapseState_Expanded));
        let all = fixture.client.CreateTrueCondition().unwrap();
        let items = fruit.FindAll(TreeScope_Children, &all).unwrap();
        assert_eq!(items.Length().unwrap(), 2);
        let pear = items.GetElement(1).unwrap();
        assert_eq!(pear.CurrentName().unwrap(), "Pear");
        assert_eq!(
            pear.CurrentControlType().unwrap(),
            UIA_ListItemControlTypeId
        );

        fixture.log.clear();
        let select: IUIAutomationSelectionItemPattern = pear
            .GetCurrentPatternAs(UIA_SelectionItemPatternId)
            .unwrap();
        let container = select.CurrentSelectionContainer().unwrap();
        assert_eq!(container.CurrentAutomationId().unwrap(), "fruit");
        select.Select().ok().unwrap();
        fixture
            .log
            .wait(&state("fruit", ExpandCollapseState_Collapsed));
        fixture.log.wait(&Observed::Property(
            "fruit".into(),
            UIA_ValueValuePropertyId,
            "Pear".into(),
        ));
        assert_eq!(value.CurrentValue().unwrap(), "Pear");

        expand.Expand().ok().unwrap();
        fixture
            .log
            .wait(&state("fruit", ExpandCollapseState_Expanded));
        expand.Collapse().ok().unwrap();
        fixture
            .log
            .wait(&state("fruit", ExpandCollapseState_Collapsed));

        // An expander's header expands it by clicking, once.
        let details: IUIAutomationExpandCollapsePattern = fixture
            .search(UIA_NamePropertyId, "Details")
            .unwrap()
            .GetCurrentPatternAs(UIA_ExpandCollapsePatternId)
            .unwrap();
        details.Expand().ok().unwrap();
        fixture
            .log
            .wait(&state("Details", ExpandCollapseState_Expanded));
        assert!(fixture.search(UIA_NamePropertyId, "Shown").is_some());
        details.Collapse().ok().unwrap();
        fixture
            .log
            .wait(&state("Details", ExpandCollapseState_Collapsed));
    }
    fixture.close();
}

#[test]
fn links_are_hyperlinks_inside_their_label() {
    let fixture = Fixture::start();
    unsafe {
        let label = fixture.find("visits");
        let link = fixture
            .search(UIA_NamePropertyId, "site")
            .expect("link not found");
        assert_eq!(
            link.CurrentControlType().unwrap(),
            UIA_HyperlinkControlTypeId
        );
        let outer = label.CurrentBoundingRectangle().unwrap();
        let inner = link.CurrentBoundingRectangle().unwrap();
        assert!(
            inner.left > outer.left
                && inner.right < outer.right
                && inner.top >= outer.top
                && inner.bottom <= outer.bottom,
            "{inner:?} not inside {outer:?}"
        );
        let invoke: IUIAutomationInvokePattern =
            link.GetCurrentPatternAs(UIA_InvokePatternId).unwrap();
        invoke.Invoke().ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "visits".into(),
            UIA_NamePropertyId,
            "Visit the site, visited 1".into(),
        ));
    }
    fixture.close();
}

#[test]
fn dialogs_are_dialog_panes_and_hide_the_page() {
    let fixture = Fixture::start();
    unsafe {
        let invoke = |element: &IUIAutomationElement| {
            let pattern: IUIAutomationInvokePattern =
                element.GetCurrentPatternAs(UIA_InvokePatternId).unwrap();
            pattern.Invoke().ok().unwrap();
        };
        assert!(!fixture.try_find("dialog"));
        invoke(&fixture.find("discard"));
        fixture.log.wait(&Observed::Structure(
            StructureChangeType_ChildrenInvalidated,
        ));
        let dialog = fixture.find("dialog");
        assert_eq!(dialog.CurrentControlType().unwrap(), UIA_PaneControlTypeId);
        assert_eq!(dialog.CurrentName().unwrap(), "Discard notes?");
        let modal = dialog
            .GetCurrentPropertyValue(UIA_IsDialogPropertyId)
            .unwrap();
        assert_eq!(text(&modal), "true");
        let page = fixture
            .find("add")
            .GetCurrentPropertyValue(UIA_IsDialogPropertyId);
        assert_eq!(text(&page.unwrap()), "false");

        // A request on the page while the dialog is open is ignored. Requests are handled in
        // order, so it has been handled once the dialog closes.
        fixture.log.clear();
        invoke(&fixture.find("add"));
        let keep = fixture
            .search(UIA_NamePropertyId, "Keep")
            .expect("close button not found");
        invoke(&keep);
        fixture.log.wait(&Observed::Structure(
            StructureChangeType_ChildrenInvalidated,
        ));
        assert!(!fixture.try_find("dialog"));
        assert!(!fixture.try_find("extra"));
    }
    fixture.close();
}

#[test]
fn closing_is_a_request_the_application_can_defer() {
    let mut fixture = Fixture::start();
    unsafe {
        let invoke = |element: &IUIAutomationElement| {
            let pattern: IUIAutomationInvokePattern =
                element.GetCurrentPatternAs(UIA_InvokePatternId).unwrap();
            pattern.Invoke().ok().unwrap();
        };
        assert_eq!(
            fixture.window.CurrentName().unwrap(),
            "windows-ui test fixture"
        );

        // The title is current when the edit's events arrive.
        let value: IUIAutomationValuePattern = fixture
            .find("notes")
            .GetCurrentPatternAs(UIA_ValuePatternId)
            .unwrap();
        value.SetValue(&BSTR::from("draft")).ok().unwrap();
        fixture.log.wait(&Observed::Event(
            "notes".into(),
            UIA_Text_TextChangedEventId,
        ));
        // A text area's value is read on request; its changes are not raised.
        assert_eq!(value.CurrentValue().unwrap(), "draft");
        let events = fixture.log.events.lock().unwrap().clone();
        assert!(
            !events.iter().any(|event| matches!(
                event,
                Observed::Property(id, property, _)
                    if id == "notes" && *property == UIA_ValueValuePropertyId
            )),
            "{events:?}"
        );
        assert_eq!(
            fixture.window.CurrentName().unwrap(),
            "windows-ui test fixture (edited)"
        );

        // With edits, closing asks first, and keeping them leaves the window open.
        fixture.log.clear();
        fixture.request_close();
        fixture.log.wait(&Observed::Structure(
            StructureChangeType_ChildrenInvalidated,
        ));
        assert_eq!(
            fixture.find("dialog").CurrentName().unwrap(),
            "Discard notes?"
        );
        fixture.log.clear();
        invoke(&fixture.search(UIA_NamePropertyId, "Keep").unwrap());
        fixture.log.wait(&Observed::Structure(
            StructureChangeType_ChildrenInvalidated,
        ));
        assert!(!fixture.try_find("dialog"));
        assert!(fixture.child.try_wait().unwrap().is_none());

        // Discarding them exits.
        fixture.log.clear();
        fixture.request_close();
        fixture.log.wait(&Observed::Structure(
            StructureChangeType_ChildrenInvalidated,
        ));
        invoke(&fixture.search(UIA_NamePropertyId, "Discard").unwrap());
        fixture.client.RemoveAllEventHandlers().ok().unwrap();
    }
    fixture.exited();
}

#[test]
fn session_end_ends_the_app_even_with_a_deferred_close() {
    let mut fixture = Fixture::start();
    unsafe {
        let value: IUIAutomationValuePattern = fixture
            .find("notes")
            .GetCurrentPatternAs(UIA_ValuePatternId)
            .unwrap();
        value.SetValue(&BSTR::from("draft")).ok().unwrap();
        fixture.log.wait(&Observed::Event(
            "notes".into(),
            UIA_Text_TextChangedEventId,
        ));
        fixture.client.RemoveAllEventHandlers().ok().unwrap();
        // The session can end once the window returns from the message, so the app has ended
        // by then, though it would ask before closing with these edits.
        let hwnd = fixture.window.CurrentNativeWindowHandle().unwrap();
        SendMessageW(hwnd.cast(), WM_ENDSESSION as u32, 1, 0);
    }
    fixture.exited();
}

/// The fixture's top-level windows, as UI Automation sees them.
fn windows(fixture: &Fixture) -> Vec<IUIAutomationElement> {
    unsafe {
        let condition = fixture
            .client
            .CreatePropertyCondition(UIA_ProcessIdPropertyId, &int(fixture.child.id() as i32))
            .unwrap();
        let root = fixture.client.GetRootElement().unwrap();
        let found = root.FindAll(TreeScope_Children, &condition).unwrap();
        (0..found.Length().unwrap())
            .map(|index| found.GetElement(index).unwrap())
            .collect()
    }
}

/// Waits until the fixture has `count` windows, as nothing signals a window being shown or
/// destroyed.
fn wait_for_windows(fixture: &Fixture, count: usize) -> Vec<IUIAutomationElement> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let windows = windows(fixture);
        if windows.len() == count {
            return windows;
        }
        if Instant::now() >= deadline {
            let names: Vec<String> = windows
                .iter()
                .map(|window| unsafe { String::from_utf16_lossy(&window.CurrentName().unwrap()) })
                .collect();
            panic!("expected {count} windows, found {names:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn declared_windows_open_close_and_share_the_model() {
    let fixture = Fixture::start();
    unsafe {
        let invoke = |element: &IUIAutomationElement| {
            let pattern: IUIAutomationInvokePattern =
                element.GetCurrentPatternAs(UIA_InvokePatternId).unwrap();
            pattern.Invoke().ok().unwrap();
        };
        invoke(&fixture.find("inspect"));
        let windows = wait_for_windows(&fixture, 2);
        let inspector = windows
            .into_iter()
            .find(|window| window.CurrentName().unwrap() == "Inspector")
            .unwrap();
        let named = |element: &IUIAutomationElement, id: &str| {
            let condition = fixture
                .client
                .CreatePropertyCondition(UIA_AutomationIdPropertyId, &string(id))
                .unwrap();
            element
                .FindFirst(TreeScope_Descendants, &condition)
                .unwrap()
                .CurrentName()
                .unwrap()
        };
        assert_eq!(named(&inspector, "inspector-name"), "Name []");

        // An edit in the main window shows in the other, which draws the same model.
        let value: IUIAutomationValuePattern = fixture
            .find("name")
            .GetCurrentPatternAs(UIA_ValuePatternId)
            .unwrap();
        value.SetValue(&BSTR::from("Ada")).ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "greeting".into(),
            UIA_NamePropertyId,
            "Hello Ada".into(),
        ));
        // The inspector publishes its own snapshot after the main window's, so wait for its result.
        wait_until("the inspector shows the edit", &|| {
            named(&inspector, "inspector-name") == "Name [Ada]"
        });

        // Closing the second window is a request; the app stops declaring it and keeps running.
        let hwnd = inspector.CurrentNativeWindowHandle().unwrap();
        assert!(PostMessageW(hwnd.cast(), WM_CLOSE as u32, 0, 0).as_bool());
        let windows = wait_for_windows(&fixture, 1);
        assert_eq!(windows[0].CurrentName().unwrap(), "windows-ui test fixture");

        // It opens again, and closing the main window ends the app with it open.
        invoke(&fixture.find("inspect"));
        wait_for_windows(&fixture, 2);
    }
    fixture.close();
}

#[test]
fn file_dialogs_are_owned_and_close_with_their_task_or_owner() {
    let fixture = Fixture::start();
    unsafe {
        let invoke = |element: &IUIAutomationElement| {
            let pattern: IUIAutomationInvokePattern =
                element.GetCurrentPatternAs(UIA_InvokePatternId).unwrap();
            pattern.Invoke().ok().unwrap();
        };
        let main = fixture.window.CurrentNativeWindowHandle().unwrap();
        // UI Automation lists an owned window under its owner, not under the desktop.
        let named = fixture
            .client
            .CreatePropertyCondition(UIA_NamePropertyId, &string("Fixture file"))
            .unwrap();
        let wait_for_dialog = |owner: &IUIAutomationElement, shown: bool| {
            let deadline = Instant::now() + TIMEOUT;
            loop {
                match owner.FindFirst(TreeScope_Children, &named) {
                    Ok(dialog) if shown => return Some(dialog),
                    Err(_) if !shown => return None,
                    _ => {}
                }
                assert!(Instant::now() < deadline, "the dialog is shown: {}", !shown);
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        // Opens the inspector and a dialog it owns, returning the inspector.
        let choose = || {
            invoke(&fixture.find("inspect"));
            let inspector = wait_for_windows(&fixture, 2)
                .into_iter()
                .find(|window| window.CurrentName().unwrap() == "Inspector")
                .unwrap();
            let condition = fixture
                .client
                .CreatePropertyCondition(UIA_AutomationIdPropertyId, &string("choose"))
                .unwrap();
            invoke(
                &inspector
                    .FindFirst(TreeScope_Descendants, &condition)
                    .unwrap(),
            );
            let dialog = wait_for_dialog(&inspector, true).unwrap();
            let hwnd = dialog.CurrentNativeWindowHandle().unwrap();
            let owner = inspector.CurrentNativeWindowHandle().unwrap();
            assert_eq!(GetWindow(hwnd.cast(), GW_OWNER as u32), owner.cast());
            // The dialog's thread scales for each monitor's DPI like the application's windows.
            assert!(
                AreDpiAwarenessContextsEqual(
                    GetWindowDpiAwarenessContext(hwnd.cast()),
                    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
                )
                .as_bool()
            );
            inspector
        };

        // The main window keeps updating while the dialog is open, and dropping the task closes
        // the dialog.
        let inspector = choose();
        let value: IUIAutomationValuePattern = fixture
            .find("name")
            .GetCurrentPatternAs(UIA_ValuePatternId)
            .unwrap();
        value.SetValue(&BSTR::from("Ada")).ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "greeting".into(),
            UIA_NamePropertyId,
            "Hello Ada".into(),
        ));
        invoke(&fixture.find("forget"));
        wait_for_dialog(&inspector, false);

        // Removing the owner closes its dialog, which completes as cancelled.
        let owner = choose().CurrentNativeWindowHandle().unwrap();
        assert!(PostMessageW(owner.cast(), WM_CLOSE as u32, 0, 0).as_bool());
        let windows = wait_for_windows(&fixture, 1);
        assert_eq!(windows[0].CurrentNativeWindowHandle().unwrap(), main);
        fixture.log.wait(&Observed::Property(
            "file".into(),
            UIA_NamePropertyId,
            "Idle".into(),
        ));

        // The app ends cleanly with a dialog open.
        choose();
    }
    fixture.close();
}

/// Invokes `button` and returns the message box captioned `caption` it shows. UI Automation
/// lists an owned box under its owner rather than on the desktop.
fn show_box(fixture: &Fixture, button: &str, caption: &str) -> HWND {
    unsafe {
        invoke_element(&fixture.find(button));
        let condition = fixture
            .client
            .CreatePropertyCondition(UIA_NamePropertyId, &string(caption))
            .unwrap();
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let owned = fixture
                .window
                .FindFirst(TreeScope_Children, &condition)
                .ok();
            if let Some(found) = owned.or_else(|| {
                windows(fixture)
                    .into_iter()
                    .find(|window| window.CurrentName().unwrap() == caption)
            }) {
                return found.CurrentNativeWindowHandle().unwrap().cast();
            }
            assert!(Instant::now() < deadline, "{caption} not shown");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Asks a window to close, reporting whether it still existed if the message was not posted.
fn post_close(window: HWND, what: &str) {
    unsafe {
        assert!(
            PostMessageW(window, WM_CLOSE as u32, 0, 0).as_bool(),
            "closing {what}: the window {}",
            if IsWindow(window).as_bool() {
                "exists"
            } else {
                "is gone"
            }
        );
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

/// Runs a message box from the application code behind the `source` button. While its nested
/// loop runs, the windows receive an invoke, a close request for the other window, a second
/// invoke, and a resize without reentering the application. Once it closes, the app applies them
/// in the order received: the invoke, the close, the second invoke, and the layout for the new
/// size, and then takes input. A close request for the main window, sent during a second box,
/// leaves the window in place and ends the app after the box closes.
fn nested_modal_loop(source: &str, caption: &str) {
    let mut fixture = Fixture::start_with(env!("CARGO_BIN_EXE_test-ui-modal"));
    unsafe {
        let main = fixture.window.CurrentNativeWindowHandle().unwrap().cast();
        invoke_element(&fixture.find("other"));
        let other = wait_for_windows(&fixture, 2)
            .into_iter()
            .find(|window| window.CurrentName().unwrap() == "Other")
            .unwrap()
            .CurrentNativeWindowHandle()
            .unwrap()
            .cast();
        let increment = fixture.find("increment");
        let wide = fixture.find("wide");
        let before = wide.CurrentBoundingRectangle().unwrap();

        let message_box = show_box(&fixture, source, caption);
        // Each invoke returns once the provider has posted its request, so the requests and the
        // close posted between them reach the UI thread's queue in this order.
        invoke_element(&increment);
        post_close(other, "the other window");
        invoke_element(&increment);
        let mut rect = RECT::default();
        GetWindowRect(main, &mut rect).ok().unwrap();
        SetWindowPos(
            main,
            core::ptr::null_mut(),
            0,
            0,
            rect.right - rect.left + 120,
            rect.bottom - rect.top,
            (SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) as u32,
        )
        .ok()
        .unwrap();
        post_close(message_box, "the message box");

        fixture.log.wait(&Observed::Property(
            "order".into(),
            UIA_NamePropertyId,
            "Order ici".into(),
        ));
        wait_until("the other window closes", &|| !IsWindow(other).as_bool());
        wait_until("the layout follows the resize", &|| {
            let after = wide.CurrentBoundingRectangle().unwrap();
            after.right - after.left == before.right - before.left + 120
        });
        invoke_element(&increment);
        fixture.log.wait(&Observed::Property(
            "count".into(),
            UIA_NamePropertyId,
            "Count 3".into(),
        ));

        let message_box = show_box(&fixture, source, caption);
        SendMessageW(main, WM_SYSCOMMAND as u32, SC_CLOSE as usize, 0);
        assert!(IsWindow(main).as_bool());
        assert!(fixture.child.try_wait().unwrap().is_none());
        fixture.client.RemoveAllEventHandlers().ok().unwrap();
        post_close(message_box, "the message box");
        fixture.exited();
    }
}

#[test]
fn nested_modal_loop_in_update() {
    nested_modal_loop("update", "From update");
}

#[test]
fn nested_modal_loop_in_a_click_handler() {
    nested_modal_loop("handler", "From handler");
}

#[test]
fn nested_modal_loop_in_a_task() {
    nested_modal_loop("task", "From task");
}

/// A message box owned by the main window disables it. When the box closes, the window is
/// enabled and its focused button has focus again.
#[test]
fn nested_modal_loop_with_an_owner() {
    let fixture = Fixture::start_with(env!("CARGO_BIN_EXE_test-ui-modal"));
    unsafe {
        let main = fixture.window.CurrentNativeWindowHandle().unwrap().cast();
        let increment = fixture.find("increment");
        let owned = fixture.find("owned");
        // Invoking the button focuses it. The app learns that the window lost focus to the box
        // only once the box has closed.
        let message_box = show_box(&fixture, "owned", "Owned");
        assert!(!IsWindowEnabled(main).as_bool());
        post_close(message_box, "the message box");
        wait_until("the window is enabled", &|| IsWindowEnabled(main).as_bool());
        wait_until("the button has focus again", &|| {
            owned.CurrentHasKeyboardFocus().unwrap().as_bool()
        });
        invoke_element(&increment);
        fixture.log.wait(&Observed::Property(
            "count".into(),
            UIA_NamePropertyId,
            "Count 1".into(),
        ));
    }
    fixture.close();
}

/// A second application run from `update` takes input while the first waits for it, and a close
/// request the first receives meanwhile ends it once the second returns.
#[test]
fn nested_application() {
    let mut fixture = Fixture::start_with(env!("CARGO_BIN_EXE_test-ui-modal"));
    unsafe {
        let main = fixture.window.CurrentNativeWindowHandle().unwrap().cast();
        invoke_element(&fixture.find("nested"));
        let nested = loop_find(&fixture, "Nested");
        let find = |id: &str| {
            let condition = fixture
                .client
                .CreatePropertyCondition(UIA_AutomationIdPropertyId, &string(id))
                .unwrap();
            nested.FindFirst(TreeScope_Descendants, &condition).unwrap()
        };
        let button = find("nested-increment");
        invoke_element(&button);
        invoke_element(&button);
        let count = find("nested-count");
        wait_until("the nested app takes input", &|| {
            count.CurrentName().unwrap() == "Nested count 2"
        });

        SendMessageW(main, WM_CLOSE as u32, 0, 0);
        assert!(IsWindow(main).as_bool());
        let nested = nested.CurrentNativeWindowHandle().unwrap().cast();
        fixture.client.RemoveAllEventHandlers().ok().unwrap();
        post_close(nested, "the nested window");
        fixture.exited();
    }
}

/// Waits for the fixture's window named `name`.
fn loop_find(fixture: &Fixture, name: &str) -> IUIAutomationElement {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(found) = windows(fixture)
            .into_iter()
            .find(|window| unsafe { window.CurrentName().unwrap() } == name)
        {
            return found;
        }
        assert!(Instant::now() < deadline, "{name} not shown");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn int_property(element: &IUIAutomationElement, property: PROPERTYID) -> String {
    text(&unsafe { element.GetCurrentPropertyValue(property).unwrap() })
}

fn selection(pattern: &IUIAutomationSelectionPattern) -> Vec<String> {
    unsafe {
        let selected = pattern.GetCurrentSelection().unwrap();
        (0..selected.Length().unwrap())
            .map(|index| {
                let element = selected.GetElement(index).unwrap();
                String::from_utf16_lossy(&element.CurrentName().unwrap())
            })
            .collect()
    }
}

#[test]
fn lists_and_tabs_expose_selection_scrolling_and_set_positions() {
    let fixture = Fixture::start();
    unsafe {
        let rows = fixture.find("rows");
        assert_eq!(rows.CurrentControlType().unwrap(), UIA_ListControlTypeId);
        let rows_selection: IUIAutomationSelectionPattern =
            rows.GetCurrentPatternAs(UIA_SelectionPatternId).unwrap();
        assert!(!rows_selection.CurrentCanSelectMultiple().unwrap().as_bool());
        assert!(
            !rows_selection
                .CurrentIsSelectionRequired()
                .unwrap()
                .as_bool()
        );
        assert!(selection(&rows_selection).is_empty());

        // Rows report their place in the whole list, not among the rows built.
        let row = |name: &str| fixture.search(UIA_NamePropertyId, name).unwrap();
        let first = row("Row 0");
        assert_eq!(int_property(&first, UIA_PositionInSetPropertyId), "1");
        assert_eq!(int_property(&first, UIA_SizeOfSetPropertyId), "30");

        let item: IUIAutomationSelectionItemPattern = row("Row 1")
            .GetCurrentPatternAs(UIA_SelectionItemPatternId)
            .unwrap();
        item.Select().ok().unwrap();
        fixture.log.wait(&Observed::Event(
            "Row 1".into(),
            UIA_SelectionItem_ElementSelectedEventId,
        ));
        assert_eq!(selection(&rows_selection), ["Row 1"]);

        // Thirty rows of 20 pixels in a 100-pixel viewport scroll 500 pixels.
        let scroll: IUIAutomationScrollPattern =
            rows.GetCurrentPatternAs(UIA_ScrollPatternId).unwrap();
        assert!(scroll.CurrentVerticallyScrollable().unwrap().as_bool());
        assert_eq!(scroll.SetScrollPercent(0.0, 50.0), E_INVALIDOPERATION);
        assert_eq!(scroll.SetScrollPercent(-1.0, 150.0), E_INVALIDARG);
        assert_eq!(
            scroll.Scroll(ScrollAmount_SmallIncrement, ScrollAmount_NoAmount),
            E_INVALIDOPERATION
        );
        scroll.SetScrollPercent(-1.0, 50.0).ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "rows".into(),
            UIA_ScrollVerticalScrollPercentPropertyId,
            "50".into(),
        ));
        assert_eq!(
            int_property(&row("Row 14"), UIA_PositionInSetPropertyId),
            "15"
        );
        // The selected row is not built, so it is not part of the selection a client sees.
        assert!(selection(&rows_selection).is_empty());

        // Row 17 is partly visible; showing it moves the list until its bottom is in view.
        let reveal: IUIAutomationScrollItemPattern = row("Row 17")
            .GetCurrentPatternAs(UIA_ScrollItemPatternId)
            .unwrap();
        reveal.ScrollIntoView().ok().unwrap();
        fixture
            .log
            .wait_for("rows scrolled to 260 of 500 pixels", |event| {
                matches!(event, Observed::Property(id, property, value)
                    if id == "rows"
                        && *property == UIA_ScrollVerticalScrollPercentPropertyId
                        // Offsets are single precision.
                        && (value.parse::<f64>().unwrap() - 52.0).abs() < 1e-4)
            });

        let tabs = fixture.find("tabs");
        assert_eq!(tabs.CurrentControlType().unwrap(), UIA_TabControlTypeId);
        let tabs_selection: IUIAutomationSelectionPattern =
            tabs.GetCurrentPatternAs(UIA_SelectionPatternId).unwrap();
        assert!(
            tabs_selection
                .CurrentIsSelectionRequired()
                .unwrap()
                .as_bool()
        );
        assert_eq!(selection(&tabs_selection), ["One"]);
        let two: IUIAutomationSelectionItemPattern = row("Two")
            .GetCurrentPatternAs(UIA_SelectionItemPatternId)
            .unwrap();
        two.Select().ok().unwrap();
        fixture.log.wait(&Observed::Event(
            "Two".into(),
            UIA_SelectionItem_ElementSelectedEventId,
        ));
        assert_eq!(selection(&tabs_selection), ["Two"]);
    }
    fixture.close();
}

fn names(elements: &IUIAutomationElementArray) -> Vec<String> {
    unsafe {
        (0..elements.Length().unwrap())
            .map(|index| {
                let element = elements.GetElement(index).unwrap();
                String::from_utf16_lossy(&element.CurrentName().unwrap())
            })
            .collect()
    }
}

#[test]
fn tables_find_cells_by_row_and_column_under_their_headers() {
    let fixture = Fixture::start();
    let state =
        || unsafe { String::from_utf16_lossy(&fixture.find("table-state").CurrentName().unwrap()) };
    unsafe {
        let table = fixture.find("table");
        assert_eq!(
            table.CurrentControlType().unwrap(),
            UIA_DataGridControlTypeId
        );
        let grid: IUIAutomationGridPattern = table.GetCurrentPatternAs(UIA_GridPatternId).unwrap();
        assert_eq!(grid.CurrentRowCount().unwrap(), 30);
        assert_eq!(grid.CurrentColumnCount().unwrap(), 2);
        let pattern: IUIAutomationTablePattern =
            table.GetCurrentPatternAs(UIA_TablePatternId).unwrap();
        assert_eq!(
            pattern.CurrentRowOrColumnMajor().unwrap(),
            RowOrColumnMajor_RowMajor
        );
        let headers = pattern.GetCurrentColumnHeaders().unwrap();
        assert_eq!(names(&headers), ["Name", "Id"]);
        assert!(names(&pattern.GetCurrentRowHeaders().unwrap()).is_empty());

        // A cell knows its place and its column's header.
        let cell = grid.GetItem(2, 1).unwrap();
        assert_eq!(String::from_utf16_lossy(&cell.CurrentName().unwrap()), "2");
        assert_eq!(
            cell.CurrentControlType().unwrap(),
            UIA_DataItemControlTypeId
        );
        let item: IUIAutomationGridItemPattern =
            cell.GetCurrentPatternAs(UIA_GridItemPatternId).unwrap();
        assert_eq!(item.CurrentRow().unwrap(), 2);
        assert_eq!(item.CurrentColumn().unwrap(), 1);
        let container = item.CurrentContainingGrid().unwrap();
        assert_eq!(
            String::from_utf16_lossy(&container.CurrentAutomationId().unwrap()),
            "table"
        );
        let item: IUIAutomationTableItemPattern =
            cell.GetCurrentPatternAs(UIA_TableItemPatternId).unwrap();
        let header = item.GetCurrentColumnHeaderItems().unwrap();
        assert_eq!(names(&header), ["Id"]);
        let header = header.GetElement(0).unwrap();
        assert_eq!(
            header.CurrentControlType().unwrap(),
            UIA_HeaderItemControlTypeId
        );

        // Only built rows have cells; asking outside the grid is an error of the caller.
        assert_eq!(
            grid.GetItem(29, 0).unwrap_err().code(),
            UIA_E_ELEMENTNOTAVAILABLE
        );
        assert_eq!(grid.GetItem(0, 2).unwrap_err().code(), E_INVALIDARG);

        // The header row comes first, then the rows, which open when invoked.
        let children = table
            .FindAll(
                TreeScope_Children,
                &fixture.client.CreateTrueCondition().unwrap(),
            )
            .unwrap();
        let first = children.GetElement(0).unwrap();
        assert_eq!(first.CurrentControlType().unwrap(), UIA_HeaderControlTypeId);
        let row = children.GetElement(2).unwrap();
        assert_eq!(row.CurrentControlType().unwrap(), UIA_DataItemControlTypeId);
        assert_eq!(int_property(&row, UIA_PositionInSetPropertyId), "2");
        invoke_element(&row);
        wait_until("row opened", &|| {
            state() == "Sorted None, opened Some(1), collapsed false"
        });

        // Tree rows report their level; a row with children expands and collapses.
        let parent = children.GetElement(1).unwrap();
        assert_eq!(int_property(&parent, UIA_LevelPropertyId), "1");
        assert_eq!(int_property(&row, UIA_LevelPropertyId), "2");
        assert!(
            row.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                UIA_ExpandCollapsePatternId
            )
            .is_err()
        );
        let third = children.GetElement(4).unwrap();
        assert_eq!(first_cell(&fixture, &third), "Item 3");
        assert_eq!(int_property(&third, UIA_PositionInSetPropertyId), "4");
        let expand: IUIAutomationExpandCollapsePattern = parent
            .GetCurrentPatternAs(UIA_ExpandCollapsePatternId)
            .unwrap();
        assert_eq!(
            expand.CurrentExpandCollapseState().unwrap(),
            ExpandCollapseState_Expanded
        );
        expand.Collapse().unwrap();
        wait_until("row collapsed", &|| {
            state() == "Sorted None, opened Some(1), collapsed true"
        });
        assert_eq!(grid.CurrentRowCount().unwrap(), 28);
        assert_eq!(
            expand.CurrentExpandCollapseState().unwrap(),
            ExpandCollapseState_Collapsed
        );
        // Elements follow their rows' keys: a hidden child is gone, and a row that moved up is
        // the same element at its new position.
        assert_eq!(
            row.CurrentName().unwrap_err().code(),
            UIA_E_ELEMENTNOTAVAILABLE
        );
        assert_eq!(first_cell(&fixture, &third), "Item 3");
        assert_eq!(int_property(&third, UIA_PositionInSetPropertyId), "2");

        // Sorting reverses the rows, so the parent moves out of the built rows and its element
        // does not become the row now in its place.
        invoke_element(&header);
        wait_until("column sorted", &|| {
            state() == "Sorted Some(1), opened Some(1), collapsed true"
        });
        assert_eq!(
            names(&pattern.GetCurrentColumnHeaders().unwrap()),
            ["Name", "Id, sorted descending"]
        );
        assert_eq!(
            parent.CurrentName().unwrap_err().code(),
            UIA_E_ELEMENTNOTAVAILABLE
        );
        assert_eq!(
            String::from_utf16_lossy(&grid.GetItem(0, 0).unwrap().CurrentName().unwrap()),
            "Item 29"
        );
    }
    fixture.close();
}

/// The name of a row's first cell.
unsafe fn first_cell(fixture: &Fixture, row: &IUIAutomationElement) -> String {
    unsafe {
        let cell = row
            .FindFirst(
                TreeScope_Children,
                &fixture.client.CreateTrueCondition().unwrap(),
            )
            .unwrap();
        String::from_utf16_lossy(&cell.CurrentName().unwrap())
    }
}

#[test]
fn scroll_views_scroll_and_reveal_disabled_elements() {
    let fixture = Fixture::start();
    unsafe {
        let view = fixture.find("notes-view");
        assert_eq!(view.CurrentControlType().unwrap(), UIA_PaneControlTypeId);
        let scroll: IUIAutomationScrollPattern =
            view.GetCurrentPatternAs(UIA_ScrollPatternId).unwrap();
        assert!(scroll.CurrentVerticallyScrollable().unwrap().as_bool());
        assert_eq!(scroll.CurrentVerticalScrollPercent().unwrap(), 0.0);
        scroll
            .Scroll(ScrollAmount_NoAmount, ScrollAmount_LargeIncrement)
            .ok()
            .unwrap();
        fixture.log.wait_for("a scroll of notes-view", |event| {
            matches!(event, Observed::Property(id, property, _)
                if id == "notes-view" && *property == UIA_ScrollVerticalScrollPercentPropertyId)
        });
        assert!(scroll.CurrentVerticalScrollPercent().unwrap() > 0.0);

        // Showing an element only changes what is seen, so disabled elements accept it.
        let disabled: IUIAutomationScrollItemPattern = fixture
            .find("disabled")
            .GetCurrentPatternAs(UIA_ScrollItemPatternId)
            .unwrap();
        disabled.ScrollIntoView().ok().unwrap();
    }
    fixture.close();
}

// The cases below post input messages to the fixture window, as the system queues them, and
// observe the result through UI Automation. They cover what the host adds to the headless tests:
// translating messages into events, capture, and the order input reaches the application. A real
// pointer moving over the window also delivers messages, so they need an idle desktop.

#[test]
fn posted_clicks_reach_controls_as_soon_as_the_window_appears() {
    let fixture = Fixture::start();
    // The first frame is presented before the window is shown, so a click that arrives at once
    // hits the control drawn there.
    fixture.click(&fixture.find("check"));
    fixture.log.wait(&Observed::Property(
        "check".into(),
        UIA_ToggleToggleStatePropertyId,
        ToggleState_On.to_string(),
    ));
    fixture.close();
}

#[test]
fn losing_the_capture_cancels_a_press() {
    let fixture = Fixture::start();
    let check = fixture.find("check");
    // Another window taking the capture, such as a menu or a drag, ends the press without a
    // click, so of the two presses only the second toggles.
    fixture.press(&check);
    fixture.post(WM_CAPTURECHANGED, 0, 0);
    fixture.release(&check);
    fixture.click(&check);
    fixture.sync();
    let toggle: IUIAutomationTogglePattern =
        unsafe { check.GetCurrentPatternAs(UIA_TogglePatternId).unwrap() };
    assert_eq!(
        unsafe { toggle.CurrentToggleState().unwrap() },
        ToggleState_On
    );
    fixture.close();
}

#[test]
fn a_double_press_opens_the_row_under_it() {
    let fixture = Fixture::start();
    let cell = unsafe {
        let grid: IUIAutomationGridPattern = fixture
            .find("table")
            .GetCurrentPatternAs(UIA_GridPatternId)
            .unwrap();
        grid.GetItem(3, 0).unwrap()
    };
    // Posted messages carry the time they were posted, so the presses are within the double
    // press time.
    fixture.click(&cell);
    fixture.click(&cell);
    fixture.log.wait(&Observed::Property(
        "table-state".into(),
        UIA_NamePropertyId,
        "Sorted None, opened Some(3), collapsed false".into(),
    ));
    fixture.close();
}

#[test]
fn wheel_rotation_scrolls_the_view_under_the_pointer() {
    let fixture = Fixture::start();
    let rows = fixture.find("rows");
    let percents = || -> Vec<f64> {
        fixture
            .log
            .events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|event| match event {
                Observed::Property(id, property, value)
                    if id == "rows" && *property == UIA_ScrollVerticalScrollPercentPropertyId =>
                {
                    Some(value.parse().unwrap())
                }
                _ => None,
            })
            .collect()
    };
    // Starting halfway, a notch in either direction shows.
    unsafe {
        let scroll: IUIAutomationScrollPattern =
            rows.GetCurrentPatternAs(UIA_ScrollPatternId).unwrap();
        scroll.SetScrollPercent(-1.0, 50.0).ok().unwrap();
    }
    fixture.sync();
    assert_eq!(percents().last(), Some(&50.0));
    fixture.log.clear();

    // Shift turns rotation sideways and tilting is sideways, and the list scrolls only
    // vertically, so of the three notches only the last moves it. Which way a tilt goes is not
    // observable here.
    fixture.wheel(WM_MOUSEWHEEL, &rows, MK_SHIFT);
    fixture.wheel(WM_MOUSEHWHEEL, &rows, 0);
    fixture.wheel(WM_MOUSEWHEEL, &rows, 0);
    // A notch moves the user's setting in rows of 20 pixels, or a 100-pixel page, of 500.
    let mut lines = 0u32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES as u32,
            0,
            (&mut lines as *mut u32).cast(),
            0,
        )
        .ok()
        .unwrap();
    }
    let distance = if lines == WHEEL_PAGESCROLL {
        100.0
    } else {
        lines as f64 * 20.0
    };
    let percent = (250.0 + distance).min(500.0) / 500.0 * 100.0;
    // The wheel glides, so the list passes through values on the way.
    fixture
        .log
        .wait_for(&format!("rows scrolled to {percent}%"), |event| {
            matches!(event, Observed::Property(id, property, value)
                if id == "rows"
                    && *property == UIA_ScrollVerticalScrollPercentPropertyId
                    && (value.parse::<f64>().unwrap() - percent).abs() < 1e-4)
        });
    // A glide still under way publishes its next value with the later click, so a notch that
    // moved the list the wrong way or too far shows outside the range.
    fixture.sync();
    let seen = percents();
    assert!(
        seen.iter()
            .all(|value| (50.0..=percent + 1e-4).contains(value)),
        "{seen:?}"
    );
    fixture.close();
}

#[test]
fn typed_characters_and_keys_edit_the_focused_field() {
    let fixture = Fixture::start();
    let value =
        |text: &str| Observed::Property("name".into(), UIA_ValueValuePropertyId, text.into());
    fixture.click(&fixture.find("name"));
    // Characters outside the BMP arrive as two code units.
    fixture.type_text("Ada\u{1F600}");
    fixture.log.wait(&value("Ada\u{1F600}"));
    // Backspace is a key; the control character it also produces types nothing.
    fixture.key(VK_BACK, Some('\u{8}'));
    fixture.type_text("x");
    fixture.log.wait(&value("Adax"));
    // A high surrogate without its low half is dropped, and so is a later low half alone.
    fixture.post(WM_CHAR, 0xd83d, 0);
    fixture.type_text("y");
    fixture.post(WM_CHAR, 0xde00, 0);
    fixture.type_text("z");
    fixture.log.wait(&value("Adaxyz"));
    fixture.close();
}

#[test]
fn space_toggles_the_focused_check_box() {
    let fixture = Fixture::start();
    fixture.click(&fixture.find("check"));
    let toggled = |state: i32| {
        Observed::Property(
            "check".into(),
            UIA_ToggleToggleStatePropertyId,
            state.to_string(),
        )
    };
    fixture.log.wait(&toggled(ToggleState_On));
    fixture.key(VK_SPACE, Some(' '));
    fixture.log.wait(&toggled(ToggleState_Off));
    // Toggled once, not twice.
    fixture.sync();
    let toggle: IUIAutomationTogglePattern = unsafe {
        fixture
            .find("check")
            .GetCurrentPatternAs(UIA_TogglePatternId)
            .unwrap()
    };
    assert_eq!(
        unsafe { toggle.CurrentToggleState().unwrap() },
        ToggleState_Off
    );
    fixture.close();
}

#[test]
fn navigation_keys_move_focus_and_selection() {
    let fixture = Fixture::start();
    let selected =
        |name: &str| Observed::Event(name.into(), UIA_SelectionItem_ElementSelectedEventId);
    let one = fixture.search(UIA_NamePropertyId, "One").unwrap();
    fixture.click(&one);
    fixture.key(VK_RIGHT, None);
    fixture.log.wait(&selected("Two"));

    // Tab, whose character types nothing, moves focus from the tabs to the list, so Down
    // selects a row rather than a tab.
    fixture.key(VK_TAB, Some('\t'));
    // Each key's selection is observed after the previous key's, so none is mistaken for
    // another.
    for (key, row) in [
        (VK_DOWN, "Row 0"),
        (VK_END, "Row 29"),
        (VK_HOME, "Row 0"),
        (VK_DOWN, "Row 1"),
        (VK_UP, "Row 0"),
    ] {
        fixture.log.clear();
        fixture.key(key, None);
        fixture.log.wait(&selected(row));
    }
    fixture.close();
}

#[test]
fn context_requests_open_menus_at_the_pointer_or_the_focus() {
    let fixture = Fixture::start();
    let hwnd = fixture.hwnd() as usize;
    // A secondary click reports the point on the screen.
    let structure = Observed::Structure(StructureChangeType_ChildrenInvalidated);
    fixture.log.clear();
    fixture.post(WM_CONTEXTMENU, hwnd, pack(center(&fixture.find("visits"))));
    fixture.log.wait(&structure);
    fixture.click(&fixture.find("visit-again"));
    fixture.log.wait(&Observed::Property(
        "visits".into(),
        UIA_NamePropertyId,
        "Visit the site, visited 1".into(),
    ));
    assert!(!fixture.try_find("visit-again"));

    // The Menu key and Shift+F10 report no point, and open the menu around the focused link.
    unsafe {
        fixture
            .search(UIA_NamePropertyId, "site")
            .unwrap()
            .SetFocus()
            .ok()
            .unwrap();
    }
    fixture.log.clear();
    fixture.post(WM_CONTEXTMENU, hwnd, -1);
    fixture.log.wait(&structure);
    assert!(fixture.try_find("visit-again"));
    fixture.log.clear();
    fixture.key(VK_ESCAPE, None);
    fixture.log.wait(&structure);
    assert!(!fixture.try_find("visit-again"));
    assert_eq!(fixture.name("visits"), "Visit the site, visited 1");
    fixture.close();
}

#[test]
fn dpi_change_messages_rescale_the_content() {
    let fixture = Fixture::start();
    let hwnd = fixture.hwnd();
    let check = fixture.find("check");
    // The check box fills its column's width, but its height is its own.
    let height = || unsafe {
        let bounds = check.CurrentBoundingRectangle().unwrap();
        bounds.bottom - bounds.top
    };
    let before = height();
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let change = |dpi: u32| unsafe {
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect).ok().unwrap();
        SendMessageW(
            hwnd,
            WM_DPICHANGED as u32,
            (dpi << 16 | dpi) as usize,
            &rect as *const RECT as isize,
        );
    };
    // The window keeps its size, and its content is laid out again at the new scale.
    let other = if dpi == 96 { 144 } else { 96 };
    // The message is sent, so it is handled when this returns, and its frame is published
    // before the later Invoke's.
    change(other);
    fixture.sync();
    let expected = before as f64 * other as f64 / dpi as f64;
    let scaled = height();
    assert!(
        (scaled as f64 - expected).abs() <= 1.0,
        "{scaled} at {other} DPI"
    );
    change(dpi);
    fixture.sync();
    assert_eq!(height(), before);
    fixture.close();
}
