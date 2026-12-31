//! What the host adds to the headless tests of a title bar with application content: the system's
//! buttons, borders, and gestures around and beneath it.

use super::system::*;
use super::*;

/// What the system finds at a point on the screen.
fn hit(hwnd: HWND, x: i32, y: i32) -> i32 {
    unsafe { SendMessageW(hwnd, WM_NCHITTEST as u32, 0, pack(POINT { x, y })) as i32 }
}

fn outer(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect).ok().unwrap() };
    rect
}

/// The client area in screen pixels, and the scale.
fn client(hwnd: HWND) -> (RECT, f32) {
    let (_, _, (width, height), scale) = lifecycle::frame(hwnd);
    let mut origin = POINT::default();
    unsafe { ClientToScreen(hwnd, &mut origin).ok().unwrap() };
    let rect = RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + width,
        bottom: origin.y + height,
    };
    (rect, scale)
}

/// Whether an element ending at `right` ends at the system buttons, which have a few pixels to the
/// left of the first that are not part of it.
fn beside(right: i32, min: i32, scale: f32) -> bool {
    (0..=(8.0 * scale) as i32).contains(&(min - right))
}

/// The left edge of each system button, by hit testing along the top of the client area.
fn buttons(hwnd: HWND) -> [i32; 3] {
    let (rect, scale) = client(hwnd);
    let y = rect.top + (20.0 * scale) as i32;
    [HTMINBUTTON, HTMAXBUTTON, HTCLOSE].map(|button| {
        (rect.left..rect.right)
            .find(|x| hit(hwnd, *x, y) == button)
            .unwrap_or_else(|| panic!("no system button {button}"))
    })
}

fn toggle(fixture: &Fixture) {
    toggle_check_box(fixture, "show");
}

fn toggle_check_box(fixture: &Fixture, id: &str) {
    unsafe {
        let pattern: IUIAutomationTogglePattern = fixture
            .find(id)
            .GetCurrentPatternAs(UIA_TogglePatternId)
            .unwrap();
        pattern.Toggle().ok().unwrap();
    }
}

#[test]
fn the_system_buttons_and_borders_work_around_title_bar_content() {
    let fixture = Fixture::start_args(&["--title-bar"]);
    let hwnd = fixture.hwnd();
    // The declared size includes the title bar.
    let (rect, scale) = client(hwnd);
    let pixels = |dips: f32| (dips * scale).round() as i32;
    assert_eq!(
        (rect.right - rect.left, rect.bottom - rect.top),
        (pixels(720.0), pixels(620.0))
    );

    let heading = unsafe { fixture.find("heading").CurrentBoundingRectangle().unwrap() };
    let [min, max, close] = buttons(hwnd);
    assert!(min < max && max < close);
    assert!(beside(heading.right, min, scale), "{heading:?} {min}");

    let at = |element: &str| {
        let point = center(&fixture.find(element));
        hit(hwnd, point.x, point.y)
    };
    assert_eq!(at("heading"), HTCAPTION);
    assert_eq!(at("menu"), HTCLIENT);
    assert_eq!(at("show"), HTCLIENT);
    let x = (rect.left + rect.right) / 2;
    assert_eq!(hit(hwnd, x, rect.top), HTTOP);
    assert_eq!(hit(hwnd, x, rect.bottom + 1), HTBOTTOM);

    // The declared limits include it too.
    let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
    unsafe {
        SetWindowPos(hwnd, core::ptr::null_mut(), 0, 0, 10, 10, flags as u32)
            .ok()
            .unwrap();
    }
    assert_eq!(
        lifecycle::frame(hwnd).2,
        (pixels(400.0), pixels(200.0)),
        "minimum size"
    );
    fixture.close();
}

#[test]
fn the_title_bar_comes_and_goes_with_its_content() {
    let fixture = Fixture::start_args(&["--title-bar"]);
    let hwnd = fixture.hwnd();
    let before = outer(hwnd);
    let with = client(hwnd).0;
    assert_eq!(with.top, before.top);
    toggle(&fixture);
    wait_until("the system's title bar", &|| client(hwnd).0.top > with.top);
    assert!(!fixture.try_find("heading"));
    assert_eq!(outer(hwnd), before);
    // The system draws and hit tests its own title bar again.
    assert_eq!(hit(hwnd, with.left + 200, with.top + 20), HTCAPTION);
    toggle(&fixture);
    wait_until("the content's title bar", &|| client(hwnd).0 == with);
    wait_until("the heading", &|| fixture.try_find("heading"));
    buttons(hwnd);
    fixture.close();
}

fn double_click_caption(hwnd: HWND) {
    unsafe {
        SendMessageW(hwnd, WM_NCLBUTTONDBLCLK as u32, HTCAPTION as usize, 0);
    }
}

#[test]
fn maximize_follows_the_declaration_on_both_title_bars() {
    let fixture = Fixture::start_args(&["--title-bar", "--no-maximize"]);
    let hwnd = fixture.hwnd();
    let check = |enabled| {
        wait_until("maximize style", &|| {
            (lifecycle::frame(hwnd).0 & WS_MAXIMIZEBOX as u32 != 0) == enabled
        });
        let style = lifecycle::frame(hwnd).0;
        assert_ne!(style & WS_MINIMIZEBOX as u32, 0);
        assert_ne!(style & WS_THICKFRAME as u32, 0);
        double_click_caption(hwnd);
        assert_eq!(unsafe { IsZoomed(hwnd) }.as_bool(), enabled);
        if enabled {
            double_click_caption(hwnd);
            assert!(!unsafe { IsZoomed(hwnd) }.as_bool());
        }
    };
    check(false);
    toggle_check_box(&fixture, "maximize");
    check(true);
    toggle(&fixture);
    wait_until("the standard title bar", &|| !fixture.try_find("heading"));
    toggle_check_box(&fixture, "maximize");
    check(false);
    toggle_check_box(&fixture, "maximize");
    check(true);
    fixture.close();
}

fn system_menu() -> HWND {
    unsafe { FindWindowW(PCWSTR(h!("#32768").as_ptr()), PCWSTR::null()) }
}

fn wait_for_system_menu(id: u32) {
    wait_until("the system menu", &|| unsafe {
        let mut owner = 0;
        let menu = system_menu();
        GetWindowThreadProcessId(menu, &mut owner);
        owner == id && IsWindowVisible(menu).as_bool()
    });
}

#[test]
fn resize_borders_follow_the_declaration_on_both_title_bars() {
    let fixture = Fixture::start_args(&["--title-bar", "--no-resize"]);
    let hwnd = fixture.hwnd();
    let shrink = || unsafe {
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(hwnd, core::ptr::null_mut(), 0, 0, 10, 10, flags as u32)
            .ok()
            .unwrap();
    };
    let check = |enabled| {
        wait_until("resize style", &|| {
            (lifecycle::frame(hwnd).0 & WS_THICKFRAME as u32 != 0) == enabled
        });
        let (style, _, _, scale) = lifecycle::frame(hwnd);
        let pixels = |dips: f32| (dips * scale).round() as i32;
        assert_ne!(style & WS_MINIMIZEBOX as u32, 0);
        assert_ne!(style & WS_MAXIMIZEBOX as u32, 0);
        let rect = outer(hwnd);
        let point = POINT {
            x: (rect.left + rect.right) / 2,
            y: rect.top + pixels(20.0),
        };
        assert_eq!(hit(hwnd, point.x, point.y), HTCAPTION);
        // Send the message that opens each menu. Two clicks in succession can instead
        // deliver a non-client double click, which doesn't open the standard menu.
        if fixture.try_find("heading") {
            fixture.post(WM_NCRBUTTONUP, HTCAPTION as usize, pack(point));
        } else {
            fixture.post(WM_CONTEXTMENU, hwnd as usize, pack(point));
        }
        wait_for_system_menu(fixture.child.id());
        let state = unsafe {
            GetMenuState(
                GetSystemMenu(hwnd, false.into()),
                SC_SIZE as u32,
                MF_BYCOMMAND as u32,
            )
        };
        fixture.post(WM_KEYDOWN, VK_ESCAPE as usize, 0);
        wait_until("no system menu", &|| system_menu().is_null());
        assert_ne!(state, u32::MAX);
        assert_eq!(state & (MF_DISABLED | MF_GRAYED) as u32 == 0, enabled);

        // The posted menu request ran after the frame change. Check the limits before
        // another sizing operation can repair a client area that shrank too far.
        let (width, height) = lifecycle::frame(hwnd).2;
        let minimum = (pixels(400.0), pixels(200.0));
        assert!(width >= minimum.0 && height >= minimum.1);
        let rect = outer(hwnd);
        let x = (rect.left + rect.right) / 2;
        assert_eq!(hit(hwnd, x, rect.top) == HTTOP, enabled);
        assert_eq!(hit(hwnd, x, rect.bottom - 1) == HTBOTTOM, enabled);
        shrink();
        assert_eq!(lifecycle::frame(hwnd).2, minimum);
    };
    shrink();
    check(false);
    toggle_check_box(&fixture, "resize");
    check(true);
    toggle(&fixture);
    wait_until("the standard title bar", &|| !fixture.try_find("heading"));
    shrink();
    toggle_check_box(&fixture, "resize");
    check(false);
    toggle_check_box(&fixture, "resize");
    check(true);
    fixture.close();
}

fn check_maximized_caption(fixture: &Fixture) -> RECT {
    let hwnd = fixture.hwnd();
    let work = unsafe {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST as u32);
        GetMonitorInfoW(monitor, &mut info).ok().unwrap();
        info.rcWork
    };
    let (rect, scale) = client(hwnd);
    let [min, ..] = buttons(hwnd);
    // IsZoomed can be true before the wider title bar is submitted.
    let heading = || unsafe { fixture.find("heading").CurrentBoundingRectangle().unwrap() };
    wait_until("the heading beside the maximized buttons", &|| {
        beside(heading().right, min, scale)
    });
    let middle = (work.left + work.right) / 2;
    assert_eq!(hit(hwnd, middle, work.top), HTCAPTION);
    assert_eq!(
        hit(hwnd, center(&fixture.find("heading")).x, work.top),
        HTCAPTION
    );
    assert_eq!(hit(hwnd, work.right - 1, work.top), HTCLOSE);
    assert!(rect.top < work.top);
    assert_eq!(
        (rect.left, rect.right, rect.bottom),
        (work.left, work.right, work.bottom)
    );
    work
}

#[test]
fn both_title_bars_maximize_and_restore_without_resize_borders() {
    let fixture = Fixture::start_args(&["--title-bar", "--no-resize"]);
    let hwnd = fixture.hwnd();
    let check = |custom| {
        let restored = client(hwnd).0;
        assert_eq!(lifecycle::frame(hwnd).0 & WS_THICKFRAME as u32, 0);
        double_click_caption(hwnd);
        assert!(unsafe { IsZoomed(hwnd) }.as_bool());
        if custom {
            check_maximized_caption(&fixture);
        }
        double_click_caption(hwnd);
        assert!(!unsafe { IsZoomed(hwnd) }.as_bool());
        assert_eq!(client(hwnd).0, restored);
    };
    check(true);
    let top = client(hwnd).0.top;
    toggle(&fixture);
    wait_until("the standard title bar", &|| client(hwnd).0.top > top);
    check(false);
    fixture.close();
}

#[test]
fn a_maximized_title_bar_starts_at_the_top_of_the_monitor() {
    let fixture = Fixture::start_args(&["--title-bar"]);
    let hwnd = fixture.hwnd();
    let command = |command: i32| unsafe {
        SendMessageW(hwnd, WM_SYSCOMMAND as u32, command as usize, 0);
    };
    let restored = client(hwnd).0;
    command(SC_MAXIMIZE);
    let work = check_maximized_caption(&fixture);
    let rect = client(hwnd).0;
    let menu = unsafe { fixture.find("menu").CurrentBoundingRectangle().unwrap() };
    assert!(menu.top >= work.top, "{menu:?}");
    assert_eq!(
        hit(hwnd, center(&fixture.find("menu")).x, menu.top),
        HTCLIENT
    );

    // Without the title bar and with it again, it covers the same area.
    toggle(&fixture);
    wait_until("the system's title bar", &|| client(hwnd).0.top > work.top);
    assert_eq!(client(hwnd).0.bottom, work.bottom);
    toggle(&fixture);
    wait_until("the content's title bar", &|| client(hwnd).0 == rect);
    wait_until("the heading", &|| fixture.try_find("heading"));
    assert_eq!(hit(hwnd, work.right - 1, work.top), HTCLOSE);
    command(SC_RESTORE);
    assert_eq!(client(hwnd).0, restored);
    fixture.close();
}

#[test]
fn the_background_continues_behind_the_system_buttons() {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST as u32,
            contrast.cbSize,
            (&raw mut contrast).cast(),
            0,
        )
        .ok()
        .unwrap();
    }
    if contrast.dwFlags & HCF_HIGHCONTRASTON as u32 != 0 {
        // The system colors its own buttons.
        return;
    }
    let fixture = start(&["--title-bar"]);
    ready(&fixture);
    let hwnd = fixture.hwnd();
    let (rect, scale) = client(hwnd);
    let [min, _, close] = buttons(hwnd);
    let pixel = |x: i32, y: i32| unsafe {
        let dc = GetDC(core::ptr::null_mut());
        let pixel = GetPixel(dc, x, y);
        ReleaseDC(core::ptr::null_mut(), dc);
        pixel
    };
    let y = rect.top + (14.0 * scale) as i32;
    wait_until("one background", &|| {
        pixel(min + 2, y) == pixel(min - (8.0 * scale) as i32, y)
    });
    // The close button's glyph shows through the content.
    let glyph = || {
        let background = pixel(min + 2, y);
        let third = (rect.right - close) / 3;
        (close + third..rect.right - third).any(|x| pixel(x, y) != background)
    };
    assert!(glyph());
    // Switching to an HWND swap chain and back can leave its old pixels behind the cutout
    // even though DWM still hit tests all three buttons.
    toggle(&fixture);
    let plain = 120 | 40 << 8 | 80 << 16;
    wait_until("the plain window's content", &|| {
        let top = client(hwnd).0.top;
        top > rect.top && pixel(min + 2, top + 4) == plain
    });
    toggle(&fixture);
    wait_until("the title bar content", &|| fixture.try_find("heading"));
    wait_until("the restored title bar", &|| {
        pixel(min - (8.0 * scale) as i32, y) == pixel(min + 2, y)
            && pixel(min + 2, y) != plain
            && glyph()
    });
    // It still does in each buffer after repaints of the caret alone.
    let field = fixture.find("text");
    fixture.click(&field);
    if caret_blink().is_some() {
        for shown in [true, false, true] {
            wait_until("the caret blinks", &|| caret_shown(hwnd, &field) == shown);
            assert!(glyph());
        }
    }
    // A full-width popup from the bottom stops below the system buttons.
    let background = pixel(min + 2, y);
    click(&fixture, &fixture.find("sheet"));
    let green = 20 | 100 << 8 | 60 << 16;
    wait_until("popup below the system buttons", &|| {
        pixel(min - (8.0 * scale) as i32, y) == background
            && pixel(min + 2, rect.top + (36.0 * scale) as i32) == green
    });
    assert_eq!(pixel(min + 2, y), background);
    assert!(glyph());
    assert_eq!(hit(hwnd, close + 4, y), HTCLOSE);
    fixture.close();
}

#[test]
fn the_title_bar_drags_maximizes_and_opens_the_system_menu() {
    let mut fixture = start(&["--title-bar"]);
    let hwnd = fixture.hwnd();
    let id = fixture.child.id();
    let press = || {
        send(&[
            mouse(MOUSEEVENTF_LEFTDOWN, 0, 0),
            mouse(MOUSEEVENTF_LEFTUP, 0, 0),
        ]);
    };

    // A press closes the open menu, as a press on the content does.
    click(&fixture, &fixture.find("menu"));
    wait_until("the menu", &|| fixture.try_find("item"));
    let heading = center(&fixture.find("heading"));
    at(heading, id);
    press();
    wait_until("no menu", &|| !fixture.try_find("item"));

    // A drag moves the window. It starts away from the last press, since a second one there would
    // be a double click.
    let before = client(hwnd).0;
    ready(&fixture);
    let from = POINT {
        x: heading.x - 60,
        y: heading.y,
    };
    at(from, id);
    let release = Release;
    send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0, 0)]);
    let target = POINT {
        x: heading.x,
        y: heading.y + 40,
    };
    at(target, id);
    // When Windows drags only the outline, the window moves on release.
    wait_until("the system move loop", &|| {
        lifecycle::modal_flags(hwnd) & GUI_INMOVESIZE as u32 != 0
    });
    send(&[mouse(MOUSEEVENTF_LEFTUP, 0, 0)]);
    wait_until("the window moves", &|| {
        let after = client(hwnd).0;
        (after.left - before.left, after.top - before.top) == (60, 40)
    });
    drop(release);

    // A secondary click opens the system menu.
    let open = |fixture: &Fixture| {
        at(center(&fixture.find("heading")), id);
        send(&[
            mouse(MOUSEEVENTF_RIGHTDOWN, 0, 0),
            mouse(MOUSEEVENTF_RIGHTUP, 0, 0),
        ]);
        wait_for_system_menu(id);
    };
    open(&fixture);
    fixture.post(WM_KEYDOWN, VK_ESCAPE as usize, 0);
    wait_until("no system menu", &|| system_menu().is_null());

    // A double click maximizes it, and another restores it.
    for maximized in [true, false] {
        ready(&fixture);
        // The top left of the heading is over it in both states.
        at(center(&fixture.find("heading")), id);
        press();
        press();
        wait_until("maximized or restored", &|| {
            unsafe { IsZoomed(hwnd) }.as_bool() == maximized
        });
        fixture.name("heading");
    }

    // Its commands apply: the last one closes the window.
    ready(&fixture);
    open(&fixture);
    unsafe { fixture.client.RemoveAllEventHandlers().ok().unwrap() };
    fixture.post(WM_KEYDOWN, VK_UP as usize, 0);
    fixture.post(WM_KEYDOWN, VK_RETURN as usize, 0);
    fixture.exited();
}
