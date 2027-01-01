//! Input messages posted to the fixture window, as the system queues them, observed through UI
//! Automation. They cover what the host adds to the headless tests: translating messages into
//! events, capture, and the order input reaches the application. A real pointer moving over the
//! window also delivers messages, so they need an idle desktop.

use super::*;

#[test]
fn changing_editors_changes_the_input_context_but_typing_does_not() {
    for mode in ["--no-ime", "--ime"] {
        let fixture = Fixture::start_args(&[mode]);
        fixture.type_text("abc");
        fixture.log.wait(&Observed::Property(
            "second".into(),
            UIA_ValueValuePropertyId,
            "bc".into(),
        ));
        fixture.close();
    }
}

#[test]
fn a_posted_click_toggles_the_control_under_it() {
    let fixture = Fixture::start();
    // Readiness for the first input is `system::a_click_as_the_window_appears_...`; this click
    // follows UI Automation discovery and a pointer move.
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
    wheel_scroll(Fixture::start());
}

#[test]
fn wheel_rotation_after_a_second_window_opens() {
    let fixture = Fixture::start();
    invoke_element(&fixture.find("inspect"));
    lifecycle::wait_for_windows(&fixture, 2);
    wheel_scroll(fixture);
}

fn wheel_scroll(fixture: Fixture) {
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
    // Both actions can share a frame. The visits label precedes the list in the tree,
    // so its notification can arrive before the scroll notification from that frame.
    fixture.log.wait_for("rows scrolled halfway", |event| {
        matches!(event, Observed::Property(id, property, value)
            if id == "rows" && *property == UIA_ScrollVerticalScrollPercentPropertyId
                && value.parse::<f64>().unwrap() == 50.0)
    });
    assert_eq!(percents().last(), Some(&50.0));
    // UIA SetScrollPercent focuses the list before scrolling. The wheel leaves focus
    // on the button, which UIA should still report when it goes offscreen.
    let button = fixture.find("row-action");
    unsafe {
        button.SetFocus().ok().unwrap();
        wait_until("row button focused", &|| {
            button.CurrentHasKeyboardFocus().unwrap().as_bool()
        });
        assert!(!button.CurrentIsOffscreen().unwrap().as_bool());
    }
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
    // The wheel glides, so the list passes through values on the way. With wheel scrolling
    // turned off no value changes, and the range check below sees none.
    if distance > 0.0 {
        fixture
            .log
            .wait_for(&format!("rows scrolled to {percent}%"), |event| {
                matches!(event, Observed::Property(id, property, value)
                    if id == "rows"
                        && *property == UIA_ScrollVerticalScrollPercentPropertyId
                        && (value.parse::<f64>().unwrap() - percent).abs() < 1e-4)
            });
    }
    if distance >= 40.0 {
        unsafe {
            assert!(
                fixture
                    .find("row-action")
                    .CurrentIsOffscreen()
                    .unwrap()
                    .as_bool()
            );
            assert!(button.CurrentHasKeyboardFocus().unwrap().as_bool());
        }
    }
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
fn punctuation_shortcuts_yield_to_a_focused_field() {
    let fixture = Fixture::start();
    // VK_OEM_PERIOD and VK_OEM_2 on a US keyboard.
    for (key, volume) in [(0xbe, "Volume 1"), (0xbf, "Volume 2")] {
        fixture.key(key);
        fixture.sync();
        assert_eq!(fixture.name("volume-label"), volume);
    }
    fixture.click(&fixture.find("name"));
    fixture.key(0xbf);
    fixture.key(0xbe);
    fixture.sync();
    assert_eq!(fixture.name("greeting"), "Hello /.");
    assert_eq!(fixture.name("volume-label"), "Volume 2");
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
    fixture.key(VK_BACK);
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
    fixture.key(VK_SPACE);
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
fn alt_and_f10_reach_access_keys_instead_of_the_system_menu() {
    let fixture = Fixture::start();
    let toggled = |state: i32| {
        Observed::Property(
            "check".into(),
            UIA_ToggleToggleStatePropertyId,
            state.to_string(),
        )
    };
    // The context code (bit 29) marks a key pressed with Alt.
    let alt = 1 << 29;
    // Tapping Alt enters access key mode. Default processing of its release would enter the
    // system menu's loop instead, which would take the letter.
    fixture.post(WM_SYSKEYDOWN, VK_MENU as usize, alt);
    fixture.post(WM_SYSKEYUP, VK_MENU as usize, alt);
    fixture.key('R' as i32);
    fixture.log.wait(&toggled(ToggleState_On));

    fixture.log.clear();
    // Alt+key invokes directly. The system sends the character as `WM_SYSCHAR`, which is not
    // typed.
    fixture.post(WM_SYSKEYDOWN, VK_MENU as usize, alt);
    fixture.post(WM_SYSKEYDOWN, 'R' as usize, alt);
    fixture.post(WM_SYSCHAR, 'r' as usize, alt);
    fixture.post(WM_SYSKEYUP, 'R' as usize, alt);
    fixture.post(WM_SYSKEYUP, VK_MENU as usize, 0);
    fixture.log.wait(&toggled(ToggleState_Off));

    fixture.log.clear();
    // F10 arrives as a system key without Alt and toggles the mode as Alt does.
    fixture.post(WM_SYSKEYDOWN, VK_F10 as usize, 0);
    fixture.post(WM_SYSKEYUP, VK_F10 as usize, 0);
    fixture.key('R' as i32);
    fixture.log.wait(&toggled(ToggleState_On));

    // Each invocation ended the mode: a plain letter now does nothing.
    fixture.key('R' as i32);
    fixture.sync();
    let toggle: IUIAutomationTogglePattern = unsafe {
        fixture
            .find("check")
            .GetCurrentPatternAs(UIA_TogglePatternId)
            .unwrap()
    };
    assert_eq!(
        unsafe { toggle.CurrentToggleState().unwrap() },
        ToggleState_On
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
    fixture.key(VK_RIGHT);
    fixture.log.wait(&selected("Two"));

    // Tab, whose character types nothing, moves focus from the tabs to the list, so Down
    // selects a row rather than a tab.
    fixture.key(VK_TAB);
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
        fixture.key(key);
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
    fixture.key(VK_ESCAPE);
    fixture.log.wait(&structure);
    assert!(!fixture.try_find("visit-again"));
    assert_eq!(fixture.name("visits"), "Visit the site, visited 1");
    fixture.close();
}

fn icons(hwnd: HWND) -> [HICON; 2] {
    [ICON_SMALL, ICON_BIG]
        .map(|kind| unsafe { SendMessageW(hwnd, WM_GETICON as u32, kind as usize, 0) as HICON })
}

fn icon_size(icon: HICON) -> Option<(i32, i32)> {
    unsafe {
        let mut info = ICONINFO::default();
        if !GetIconInfo(icon, &mut info).as_bool() {
            return None;
        }
        let mut bitmap = BITMAP::default();
        let size = size_of::<BITMAP>() as i32;
        let read = GetObjectW(info.hbmColor.cast(), size, (&raw mut bitmap).cast());
        DeleteObject(info.hbmColor.cast()).ok().unwrap();
        DeleteObject(info.hbmMask.cast()).ok().unwrap();
        assert_eq!(read, size);
        Some((bitmap.bmWidth, bitmap.bmHeight))
    }
}

#[test]
fn window_icons_follow_the_dpi() {
    let plain = Fixture::start_with(env!("CARGO_BIN_EXE_test-ui-modal"));
    assert!(icons(plain.hwnd()).iter().all(|icon| icon.is_null()));
    plain.close();

    if !cfg!(target_env = "msvc") {
        return;
    }
    for args in [&[][..], &["--title-bar"]] {
        let fixture = Fixture::start_args(args);
        let hwnd = fixture.hwnd();
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let other = if dpi == 96 { 144 } else { 96 };
        let check = |target| {
            let expected = [SM_CXSMICON, SM_CXICON].map(|metric| {
                let pixels = unsafe { GetSystemMetricsForDpi(metric, target) };
                Some((pixels, pixels))
            });
            assert_eq!(icons(hwnd).map(icon_size), expected);
        };
        check(dpi);
        for target in [other, dpi] {
            let old = icons(hwnd);
            change_dpi(hwnd, target);
            check(target);
            assert_eq!(old.map(icon_size), [None, None]);
        }
        fixture.close();
    }
}

#[cfg(target_env = "msvc")]
#[test]
fn closing_a_window_releases_only_its_icons() {
    let fixture = Fixture::start();
    let main = fixture.hwnd();
    let original = icons(main);
    invoke_element(&fixture.find("inspect"));
    let other = lifecycle::wait_for_windows(&fixture, 2)
        .into_iter()
        .map(|window| unsafe { window.CurrentNativeWindowHandle().unwrap().cast() })
        .find(|hwnd| *hwnd != main)
        .unwrap();
    let retired = icons(other);
    assert!(retired.map(icon_size).iter().all(Option::is_some));
    unsafe { PostMessageW(other, WM_CLOSE as u32, 0, 0).ok().unwrap() };
    lifecycle::wait_for_windows(&fixture, 1);
    fixture.sync();
    assert_eq!(retired.map(icon_size), [None, None]);
    assert_eq!(icons(main), original);
    assert!(original.map(icon_size).iter().all(Option::is_some));
    fixture.close();
}

fn change_dpi(hwnd: HWND, dpi: u32) {
    unsafe {
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect).ok().unwrap();
        SendMessageW(
            hwnd,
            WM_DPICHANGED as u32,
            (dpi << 16 | dpi) as usize,
            &rect as *const RECT as isize,
        );
    }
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
    // The window keeps its size, and its content is laid out again at the new scale.
    let other = if dpi == 96 { 144 } else { 96 };
    // The message is sent, so it is handled when this returns, and its frame is published
    // before the later Invoke's.
    change_dpi(hwnd, other);
    fixture.sync();
    let expected = before as f64 * other as f64 / dpi as f64;
    let scaled = height();
    assert!(
        (scaled as f64 - expected).abs() <= 1.0,
        "{scaled} at {other} DPI"
    );
    change_dpi(hwnd, dpi);
    fixture.sync();
    assert_eq!(height(), before);
    fixture.close();
}
