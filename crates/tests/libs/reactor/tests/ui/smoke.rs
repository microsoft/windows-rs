use super::*;

const QUIET: Duration = Duration::from_millis(500);
const BUTTON: i32 = 50000;
const TOOL_TIP: i32 = 50022;

fn icon_bounds(
    element: &IUIAutomationElement,
) -> windows_core::Result<Option<(i32, i32, i32, i32)>> {
    let (width, height, pixels) = snapshot(element)?;
    let (mut left, mut top, mut right, mut bottom) = (width, height, -1, -1);
    for (index, pixel) in pixels.into_iter().enumerate() {
        if (pixel >> 16) & 0xff > 200 && (pixel >> 8) & 0xff < 60 && pixel & 0xff < 60 {
            let x = index as i32 % width;
            let y = index as i32 / width;
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
        }
    }
    Ok((right >= left).then_some((left, top, right, bottom)))
}

#[test]
fn rejected_value_is_reported_and_skipped() -> Result<()> {
    process::run("rejected-value", |ui| rejected_value(ui, false))
}

#[test]
fn rejected_value_on_mount_keeps_the_native_default() -> Result<()> {
    process::run("rejected-value-mount", |ui| rejected_value(ui, true))
}

fn rejected_value(ui: &Automation, on_mount: bool) -> Result<()> {
    let _physical = PhysicalCoordinates::new()?;
    ui.name("label", "initial")?;
    let target = ui.element("target")?;
    let size = || -> windows_core::Result<(i32, i32)> {
        let bounds = unsafe { target.CurrentBoundingRectangle()? };
        Ok((bounds.right - bounds.left, bounds.bottom - bounds.top))
    };
    let initial = ui.wait("the target is laid out", &size, |size| {
        size.0 > 0 && size.1 > 0
    })?;
    let reference = ui.element("default")?;
    let default_width = ui.wait(
        "the default-width reference is laid out",
        || {
            let bounds = unsafe { reference.CurrentBoundingRectangle()? };
            Ok(bounds.right - bounds.left)
        },
        |width| *width > 0,
    )?;
    let scaled = |from: i32, value: f64, declared: f64| f64::from(from) * value / declared;
    let near = |actual: i32, expected: f64| (f64::from(actual) - expected).abs() <= 2.0;
    let report = "windows-reactor: Button rejected Width F64(-8.0): 0x80070057";
    let reports =
        || -> Result<usize> { Ok(ui.stderr()?.lines().filter(|line| *line == report).count()) };
    assert_eq!(reports()?, usize::from(on_mount));
    if on_mount {
        assert_eq!(initial.0, default_width);
    }

    ui.invoke("reject")?;
    ui.name("target", "rejected")?;
    ui.name("label", "rejected")?;
    let height = scaled(initial.1, 60.0, 40.0);
    let rejected = ui.wait(
        "the height after the rejected width applies",
        &size,
        |size| near(size.1, height),
    )?;
    assert_eq!(rejected.0, initial.0, "the rejected width was not skipped");
    let stderr = ui.stderr()?;
    assert_eq!(reports()?, 1, "{stderr}");
    assert!(stderr.contains("0x80070057"), "{stderr}");

    ui.invoke("repeat")?;
    ui.name("target", "repeated")?;
    ui.name("label", "repeated")?;
    assert_eq!(
        reports()?,
        1,
        "an unchanged rejected value was written again"
    );

    ui.invoke("restore")?;
    ui.name("target", "restored")?;
    ui.name("label", "restored")?;
    let expected = (
        scaled(initial.1, 200.0, 40.0),
        scaled(initial.1, 80.0, 40.0),
    );
    ui.wait("later valid values apply", &size, |size| {
        near(size.0, expected.0) && near(size.1, expected.1)
    })?;

    ui.invoke("reject")?;
    ui.name("label", "rejected")?;
    ui.wait(
        "a second rejected width retains the valid width",
        &size,
        |size| near(size.0, expected.0) && near(size.1, height),
    )?;
    assert_eq!(reports()?, 2);

    ui.invoke("clear")?;
    ui.name("label", "cleared")?;
    ui.wait(
        "removing the rejected width restores the native default",
        &size,
        |size| size.0 == default_width && size.1 == initial.1,
    )?;
    assert_eq!(reports()?, 2, "clearing a rejected value must not report");
    Ok(())
}

#[test]
fn button_padding_unclips_content_updates_and_clears() -> Result<()> {
    process::run("button-padding", |ui| {
        let _physical = PhysicalCoordinates::new()?;
        ui.pointer_move("apply", 0.5, 0.5)?;
        let button = ui.element("padded")?;
        let reference = ui.element("reference")?;
        let full = ui
            .wait(
                "reference icon is drawn",
                || icon_bounds(&reference),
                Option::is_some,
            )?
            .unwrap();
        let baseline = ui
            .wait(
                "button icon is drawn",
                || icon_bounds(&button),
                Option::is_some,
            )?
            .unwrap();
        eprintln!("default button icon {baseline:?}; unclipped reference {full:?}");
        assert!(baseline.2 - baseline.0 < full.2 - full.0);
        let unclipped = |sample: &Option<(i32, i32, i32, i32)>| {
            sample.is_some_and(|(left, top, right, bottom)| {
                (right - left - (full.2 - full.0)).abs() <= 1
                    && (bottom - top - (full.3 - full.1)).abs() <= 1
            })
        };
        let initial = ui.element("initial")?;
        ui.wait(
            "initial padding reveals the complete icon",
            || icon_bounds(&initial),
            unclipped,
        )?;
        ui.invoke("apply")?;
        let applied = ui
            .wait(
                "padding reveals the complete icon",
                || icon_bounds(&button),
                unclipped,
            )?
            .unwrap();
        ui.invoke("padded")?;
        ui.name("clicks", "1")?;
        ui.invoke("asymmetric")?;
        let width = unsafe { button.CurrentBoundingRectangle()? };
        let dpi = f64::from(width.right - width.left) / 40.0;
        ui.wait(
            "asymmetric padding moves the complete icon",
            || icon_bounds(&button),
            |sample| {
                unclipped(sample)
                    && sample.is_some_and(|(left, top, _, _)| {
                        (f64::from(left - applied.0) - 6.0 * dpi).abs() <= 1.0
                            && (f64::from(top - applied.1) - 5.0 * dpi).abs() <= 1.0
                    })
            },
        )?;
        ui.invoke("zero")?;
        ui.wait(
            "zero padding recenters the complete icon",
            || icon_bounds(&button),
            |sample| *sample == Some(applied),
        )?;
        ui.invoke("reset")?;
        ui.wait(
            "omitting padding restores the native default",
            || icon_bounds(&button),
            |sample| *sample == Some(baseline),
        )?;
        ui.invoke("padded")?;
        ui.name("clicks", "2")?;
        assert!(unsafe {
            ui.client
                .CompareElements(&button, &ui.element("padded")?)?
                .as_bool()
        });
        Ok(())
    })
}

#[test]
fn action_controls_report_each_invocation() -> Result<()> {
    process::run("smoke", |ui| {
        let mut events = Vec::new();
        for (id, event) in [
            ("hyperlink", "hyperlink"),
            ("repeat", "repeat"),
            ("split", "split"),
            ("app-bar", "app-bar"),
            ("PART_BackButton", "back"),
        ] {
            ui.invoke(id)?;
            events.push(event);
            ui.name("events", &format!("Events [{}]", events.join(", ")))?;
        }
        unsafe {
            ui.named(BUTTON, "Leaf")?
                .GetCurrentPatternAs::<IUIAutomationInvokePattern>(INVOKE_PATTERN)?
                .Invoke()
                .ok()?;
        }
        events.push("crumb Leaf");
        let expected = format!("Events [{}]", events.join(", "));
        ui.name("events", &expected)?;
        ui.name_stays("events", &expected, QUIET)
    })
}

#[test]
fn display_objects_update_remove_and_remount() -> Result<()> {
    process::run("smoke", |ui| {
        displayed(ui, "Gen 0", 30.0)?;
        ui.invoke("advance")?;
        displayed(ui, "Gen 1", 60.0)?;
        ui.invoke("hide")?;
        for id in DISPLAYED {
            ui.gone(id)?;
        }
        ui.invoke("advance")?;
        ui.invoke("show")?;
        displayed(ui, "Gen 2", 30.0)?;
        // The image-backed icon element and icon source both render.
        shows_red(ui, "AppBarButton image icon", "image-icon", |button| {
            let height = button.bottom - button.top;
            (button.top + height * 47 / 100, button.left, button.right)
        })?;
        let back = unsafe { ui.element("PART_BackButton")?.CurrentBoundingRectangle()? };
        shows_red(ui, "TitleBar SVG icon", "PART_TitleText", |title| {
            ((title.top + title.bottom) / 2, back.right, title.left)
        })
    })
}

/// Waits for a red pixel in the row `region` derives from the element's physical bounds.
fn shows_red(
    ui: &Automation,
    description: &str,
    id: &str,
    region: impl Fn(RECT) -> (i32, i32, i32),
) -> Result<()> {
    let _physical = PhysicalCoordinates::new()?;
    let element = ui.element(id)?;
    ui.wait(
        &format!("{description} shows red"),
        || unsafe {
            let (y, left, right) = region(element.CurrentBoundingRectangle()?);
            let dc = GetDC(std::ptr::null_mut());
            assert!(!dc.is_null(), "GetDC failed");
            let red = (left..right).any(|x| {
                let pixel = GetPixel(dc, x, y);
                pixel != u32::MAX
                    && pixel & 0xff > 200
                    && (pixel >> 8) & 0xff < 60
                    && (pixel >> 16) & 0xff < 60
            });
            assert_ne!(ReleaseDC(std::ptr::null_mut(), dc), 0);
            Ok(red)
        },
        |red| *red,
    )?;
    Ok(())
}

#[test]
fn tooltip_shows_and_updates_declared_text() -> Result<()> {
    process::run("smoke", |ui| {
        // Enter from another element: a move that ends where the cursor already rests does not
        // raise PointerEntered, so the tooltip would never open.
        ui.pointer_move("advance", 0.5, 0.5)?;
        ui.pointer_move("tipped", 0.5, 0.5)?;
        ui.named(TOOL_TIP, "Gen 0")?;
        // WinUI owns how long an open tooltip stays up, so update while away and hover again.
        ui.pointer_move("advance", 0.5, 0.5)?;
        ui.invoke("advance")?;
        ui.pointer_move("tipped", 0.5, 0.5)?;
        ui.named(TOOL_TIP, "Gen 1")?;
        Ok(())
    })
}

const DISPLAYED: [&str; 15] = [
    "viewbox-text",
    "scroll-text",
    "wrap-text",
    "relative-text",
    "list-item",
    "grid-item",
    "weighted-text",
    "styled",
    "uri-link",
    "rich",
    "progress-bar",
    "progress-ring",
    "date",
    "time",
    "tipped",
];

/// Waits for the display objects to show `label` and `value`.
fn displayed(ui: &Automation, label: &str, value: f64) -> Result<()> {
    for id in &DISPLAYED[..9] {
        ui.name(id, label)?;
    }
    let rich = ui.element("rich")?;
    ui.wait(
        &format!("\"rich\" text becomes {label:?}"),
        || unsafe { rich.CurrentName() },
        |name| String::from_utf16_lossy(name).trim_end() == label,
    )?;
    for id in ["progress-bar", "progress-ring"] {
        let element = ui.element(id)?;
        ui.wait(
            &format!("{id:?} value becomes {value}"),
            || unsafe {
                element
                    .GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(RANGE_VALUE_PATTERN)?
                    .CurrentValue()
            },
            |current| *current == value,
        )?;
    }
    for id in ["date", "time", "tipped"] {
        ui.element(id)?;
    }
    Ok(())
}
