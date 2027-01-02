//! Close requests, session end, declared windows, file dialogs, and nested modal loops.

use super::*;

#[test]
fn startup_and_first_update_follow_client_animation() {
    let fixture = Fixture::start_args(&["--startup"]);
    let mut enabled = 0i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION as u32,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        )
        .ok()
        .unwrap();
        let animate = enabled != 0;
        assert_eq!(
            fixture.find("animation").CurrentName().unwrap(),
            format!("{animate} {animate}").as_str()
        );
    }
}

#[test]
fn a_resize_covers_pending_damage_but_not_an_invalidation_during_drawing() {
    resize_fixture("--resize");
}

fn open_inspector(fixture: &Fixture) -> HWND {
    fixture.request_close();
    let inspector = || fixture.search(UIA_NamePropertyId, "Inspector");
    wait_until("inspector under its owner", &|| inspector().is_some());
    unsafe {
        let hwnd = inspector()
            .unwrap()
            .CurrentNativeWindowHandle()
            .unwrap()
            .cast();
        assert_eq!(GetWindow(hwnd, GW_OWNER as u32), fixture.hwnd());
        hwnd
    }
}

#[test]
fn opening_an_inspector_after_minimize_leaves_the_owner_minimized() {
    let mut fixture = Fixture::start_args(&["--owned"]);
    unsafe {
        let pattern: IUIAutomationWindowPattern = fixture
            .window
            .GetCurrentPatternAs(UIA_WindowPatternId)
            .unwrap();
        pattern
            .SetWindowVisualState(WindowVisualState_Minimized)
            .ok()
            .unwrap();
        wait_until("owner minimized before opening", &|| {
            pattern.CurrentWindowVisualState().unwrap() == WindowVisualState_Minimized
        });
        let hwnd = open_inspector(&fixture);
        assert!(IsWindowVisible(hwnd).as_bool());
        assert_eq!(
            pattern.CurrentWindowVisualState().unwrap(),
            WindowVisualState_Minimized
        );
        assert!(PostMessageW(hwnd, WM_CLOSE as u32, 0, 0).as_bool());
    }
    fixture.exited();
}

#[test]
fn activating_an_owned_inspector_restores_its_minimized_owner() {
    let mut fixture = Fixture::start_args(&["--owned"]);
    let owner = fixture.hwnd();
    let hwnd = open_inspector(&fixture);
    unsafe {
        // Check activation before minimizing. Restore can show both windows while the
        // activation request is still in flight, and Windows may deny the foreground then.
        fixture.window.SetFocus().unwrap();
        wait_until("the owner is active", &|| GetForegroundWindow() == owner);
        fixture.request_close();
        wait_until("the inspector is active", &|| GetForegroundWindow() == hwnd);
        let pattern: IUIAutomationWindowPattern = fixture
            .window
            .GetCurrentPatternAs(UIA_WindowPatternId)
            .unwrap();
        pattern
            .SetWindowVisualState(WindowVisualState_Minimized)
            .ok()
            .unwrap();
        wait_until("minimize hides the inspector", &|| {
            !IsWindowVisible(hwnd).as_bool()
        });
        fixture.request_close();
        wait_until("activation restores both windows", &|| {
            pattern.CurrentWindowVisualState().unwrap() == WindowVisualState_Normal
                && IsWindowVisible(hwnd).as_bool()
        });
        assert_eq!(GetWindow(hwnd, GW_OWNER as u32), owner);
        assert!(PostMessageW(hwnd, WM_CLOSE as u32, 0, 0).as_bool());
    }
    fixture.exited();
}

#[test]
fn a_hidden_window_defers_drawing_a_resize_until_shown() {
    use std::io::Write;

    for args in [&["--hidden"][..], &["--hidden", "--resize-first"]] {
        let mut fixture = Fixture::start_args(args);
        let mut input = fixture.child.stdin.take().unwrap();
        writeln!(input, "{}", fixture.hwnd() as usize).unwrap();
        fixture.request_close();
        fixture.exited();
    }
}

#[test]
fn destroying_the_window_during_resize_or_paint_ends_the_turn() {
    resize_fixture("--destroy-on-resize");
    resize_fixture("--destroy-on-restyle");
    resize_fixture("--destroy-on-paint");
}

fn resize_fixture(mode: &str) {
    use std::io::Write;

    let mut fixture = Fixture::start_args(&[mode]);
    let mut input = fixture.child.stdin.take().unwrap();
    writeln!(input, "{}", fixture.hwnd() as usize).unwrap();
    fixture.click(&fixture.find("resize"));
    fixture.exited();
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
fn a_saved_placement_is_restored_and_reported_when_closing() {
    let fixture = Fixture::start_args(&["--placement", "120,140,900,700,0"]);
    let expected = "Closed Some(Placement { x: 120, y: 140, width: 900, height: 700, \
                    maximized: false })";
    unsafe {
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        GetWindowPlacement(fixture.hwnd(), &mut placement)
            .ok()
            .unwrap();
        let normal = placement.rcNormalPosition;
        assert_eq!(
            (normal.left, normal.top, normal.right, normal.bottom),
            (120, 140, 1020, 840)
        );
        assert_ne!(placement.showCmd, SW_SHOWMAXIMIZED as u32);

        // Edits defer the close, so the request's placement can be shown.
        let value: IUIAutomationValuePattern = fixture
            .find("notes")
            .GetCurrentPatternAs(UIA_ValuePatternId)
            .unwrap();
        value.SetValue(&BSTR::from("draft")).ok().unwrap();
        fixture.request_close();
        fixture.log.wait(&Observed::Property(
            "closed".into(),
            UIA_NamePropertyId,
            expected.into(),
        ));
        invoke_element(&fixture.search(UIA_NamePropertyId, "Discard").unwrap());
        fixture.client.RemoveAllEventHandlers().ok().unwrap();
    }
    let mut fixture = fixture;
    fixture.exited();
}

#[test]
fn initial_focus_and_selection_use_the_maximized_layout() {
    let fixture = Fixture::start_args(&["--initial-focus", "--placement", "100,110,320,300,1"]);
    fixture.find("editor");
    fixture.type_text("x");
    fixture.log.wait(&Observed::Property(
        "editor".into(),
        UIA_ValueValuePropertyId,
        "Axce".into(),
    ));
    unsafe {
        let window: IUIAutomationWindowPattern = fixture
            .window
            .GetCurrentPatternAs(UIA_WindowPatternId)
            .unwrap();
        window
            .SetWindowVisualState(WindowVisualState_Normal)
            .ok()
            .unwrap();
    }
    wait_until("restored layout", &|| fixture.try_find("narrow"));
    fixture.close();
}

#[test]
fn maximizing_uses_the_same_monitor_as_restoring() {
    let x =
        unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) + GetSystemMetrics(SM_CXVIRTUALSCREEN) } - 800;
    let monitor = |maximized| {
        let placement = format!("{x},120,800,600,{maximized}");
        let fixture = Fixture::start_args(&["--placement", &placement]);
        let monitor = unsafe { MonitorFromWindow(fixture.hwnd(), MONITOR_DEFAULTTONEAREST as u32) };
        fixture.close();
        monitor
    };
    assert_eq!(monitor(0), monitor(1));
}

#[test]
fn a_maximized_placement_shows_maximized_and_restores_to_its_frame() {
    let fixture = Fixture::start_args(&["--placement", "100,110,800,600,1"]);
    unsafe {
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        GetWindowPlacement(fixture.hwnd(), &mut placement)
            .ok()
            .unwrap();
        assert_eq!(placement.showCmd, SW_SHOWMAXIMIZED as u32);
        let normal = placement.rcNormalPosition;
        assert_eq!(
            (normal.left, normal.top, normal.right, normal.bottom),
            (100, 110, 900, 710)
        );
    }
    fixture.close();
}

#[test]
fn closing_immediately_after_maximizing_reports_the_moved_restore_frame() {
    close_after_move(WindowVisualState_Maximized, false);
}

#[test]
fn closing_while_minimized_reports_the_state_to_restore() {
    close_after_move(WindowVisualState_Normal, true);
    close_after_move(WindowVisualState_Maximized, true);
}

fn close_after_move(state: WindowVisualState, minimize: bool) {
    let mut fixture = Fixture::start_args(&["--placement", "40,40,800,600,1"]);
    unsafe {
        let window: IUIAutomationWindowPattern = fixture
            .window
            .GetCurrentPatternAs(UIA_WindowPatternId)
            .unwrap();
        let show = |state| {
            window.SetWindowVisualState(state).ok().unwrap();
            let deadline = Instant::now() + TIMEOUT;
            while window.CurrentWindowVisualState().unwrap() != state {
                assert!(
                    Instant::now() < deadline,
                    "window did not reach state {state:?}"
                );
                std::thread::yield_now();
            }
        };
        assert_eq!(
            window.CurrentWindowVisualState().unwrap(),
            WindowVisualState_Maximized
        );
        show(WindowVisualState_Normal);
        let transform: IUIAutomationTransformPattern = fixture
            .window
            .GetCurrentPatternAs(UIA_TransformPatternId)
            .unwrap();
        transform.Move(64.0, 72.0).ok().unwrap();
        // UIA moves in screen coordinates. The restore frame uses workspace coordinates.
        let mut current = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        GetWindowPlacement(fixture.hwnd(), &mut current)
            .ok()
            .unwrap();
        let frame = current.rcNormalPosition;
        assert_ne!((frame.left, frame.top), (40, 40));
        let expected = windows_ui::Placement {
            x: frame.left,
            y: frame.top,
            width: frame.right - frame.left,
            height: frame.bottom - frame.top,
            maximized: state == WindowVisualState_Maximized,
        };
        fixture.client.RemoveAllEventHandlers().ok().unwrap();
        if state == WindowVisualState_Maximized {
            show(state);
        }
        if minimize {
            show(WindowVisualState_Minimized);
        }
        // #5569: close as soon as UIA reports the state, without another observation.
        window.Close().ok().unwrap();
        fixture.exited();
        let output = std::io::read_to_string(fixture.child.stdout.take().unwrap()).unwrap();
        assert_eq!(output.trim(), format!("{expected:?}"));
    }
}

#[test]
fn background_work_delivers_its_result_to_the_ui_thread() {
    let mut fixture = Fixture::start_args(&[]);
    fixture.click(&fixture.find("work"));
    fixture.log.wait(&Observed::Property(
        "worked".into(),
        UIA_NamePropertyId,
        "Working".into(),
    ));
    // The work ends after the frame showing it is published. Any later message also runs the
    // task, so that its wake posts to the loop is checked by the host's unit test.
    let mut input = fixture.child.stdin.take().unwrap();
    std::io::Write::write_all(&mut input, b"42\n").unwrap();
    fixture.log.wait(&Observed::Property(
        "worked".into(),
        UIA_NamePropertyId,
        "Worked Some(42)".into(),
    ));
    fixture.close();
}

/// The fixture thread's modal loop flags, such as `GUI_INMENUMODE`.
pub(super) fn modal_flags(hwnd: HWND) -> u32 {
    unsafe {
        let thread = GetWindowThreadProcessId(hwnd, core::ptr::null_mut());
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        GetGUIThreadInfo(thread, &mut info).ok().unwrap();
        info.flags
    }
}

#[test]
fn background_work_completes_inside_the_system_modal_loops() {
    let mut fixture = Fixture::start_args(&[]);
    let hwnd = fixture.hwnd();
    let mut input = fixture.child.stdin.take().unwrap();
    // The system menu (Alt+Space) and the move loop (a title bar drag, here from the keyboard)
    // run their own message loops until they end; the work's result arrives inside them.
    for (result, (command, param, flag)) in [
        (SC_KEYMENU, ' ' as isize, GUI_INMENUMODE),
        (SC_MOVE, 0, GUI_INMOVESIZE),
    ]
    .into_iter()
    .enumerate()
    {
        // The first pass raised the same "Working", so only events after this click count.
        fixture.log.clear();
        fixture.click(&fixture.find("work"));
        fixture.log.wait(&Observed::Property(
            "worked".into(),
            UIA_NamePropertyId,
            "Working".into(),
        ));
        fixture.post(WM_SYSCOMMAND, command as usize, param);
        wait_until("the modal loop", &|| modal_flags(hwnd) & flag as u32 != 0);
        std::io::Write::write_all(&mut input, format!("{result}\n").as_bytes()).unwrap();
        fixture.log.wait(&Observed::Property(
            "worked".into(),
            UIA_NamePropertyId,
            format!("Worked Some({result})"),
        ));
        assert_ne!(modal_flags(hwnd) & flag as u32, 0, "the loop ended first");
        fixture.post(WM_CANCELMODE, 0, 0);
        wait_until(&format!("command {command:#x} to end"), &|| {
            modal_flags(hwnd) & flag as u32 == 0
        });
    }
    fixture.close();
}

#[test]
fn a_timer_opens_the_first_window_and_a_worker_reopens_it_after_close() {
    let mut fixture = Fixture::start_args(&["--windowless"]);
    unsafe { fixture.client.RemoveAllEventHandlers().ok().unwrap() };
    let close = |hwnd| {
        post_close(hwnd, "the only window");
        wait_until("the window is destroyed", &|| {
            !unsafe { IsWindow(hwnd) }.as_bool()
        });
    };
    let pid = fixture.child.id();
    close(fixture.hwnd());
    std::io::Write::write_all(fixture.child.stdin.as_mut().unwrap(), b"\n").unwrap();
    close(system::first_window(pid));

    // With no visible window, the host must still receive session shutdown.
    let mut hwnd = core::ptr::null_mut();
    unsafe {
        loop {
            hwnd = FindWindowExW(
                GetDesktopWindow(),
                hwnd,
                w!("windows-ui.Window"),
                PCWSTR::null(),
            );
            assert!(!hwnd.is_null(), "no window listening for session shutdown");
            let mut owner = 0;
            GetWindowThreadProcessId(hwnd, &mut owner);
            if owner == pid {
                assert!(!IsWindowVisible(hwnd).as_bool());
                SendMessageW(hwnd, WM_ENDSESSION as u32, 1, 0);
                break;
            }
        }
    }
    fixture.exited();
}

#[test]
fn session_end_cannot_reenter_an_update_or_wait_like_an_ordinary_close() {
    let fixture = Fixture::start_with(env!("CARGO_BIN_EXE_test-ui-modal"));
    invoke_element(&fixture.find("other"));
    let main = fixture.hwnd();
    let other = wait_for_windows(&fixture, 2)
        .into_iter()
        .map(|window| unsafe { window.CurrentNativeWindowHandle().unwrap().cast() })
        .find(|&hwnd| hwnd != main)
        .unwrap();
    let increment = fixture.find("increment");
    let message_box = show_box(&fixture, "update", "From update");
    // Windows can terminate the process on return. Simulate only the notification so we can
    // check what runs after the box closes: the increment (i) and the ordinary close (c).
    unsafe { SendMessageW(other, WM_ENDSESSION as u32, 1, 0) };
    invoke_element(&increment);
    post_close(other, "the other window");
    post_close(message_box, "the message box");
    fixture.log.wait(&Observed::Property(
        "order".into(),
        UIA_NamePropertyId,
        "Order ic".into(),
    ));
    fixture.close();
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

/// Starts the panic fixture with `case`.
fn start_panic(case: &str) -> Process {
    Process(
        Command::new(env!("CARGO_BIN_EXE_test-ui-panic"))
            .arg(case)
            .spawn()
            .unwrap(),
    )
}

/// Expects `child` to abort, rather than unwind out of `main` with exit code 101.
fn aborted(child: &mut Child) {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert_eq!(status.code().map(|code| code as u32), Some(0xC000_0409));
            return;
        }
        assert!(Instant::now() < deadline, "fixture did not exit");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_panic_aborts_wherever_the_host_calls_the_application() {
    for case in ["view", "task", "canvas"] {
        aborted(&mut start_panic(case));
    }
    let serial = Fixture::prepare();
    let mut fixture = Fixture::attach(start_panic("input"), serial);
    unsafe { fixture.client.RemoveAllEventHandlers().ok().unwrap() };
    fixture.click(&fixture.find("panic"));
    aborted(&mut fixture.child);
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
pub(super) fn wait_for_windows(fixture: &Fixture, count: usize) -> Vec<IUIAutomationElement> {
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
        let child = |element: &IUIAutomationElement, id: &str| {
            let condition = fixture
                .client
                .CreatePropertyCondition(UIA_AutomationIdPropertyId, &string(id))
                .unwrap();
            element
                .FindFirst(TreeScope_Descendants, &condition)
                .unwrap()
        };
        let name = child(&inspector, "inspector-name");
        assert_eq!(name.CurrentName().unwrap(), "Name []");
        fixture.watch_names(&inspector);

        // The opening update focused the editor built by layout, not the first Tab stop.
        let hwnd = inspector.CurrentNativeWindowHandle().unwrap();
        assert!(PostMessageW(hwnd.cast(), WM_CHAR as u32, 'A' as usize, 0).as_bool());
        fixture.log.wait(&Observed::Property(
            "inspector-name".into(),
            UIA_NamePropertyId,
            "Name [A]".into(),
        ));

        // Visits change only the inspector's accessibility tree. Each new name must reach
        // the client even if there is nothing to present, and the next edit must still draw.
        for visits in 1..=2 {
            fixture.sync();
            fixture.log.wait(&Observed::Property(
                "inspector-editor".into(),
                UIA_NamePropertyId,
                format!("Name, {visits} visits"),
            ));
        }

        // Resize the secondary chain between submissions. The next edit must still reach
        // both windows without input in the resized window.
        for width in [500, 600, 550] {
            SetWindowPos(
                hwnd.cast(),
                core::ptr::null_mut(),
                0,
                0,
                width,
                300,
                (SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) as u32,
            )
            .ok()
            .unwrap();
        }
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
        fixture.log.wait(&Observed::Property(
            "inspector-name".into(),
            UIA_NamePropertyId,
            "Name [Ada]".into(),
        ));

        // Closing the second window is a request; the app stops declaring it and keeps running.
        assert!(PostMessageW(hwnd.cast(), WM_CLOSE as u32, 0, 0).as_bool());
        let windows = wait_for_windows(&fixture, 1);
        assert_eq!(windows[0].CurrentName().unwrap(), "windows-ui test fixture");

        // It opens again, and closing the main window ends the app with it open.
        invoke(&fixture.find("inspect"));
        let windows = wait_for_windows(&fixture, 2);
        let reopened = windows
            .iter()
            .find(|window| window.CurrentName().unwrap() == "Inspector")
            .unwrap();
        assert_eq!(
            child(reopened, "inspector-name").CurrentName().unwrap(),
            "Name [Ada]"
        );
        assert_eq!(
            name.CurrentName().unwrap_err().code(),
            UIA_E_ELEMENTNOTAVAILABLE
        );
    }
    fixture.close();
}

/// The window's style bits, client size in physical pixels, and scale.
pub(super) fn frame(hwnd: HWND) -> (u32, u32, (i32, i32), f32) {
    unsafe {
        let mut client = RECT::default();
        GetClientRect(hwnd, &mut client).ok().unwrap();
        (
            GetWindowLongW(hwnd, GWL_STYLE) as u32,
            GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
            (client.right, client.bottom),
            GetDpiForWindow(hwnd) as f32 / 96.0,
        )
    }
}

#[test]
fn windows_keep_their_declared_size_limits_and_frame() {
    let fixture = Fixture::start();
    let inspector = |fixture: &Fixture| -> HWND {
        let window = wait_for_windows(fixture, 2)
            .into_iter()
            .find(|window| unsafe { window.CurrentName().unwrap() } == "Inspector")
            .unwrap();
        unsafe { window.CurrentNativeWindowHandle().unwrap().cast() }
    };
    let resize = |hwnd: HWND, width: i32, height: i32| unsafe {
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        // Sizing another process's window waits for its window procedure.
        SetWindowPos(
            hwnd,
            core::ptr::null_mut(),
            0,
            0,
            width,
            height,
            flags as u32,
        )
        .ok()
        .unwrap();
    };
    let pixels = |dips: f32, scale: f32| (dips * scale).round() as i32;
    let pin = || unsafe {
        let pattern: IUIAutomationTogglePattern = fixture
            .find("pin")
            .GetCurrentPatternAs(UIA_TogglePatternId)
            .unwrap();
        pattern.Toggle().ok().unwrap();
    };
    let invoke = |id: &str| unsafe {
        let pattern: IUIAutomationInvokePattern = fixture
            .find(id)
            .GetCurrentPatternAs(UIA_InvokePatternId)
            .unwrap();
        pattern.Invoke().ok().unwrap();
    };

    invoke("inspect");
    let hwnd = inspector(&fixture);
    let (style, ex_style, _, scale) = frame(hwnd);
    assert_ne!(style & WS_MINIMIZEBOX as u32, 0);
    assert_eq!(ex_style & WS_EX_TOPMOST as u32, 0);

    // The user cannot size the window past its limits.
    resize(hwnd, 10, 10);
    assert_eq!(frame(hwnd).2.0, pixels(200.0, scale));
    resize(hwnd, 600, 2000);
    assert_eq!(frame(hwnd).2.1, pixels(240.0, scale));

    // Pinning changes the frame and limits of the open window without activating it; the
    // window shrinks to its new maximum height, which is applied last.
    // The main window, which holds the check box, takes the foreground first, since the
    // inspector is active once shown. UI Automation activates it; the test process has no right
    // to.
    let main = fixture.hwnd();
    unsafe { fixture.window.SetFocus().unwrap() };
    wait_until("the main window is active", &|| unsafe {
        GetForegroundWindow() == main
    });
    pin();
    wait_until("the pinned window fits its new maximum height", &|| {
        frame(hwnd).2.1 == pixels(200.0, scale)
    });
    let (style, ex_style, ..) = frame(hwnd);
    assert_eq!(style & WS_MINIMIZEBOX as u32, 0);
    assert_ne!(ex_style & WS_EX_TOPMOST as u32, 0);
    assert_eq!(unsafe { GetForegroundWindow() }, main);

    // A window opened with the style has it before it is shown.
    assert!(unsafe { PostMessageW(hwnd, WM_CLOSE as u32, 0, 0) }.as_bool());
    wait_for_windows(&fixture, 1);
    invoke("inspect");
    let hwnd = inspector(&fixture);
    let (style, ex_style, ..) = frame(hwnd);
    assert_eq!(style & WS_MINIMIZEBOX as u32, 0);
    assert_ne!(ex_style & WS_EX_TOPMOST as u32, 0);

    // Unpinning restores the minimize button and the z-order.
    pin();
    wait_until("the unpinned window is not topmost", &|| {
        frame(hwnd).1 & WS_EX_TOPMOST as u32 == 0
    });
    assert_ne!(frame(hwnd).0 & WS_MINIMIZEBOX as u32, 0);
    fixture.close();
}

// Check ownership and destruction on the picker HWND, not its presence in the UIA tree.
fn open_picker(fixture: &Fixture, button: &IUIAutomationElement, owner: HWND) -> HWND {
    invoke_element(button);
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let mut hwnd = core::ptr::null_mut();
        unsafe {
            loop {
                hwnd = FindWindowExW(
                    core::ptr::null_mut(),
                    hwnd,
                    PCWSTR::null(),
                    w!("Fixture file"),
                );
                if hwnd.is_null() {
                    break;
                }
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                if pid == fixture.child.id() && IsWindowVisible(hwnd).as_bool() {
                    assert_eq!(GetWindow(hwnd, GW_OWNER as u32), owner);
                    return hwnd;
                }
            }
        }
        assert!(Instant::now() < deadline, "Fixture file not shown");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn file_dialogs_are_owned_and_close_with_their_task_or_owner() {
    let fixture = Fixture::start();
    unsafe {
        let main = fixture.window.CurrentNativeWindowHandle().unwrap();
        // Opens the inspector and a dialog it owns.
        let choose = || {
            invoke_element(&fixture.find("inspect"));
            let inspector = wait_for_windows(&fixture, 2)
                .into_iter()
                .find(|window| window.CurrentName().unwrap() == "Inspector")
                .unwrap();
            let condition = fixture
                .client
                .CreatePropertyCondition(UIA_AutomationIdPropertyId, &string("choose"))
                .unwrap();
            let button = inspector
                .FindFirst(TreeScope_Descendants, &condition)
                .unwrap();
            let owner = inspector.CurrentNativeWindowHandle().unwrap().cast();
            let hwnd = open_picker(&fixture, &button, owner);
            // The dialog's thread scales for each monitor's DPI like the application's windows.
            assert!(
                AreDpiAwarenessContextsEqual(
                    GetWindowDpiAwarenessContext(hwnd),
                    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
                )
                .as_bool()
            );
            (owner, hwnd)
        };

        // The main window keeps updating while the dialog is open, and dropping the task closes
        // the dialog.
        let (_, dialog) = choose();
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
        invoke_element(&fixture.find("forget"));
        wait_until("picker still open after dropping its task", &|| {
            !IsWindow(dialog).as_bool()
        });
        fixture.log.wait(&Observed::Property(
            "file".into(),
            UIA_NamePropertyId,
            "Idle".into(),
        ));

        // Removing the owner closes its dialog, which completes as cancelled. Forgetting raised
        // the same "Idle", so only events after the close count.
        fixture.log.clear();
        let (owner, dialog) = choose();
        fixture.log.wait(&Observed::Property(
            "file".into(),
            UIA_NamePropertyId,
            "Choosing".into(),
        ));
        fixture.log.clear();
        assert!(PostMessageW(owner, WM_CLOSE as u32, 0, 0).as_bool());
        // The picker runs on another thread and can briefly outlive its owner. Wait for the
        // choice to complete before checking which windows remain.
        fixture.log.wait(&Observed::Property(
            "file".into(),
            UIA_NamePropertyId,
            "Idle".into(),
        ));
        assert!(!IsWindow(owner).as_bool(), "inspector {owner:?} still open");
        assert!(!IsWindow(dialog).as_bool(), "dialog {dialog:?} still open");
        let remaining: Vec<_> = windows(&fixture)
            .iter()
            .map(|window| window.CurrentNativeWindowHandle().unwrap())
            .collect();
        assert_eq!(remaining, [main], "inspector {owner:?}, dialog {dialog:?}");

        // The app ends cleanly with a dialog open.
        choose();
    }
    fixture.close();
}

#[test]
fn destroying_the_owner_cancels_a_choice_held_past_exit() {
    use std::io::Write;

    let mut fixture = Fixture::start_args(&["--destroy-picker"]);
    let owner = fixture.hwnd();
    let dialog = open_picker(&fixture, &fixture.find("choose"), owner);
    let mut input = fixture.child.stdin.take().unwrap();
    writeln!(input, "{}", owner as usize).unwrap();
    writeln!(input, "{}", dialog as usize).unwrap();
    fixture.exited();
}

/// Invokes `button` and returns the dialog captioned `caption` it shows. UI Automation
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
        fixture.watch_names(&nested);
        invoke_element(&button);
        invoke_element(&button);
        fixture.log.wait(&Observed::Property(
            "nested-count".into(),
            UIA_NamePropertyId,
            "Nested count 2".into(),
        ));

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
