use super::*;

const QUIET: Duration = Duration::from_millis(500);
const SETTLE: Duration = Duration::from_millis(250);

#[test]
fn info_bar_open_state_is_controlled() -> Result<()> {
    process::run("surface", |ui| {
        ui.name("state", "Info false; tip false")?;
        ui.gone("CloseButton")?;

        ui.invoke("show-info")?;
        ui.element("CloseButton")?;
        ui.invoke("hide-info")?;
        ui.gone("CloseButton")?;
        ui.name_stays("events", "Events []", QUIET)?;

        ui.invoke("show-info")?;
        ui.invoke("CloseButton")?;
        ui.name("events", "Events [Info closed]")?;
        ui.name("state", "Info false; tip false")?;
        ui.gone("CloseButton")?;
        ui.invoke("show-info")?;
        ui.element("CloseButton")?;

        ui.invoke("reject")?;
        ui.invoke("CloseButton")?;
        ui.name("events", "Events [Info closed, Info closed]")?;
        ui.name("state", "Info true; tip false")?;
        ui.element("CloseButton")?;
        ui.name_stays("events", "Events [Info closed, Info closed]", QUIET)
    })
}

#[test]
fn info_bar_action_button_is_hosted() -> Result<()> {
    process::run("surface", |ui| {
        ui.invoke("cycle-action")?;
        ui.gone("info-button")?;

        ui.invoke("show-info")?;
        ui.invoke("info-button")?;
        ui.name("events", "Events [Info button]")?;

        ui.invoke("cycle-action")?;
        ui.removed_from_tree("info-button")?;
        ui.invoke("info-link")?;
        ui.name("events", "Events [Info button, Info link]")?;

        ui.invoke("cycle-action")?;
        ui.removed_from_tree("info-link")?;
        ui.element("CloseButton")?;
        ui.name_stays("events", "Events [Info button, Info link]", QUIET)
    })
}

#[test]
fn teaching_tip_open_state_is_controlled() -> Result<()> {
    process::run("surface", |ui| {
        ui.name("state", "Info false; tip false")?;
        ui.gone("ActionButton")?;

        ui.invoke("show-tip")?;
        ui.settled("ActionButton", SETTLE)?;
        ui.invoke("hide-tip")?;
        ui.gone("ActionButton")?;
        ui.name_stays("events", "Events []", QUIET)?;

        ui.invoke("show-tip")?;
        ui.settled("ActionButton", SETTLE)?;
        ui.invoke("ActionButton")?;
        ui.name("events", "Events [Tip action]")?;
        ui.invoke("CloseButton")?;
        ui.name("events", "Events [Tip action, Tip closed]")?;
        ui.name("state", "Info false; tip false")?;
        ui.gone("ActionButton")?;

        ui.invoke("show-tip")?;
        ui.settled("ActionButton", SETTLE)?;
        ui.invoke("reject")?;
        ui.invoke("CloseButton")?;
        ui.name("events", "Events [Tip action, Tip closed, Tip closed]")?;
        ui.name("state", "Info false; tip true")?;
        ui.element("ActionButton")?;
        ui.name_stays(
            "events",
            "Events [Tip action, Tip closed, Tip closed]",
            QUIET,
        )
    })
}

#[test]
fn teaching_tip_hide_during_opening_is_restored() -> Result<()> {
    process::run("surface", |ui| {
        ui.invoke("show-tip")?;
        ui.settled("ActionButton", SETTLE)?;
        ui.invoke("hide-tip")?;
        ui.gone("ActionButton")?;

        // Depending on timing, WinUI either coalesces the two writes or ignores the hide during its
        // opening animation. A later render that keeps declaring `false` must close it.
        ui.invoke("show-tip")?;
        ui.invoke("hide-tip")?;
        ui.name_stays("events", "Events []", Duration::from_secs(1))?;
        ui.invoke("hide-tip")?;
        ui.gone("ActionButton")?;
        ui.name_stays("events", "Events []", QUIET)
    })
}

#[test]
fn teaching_tip_programmatic_close_is_not_reported() -> Result<()> {
    process::run("surface", |ui| {
        ui.invoke("show-tip")?;
        ui.settled("ActionButton", SETTLE)?;

        // Depending on timing, WinUI either coalesces the two writes or ignores the reopen during
        // its close animation and then raises `Closed`. Neither reports a user close.
        ui.invoke("hide-tip")?;
        ui.invoke("show-tip")?;
        ui.name_stays("events", "Events []", QUIET)?;
        ui.name("state", "Info false; tip true")?;

        // A render keeps or restores the declared open state.
        ui.invoke("show-tip")?;
        ui.element("ActionButton")?;
        ui.name_stays("events", "Events []", QUIET)
    })
}
