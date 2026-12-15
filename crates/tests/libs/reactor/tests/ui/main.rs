#![cfg(target_arch = "x86_64")]

use bindings::*;
use std::time::{Duration, Instant};

#[expect(
    dead_code,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    clippy::all
)]
mod bindings {
    include!(concat!(env!("OUT_DIR"), "\\bindings.rs"));
}

mod accessibility;
mod application;
mod automation;
mod backdrop;
mod background;
mod canvas;
mod context;
mod controlled;
mod dialog;
mod dialog_theme;
mod drag;
mod events;
mod flyout;
mod image;
mod keyboard;
mod list;
mod menu;
mod pane;
mod pointer;
mod process;
mod reference;
mod repeater;
mod retirement;
mod scale;
mod scroll;
mod selection;
mod smoke;
mod surface;
mod tab;
mod text;
mod timer;
mod tree;
mod typography;
mod window;

use automation::*;
use pointer::*;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[test]
fn webview_callback_ownership() -> Result<()> {
    process::run_to_exit("webview-callbacks")
}

#[test]
fn winui_collection_source_contracts() -> Result<()> {
    process::run_to_exit("collection-contracts")
}

#[test]
fn winui_read_only_vector_live_consumers() -> Result<()> {
    const BUTTON: i32 = 50000;
    const SELECTION_ITEM_PATTERN: i32 = 10010;
    for fixture in [
        "collection-live-mutable",
        "collection-live-read-only",
        "collection-live-shared",
        "collection-live-trusted",
    ] {
        process::run(fixture, |ui| {
            ui.name("state", "Mounted")?;
            for revision in 0..2 {
                if revision > 0 {
                    ui.invoke("replace")?;
                    ui.name("state", "Replaced")?;
                }
                ui.invoke("select")?;
                ui.selected_name("native-radio", &format!("Radio {revision} 1"))?;
                unsafe {
                    let combo = ui
                        .element("native-combo")?
                        .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                            EXPAND_COLLAPSE_PATTERN,
                        )?;
                    combo.Expand().ok()?;
                    selection::select_item(ui, "native-combo", &format!("Combo {revision} 2"))?;
                    ui.selected_name("native-combo", &format!("Combo {revision} 2"))?;
                    combo.Collapse().ok()?;
                }
                selection::select_item(ui, "native-radio", &format!("Radio {revision} 2"))?;
                ui.selected_name("native-radio", &format!("Radio {revision} 2"))?;
                unsafe {
                    ui.named(BUTTON, &format!("Crumb {revision} 0"))?
                        .GetCurrentPatternAs::<IUIAutomationInvokePattern>(INVOKE_PATTERN)?
                        .Invoke()
                        .ok()?;
                }
                ui.invoke("suggest")?;
                ui.name("state", "Suggestions")?;
                unsafe {
                    ui.named(LIST_ITEM, &format!("Suggest {revision} 1"))?
                        .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                            SELECTION_ITEM_PATTERN,
                        )?
                        .Select()
                        .ok()?;
                }
            }
            ui.invoke("clear")?;
            ui.name("state", "Cleared")?;
            ui.invoke("verify")?;
            ui.name("state", "Verified")
        })?;
    }
    Ok(())
}

#[test]
fn text_box_native_edit_and_controlled_reset() -> Result<()> {
    process::run("text", |ui| {
        ui.value("input", "")?;
        ui.set_value("input", "native edit")?;
        ui.name("echo", "Text: native edit")?;
        ui.value("input", "native edit")?;
        ui.invoke("reset")?;
        ui.name("echo", "Text: ")?;
        ui.value("input", "")?;
        ui.type_text("input", "x")?;
        ui.name("echo", "Text: x")?;
        ui.value("input", "x")
    })
}

#[test]
fn keyed_reorder_moves_only_displaced_children() -> Result<()> {
    process::run("keyed-reorder", |ui| {
        let keys = ["a", "b", "c", "d"];
        let before = keys
            .iter()
            .map(|key| ui.element(key))
            .collect::<Result<Vec<_>>>()?;
        ui.type_text("b", "x")?;
        ui.name("order", "Order d a b c")?;
        for (key, original) in keys.iter().zip(&before) {
            unsafe {
                assert!(
                    ui.client
                        .CompareElements(original, &ui.element(key)?)?
                        .as_bool(),
                    "{key:?} lost its native identity"
                );
            }
        }
        let reordered = [&before[3], &before[0], &before[1], &before[2]];
        ui.wait(
            "native order becomes d a b c with distinct row positions",
            || {
                reordered
                    .iter()
                    .map(|element| Ok(unsafe { element.CurrentBoundingRectangle()?.top }))
                    .collect::<windows_core::Result<Vec<_>>>()
            },
            |tops| tops.windows(2).all(|pair| pair[0] < pair[1]),
        )?;
        // Removing and reinserting an element drops its focus, so b must not have been moved.
        ui.focused("b")
    })
}

#[test]
fn pointer_capture_policy_at_mount() -> Result<()> {
    process::run("pointer-capture-mounted", |ui| capture_policy(ui, false))
}

#[test]
fn pointer_capture_policy_added_to_existing_border() -> Result<()> {
    process::run("pointer-capture-added", |ui| capture_policy(ui, true))
}

#[test]
fn pointer_focus_policy_at_mount() -> Result<()> {
    process::run("pointer-focus-mounted", |ui| focus_policy(ui, false))
}

#[test]
fn pointer_focus_policy_added_to_existing_border() -> Result<()> {
    process::run("pointer-focus-added", |ui| focus_policy(ui, true))
}

#[test]
fn pointer_wheel_changed_delivers_delta() -> Result<()> {
    process::run("pointer-wheel", |ui| {
        ui.pointer_move("left", 0.5, 0.5)?;
        ui.name("wheel", "No wheel")?;
        ui.pointer_wheel("left", 120)?;
        ui.name("wheel", "Delta 120; horizontal false")?;
        ui.pointer_wheel("left", -120)?;
        ui.name("wheel", "Delta -120; horizontal false")
    })
}

#[test]
fn pointer_wheel_preserves_axis_small_deltas_and_repeated_delivery() -> Result<()> {
    process::run("pointer-wheel", |ui| {
        ui.pointer_move("left", 0.5, 0.5)?;
        for (index, (delta, horizontal)) in [
            (30, false),
            (30, false),
            (-30, false),
            (120, true),
            (-120, true),
        ]
        .into_iter()
        .enumerate()
        {
            ui.pointer_wheel_axis("left", delta, horizontal)?;
            ui.name("deliveries", &(index + 1).to_string())?;
            ui.name("wheel", &format!("Delta {delta}; horizontal {horizontal}"))?;
        }
        Ok(())
    })
}

#[test]
fn pointer_wheel_routing_controls_ancestor_scrolling() -> Result<()> {
    process::run("pointer-wheel-routing", |ui| wheel_routing(ui, 0))?;
    process::run("pointer-wheel-routing", |ui| wheel_routing(ui, 1))?;
    process::run("pointer-wheel-routing", |ui| wheel_routing(ui, 2))?;
    process::run("pointer-wheel-routing", |ui| wheel_routing(ui, 3))?;
    process::run("pointer-wheel-routing", |ui| wheel_routing(ui, 4))
}

fn wheel_routing(ui: &Automation, index: usize) -> Result<()> {
    wheel_routing_case(ui, index).map_err(|error| format!("case {index}: {error}").into())
}

fn wheel_routing_case(ui: &Automation, index: usize) -> Result<()> {
    let expected = [
        "parent, queued",
        "routed, parent",
        "routed",
        "parent",
        "parent, queued",
    ][index];
    for mode in 1..=index {
        ui.invoke("mode")?;
        ui.name("mode-state", &(mode % 4).to_string())?;
    }
    let scroll = unsafe {
        ui.element("wheel-scroll")?
            .GetCurrentPatternAs::<IUIAutomationScrollPattern>(10004)?
    };
    ui.wait(
        "scroll starts at top",
        || unsafe { scroll.CurrentVerticalScrollPercent() },
        |offset| *offset == 0.0,
    )?;
    ui.pointer_move("wheel-target", 0.5, 0.5)?;
    ui.pointer_wheel("wheel-target", -120)?;
    ui.name("calls", expected)?;
    if index == 2 {
        ui.name_stays("calls", expected, Duration::from_millis(300))?;
        assert_eq!(unsafe { scroll.CurrentVerticalScrollPercent()? }, 0.0);
    } else {
        ui.wait(
            "unhandled wheel scrolls ancestor",
            || unsafe { scroll.CurrentVerticalScrollPercent() },
            |offset| *offset > 0.0,
        )?;
    }
    Ok(())
}

#[test]
fn queued_clicks_reach_the_callback_they_fired_under() -> Result<()> {
    process::run("pointer-clicks", |ui| {
        ui.name("clicks", "Clicks 0")?;
        ui.pointer_move("button", 0.5, 0.5)?;
        // Clicks queued behind a render that replaces the callback are still delivered.
        ui.pointer_clicks(5)?;
        ui.name("clicks", "Clicks 5")?;
        ui.name_stays("clicks", "Clicks 5", Duration::from_millis(500))
    })
}

#[test]
fn pointer_delivery_modes_preserve_routing_and_queued_order() -> Result<()> {
    process::run("pointer-routing", |ui| {
        for (index, expected) in [
            "parent, queued",
            "routed, parent",
            "routed",
            "parent, queued",
        ]
        .into_iter()
        .enumerate()
        {
            if index == 0 {
                ui.pointer_enter("routing-target", "routing-entered", "Entered 1")?;
            } else {
                ui.invoke("mode")?;
                ui.name("mode-state", &format!("Mode {}", index % 3))?;
                ui.pointer_move("routing-target", 0.5, 0.5)?;
            }
            ui.pointer_clicks(1)?;
            ui.name("calls", expected)?;
        }
        Ok(())
    })
}

#[test]
fn pointer_cursor_follows_declarations_under_a_stationary_pointer() -> Result<()> {
    process::run("pointer-cursor", |ui| {
        ui.pointer_enter("cursor-inner", "cursor-entered", "Entered 1")?;
        system_cursor(ui, "SizeWestEast", IDC_SIZEWE)?;
        // Invoke changes declarations without moving the pointer.
        ui.invoke("inner-cursor")?;
        ui.name("cursor-state", "Inner None; outer Hand")?;
        system_cursor(ui, "inherited Hand", IDC_HAND)?;
        ui.invoke("inner-cursor")?;
        ui.name("cursor-state", "Inner Some(IBeam); outer Hand")?;
        system_cursor(ui, "IBeam", IDC_IBEAM)?;
        ui.pointer_move("cursor-outer", 0.5, 0.5)?;
        system_cursor(ui, "Hand", IDC_HAND)?;
        ui.invoke("outer-cursor")?;
        ui.name("cursor-state", "Inner Some(IBeam); outer None")?;
        system_cursor(ui, "Arrow", IDC_ARROW)
    })
}

fn enable_pointer_policy(ui: &Automation) -> Result<()> {
    let original = ui.element("left")?;
    ui.name("policy", "Absent")?;
    ui.pointer_move("left", 0.5, 2.0)?;
    ui.name("pointer", "Left false; outside false")?;
    ui.pointer_button(true)?;
    ui.pointer_move("right", 0.5, 2.0)?;
    ui.name("pointer", "Left true; outside false")?;
    ui.pointer_button(false)?;
    ui.pointer_move("left", 0.5, 2.0)?;
    ui.name("pointer", "Left false; outside false")?;
    ui.name("focus", "Unfocused")?;
    ui.invoke("enable")?;
    ui.name("policy", "Enabled")?;
    unsafe {
        assert!(
            ui.client
                .CompareElements(&original, &ui.element("left")?)?
                .as_bool()
        );
    }
    Ok(())
}

fn capture_policy(ui: &Automation, added: bool) -> Result<()> {
    ui.focus("baseline")?;
    if added {
        enable_pointer_policy(ui)?;
    }
    ui.pointer_move("left", 0.5, 2.0)?;
    ui.name("pointer", "Left false; outside false")?;
    ui.pointer_button(true)?;
    ui.pointer_move("right", 0.5, 2.0)?;
    ui.name("pointer", "Left true; outside false")?;
    ui.pointer_move("outside", 0.5, 0.5)?;
    ui.name("pointer", "Left true; outside true")?;
    ui.name("outside-state", "No released move outside")?;
    ui.pointer_button(false)?;
    ui.pointer_move("outside", 0.75, 0.5)?;
    ui.name("outside-state", "Released move outside")?;
    ui.pointer_move("right", 0.5, 2.0)?;
    ui.name("pointer", "Left false; outside false")?;
    ui.name("focus", "Unfocused")
}

fn focus_policy(ui: &Automation, added: bool) -> Result<()> {
    ui.focus("baseline")?;
    if added {
        enable_pointer_policy(ui)?;
    }
    ui.pointer_move("right", 0.5, 2.0)?;
    ui.name("pointer", "Left false; outside false")?;
    ui.pointer_button(true)?;
    ui.pointer_move("left", 0.5, 2.0)?;
    ui.name("pointer", "Left true; outside false")?;
    ui.name("focus", "Unfocused")?;
    ui.pointer_button(false)?;
    ui.name("focus", "Pointer focused")
}
