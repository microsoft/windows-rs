//! Real input through `SendInput`, for what posted messages cannot show: the system's key state
//! (Ctrl and Shift), the cursor the window sets, the clipboard, and input sent as soon as the
//! window appears. Input goes to the foreground window and the window under the pointer, so each
//! injection first checks that both belong to the fixture and that no button or modifier is held.
//! Run them on an idle desktop.
//!
//! The system queues this input after any posted message, so `Fixture::sync` does not order after
//! it. Each step instead waits for an event raised by the input itself, or by later real input.

use super::*;

/// Cascaded windows can put controls behind the taskbar. Move once before querying targets,
/// except in the first-show test, which must exercise the window as it appears.
pub(super) fn start(args: &[&str]) -> Fixture {
    let fixture = Fixture::start_args(args);
    unsafe {
        let mut work = RECT::default();
        SystemParametersInfoW(
            SPI_GETWORKAREA as u32,
            0,
            (&mut work as *mut RECT).cast(),
            0,
        )
        .ok()
        .unwrap();
        SetWindowPos(
            fixture.hwnd(),
            core::ptr::null_mut(),
            work.left,
            work.top,
            0,
            0,
            (SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) as u32,
        )
        .ok()
        .unwrap();
    }
    fixture
}

#[test]
fn clicking_a_song_selects_it_at_the_top_when_loading_finishes() {
    let mut fixture = start(&["--recent"]);
    let selection: IUIAutomationSelectionPattern = unsafe {
        fixture
            .find("songs")
            .GetCurrentPatternAs(UIA_SelectionPatternId)
            .unwrap()
    };
    let third = fixture.find("Three");
    click(&fixture, &third);
    fixture.log.wait(&Observed::Property(
        "songs".into(),
        UIA_NamePropertyId,
        "Loading".into(),
    ));
    assert!(access::selection(&selection).is_empty());
    assert_eq!(
        access::int_property(&third, UIA_PositionInSetPropertyId),
        "3"
    );

    std::io::Write::write_all(fixture.child.stdin.as_mut().unwrap(), b"\n").unwrap();
    fixture.log.wait(&Observed::Event(
        "Three".into(),
        UIA_SelectionItem_ElementSelectedEventId,
    ));
    assert_eq!(access::selection(&selection), ["Three"]);
    assert_eq!(
        access::int_property(&third, UIA_PositionInSetPropertyId),
        "1"
    );
    fixture.close();
}

/// The blink interval and idle timeout if the test can observe the caret disappear.
pub(super) fn caret_blink() -> Option<(Duration, Duration)> {
    let interval = unsafe { GetCaretBlinkTime() };
    let mut timeout = u32::MAX;
    let timed = unsafe {
        SystemParametersInfoW(
            SPI_GETCARETTIMEOUT as u32,
            0,
            (&mut timeout as *mut u32).cast(),
            0,
        )
        .as_bool()
    };
    if !timed {
        timeout = u32::MAX;
    }
    let interval = Duration::from_millis(interval.into());
    let idle = Duration::from_millis(timeout.into());
    (!interval.is_zero() && interval < TIMEOUT && interval < idle).then_some((interval, idle))
}

fn screen_pixels<const N: usize>(points: [POINT; N]) -> [u32; N] {
    unsafe {
        let dc = GetDC(core::ptr::null_mut());
        assert!(!dc.is_null());
        let colors = points.map(|p| GetPixel(dc, p.x, p.y));
        ReleaseDC(core::ptr::null_mut(), dc);
        colors
    }
}

#[test]
fn software_rendering_survives_device_loss_reported_by_a_canvas() {
    let fixture = start(&["--software"]);
    ready(&fixture);
    let point = center(&fixture.window);
    wait_until("green frame from the replacement device", &|| {
        screen_pixels([point]) == [0x00ff00]
    });
    fixture.close();
}

#[test]
fn separated_repairs_reach_the_screen_across_buffer_flips() {
    let fixture = start(&["--repairs"]);
    ready(&fixture);
    let points = ["first", "middle", "last"].map(|id| center(&fixture.find(id)));
    let swap = fixture.find("swap");
    let pixels = || screen_pixels(points);
    let (red, green, blue, white) = (0x0000ff, 0x00ff00, 0xff0000, 0xffffff);
    wait_until("initial markers", &|| pixels() == [blue, green, red]);
    for expected in [
        [red, green, blue],
        [red, white, blue],
        [blue, white, red],
        [blue, green, red],
    ] {
        invoke_element(&swap);
        wait_until("changed and retained markers", &|| pixels() == expected);
    }
    fixture.close();
}

#[test]
fn a_focused_field_blinks_across_window_buffer_flips() {
    let Some((interval, idle)) = caret_blink() else {
        return;
    };
    let fixture = start(&[]);
    ready(&fixture);
    let field = fixture.find("name");
    fixture.click(&field);
    wait_until("name focused", &|| unsafe {
        field.CurrentHasKeyboardFocus().unwrap().as_bool()
    });
    let shown = || caret_shown(fixture.hwnd(), &field);
    wait_until("caret shown", &shown);
    wait_until("caret erased", &|| !shown());
    wait_until("caret shown again", &shown);
    // A timeout can fall in either half-cycle. After it, observe a whole cycle with no erasure.
    let cycle = interval * 2;
    if idle + cycle <= TIMEOUT {
        let start = Instant::now() + idle;
        wait_until("caret steady after timeout", &|| {
            let visible = shown();
            let now = Instant::now();
            if now >= start {
                assert!(visible, "caret hidden after timeout");
            }
            now >= start + cycle
        });
    }
    fixture.close();
}

/// Whether the caret shows in an empty text field.
pub(super) fn caret_shown(hwnd: HWND, field: &IUIAutomationElement) -> bool {
    unsafe {
        let bounds = field.CurrentBoundingRectangle().unwrap();
        let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
        let padding = windows_ui::Metrics::STANDARD.field_padding_x * scale;
        let x = bounds.left + padding.floor() as i32;
        let y = (bounds.top + bounds.bottom) / 2;
        assert_eq!(WindowFromPoint(POINT { x, y }), hwnd, "field covered");
        // Only the caret differs from the empty field's fill along this short horizontal line.
        let pixels = screen_pixels([-1, 0, 1, 2, 12].map(|dx| POINT { x: x + dx, y }));
        assert!(!pixels.contains(&u32::MAX));
        pixels[..4].iter().any(|pixel| *pixel != pixels[4])
    }
}

/// Fails unless the fixture has the foreground and no button or modifier is held, so that the
/// input reaches only the fixture.
pub(super) fn ready(fixture: &Fixture) {
    focus(fixture.hwnd(), fixture.child.id());
}

/// Fails unless `window` of process `id` has the foreground and no button or modifier is held.
fn focus(window: HWND, id: u32) {
    wait_for_foreground(window);
    unsafe {
        let mut owner = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), &mut owner);
        assert_eq!(owner, id, "foreground process; refusing input");
        for key in [1, 2, 4, VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN] {
            assert!(
                GetAsyncKeyState(key) >= 0,
                "key {key:#x} is held; refusing input"
            );
        }
    }
}

/// Waits until `window` has the foreground, which the system gives a newly started application's
/// window. The test process has no right to take it for the fixture, so it only observes the
/// foreground changes.
fn wait_for_foreground(window: HWND) {
    unsafe extern "system" fn changed(
        _: HWINEVENTHOOK,
        _: u32,
        _: HWND,
        _: i32,
        _: i32,
        _: u32,
        _: u32,
    ) {
    }
    unsafe {
        // Installed before the first check, so a change after it wakes the wait.
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND as u32,
            EVENT_SYSTEM_FOREGROUND as u32,
            core::ptr::null_mut(),
            Some(changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT as u32,
        );
        assert!(!hook.is_null(), "SetWinEventHook");
        let deadline = Instant::now() + TIMEOUT;
        let foreground = loop {
            // Retrieving messages delivers the hook's events.
            let mut message = MSG::default();
            while PeekMessageW(&mut message, core::ptr::null_mut(), 0, 0, PM_REMOVE as u32)
                .as_bool()
            {
                DispatchMessageW(&message);
            }
            if GetForegroundWindow() == window {
                break true;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break false;
            }
            MsgWaitForMultipleObjects(
                0,
                core::ptr::null(),
                false.into(),
                left.as_millis().max(1) as u32,
                QS_ALLINPUT as u32,
            );
        };
        _ = UnhookWinEvent(hook);
        assert!(
            foreground,
            "the fixture did not get the foreground; refusing input"
        );
    }
}

pub(super) fn send(inputs: &[INPUT]) {
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr().cast_mut(),
            size_of::<INPUT>() as i32,
        )
    };
    assert_eq!(sent as usize, inputs.len(), "SendInput was blocked");
}

pub(super) fn mouse(flags: i32, x: i32, y: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE as u32,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: x,
                dy: y,
                dwFlags: flags as u32,
                ..Default::default()
            },
        },
    }
}

fn key(key: i32, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD as u32,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key as u16,
                dwFlags: if up { KEYEVENTF_KEYUP as u32 } else { 0 },
                ..Default::default()
            },
        },
    }
}

/// Moves the pointer to the center of `element`, which must be the fixture's at that point.
fn move_to(fixture: &Fixture, element: &IUIAutomationElement) {
    ready(fixture);
    at(center(element), fixture.child.id());
}

/// Moves the pointer to `point`, which must be over a window of process `id`.
pub(super) fn at(point: POINT, id: u32) {
    unsafe {
        let mut owner = 0;
        let window = WindowFromPoint(point);
        GetWindowThreadProcessId(window, &mut owner);
        assert_eq!(
            owner,
            id,
            "window at {point:?} (class {}); refusing input",
            {
                let mut class = [0; 256];
                let len = GetClassNameW(window, PWSTR(class.as_mut_ptr()), class.len() as i32);
                String::from_utf16_lossy(&class[..len as usize])
            }
        );
    }
    move_pointer(point);
}

/// Moves the pointer to `point` while `window` holds the capture, which receives the move
/// wherever the point is.
fn captured_at(point: POINT, window: HWND) {
    assert_eq!(capture(window), window, "capture; refusing input");
    move_pointer(point);
}

/// The window holding the capture on the thread of `window`, or null.
fn capture(window: HWND) -> HWND {
    unsafe {
        let thread = GetWindowThreadProcessId(window, core::ptr::null_mut());
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        GetGUIThreadInfo(thread, &mut info).ok().unwrap();
        info.hwndCapture
    }
}

fn move_pointer(point: POINT) {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let width = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let height = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        let normal = |value: i32, origin: i32, extent: i32| {
            ((value - origin) as f64 * 65535.0 / (extent - 1) as f64).round() as i32
        };
        send(&[mouse(
            MOUSEEVENTF_MOVE
                | MOUSEEVENTF_MOVE_NOCOALESCE
                | MOUSEEVENTF_ABSOLUTE
                | MOUSEEVENTF_VIRTUALDESK,
            normal(point.x, x, width),
            normal(point.y, y, height),
        )]);
    }
}

/// Moves the pointer to `element` and clicks there.
pub(super) fn click(fixture: &Fixture, element: &IUIAutomationElement) {
    move_to(fixture, element);
    send(&[
        mouse(MOUSEEVENTF_LEFTDOWN, 0, 0),
        mouse(MOUSEEVENTF_LEFTUP, 0, 0),
    ]);
}

/// Presses `keys` in order and releases them in reverse, as one uninterrupted sequence.
fn chord(fixture: &Fixture, keys: &[i32]) {
    ready(fixture);
    let inputs: Vec<INPUT> = keys
        .iter()
        .map(|&vk| key(vk, false))
        .chain(keys.iter().rev().map(|&vk| key(vk, true)))
        .collect();
    send(&inputs);
}

#[track_caller]
fn assert_cursor(window: HWND, expected: PCWSTR, location: &str) {
    unsafe {
        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        GetCursorInfo(&mut info).ok().unwrap();
        assert_eq!(
            WindowFromPoint(info.ptScreenPos),
            window,
            "{location}: window"
        );
        // During process startup Windows displays the working-in-background cursor for
        // the arrow. GetCursor on the fixture thread still returns IDC_ARROW.
        if expected == IDC_ARROW && info.hCursor == system_cursor(IDC_APPSTARTING) {
            return;
        }
        assert_eq!(info.hCursor, system_cursor(expected), "{location}");
    }
}

fn system_cursor(name: PCWSTR) -> HCURSOR {
    let cursor = unsafe { LoadCursorW(core::ptr::null_mut(), name) };
    assert!(!cursor.is_null());
    cursor
}

fn toggled(state: i32) -> Observed {
    Observed::Property(
        "check".into(),
        UIA_ToggleToggleStatePropertyId,
        state.to_string(),
    )
}

/// The visits label after `count` visits.
fn visited(count: u32) -> Observed {
    Observed::Property(
        "visits".into(),
        UIA_NamePropertyId,
        format!("Visit the site, visited {count}"),
    )
}

/// Finds the first visible window without asking UI Automation or waiting for activation.
pub(super) fn first_window(id: u32) -> HWND {
    unsafe extern "system" fn each(window: HWND, param: LPARAM) -> BOOL {
        let (id, found) = unsafe { &mut *(param as *mut (u32, Option<HWND>)) };
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(window, &mut owner) };
        if owner == *id && unsafe { IsWindowVisible(window) }.as_bool() {
            *found = Some(window);
            return false.into();
        }
        true.into()
    }
    let mut search = (id, None);
    let deadline = Instant::now() + TIMEOUT;
    loop {
        unsafe { _ = EnumWindows(Some(each), &mut search as *mut _ as LPARAM) };
        if let Some(window) = search.1 {
            return window;
        }
        assert!(Instant::now() < deadline, "fixture window not shown");
        std::thread::yield_now();
    }
}

#[test]
fn a_click_as_the_window_appears_reaches_the_control_drawn_there() {
    // A first instance shows where the check box is; the layout is the same in the second.
    let fixture = Fixture::start();
    let window = fixture.hwnd();
    let mut rect = RECT::default();
    unsafe { GetWindowRect(window, &mut rect).ok().unwrap() };
    let check = center(&fixture.find("check"));
    let offset = (check.x - rect.left, check.y - rect.top);
    fixture.close();

    // The second instance gets the click as soon as its window is visible, before any UI
    // Automation client could ask for its elements. The first frame is presented before the
    // window is shown, so the click hits the check box drawn in it.
    let serial = Fixture::prepare();
    let child = Process(Command::new(env!("CARGO_BIN_EXE_test-ui")).spawn().unwrap());
    let window = first_window(child.id());
    unsafe { GetWindowRect(window, &mut rect).ok().unwrap() };
    // Activation can follow the window becoming visible, so the click waits for it.
    focus(window, child.id());
    let point = POINT {
        x: rect.left + offset.0,
        y: rect.top + offset.1,
    };
    at(point, child.id());
    send(&[
        mouse(MOUSEEVENTF_LEFTDOWN, 0, 0),
        mouse(MOUSEEVENTF_LEFTUP, 0, 0),
    ]);

    // Input is handled in order, so a second click turns the check box off only if the first
    // turned it on.
    let fixture = Fixture::attach(child, serial);
    click(&fixture, &fixture.find("check"));
    fixture.log.wait(&toggled(ToggleState_Off));
    fixture.close();
}

#[test]
fn the_cursor_follows_what_is_under_the_pointer() {
    let fixture = start(&[]);
    let window = fixture.hwnd();
    // Each move is followed by a click whose effect is observed, and the cursor is set for the
    // move before the click is handled.
    click(&fixture, &fixture.find("notes-view"));
    fixture.log.wait(&Observed::Event(
        "notes".into(),
        UIA_Text_TextSelectionChangedEventId,
    ));
    assert_cursor(window, IDC_IBEAM, "over the notes");

    // A dialog opened through UI Automation covers the notes under the stationary pointer, and
    // closing it uncovers them. No input follows the click, so only the frames set the cursor,
    // before their events are raised.
    let structure = Observed::Structure(StructureChangeType_ChildrenInvalidated);
    fixture.log.clear();
    invoke_element(&fixture.find("discard"));
    fixture.log.wait(&structure);
    assert!(fixture.try_find("dialog"));
    assert_cursor(window, IDC_ARROW, "over the dialog's scrim");
    fixture.log.clear();
    invoke_element(&fixture.search(UIA_NamePropertyId, "Keep").unwrap());
    fixture.log.wait(&structure);
    assert!(!fixture.try_find("dialog"));
    assert_cursor(window, IDC_IBEAM, "over the notes once the dialog closes");

    click(
        &fixture,
        &fixture.search(UIA_NamePropertyId, "site").unwrap(),
    );
    fixture.log.wait(&visited(1));
    assert_cursor(window, IDC_HAND, "over the link");
    click(&fixture, &fixture.find("check"));
    fixture.log.wait(&toggled(ToggleState_On));
    assert_cursor(window, IDC_ARROW, "over the check box");
    fixture.log.clear();
    click(&fixture, &fixture.find("add"));
    fixture.log.wait(&structure);
    click(&fixture, &fixture.find("extra"));
    fixture.log.wait(&visited(2));
    assert_cursor(window, IDC_CROSS, "over the custom target");
    fixture.close();
}

/// The text on the clipboard, if any.
fn clipboard() -> Option<String> {
    unsafe {
        assert!(OpenClipboard(core::ptr::null_mut()).as_bool());
        let mut text = None;
        if IsClipboardFormatAvailable(CF_UNICODETEXT as u32).as_bool() {
            let handle = GetClipboardData(CF_UNICODETEXT as u32);
            let data = GlobalLock(handle) as *const u16;
            if !data.is_null() {
                // Another process can leave the text unterminated, so the scan stops at the end
                // of the block.
                let size = GlobalSize(handle) / 2;
                let units = core::slice::from_raw_parts(data, size);
                let len = units.iter().position(|unit| *unit == 0).unwrap_or(size);
                text = Some(String::from_utf16_lossy(&units[..len]));
                _ = GlobalUnlock(handle);
            }
        }
        CloseClipboard().ok().unwrap();
        text
    }
}

/// Replaces the clipboard with `text`, or empties it.
fn set_clipboard(text: Option<&str>) {
    assert!(write_clipboard(text), "setting the clipboard to {text:?}");
}

/// Replaces the clipboard with `text`, or empties it, reporting whether that succeeded.
fn write_clipboard(text: Option<&str>) -> bool {
    unsafe {
        if !OpenClipboard(core::ptr::null_mut()).as_bool() {
            return false;
        }
        let mut written = EmptyClipboard().as_bool();
        if let (true, Some(text)) = (written, text) {
            let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
            let memory = GlobalAlloc(GMEM_MOVEABLE as u32, units.len() * 2);
            let data = GlobalLock(memory) as *mut u16;
            written = !data.is_null();
            if written {
                data.copy_from_nonoverlapping(units.as_ptr(), units.len());
                _ = GlobalUnlock(memory);
                // The clipboard owns the memory once this succeeds.
                written = !SetClipboardData(CF_UNICODETEXT as u32, memory).is_null();
            }
            if !written && !memory.is_null() {
                GlobalFree(memory);
            }
        }
        CloseClipboard().as_bool() && written
    }
}

/// Puts the saved clipboard text back however the test ends. Content without text is cleared.
/// A failed test does not also fail here, since a second panic would abort the run.
struct Restore(Option<String>);

impl Drop for Restore {
    fn drop(&mut self) {
        let restored = write_clipboard(self.0.as_deref());
        assert!(
            restored || std::thread::panicking(),
            "restoring the clipboard"
        );
    }
}

#[test]
fn ctrl_shortcuts_cut_and_paste_through_the_system_clipboard() {
    let fixture = start(&[]);
    let _restore = Restore(clipboard());
    set_clipboard(Some("Grace"));
    let sequence = unsafe { GetClipboardSequenceNumber() };
    let field = fixture.find("name");
    let wait = |step: &str, expected: &str, sequence: u32| {
        let event = Observed::Property("name".into(), UIA_ValueValuePropertyId, expected.into());
        if let Err(events) = fixture.log.wait_matching(|e| *e == event) {
            // Sample only on failure. A clipboard reader may have released it by now.
            unsafe {
                let changed = GetClipboardSequenceNumber() != sequence;
                let focused = field.CurrentHasKeyboardFocus().map(|v| v.as_bool());
                let value = field
                    .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .and_then(|pattern| pattern.CurrentValue())
                    .map(|text| {
                        if text == expected {
                            "expected"
                        } else if text.is_empty() {
                            "empty"
                        } else {
                            "unexpected"
                        }
                    });
                panic!(
                    "{step}: {event:?} not raised; got {events:?}; at timeout: \
                     focused={focused:?}, value={value:?}, \
                     clipboard changed={changed}"
                );
            }
        }
    };
    click(&fixture, &field);
    // Ctrl is read from the system's key state, which posted messages do not change.
    chord(&fixture, &[VK_CONTROL, b'V' as i32]);
    wait("Ctrl+V", "Grace", sequence);
    set_clipboard(Some("unchanged"));
    let sequence = unsafe { GetClipboardSequenceNumber() };
    chord(&fixture, &[VK_CONTROL, b'A' as i32]);
    chord(&fixture, &[VK_CONTROL, b'X' as i32]);
    wait("Ctrl+X", "", sequence);
    assert_eq!(clipboard().as_deref(), Some("Grace"));
    fixture.close();
}

#[test]
fn ctrl_alt_keys_do_nothing_in_a_field() {
    let fixture = start(&[]);
    let value =
        |text: &str| Observed::Property("name".into(), UIA_ValueValuePropertyId, text.into());
    click(&fixture, &fixture.find("name"));
    chord(&fixture, &[VK_SPACE]);
    fixture.log.wait(&value(" "));
    // As in WinUI, Ctrl+Alt+Backspace deletes nothing; the system reports it as a plain key
    // with both modifiers held, not as a system key.
    chord(&fixture, &[VK_CONTROL, VK_MENU, VK_BACK]);
    chord(&fixture, &[VK_SPACE]);
    fixture.log.wait(&value("  "));
    fixture.close();
}

#[test]
fn shift_f10_opens_the_context_menu_of_the_focused_link() {
    let fixture = start(&[]);
    // Pressing the link focuses and invokes it.
    click(
        &fixture,
        &fixture.search(UIA_NamePropertyId, "site").unwrap(),
    );
    fixture.log.wait(&visited(1));
    let structure = Observed::Structure(StructureChangeType_ChildrenInvalidated);
    fixture.log.clear();
    chord(&fixture, &[VK_SHIFT, VK_F10]);
    fixture.log.wait(&structure);
    assert!(fixture.try_find("visit-again"));
    // The menu takes the keys rather than the window menu that F10's release would enter, and
    // the item that opens focused invokes on Enter.
    chord(&fixture, &[VK_RETURN]);
    fixture.log.wait(&visited(2));
    assert!(!fixture.try_find("visit-again"));
    fixture.close();
}

/// Releases the left button if a failed step left it held, which would otherwise refuse the
/// input of every later case. A failed test does not also fail here, since a second panic would
/// abort the run.
pub(super) struct Release;

impl Drop for Release {
    fn drop(&mut self) {
        if unsafe { GetAsyncKeyState(1) } < 0 {
            let up = [mouse(MOUSEEVENTF_LEFTUP, 0, 0)];
            let sent = unsafe { SendInput(1, up.as_ptr().cast_mut(), size_of::<INPUT>() as i32) };
            assert!(
                sent == 1 || std::thread::panicking(),
                "releasing the button"
            );
        }
    }
}

/// The Id column's width in the fixture's label, once it is within a hundredth of `width`, since
/// the pointer's DIPs come from physical pixels.
fn id_width(width: f64) -> impl Fn(&Observed) -> bool {
    move |event| match event {
        Observed::Property(id, property, value)
            if id == "table-width" && *property == UIA_NamePropertyId =>
        {
            value
                .strip_prefix("Id width Some(Fixed(")
                .and_then(|value| value.strip_suffix("))"))
                .is_some_and(|value| (value.parse::<f64>().unwrap() - width).abs() < 0.01)
        }
        _ => false,
    }
}

#[test]
fn releasing_a_covered_drag_during_a_space_press_releases_capture() {
    let fixture = start(&[]);
    let window = fixture.hwnd();
    let slider = fixture.find("volume");
    let point = fixture.client_point(&slider);
    fixture.press(&slider);
    fixture.sync();
    assert_eq!(capture(window), window);

    let changed = Observed::Structure(StructureChangeType_ChildrenInvalidated);
    fixture.log.clear();
    invoke_element(&fixture.find("discard"));
    fixture.log.wait(&changed);
    assert!(fixture.try_find("dialog"));

    // Releasing Space invokes the dialog's primary button after the mouse release.
    fixture.log.clear();
    fixture.post(WM_KEYDOWN, VK_SPACE as usize, 0);
    fixture.post(WM_LBUTTONUP, 0, point);
    fixture.post(WM_KEYUP, VK_SPACE as usize, 0);
    fixture.log.wait(&changed);
    assert!(!fixture.try_find("dialog"));
    assert!(capture(window).is_null());
    fixture.close();
}

#[test]
fn a_drag_follows_the_pointer_outside_the_window_until_release() {
    let fixture = start(&[]);
    let window = fixture.hwnd();
    let id = fixture.child.id();
    let dpi = unsafe { GetDpiForWindow(window) } as i32;
    let scale = dpi as f64 / 96.0;
    // The 12 DIP gap after the Id column's header resizes the column, which starts 40 DIPs wide.
    let header = fixture.search(UIA_NamePropertyId, "Id").unwrap();
    let bounds = unsafe { header.CurrentBoundingRectangle().unwrap() };
    let press = POINT {
        x: bounds.right + (6.0 * scale).round() as i32,
        y: (bounds.top + bounds.bottom) / 2,
    };
    ready(&fixture);
    at(press, id);
    let _release = Release;
    send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0, 0)]);
    // A move inside shows the drag has started, and with it the capture.
    let inside = POINT {
        x: press.x + dpi / 24,
        ..press
    };
    at(inside, id);
    fixture
        .log
        .wait_for("the column 4 DIPs wider", id_width(44.0));

    // The capture delivers a move past the window's right edge, by a whole number of DIPs that
    // is also a whole number of pixels at any DPI that is a multiple of 24.
    let mut rect = RECT::default();
    unsafe { GetWindowRect(window, &mut rect).ok().unwrap() };
    let dips = ((rect.right + 16 - press.x) as f64 / scale / 4.0).ceil() as i32 * 4;
    let outside = POINT {
        x: press.x + dips * dpi / 96,
        ..press
    };
    let screen =
        unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) + GetSystemMetrics(SM_CXVIRTUALSCREEN) };
    assert!(
        outside.x < screen,
        "no room on the screen to the right of the fixture"
    );
    captured_at(outside, window);
    let width = 40.0 + dips as f64;
    fixture
        .log
        .wait_for(&format!("the column {width} DIPs wide"), id_width(width));
    send(&[mouse(MOUSEEVENTF_LEFTUP, 0, 0)]);

    // The release outside ended the drag, so moving back in to click the check box leaves the
    // width alone.
    fixture.log.clear();
    click(&fixture, &fixture.find("check"));
    fixture.log.wait(&toggled(ToggleState_On));
    assert!(capture(window).is_null(), "capture kept after the release");
    let changed = fixture
        .log
        .events
        .lock()
        .unwrap()
        .iter()
        .any(|event| matches!(event, Observed::Property(id, ..) if id == "table-width"));
    assert!(!changed, "the width changed after the release");
    fixture.close();
}
