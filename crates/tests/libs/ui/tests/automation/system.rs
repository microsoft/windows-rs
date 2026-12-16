//! Real input through `SendInput`, for what posted messages cannot show: the system's key state
//! (Ctrl and Shift), the cursor the window sets, the clipboard, and input sent as soon as the
//! window appears. Input goes to the foreground window and the window under the pointer, so each
//! injection first checks that both belong to the fixture and that no button or modifier is held.
//! Run them on an idle desktop.
//!
//! The system queues this input after any posted message, so `Fixture::sync` does not order after
//! it. Each step instead waits for an event raised by the input itself, or by later real input.

use super::*;

/// Fails unless the fixture has the foreground and no button or modifier is held, so that the
/// input reaches only the fixture.
fn ready(fixture: &Fixture) {
    focus(fixture.hwnd(), fixture.child.id());
}

/// Fails unless `window` of process `id` has the foreground and no button or modifier is held.
fn focus(window: HWND, id: u32) {
    unsafe {
        if GetForegroundWindow() != window {
            assert!(
                SetForegroundWindow(window).as_bool(),
                "the fixture could not take the foreground; refusing input"
            );
        }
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

fn send(inputs: &[INPUT]) {
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr().cast_mut(),
            size_of::<INPUT>() as i32,
        )
    };
    assert_eq!(sent as usize, inputs.len(), "SendInput was blocked");
}

fn mouse(flags: i32, x: i32, y: i32) -> INPUT {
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
fn at(point: POINT, id: u32) {
    unsafe {
        let mut owner = 0;
        GetWindowThreadProcessId(WindowFromPoint(point), &mut owner);
        assert_eq!(owner, id, "window at {point:?}; refusing input");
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
fn click(fixture: &Fixture, element: &IUIAutomationElement) {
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

/// The cursor the system shows.
fn cursor() -> HCURSOR {
    unsafe {
        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        GetCursorInfo(&mut info).ok().unwrap();
        info.hCursor
    }
}

fn system_cursor(name: PCWSTR) -> HCURSOR {
    unsafe { LoadCursorW(core::ptr::null_mut(), name) }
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

/// The visible top-level window of process `id`, if it has one yet.
fn visible_window(id: u32) -> Option<HWND> {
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
    unsafe { _ = EnumWindows(Some(each), &mut search as *mut _ as LPARAM) };
    search.1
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
    let deadline = Instant::now() + TIMEOUT;
    let window = loop {
        if let Some(window) = visible_window(child.id()) {
            break window;
        }
        assert!(Instant::now() < deadline, "fixture window not shown");
        std::thread::yield_now();
    };
    unsafe { GetWindowRect(window, &mut rect).ok().unwrap() };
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
    let fixture = Fixture::start();
    let (arrow, beam, hand) = (
        system_cursor(IDC_ARROW),
        system_cursor(IDC_IBEAM),
        system_cursor(IDC_HAND),
    );
    // Each move is followed by a click whose effect is observed, and the cursor is set for the
    // move before the click is handled.
    click(&fixture, &fixture.find("notes-view"));
    fixture.log.wait(&Observed::Event(
        "notes".into(),
        UIA_Text_TextSelectionChangedEventId,
    ));
    assert_eq!(cursor(), beam, "over the notes");

    // A dialog opened through UI Automation covers the notes under the stationary pointer, and
    // closing it uncovers them. No input follows the click, so only the frames set the cursor,
    // before their events are raised.
    let structure = Observed::Structure(StructureChangeType_ChildrenInvalidated);
    fixture.log.clear();
    invoke_element(&fixture.find("discard"));
    fixture.log.wait(&structure);
    assert!(fixture.try_find("dialog"));
    assert_eq!(cursor(), arrow, "over the dialog's scrim");
    fixture.log.clear();
    invoke_element(&fixture.search(UIA_NamePropertyId, "Keep").unwrap());
    fixture.log.wait(&structure);
    assert!(!fixture.try_find("dialog"));
    assert_eq!(cursor(), beam, "over the notes once the dialog closes");

    click(
        &fixture,
        &fixture.search(UIA_NamePropertyId, "site").unwrap(),
    );
    fixture.log.wait(&visited(1));
    assert_eq!(cursor(), hand, "over the link");
    click(&fixture, &fixture.find("check"));
    fixture.log.wait(&toggled(ToggleState_On));
    assert_eq!(cursor(), arrow, "over the check box");
    fixture.close();
}

/// The text on the clipboard. Fails if the clipboard holds content without text, which
/// replacing it would destroy.
fn clipboard() -> Option<String> {
    unsafe {
        assert!(OpenClipboard(core::ptr::null_mut()).as_bool());
        let mut text = None;
        if IsClipboardFormatAvailable(CF_UNICODETEXT as u32).as_bool() {
            let handle = GetClipboardData(CF_UNICODETEXT as u32);
            let data = GlobalLock(handle) as *const u16;
            if !data.is_null() {
                let len = (0..).take_while(|&i| *data.add(i) != 0).count();
                text = Some(String::from_utf16_lossy(core::slice::from_raw_parts(
                    data, len,
                )));
                _ = GlobalUnlock(handle);
            }
        }
        let formats = CountClipboardFormats();
        CloseClipboard().ok().unwrap();
        assert!(
            text.is_some() || formats == 0,
            "the clipboard holds content without text; clear it or copy text to run this test"
        );
        text
    }
}

/// Replaces the clipboard with `text`, or empties it.
fn set_clipboard(text: Option<&str>) {
    unsafe {
        assert!(OpenClipboard(core::ptr::null_mut()).as_bool());
        EmptyClipboard().ok().unwrap();
        if let Some(text) = text {
            let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
            let memory = GlobalAlloc(GMEM_MOVEABLE as u32, units.len() * 2);
            let data = GlobalLock(memory) as *mut u16;
            assert!(!data.is_null());
            data.copy_from_nonoverlapping(units.as_ptr(), units.len());
            _ = GlobalUnlock(memory);
            assert!(!SetClipboardData(CF_UNICODETEXT as u32, memory).is_null());
        }
        CloseClipboard().ok().unwrap();
    }
}

/// Puts the saved clipboard text back however the test ends.
struct Restore(Option<String>);

impl Drop for Restore {
    fn drop(&mut self) {
        set_clipboard(self.0.as_deref());
    }
}

#[test]
fn ctrl_shortcuts_cut_and_paste_through_the_system_clipboard() {
    let fixture = Fixture::start();
    let _restore = Restore(clipboard());
    let value =
        |text: &str| Observed::Property("name".into(), UIA_ValueValuePropertyId, text.into());
    set_clipboard(Some("Grace"));
    click(&fixture, &fixture.find("name"));
    // Ctrl is read from the system's key state, which posted messages do not change.
    chord(&fixture, &[VK_CONTROL, b'V' as i32]);
    fixture.log.wait(&value("Grace"));
    set_clipboard(Some("unchanged"));
    chord(&fixture, &[VK_CONTROL, b'A' as i32]);
    chord(&fixture, &[VK_CONTROL, b'X' as i32]);
    fixture.log.wait(&value(""));
    assert_eq!(clipboard().as_deref(), Some("Grace"));
    fixture.close();
}

#[test]
fn shift_f10_opens_the_context_menu_of_the_focused_link() {
    let fixture = Fixture::start();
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
