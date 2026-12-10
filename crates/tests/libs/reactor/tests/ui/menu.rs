use super::*;

#[test]
fn command_bar_label_position() -> Result<()> {
    process::run("command-bar-properties", |ui| {
        let _physical = PhysicalCoordinates::new()?;
        let alpha = ui.element("alpha")?;
        let width = || unsafe {
            alpha
                .CurrentBoundingRectangle()
                .map(|rect| rect.right - rect.left)
        };
        let baseline = width()?;
        ui.invoke("right")?;
        ui.name("state", "Label Some(Right); narrow false")?;
        ui.wait("right label widens the command", width, |value| {
            *value > baseline
        })?;
        ui.wait(
            "text is painted to the right of the icon",
            || {
                let (width, height, pixels) = snapshot(&alpha)?;
                let dark = (height / 4..height * 3 / 4)
                    .flat_map(|y| {
                        (width * 2 / 3..width * 9 / 10).map(move |x| (y * width + x) as usize)
                    })
                    .filter(|&index| {
                        let pixel = pixels[index];
                        pixel & 255 < 100 && (pixel >> 8) & 255 < 100 && (pixel >> 16) & 255 < 100
                    })
                    .count();
                Ok(dark)
            },
            |dark| *dark > 20,
        )?;
        ui.invoke("clear-label")?;
        ui.name("state", "Label None; narrow false")?;
        ui.wait("cleared label restores width", width, |value| {
            *value == baseline
        })?;
        Ok(())
    })
}

#[test]
fn command_bar_focus() -> Result<()> {
    process::run("command-bar-properties", |ui| {
        ui.focus("outside")?;
        ui.invoke("focus-bar")?;
        ui.name("focus-result", "Ok(true)")?;
        ui.focused("alpha")?;
        ui.press_keys_on(&ui.element("alpha")?, "alpha", &[0x27])?;
        ui.focused("beta")?;
        ui.press_keys_on(&ui.element("beta")?, "beta", &[VK_RETURN])?;
        ui.name("clicked", "beta")
    })
}

#[test]
fn command_bar_default_overflow() -> Result<()> {
    process::run("command-bar-properties", |ui| {
        overflow(ui, &["alpha", "beta"])
    })
}

#[test]
fn command_bar_overflow_order() -> Result<()> {
    process::run("command-bar-priority", |ui| {
        overflow(ui, &["beta", "gamma"])
    })
}

fn overflow(ui: &Automation, visible: &[&str]) -> Result<()> {
    let bar = ui.element("bar")?;
    ui.wait(
        "all commands are initially visible",
        || primary_commands(ui, &bar),
        |commands| commands == &["alpha", "beta", "gamma"],
    )?;
    ui.invoke("narrow")?;
    ui.name("state", "Label None; narrow true")?;
    ui.wait(
        "narrowing keeps the expected command visible",
        || primary_commands(ui, &bar),
        |commands| commands == visible,
    )?;
    Ok(())
}

fn primary_commands(
    ui: &Automation,
    bar: &IUIAutomationElement,
) -> windows_core::Result<Vec<String>> {
    unsafe {
        let all = bar.FindAll(TreeScope_Descendants, &ui.client.CreateTrueCondition()?)?;
        let mut visible = Vec::new();
        for index in 0..all.Length()? {
            let element = all.GetElement(index)?;
            let id = String::from_utf16_lossy(&element.CurrentAutomationId()?);
            if matches!(id.as_str(), "alpha" | "beta" | "gamma")
                && !element.CurrentIsOffscreen()?.as_bool()
            {
                visible.push(id);
            }
        }
        Ok(visible)
    }
}

fn open(ui: &Automation, label: &str) -> Result<IUIAutomationElement> {
    if unsafe { ui.element("open")?.CurrentName()? } == "Context menu" {
        ui.press_keys("open", &[0x10, 0x79])?;
    } else {
        ui.invoke("open")?;
    }
    let item = ui.menu_item(label)?;
    ui.menu_item("More")?;
    Ok(item)
}

fn closed(ui: &Automation, label: &str) -> Result<()> {
    ui.menu_gone(label)?;
    ui.menu_gone("More")
}

fn invoke(item: &IUIAutomationElement) -> Result<()> {
    unsafe {
        item.GetCurrentPatternAs::<IUIAutomationInvokePattern>(INVOKE_PATTERN)?
            .Invoke()
            .ok()?;
    }
    Ok(())
}

fn same_item(ui: &Automation, item: &IUIAutomationElement, label: &str) -> Result<()> {
    unsafe {
        assert!(
            ui.client
                .CompareElements(item, &ui.menu_item(label)?)?
                .as_bool()
        );
    }
    Ok(())
}

#[test]
fn menu_callback_replacement_and_removal() -> Result<()> {
    process::run("menu", callback_replacement_and_removal)
}

#[test]
fn dropdown_callback_replacement_and_removal() -> Result<()> {
    process::run("menu-dropdown", callback_replacement_and_removal)
}

#[test]
fn menu_bar_callback_replacement_and_removal() -> Result<()> {
    process::run("menu-bar", callback_replacement_and_removal)
}

#[test]
fn context_menu_callback_replacement_and_removal() -> Result<()> {
    process::run("menu-context", callback_replacement_and_removal)
}

#[test]
fn context_menu_removal_restores_native_text_commands() -> Result<()> {
    process::run("menu-text-context", |ui| {
        ui.focus("replace")?;
        open(ui, "Command")?;
        ui.invoke("remove")?;
        ui.name("state", "Generation 0; attached false")?;
        closed(ui, "Command")?;
        ui.press_keys("open", &[0x10, 0x79])?;
        ui.menu_item("Select All")?;
        ui.menu_gone("Command")
    })
}

fn callback_replacement_and_removal(ui: &Automation) -> Result<()> {
    ui.focus("replace")?;
    ui.name("state", "Generation 0; attached true")?;
    let original = open(ui, "Command")?;
    ui.invoke("replace")?;
    ui.name("state", "Generation 1; attached true")?;
    same_item(ui, &original, "Command")?;
    invoke(&original)?;
    ui.name("selection", "Selected 1; calls 1")?;
    closed(ui, "Command")?;
    let stale = unsafe {
        open(ui, "Command")?.GetCurrentPatternAs::<IUIAutomationInvokePattern>(INVOKE_PATTERN)?
    };
    ui.invoke("remove")?;
    ui.name("state", "Generation 1; attached false")?;
    closed(ui, "Command")?;
    retired(ui, &stale, "Selected 1; calls 1")
}

#[test]
fn menu_content_replacement_retires_open_items() -> Result<()> {
    process::run("menu", content_replacement_retires_open_items)
}

#[test]
fn menu_bar_content_replacement_retires_open_items() -> Result<()> {
    process::run("menu-bar", content_replacement_retires_open_items)
}

#[test]
fn context_menu_content_replacement_retires_open_items() -> Result<()> {
    process::run("menu-context", content_replacement_retires_open_items)
}

fn content_replacement_retires_open_items(ui: &Automation) -> Result<()> {
    ui.focus("replace")?;
    let owner = ui.element("open")?;
    let original = open(ui, "Command")?;
    let stale =
        unsafe { original.GetCurrentPatternAs::<IUIAutomationInvokePattern>(INVOKE_PATTERN)? };
    ui.invoke("change")?;
    ui.name("content", "Changed")?;
    closed(ui, "Command")?;
    retired(ui, &stale, "Selected 0; calls 0")?;
    let current = open(ui, "Changed command")?;
    unsafe {
        assert!(
            ui.client
                .CompareElements(&owner, &ui.element("open")?)?
                .as_bool()
        );
        assert!(!ui.client.CompareElements(&original, &current)?.as_bool());
    }
    retired(ui, &stale, "Selected 0; calls 0")?;
    same_item(ui, &current, "Changed command")?;
    invoke(&current)?;
    ui.name("selection", "Selected 0; calls 1")?;
    closed(ui, "Changed command")?;
    ui.name_stays(
        "selection",
        "Selected 0; calls 1",
        Duration::from_millis(250),
    )
}

#[test]
fn menu_reattachment_does_not_revive_retired_items() -> Result<()> {
    process::run("menu", reattachment_does_not_revive_retired_items)
}

#[test]
fn menu_bar_reattachment_does_not_revive_retired_items() -> Result<()> {
    process::run("menu-bar", reattachment_does_not_revive_retired_items)
}

fn reattachment_does_not_revive_retired_items(ui: &Automation) -> Result<()> {
    ui.focus("replace")?;
    let owner = ui.element("open")?;
    let original = open(ui, "Command")?;
    let stale =
        unsafe { original.GetCurrentPatternAs::<IUIAutomationInvokePattern>(INVOKE_PATTERN)? };
    ui.invoke("remove")?;
    ui.name("state", "Generation 0; attached false")?;
    closed(ui, "Command")?;
    retired(ui, &stale, "Selected 0; calls 0")?;
    ui.invoke("attach")?;
    ui.name("state", "Generation 0; attached true")?;
    let current = open(ui, "Command")?;
    unsafe {
        assert!(
            ui.client
                .CompareElements(&owner, &ui.element("open")?)?
                .as_bool()
        );
        assert!(!ui.client.CompareElements(&original, &current)?.as_bool());
    }
    retired(ui, &stale, "Selected 0; calls 0")?;
    same_item(ui, &current, "Command")?;
    invoke(&current)?;
    ui.name("selection", "Selected 0; calls 1")?;
    closed(ui, "Command")?;
    ui.name_stays(
        "selection",
        "Selected 0; calls 1",
        Duration::from_millis(250),
    )
}

#[test]
fn menu_owner_replacement_retires_open_items() -> Result<()> {
    process::run("menu", owner_replacement_retires_open_items)
}

#[test]
fn menu_bar_owner_replacement_retires_open_items() -> Result<()> {
    process::run("menu-bar", owner_replacement_retires_open_items)
}

#[test]
fn context_menu_owner_replacement_retires_open_items() -> Result<()> {
    process::run("menu-context", owner_replacement_retires_open_items)
}

fn owner_replacement_retires_open_items(ui: &Automation) -> Result<()> {
    ui.focus("replace")?;
    let owner = ui.element("open")?;
    let original = open(ui, "Command")?;
    let stale =
        unsafe { original.GetCurrentPatternAs::<IUIAutomationInvokePattern>(INVOKE_PATTERN)? };
    ui.invoke("replace-owner")?;
    ui.name("owner", "Owner 1")?;
    ui.name("state", "Generation 1; attached true")?;
    closed(ui, "Command")?;
    unsafe {
        assert!(
            !ui.client
                .CompareElements(&owner, &ui.element("open")?)?
                .as_bool()
        );
    }

    retired(ui, &stale, "Selected 0; calls 0")?;
    let current = open(ui, "Command")?;
    unsafe {
        assert!(!ui.client.CompareElements(&original, &current)?.as_bool());
    }
    ui.invoke("replace")?;
    ui.name("state", "Generation 2; attached true")?;
    same_item(ui, &current, "Command")?;
    retired(ui, &stale, "Selected 0; calls 0")?;
    same_item(ui, &current, "Command")?;
    invoke(&current)?;
    ui.name("selection", "Selected 2; calls 1")?;
    closed(ui, "Command")?;
    ui.name_stays(
        "selection",
        "Selected 2; calls 1",
        Duration::from_millis(250),
    )
}

#[test]
fn command_callback_replacement_and_removal() -> Result<()> {
    process::run("command-bar", |ui| {
        ui.focus("replace")?;
        ui.invoke("open")?;
        let original = ui.menu_item("Command")?;
        let stale =
            unsafe { original.GetCurrentPatternAs::<IUIAutomationInvokePattern>(INVOKE_PATTERN)? };
        ui.invoke("replace")?;
        ui.name("state", "Generation 1; attached true")?;
        unsafe {
            assert!(
                ui.client
                    .CompareElements(&original, &ui.menu_item("Command")?)?
                    .as_bool()
            );
        }
        invoke(&original)?;
        ui.name("selection", "Selected 1; calls 1")?;
        ui.invoke("remove")?;
        ui.name("state", "Generation 1; attached false")?;
        ui.menu_gone("Command")?;
        retired(ui, &stale, "Selected 1; calls 1")
    })
}

#[test]
fn command_content_replacement_retires_open_items() -> Result<()> {
    process::run("command-bar", |ui| {
        ui.focus("replace")?;
        let owner = ui.element("open")?;
        ui.invoke("open")?;
        let original = ui.menu_item("Command")?;
        let stale =
            unsafe { original.GetCurrentPatternAs::<IUIAutomationInvokePattern>(INVOKE_PATTERN)? };
        ui.invoke("change")?;
        ui.name("content", "Changed")?;
        ui.menu_gone("Command")?;
        retired(ui, &stale, "Selected 0; calls 0")?;
        ui.invoke("open")?;
        let current = ui.menu_item("Changed command")?;
        unsafe {
            assert!(
                ui.client
                    .CompareElements(&owner, &ui.element("open")?)?
                    .as_bool()
            );
            assert!(!ui.client.CompareElements(&original, &current)?.as_bool());
        }
        retired(ui, &stale, "Selected 0; calls 0")?;
        unsafe {
            assert!(
                ui.client
                    .CompareElements(&current, &ui.menu_item("Changed command")?)?
                    .as_bool()
            );
        }
        invoke(&current)?;
        ui.name("selection", "Selected 0; calls 1")?;
        ui.name_stays(
            "selection",
            "Selected 0; calls 1",
            Duration::from_millis(250),
        )
    })
}

#[test]
fn refused_tray_image_retries_latest_path_with_pending_tooltip() -> Result<()> {
    fn rejected(ui: &Automation, property: &str) -> Result<usize> {
        Ok(ui
            .stderr()?
            .matches(&format!("failed to update notification-area {property}"))
            .count())
    }

    process::run("tray", |ui| {
        ui.focus("image")?;
        ui.remove_tray_registration()?;
        ui.invoke("image")?;
        ui.name("state", "Generation 1; attached true")?;
        assert_eq!(rejected(ui, "image")?, 1);

        ui.invoke("tooltip")?;
        ui.name("state", "Generation 2; attached true")?;
        assert_eq!(rejected(ui, "image")?, 2);
        assert_eq!(rejected(ui, "tooltip")?, 1);
        ui.invoke("refresh")?;
        ui.name("updates", "Activated 0; refreshes 1")?;
        assert_eq!(rejected(ui, "image")?, 3);
        assert_eq!(rejected(ui, "tooltip")?, 2);

        ui.invoke("image")?;
        ui.name("state", "Generation 3; attached true")?;
        ui.activate_tray_icon()?;
        ui.name("updates", "Activated 3; refreshes 1")?;
        ui.name("state", "Generation 4; attached true")?;
        assert_eq!(rejected(ui, "image")?, 5);
        assert_eq!(rejected(ui, "tooltip")?, 4);

        ui.recover_tray_registration()?;
        ui.invoke("refresh")?;
        ui.name("updates", "Activated 3; refreshes 2")?;
        assert_eq!(rejected(ui, "image")?, 5);
        assert_eq!(rejected(ui, "tooltip")?, 4);

        ui.remove_tray_registration()?;
        ui.invoke("refresh")?;
        ui.name("updates", "Activated 3; refreshes 3")?;
        assert_eq!(rejected(ui, "image")?, 5);
        assert_eq!(rejected(ui, "tooltip")?, 4);
        ui.invoke("image")?;
        ui.name("state", "Generation 5; attached true")?;
        assert_eq!(rejected(ui, "image")?, 6);

        ui.invoke("remove")?;
        ui.name("activation", "Remove icon")?;
        ui.activate_tray_icon()?;
        ui.name("state", "Generation 5; attached false")?;
        ui.name("updates", "Activated 5; refreshes 3")?;
        ui.tray_gone()?;
        let failures = rejected(ui, "image")?;
        ui.invoke("refresh")?;
        ui.name("updates", "Activated 5; refreshes 4")?;
        ui.tray_gone()?;
        assert_eq!(rejected(ui, "image")?, failures);
        Ok(())
    })
}

#[test]
fn refused_tray_tooltip_retries_without_retaining_old_callbacks() -> Result<()> {
    fn rejected(ui: &Automation) -> Result<usize> {
        Ok(ui
            .stderr()?
            .matches("failed to update notification-area tooltip")
            .count())
    }

    process::run("tray", |ui| {
        ui.focus("tooltip")?;
        // The callback window remains alive, but the real Shell must reject NIM_MODIFY.
        ui.remove_tray_registration()?;
        ui.invoke("tooltip")?;
        ui.name("state", "Generation 1; attached true")?;
        assert_eq!(rejected(ui)?, 1);

        ui.invoke("refresh")?;
        ui.name("updates", "Activated 0; refreshes 1")?;
        assert_eq!(rejected(ui)?, 2);

        ui.activate_tray_icon()?;
        ui.name("updates", "Activated 1; refreshes 1")?;
        ui.name("state", "Generation 2; attached true")?;
        ui.open_tray_menu()?;
        invoke(&ui.menu_item("Command")?)?;
        ui.name("selection", "Selected 2; calls 1")?;
        closed(ui, "Command")?;
        assert_eq!(rejected(ui)?, 4);

        ui.recover_tray_registration()?;
        ui.invoke("refresh")?;
        ui.name("updates", "Activated 1; refreshes 2")?;
        assert_eq!(rejected(ui)?, 4);

        // A successful retry clears pending work; an unchanged declaration makes no Shell call.
        ui.remove_tray_registration()?;
        ui.invoke("refresh")?;
        ui.name("updates", "Activated 1; refreshes 3")?;
        assert_eq!(rejected(ui)?, 4);

        ui.invoke("tooltip")?;
        ui.name("state", "Generation 3; attached true")?;
        assert_eq!(rejected(ui)?, 5);
        ui.invoke("remove")?;
        ui.name("activation", "Remove icon")?;
        ui.activate_tray_icon()?;
        ui.name("state", "Generation 3; attached false")?;
        ui.name("updates", "Activated 3; refreshes 3")?;
        ui.tray_gone()?;
        let failures = rejected(ui)?;
        ui.invoke("refresh")?;
        ui.name("updates", "Activated 3; refreshes 4")?;
        ui.tray_gone()?;
        assert_eq!(rejected(ui)?, failures);
        Ok(())
    })
}

#[test]
fn tray_callback_replacement_and_icon_removal() -> Result<()> {
    process::run("tray", |ui| {
        ui.focus("replace")?;
        ui.open_tray_menu()?;
        let original = ui.menu_item("Command")?;
        ui.menu_item("More")?;
        ui.activate_tray_icon()?;
        ui.name("state", "Generation 1; attached true")?;
        same_item(ui, &original, "Command")?;
        invoke(&original)?;
        ui.name("selection", "Selected 1; calls 1")?;
        closed(ui, "Command")?;
        ui.invoke("remove")?;
        ui.name("activation", "Remove icon")?;
        ui.open_tray_menu()?;
        let stale = unsafe {
            ui.menu_item("Command")?
                .GetCurrentPatternAs::<IUIAutomationInvokePattern>(INVOKE_PATTERN)?
        };
        ui.activate_tray_icon()?;
        ui.name("state", "Generation 1; attached false")?;
        ui.tray_gone()?;
        closed(ui, "Command")?;
        retired(ui, &stale, "Selected 1; calls 1")
    })
}

#[test]
fn tray_icon_replacement_retires_open_items() -> Result<()> {
    process::run("tray", |ui| {
        ui.focus("replace")?;
        ui.invoke("replace-owner")?;
        ui.name("activation", "Replace icon")?;
        ui.open_tray_menu()?;
        let original = ui.menu_item("Command")?;
        let stale =
            unsafe { original.GetCurrentPatternAs::<IUIAutomationInvokePattern>(INVOKE_PATTERN)? };
        ui.activate_tray_icon()?;
        ui.name("owner", "Owner 1")?;
        ui.name("state", "Generation 1; attached true")?;
        closed(ui, "Command")?;
        retired(ui, &stale, "Selected 0; calls 0")?;
        ui.open_tray_menu()?;
        let current = ui.menu_item("Command")?;
        unsafe {
            assert!(!ui.client.CompareElements(&original, &current)?.as_bool());
        }
        retired(ui, &stale, "Selected 0; calls 0")?;
        same_item(ui, &current, "Command")?;
        invoke(&current)?;
        ui.name("selection", "Selected 1; calls 1")?;
        closed(ui, "Command")?;
        ui.name_stays(
            "selection",
            "Selected 1; calls 1",
            Duration::from_millis(250),
        )
    })
}
