use super::*;

#[test]
fn list_item_transitions_change_and_clear() -> Result<()> {
    let mut animations = 0i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION as u32,
            0,
            std::ptr::from_mut(&mut animations).cast(),
            Default::default(),
        )
        .ok()?;
    }
    assert_ne!(
        animations, 0,
        "item transition coverage requires Windows animations"
    );
    process::run("list-transitions", |ui| {
        let _physical = PhysicalCoordinates::new()?;
        let window = ui.window_handle()?;
        assert_eq!(
            unsafe { GetForegroundWindow() } as usize,
            window,
            "fixture must own the foreground for pixel sampling"
        );
        let frame = ui.element("transition-frame")?;
        let list = ui.element("transition-list")?;
        ui.wait(
            "initial green rows are painted",
            || row_pixels(&frame),
            |(marker, red, green)| *marker == Some(false) && *red == 0 && *green > 100,
        )?;
        for (index, (action, mode)) in [
            (None, "Default"),
            (None, "Default"),
            (Some("empty"), "Empty"),
            (Some("custom"), "Custom"),
            (Some("empty"), "Empty"),
            (Some("clear"), "Default"),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(action) = action {
                ui.invoke(action)?;
            }
            ui.name("transition-mode", mode)?;
            replace_rows(ui, &frame, index.is_multiple_of(2))?;
            assert!(
                unsafe {
                    ui.client
                        .CompareElements(&list, &ui.element("transition-list")?)?
                        .as_bool()
                },
                "changing transitions replaced the ListView"
            );
        }
        assert!(!ui.stderr()?.contains("ItemContainerTransitions"));
        Ok(())
    })
}

#[test]
fn list_item_transitions_can_be_empty_at_mount() -> Result<()> {
    process::run("list-transitions-empty", |ui| {
        let _physical = PhysicalCoordinates::new()?;
        let window = ui.window_handle()?;
        assert_eq!(
            unsafe { GetForegroundWindow() } as usize,
            window,
            "fixture must own the foreground for pixel sampling"
        );
        let frame = ui.element("transition-frame")?;
        ui.wait(
            "initial green rows are painted",
            || row_pixels(&frame),
            |(marker, red, green)| *marker == Some(false) && *red == 0 && *green > 100,
        )?;
        assert!(!replace_rows(ui, &frame, true)?);
        Ok(())
    })
}

#[test]
fn list_item_transitions_can_be_disabled_after_mount() -> Result<()> {
    process::run("list-transitions", |ui| {
        let _physical = PhysicalCoordinates::new()?;
        let window = ui.window_handle()?;
        assert_eq!(unsafe { GetForegroundWindow() } as usize, window);
        let frame = ui.element("transition-frame")?;
        ui.wait(
            "initial green rows are painted",
            || row_pixels(&frame),
            |(marker, red, green)| *marker == Some(false) && *red == 0 && *green > 100,
        )?;
        ui.invoke("empty")?;
        ui.name("transition-mode", "Empty")?;
        assert!(!replace_rows(ui, &frame, true)?);
        Ok(())
    })
}

fn row_pixels(frame: &IUIAutomationElement) -> windows_core::Result<(Option<bool>, usize, usize)> {
    let (width, height, pixels) = snapshot(frame)?;
    let red = |pixel: u32| {
        let r = (pixel >> 16) & 255;
        r > ((pixel >> 8) & 255) + 32 && r > (pixel & 255) + 32
    };
    let green = |pixel: u32| {
        let g = (pixel >> 8) & 255;
        g > ((pixel >> 16) & 255) + 32 && g > (pixel & 255) + 32
    };
    let marker = pixels[(height / 64 * width + width / 2) as usize];
    let rows = &pixels[(height / 8 * width) as usize..];
    Ok((
        if red(marker) {
            Some(true)
        } else if green(marker) {
            Some(false)
        } else {
            None
        },
        rows.iter().filter(|pixel| red(**pixel)).count(),
        rows.iter().filter(|pixel| green(**pixel)).count(),
    ))
}

fn replace_rows(ui: &Automation, frame: &IUIAutomationElement, red: bool) -> Result<bool> {
    ui.invoke("replace")?;
    let mut blank_samples = 0;
    ui.wait(
        "replacement rows are painted",
        || {
            let observed = row_pixels(frame)?;
            if observed.0 == Some(red) && observed.1 == 0 && observed.2 == 0 {
                blank_samples += 1;
            }
            Ok(observed)
        },
        |(marker, red_count, green_count)| {
            *marker == Some(red)
                && if red {
                    *red_count > 100 && *green_count == 0
                } else {
                    *green_count > 100 && *red_count == 0
                }
        },
    )?;
    eprintln!("replacement: {blank_samples} blank samples after marker");
    Ok(blank_samples != 0)
}

/// Keyed DataItem edits keep the native item order and text, and a selected index applied at mount
/// or with a selection mode change lands after the items and mode it depends on.
#[test]
fn list_items_and_selection() -> Result<()> {
    process::run("list", |ui| {
        let second = ui.list_item("mounted", "Second")?;
        ui.selected_list_item("mounted", Some(&second))?;

        order(ui, &["Alpha", "Beta", "Rich content"])?;
        ui.invoke("reverse")?;
        order(ui, &["Rich content", "Beta", "Alpha"])?;
        ui.invoke("insert")?;
        order(ui, &["Rich content", "Delta", "Beta", "Alpha"])?;
        ui.invoke("remove")?;
        order(ui, &["Rich content", "Delta", "Alpha"])?;
        // The new item may reuse the removed item's container and must show its own text.
        ui.invoke("insert-first")?;
        order(ui, &["Gamma", "Rich content", "Delta", "Alpha"])?;

        // Selection mode and index change in one update; the index must apply after the mode.
        ui.invoke("enable-selection")?;
        let three = ui.list_item("selectable", "Three")?;
        ui.selected_list_item("selectable", Some(&three))
    })
}

/// Moving an item with content and selecting it in one update keeps its content. The selection
/// write realizes the item's new container before WinUI recycles the old one, which must release
/// the content.
#[test]
fn list_move_selected_content() -> Result<()> {
    process::run("list", |ui| {
        // Clicking a row promotes it to the top and selects it shortly afterwards.
        let rich = ui.list_item("items", "Rich content")?;
        ui.pointer_move_to(&rich, "rich", 0.2, 0.5)?;
        ui.pointer_clicks(1)?;
        let result = order(ui, &["Rich content", "Alpha", "Beta"]);
        if result.is_err() {
            unsafe {
                eprintln!(
                    "rich selection after failed promotion: {:?}",
                    rich.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(10010)
                        .and_then(|item| item.CurrentIsSelected())
                );
                eprintln!(
                    "rich bounds after failed promotion: {:?}",
                    rich.CurrentBoundingRectangle()
                );
            }
        }
        result?;
        let rich = ui.list_item("items", "Rich content")?;
        ui.selected_list_item("items", Some(&rich))
    })
}

/// Waits until the list items in "items" have the given names, in order. A DataItem's text, or
/// its rich content, belongs to the first named descendant of the item container.
fn order(ui: &Automation, expected: &[&str]) -> Result<()> {
    let list = ui.element("items")?;
    ui.wait(
        &format!("\"items\" order becomes {expected:?}"),
        || unsafe {
            let all = ui.client.CreateTrueCondition()?;
            let items = list.FindAll(TreeScope_Children, &all)?;
            let mut names = Vec::new();
            for index in 0..items.Length()? {
                let item = items.GetElement(index)?;
                if item.CurrentControlType()? != LIST_ITEM {
                    continue;
                }
                let content = item.FindAll(TreeScope_Descendants, &all)?;
                let mut name = String::new();
                for index in 0..content.Length()? {
                    let candidate = content.GetElement(index)?.CurrentName()?;
                    if !candidate.is_empty() {
                        name = String::from_utf16_lossy(&candidate);
                        break;
                    }
                }
                names.push(name);
            }
            Ok(names)
        },
        |names| {
            names
                .iter()
                .map(String::as_str)
                .eq(expected.iter().copied())
        },
    )?;
    Ok(())
}
