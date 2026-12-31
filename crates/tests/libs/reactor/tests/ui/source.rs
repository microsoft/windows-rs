use super::*;

#[test]
fn source_labels_follow_controls_without_running_app_code() -> Result<()> {
    process::run("source-labels", |ui| {
        ui.name("row", "Row")?;
        // The fixture finds the labelled controls next to the focused one.
        ui.focus("change")?;
        ui.invoke("read")?;
        labels(ui, "Button")?;
        for state in ["Changed", "Mounted", "Changed"] {
            ui.invoke("change")?;
            ui.name("state", state)?;
        }
        ui.invoke("replace")?;
        ui.name("replaced", "Replaced")?;
        ui.invoke("read")?;
        labels(ui, "Border")?;
        ui.name("runs", "0 input changes, 1 renders")?;
        ui.name(
            "published",
            if cfg!(debug_assertions) { "1" } else { "none" },
        )
    })
}

/// Checks the labels of a reused control, of a component's replaced outermost control, and of a
/// list row built on demand.
fn labels(ui: &Automation, replaced: &str) -> Result<()> {
    if !cfg!(debug_assertions) {
        // Release builds have no label code.
        ui.name("reused-label", "none")?;
        ui.name("replaced-label", "none")?;
        return ui.name("row-label", "none");
    }
    // SAFETY: the element is a valid UI Automation object.
    let line = String::from_utf16_lossy(&unsafe { ui.element("line")?.CurrentName()? });
    label(
        ui,
        "reused-label",
        &format!("v=1|at={line}:"),
        "|owner=SourceFixture|element=TextBlock",
    )?;
    label(
        ui,
        "replaced-label",
        "v=1|at=",
        &format!("|owner=ReplacedRoot|element={replaced}|mounts=ReplacedRoot"),
    )?;
    label(
        ui,
        "row-label",
        "v=1|at=",
        "|owner=SourceFixture|element=TextBlock",
    )
}

fn label(ui: &Automation, id: &str, start: &str, end: &str) -> Result<()> {
    let element = ui.element(id)?;
    ui.wait(
        &format!("{id:?} becomes {start:?}...{end:?}"),
        // SAFETY: the element is a valid UI Automation object.
        || unsafe { element.CurrentName() },
        |name| {
            let name = String::from_utf16_lossy(name);
            name.starts_with(start) && name.ends_with(end)
        },
    )?;
    Ok(())
}
