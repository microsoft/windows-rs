//! Accessibility checks that read the snapshot and events the public testing harness does not
//! expose: change events, live announcements, hit tests, notices, and actions on missing
//! elements. The rest are in `tests/behavior/access.rs`.

use super::*;

struct Form {
    checked: bool,
    on: bool,
    value: f64,
    saves: usize,
    extra: bool,
    enabled: bool,
    selected: Option<usize>,
}

#[derive(Clone)]
enum Change {
    Check(bool),
    Switch(bool),
    Value(f64),
    Save,
    Select(usize),
    Extra,
    Disable,
}

impl Component for Form {
    type Message = Change;

    fn update(&mut self, change: Change, _: &mut Context<Self>) {
        match change {
            Change::Check(checked) => self.checked = checked,
            Change::Switch(on) => self.on = on,
            Change::Value(value) => self.value = value,
            Change::Save => self.saves += 1,
            Change::Select(index) => self.selected = Some(index),
            Change::Extra => self.extra = true,
            Change::Disable => self.enabled = false,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let rows = cx
            .list(3, 20.0, |_: &Self, index, _| {
                label(format!("Row {index}")).into()
            })
            .id("rows")
            .height(Length::Fixed(60.0))
            .selected(self.selected)
            .on_select(cx.callback(Change::Select));
        let mut form = column()
            .child(
                row()
                    .id("save")
                    .on_click(cx.message(Change::Save))
                    .enabled(self.enabled)
                    .child(icon('\u{E74E}'))
                    .child(label("Save"))
                    .child(label("draft")),
            )
            .child(
                row()
                    .id("search")
                    .on_click(cx.message(Change::Save))
                    .tooltip("Search")
                    .child(icon('\u{E721}')),
            )
            .child(
                button("Open")
                    .id("open")
                    .tooltip("Opens a file")
                    .on_click(cx.message(Change::Save)),
            )
            .child(
                check_box(self.checked, "Remember me")
                    .id("check")
                    .on_change(cx.callback(Change::Check)),
            )
            .child(
                toggle_switch(self.on, "Wi-Fi")
                    .id("switch")
                    .on_change(cx.callback(Change::Switch)),
            )
            .child(
                slider(self.value, 0.0..=100.0)
                    .id("volume")
                    .name("Volume")
                    .enabled(self.enabled)
                    .on_change(cx.callback(Change::Value)),
            )
            .child(label(format!("Saved {}", self.saves)).id("status"))
            .child(rows);
        if self.extra {
            form = form.child(label("Extra"));
        }
        form.into()
    }
}

fn form() -> Ui<Form> {
    let mut ui = new_ui(Form {
        checked: false,
        on: true,
        value: 30.0,
        saves: 0,
        extra: false,
        enabled: true,
        selected: None,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui
}

fn find<'a>(tree: &'a AccessTree, id: &str) -> &'a AccessNode {
    tree.nodes
        .iter()
        .find(|node| node.automation_id == Some(id))
        .unwrap_or_else(|| panic!("{id} is not exposed"))
}

fn act(ui: &mut Ui<impl Component>, id: &str, action: Action) {
    let id = find(&ui.access(MAIN).unwrap(), id).id;
    send(ui, Event::Action { id, action });
}

#[test]
fn a_modal_row_does_not_forward_automation_to_the_list() {
    let mut ui = popper(|cx| {
        cx.list(1, 40.0, |_, _, cx| {
            modal(button("OK").id("ok").on_click(cx.message(3))).into()
        })
        .on_select(cx.callback(|_| 1))
        .on_invoke(cx.callback(|_| 2))
        .into()
    });
    let tree = ui.access(MAIN).unwrap();
    let id = tree
        .nodes
        .iter()
        .find(|node| node.role == Some(Role::ListItem))
        .unwrap()
        .id;
    for action in [Action::Select, Action::Click, Action::Focus] {
        send(&mut ui, Event::Action { id, action });
    }
    assert!(ui.component().clicks.is_empty());
    assert_eq!(focused_label(&ui), "OK");
    act(&mut ui, "ok", Action::Click);
    assert_eq!(ui.component().clicks, [3]);
}

#[test]
fn actions_skip_children_waiting_for_layout_but_not_the_list_header() {
    fn content(page: &Popper, cx: &ViewContext<Popper>, id: &'static str) -> Element {
        if page.clicks.is_empty() {
            row()
                .child(button(id).id(id).on_click(cx.message(1)))
                .into()
        } else {
            label("Removed").into()
        }
    }

    let mut ui = popper(|cx| {
        let panel = cx
            .responsive(|page, _, cx| content(page, cx, "panel"))
            .width(Length::Fixed(160.0))
            .height(Length::Fixed(40.0));
        let list = cx
            .list(1, 40.0, |page, _, cx| content(page, cx, "row"))
            .header(button("Header").id("header").on_click(cx.message(2)))
            .height(Length::Fixed(120.0));
        column().child(panel).child(list).into()
    });
    ui.access(MAIN);
    ui.resize(MAIN, Vector2::zero());
    // Minimizing alone does not invalidate a declaration. The first click removes both
    // buttons, but the last submitted snapshot still exposes them.
    act(&mut ui, "panel", Action::Click);
    assert_eq!(ui.component().clicks, [1]);
    click_at(&mut ui, Vector2::new(10.0, 10.0));
    assert_eq!(ui.component().clicks, [1]);
    for id in ["panel", "row", "header"] {
        act(&mut ui, id, Action::Click);
    }
    assert_eq!(ui.component().clicks, [1, 2]);
}

#[test]
fn a_retained_field_can_end_but_not_start_or_commit_a_composition() {
    for end in [
        Event::Compose {
            text: String::new(),
            cursor: 0,
        },
        Event::Commit("result".into()),
    ] {
        end_retained_composition(end);
    }
}

fn end_retained_composition(end: Event) {
    struct Page;
    impl Component for Page {
        type Message = bool;
        fn update(&mut self, focus: bool, cx: &mut Context<Self>) {
            if focus {
                cx.focus("next");
            }
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let editor = cx.responsive(|_, _, _| {
                text_field("")
                    .id("editor")
                    .on_change(Callback::new(|_: Rope| panic!("stale commit")))
                    .into()
            });
            scroll_view(
                column()
                    .child(
                        editor
                            .width(Length::Fixed(160.0))
                            .height(Length::Fixed(40.0)),
                    )
                    .child(label("Gap").height(Length::Fixed(400.0)))
                    .child(button("Next").id("next")),
            )
            .into()
        }
    }
    let mut ui = new_ui(Page);
    let size = Vector2::new(300.0, 300.0);
    ui.resize(MAIN, size);
    present(&mut ui);
    act(&mut ui, "editor", Action::Focus);
    let id = ui.window(MAIN).input.focused().unwrap();
    let composing = |ui: &Ui<Page>| {
        let NodeKind::TextField(field) = &ui.root(MAIN).find(id).unwrap().kind else {
            panic!()
        };
        field.composition.is_some()
    };
    let compose = |text: &str| Event::Compose {
        text: text.into(),
        cursor: text.len(),
    };
    send(&mut ui, compose("a"));
    present(&mut ui);
    assert!(composing(&ui));
    ui.resize(MAIN, Vector2::zero());
    ui.queue(false);
    ui.update();
    send(&mut ui, end);
    send(&mut ui, compose("b"));
    assert!(!composing(&ui));
    send(&mut ui, Event::Commit("c".into()));
    ui.queue(true);
    ui.update();
    ui.resolve_requests().unwrap();
    ui.resize(MAIN, size);
    present(&mut ui);
    assert!(!composing(&ui));
    let root = ui.root(MAIN);
    let next = root.find_marked(&Mark::Id("next")).unwrap();
    assert_eq!(ui.window(MAIN).input.focused(), Some(next));
    assert!(root.find(next).unwrap().bounds.bottom <= size.y);
}

#[test]
fn moving_focus_does_not_commit_to_a_field_waiting_for_rebuild() {
    let mut ui = popper(|cx| {
        let editor = cx
            .responsive(|page: &Popper, _, cx| {
                if page.clicks.is_empty() {
                    text_field("")
                        .id("editor")
                        .on_change(cx.callback(|_: Rope| 2))
                        .into()
                } else {
                    label("Removed").into()
                }
            })
            .width(Length::Fixed(160.0))
            .height(Length::Fixed(40.0));
        column()
            .child(editor)
            .child(button("Next").id("next"))
            .into()
    });
    act(&mut ui, "editor", Action::Focus);
    send(
        &mut ui,
        Event::Compose {
            text: "a".into(),
            cursor: 1,
        },
    );
    let owner = ui.text_input(MAIN).unwrap().editor;
    ui.resize(MAIN, Vector2::zero());
    ui.queue(1);
    ui.update();
    let id = find(&ui.access(MAIN).unwrap(), "next").id;
    let effects = ui.event(
        MAIN,
        Event::Action {
            id,
            action: Action::Focus,
        },
    );
    assert_eq!(effects.cancel, [(MAIN, owner)]);
    for call in effects.calls {
        call();
    }
    ui.update();
    assert_eq!(focused_label(&ui), "Next");
    assert_eq!(ui.component().clicks, [1]);
}

/// The harness reads no snapshots or events.
#[test]
fn snapshots_start_when_a_client_asks() {
    let mut ui = form();
    assert!(present(&mut ui).is_none());
    send(&mut ui, Event::FocusIn);
    key(&mut ui, VirtualKey::Tab, false);
    assert!(present(&mut ui).is_none());

    let first = ui.access(MAIN).unwrap();
    assert!(first.focus.is_some());
    // Later frames publish new snapshots and what changed since the last one.
    act(&mut ui, "check", Action::Click);
    let (tree, events) = present(&mut ui).unwrap();
    assert!(Arc::ptr_eq(&tree, &ui.access(MAIN).unwrap()));
    assert_eq!(events, [AccessEvent::Toggle(find(&tree, "check").id)]);
}

/// A check box that cycles through three states, as a "select all" box does.
struct Mixed(Toggle);

impl Component for Mixed {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {
        self.0 = match self.0 {
            Toggle::Off => Toggle::Indeterminate,
            Toggle::Indeterminate => Toggle::On,
            _ => Toggle::Off,
        };
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        row()
            .id("all")
            .role(Role::CheckBox)
            .toggled(self.0)
            .on_click(cx.message(()))
            .child(label("All"))
            .into()
    }
}

/// The harness reads no events.
#[test]
fn every_declared_toggle_state_is_exposed_and_reported() {
    let mut ui = new_ui(Mixed(Toggle::Off));
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    assert_eq!(
        find(&ui.access(MAIN).unwrap(), "all").toggle,
        Some(Toggle::Off)
    );
    for state in [Toggle::Indeterminate, Toggle::On, Toggle::Off] {
        act(&mut ui, "all", Action::Click);
        let (tree, events) = present(&mut ui).unwrap();
        let all = find(&tree, "all");
        assert_eq!(all.toggle, Some(state));
        assert_eq!(events, [AccessEvent::Toggle(all.id)]);
    }
}

/// The harness reads no events and cannot take window focus away.
#[test]
fn changes_report_state_names_children_enabled_and_focus() {
    let mut ui = form();
    ui.access(MAIN).unwrap();

    act(&mut ui, "save", Action::Click);
    let (tree, events) = present(&mut ui).unwrap();
    assert_eq!(events, [AccessEvent::Name(find(&tree, "status").id)]);

    ui.queue(Change::Extra);
    ui.queue(Change::Disable);
    ui.update();
    let (tree, events) = present(&mut ui).unwrap();
    assert_eq!(
        events,
        [
            AccessEvent::Children(
                find(&tree, "save")
                    .parent
                    .map(|i| tree.nodes[i].id)
                    .unwrap()
            ),
            AccessEvent::Enabled(find(&tree, "save").id),
            AccessEvent::Enabled(find(&tree, "volume").id),
        ]
    );

    // Focus is reported only while the window has it, including focus nothing draws.
    send(&mut ui, Event::FocusIn);
    let open = find(&tree, "open").id;
    click_at(&mut ui, center(&tree, "open"));
    let (tree, events) = present(&mut ui).unwrap();
    assert_eq!(tree.focus, Some(open));
    assert!(events.contains(&AccessEvent::Focus(open)), "{events:?}");
    send(&mut ui, Event::FocusOut);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(tree.focus, None);
}

/// The harness reads neither events nor whether rows are focusable.
#[test]
fn a_focused_list_reports_focus_on_its_selected_row() {
    let mut ui = form();
    ui.access(MAIN).unwrap();
    send(&mut ui, Event::FocusIn);
    act(&mut ui, "rows", Action::Focus);
    let (tree, _) = present(&mut ui).unwrap();
    let rows = find(&tree, "rows");
    assert!(
        rows.children
            .iter()
            .all(|&index| tree.nodes[index].focusable)
    );

    // Arrow keys move focus with the selection, and focus is reported first.
    key(&mut ui, VirtualKey::Down, false);
    let (tree, events) = present(&mut ui).unwrap();
    let first = tree.nodes[find(&tree, "rows").children[0]].id;
    assert_eq!(events.first(), Some(&AccessEvent::Focus(first)));
    key(&mut ui, VirtualKey::Down, false);
    let (tree, events) = present(&mut ui).unwrap();
    let second = tree.nodes[find(&tree, "rows").children[1]].id;
    assert_eq!(events.first(), Some(&AccessEvent::Focus(second)));
}
fn center(tree: &AccessTree, id: &str) -> Vector2 {
    let bounds = find(tree, id).bounds;
    Vector2::new(
        (bounds.left + bounds.right) / 2.0,
        (bounds.top + bounds.bottom) / 2.0,
    )
}

/// The harness has no select action, does not read whether an element is invokable, and names
/// only elements that exist.
#[test]
fn rows_take_select_requests_and_unknown_elements_ignore_requests() {
    let mut ui = form();
    let tree = ui.access(MAIN).unwrap();
    let rows = find(&tree, "rows");
    let row = tree.nodes[rows.children[1]].id;
    send(
        &mut ui,
        Event::Action {
            id: row,
            action: Action::Select,
        },
    );
    assert_eq!(ui.component().selected, Some(1));
    let (tree, _) = present(&mut ui).unwrap();
    let rows = find(&tree, "rows");
    assert_eq!(tree.nodes[rows.children[1]].selected, Some(true));
    assert_eq!(tree.nodes[rows.children[0]].selected, Some(false));
    // Rows of a list without an invoke handler do not open.
    assert!(!tree.nodes[rows.children[0]].invokable);

    send(
        &mut ui,
        Event::Action {
            id: NodeId(u64::MAX),
            action: Action::Click,
        },
    );
    assert_eq!(ui.component().saves, 0);
}
/// The harness does not hit-test points.
#[test]
fn hits_find_the_innermost_visible_element() {
    let mut ui = form();
    let tree = ui.access(MAIN).unwrap();
    assert_eq!(
        tree.hit(center(&tree, "open")),
        Some(find(&tree, "open").id)
    );
    // Labels inside a button belong to the button.
    let save = find(&tree, "save");
    let left = Vector2::new(save.bounds.left + 2.0, save.bounds.top + 2.0);
    assert_eq!(tree.hit(left), Some(save.id));
    assert_eq!(tree.hit(Vector2::new(299.0, 299.0)), None);
    // A row is found rather than the list around it.
    let row = &tree.nodes[find(&tree, "rows").children[1]];
    let point = Vector2::new(row.bounds.left + 2.0, row.bounds.top + 2.0);
    assert_eq!(tree.hit(point), Some(row.id));
}

struct Sizes(usize);

impl Component for Sizes {
    type Message = usize;

    fn update(&mut self, index: usize, _: &mut Context<Self>) {
        self.0 = index;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        row()
            .roving(Roving::Select)
            .children(
                ["Small", "Medium"]
                    .into_iter()
                    .enumerate()
                    .map(|(index, size)| {
                        radio_button(self.0 == index, size)
                            .id(size)
                            .on_select(cx.message(index))
                    }),
            )
            .into()
    }
}

/// The harness reads no events.
#[test]
fn focus_is_reported_before_the_state_changes_that_move_it() {
    let mut ui = new_ui(Sizes(0));
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.access(MAIN).unwrap();
    send(&mut ui, Event::FocusIn);
    key(&mut ui, VirtualKey::Tab, false);
    present(&mut ui);

    // An arrow moves focus and selection together. Reported the other way around, a screen
    // reader would read the deselection of the element it still considers focused.
    key(&mut ui, VirtualKey::Right, false);
    let (tree, events) = present(&mut ui).unwrap();
    let (small, medium) = (find(&tree, "Small").id, find(&tree, "Medium").id);
    assert_eq!(
        events,
        [
            AccessEvent::Focus(medium),
            AccessEvent::Selected(small),
            AccessEvent::Selected(medium),
        ]
    );
}

/// A list longer than its viewport, whose rows are keyed by their item number.
struct Long {
    first: usize,
    count: usize,
    selected: Option<usize>,
}

enum Rows {
    Select(usize),
    /// Removes items from the front, keeping the selected item selected.
    Drop(usize),
    /// Shows the items after the first, leaving the selected index as it is.
    Shift,
}

impl Component for Long {
    type Message = Rows;

    fn update(&mut self, message: Rows, _: &mut Context<Self>) {
        match message {
            Rows::Select(index) => self.selected = Some(index),
            Rows::Drop(count) => {
                self.first += count;
                self.count -= count;
                self.selected = self.selected.map(|index| index - count);
            }
            Rows::Shift => self.first += 1,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        cx.list(self.count, 20.0, |long: &Self, index, _| {
            let item = long.first + index;
            label(format!("Row {item}")).key(item as u64).into()
        })
        .id("rows")
        .height(Length::Fixed(60.0))
        .selected(self.selected)
        .on_select(cx.callback(Rows::Select))
        .into()
    }
}

/// Reactor #5615: focusing a list whose selected row is out of view, as the window's first Tab
/// stop or by assistive technology, scrolls to the row and reports focus on it. The harness reads
/// no events and cannot act before the window has focus.
#[test]
fn focusing_a_list_shows_its_selected_row() {
    let long = |selected| {
        let mut ui = new_ui(Long {
            first: 0,
            count: 30,
            selected: Some(selected),
        });
        ui.resize(MAIN, Vector2::new(300.0, 300.0));
        ui.access(MAIN).unwrap();
        present(&mut ui);
        ui
    };
    let shown = |ui: &mut Ui<Long>| {
        let (tree, events) = present(ui).unwrap();
        let last = tree.nodes.iter().find(|node| node.name == "Row 29");
        let last = last.expect("the selected row is built").id;
        assert_eq!(tree.focus, Some(last));
        assert!(events.contains(&AccessEvent::Focus(last)), "{events:?}");
    };
    let mut ui = long(29);
    send(&mut ui, Event::FocusIn);
    shown(&mut ui);
    // The snapshot reports focus once the window is active, which leaves focus that is set alone.
    let mut ui = long(29);
    act(&mut ui, "rows", Action::Focus);
    send(&mut ui, Event::FocusIn);
    shown(&mut ui);

    // Focusing a shown row from outside the list selects it and keeps it shown, rather than
    // showing the row selected before.
    let mut ui = long(29);
    let tree = ui.access(MAIN).unwrap();
    let first = tree.nodes.iter().find(|node| node.name == "Row 1").unwrap();
    send(
        &mut ui,
        Event::Action {
            id: first.id,
            action: Action::Focus,
        },
    );
    send(&mut ui, Event::FocusIn);
    let (tree, _) = present(&mut ui).unwrap();
    let first = tree.nodes.iter().find(|node| node.name == "Row 1");
    assert_eq!(
        tree.focus,
        Some(first.expect("the focused row is built").id)
    );
}
/// The harness reads no events.
#[test]
fn rows_built_selected_report_their_selection_only_when_it_moved() {
    let mut ui = new_ui(Long {
        first: 0,
        count: 30,
        selected: None,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.access(MAIN).unwrap();
    send(&mut ui, Event::FocusIn);
    key(&mut ui, VirtualKey::Tab, false);
    present(&mut ui);
    let row = |tree: &AccessTree, name: &str| {
        tree.nodes
            .iter()
            .find(|node| node.name == name)
            .map(|node| node.id)
    };

    // End selects a row that is built only once the list scrolls to it.
    key(&mut ui, VirtualKey::End, false);
    let (tree, events) = present(&mut ui).unwrap();
    let last = row(&tree, "Row 29").unwrap();
    assert!(events.contains(&AccessEvent::Selected(last)), "{events:?}");

    // Scrolled away and back, the row is built again, still selected but not newly selected.
    // Focus is on the list while the row is not built, but scrolling moves no focus, so a
    // screen reader announces nothing.
    let list = find(&tree, "rows").id;
    let point = center(&tree, "rows");
    let wheel = |ui: &mut Ui<Long>, lines| {
        let amount = WheelAmount::Lines(lines);
        let (notches, axis, ctrl) = (0.0, Axis::Vertical, false);
        send(
            ui,
            Event::Wheel {
                point,
                amount,
                notches,
                axis,
                ctrl,
            },
        );
    };
    wheel(&mut ui, 30.0);
    let (tree, events) = present(&mut ui).unwrap();
    assert_eq!(row(&tree, "Row 29"), None);
    assert_eq!(tree.focus, Some(list));
    assert!(!events.contains(&AccessEvent::Focus(list)), "{events:?}");
    wheel(&mut ui, -30.0);
    let (tree, events) = present(&mut ui).unwrap();
    let last = row(&tree, "Row 29").unwrap();
    assert!(!events.contains(&AccessEvent::Selected(last)), "{events:?}");
    assert_eq!(tree.focus, Some(last));
    assert!(!events.contains(&AccessEvent::Focus(last)), "{events:?}");

    // Removing the rows above it moves it into view at another index, not newly selected.
    wheel_at(&mut ui, point, 30.0);
    ui.queue(Rows::Drop(27));
    ui.update();
    let (tree, events) = present(&mut ui).unwrap();
    let last = row(&tree, "Row 29").unwrap();
    assert!(!events.contains(&AccessEvent::Selected(last)), "{events:?}");

    // Another item at the same index is a new selection.
    ui.queue(Rows::Shift);
    ui.update();
    let (tree, events) = present(&mut ui).unwrap();
    let next = row(&tree, "Row 30").unwrap();
    assert!(events.contains(&AccessEvent::Selected(next)), "{events:?}");
}

#[test]
fn list_selection_events_ignore_unpublished_layouts() {
    for restore in [false, true] {
        let mut ui = new_ui(Long {
            first: 0,
            count: 100,
            selected: None,
        });
        ui.resize(MAIN, Vector2::new(300.0, 300.0));
        ui.access(MAIN).unwrap();
        send(&mut ui, Event::FocusIn);
        let (tree, _) = present(&mut ui).unwrap();
        let point = center(&tree, "rows");
        wheel_at(&mut ui, point, -10.0);
        click_at(&mut ui, point);
        let (tree, _) = present(&mut ui).unwrap();
        assert_eq!(tree.get(tree.focus.unwrap()).unwrap().name, "Row 17");

        // Down lays out row 18 as selected. Before submission the app keeps that selection
        // or restores row 17, and removing rows above moves both out of view.
        key(&mut ui, VirtualKey::Down, false);
        assert_eq!(ui.component().selected, Some(18));
        if restore {
            ui.queue(Rows::Select(17));
        }
        ui.queue(Rows::Drop(10));
        ui.update();
        let (tree, events) = present(&mut ui).unwrap();
        let list = find(&tree, "rows").id;
        assert_eq!(tree.focus, Some(list));
        assert!(!events.contains(&AccessEvent::Focus(list)), "{events:?}");

        act(
            &mut ui,
            "rows",
            Action::Scroll(Axis::Vertical, Scroll::Percent(0.0)),
        );
        let (tree, events) = present(&mut ui).unwrap();
        let row = tree.focus.unwrap();
        let name = if restore { "Row 17" } else { "Row 18" };
        assert_eq!(tree.get(row).unwrap().name, name);
        assert_eq!(events.contains(&AccessEvent::Focus(row)), !restore);
        assert_eq!(events.contains(&AccessEvent::Selected(row)), !restore);
    }
}

struct Links {
    clicks: Vec<usize>,
    enabled: bool,
}

impl Component for Links {
    /// A link click, or `None` to disable the label.
    type Message = Option<usize>;

    fn update(&mut self, message: Option<usize>, _: &mut Context<Self>) {
        match message {
            Some(index) => self.clicks.push(index),
            None => self.enabled = false,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .padding(10.0)
            .child(
                label("Read the ")
                    .id("intro")
                    .enabled(self.enabled)
                    .span(span("docs").on_click(cx.message(Some(0))))
                    .span(" or ")
                    .span(span("FAQ").on_click(cx.message(Some(1)))),
            )
            .into()
    }
}

/// The harness does not hit-test points, read events, or send selection, expansion, and text
/// requests or requests for elements that are gone.
#[test]
fn links_take_only_focus_and_clicks() {
    let mut ui = new_ui(Links {
        clicks: Vec::new(),
        enabled: true,
    });
    ui.resize(MAIN, Vector2::new(300.0, 100.0));
    let tree = ui.access(MAIN).unwrap();

    let intro = find(&tree, "intro");
    let links: Vec<_> = intro.children.iter().map(|&i| &tree.nodes[i]).collect();
    let (docs, faq) = (links[0].id, links[1].id);
    let b = links[1].bounds;
    let middle = |r: Rect| Vector2::new((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
    assert_eq!(tree.hit(middle(b)), Some(faq));

    // Focus is reported on the link.
    send(&mut ui, Event::FocusIn);
    let (_, events) = present(&mut ui).unwrap();
    assert!(events.contains(&AccessEvent::Focus(docs)), "{events:?}");

    // Links only take focus and clicks; text requests on the label do nothing.
    let request = |ui: &mut Ui<Links>, id, action| send(ui, Event::Action { id, action });
    for action in [
        Action::Select,
        Action::Expand(true),
        Action::SetText("x".into()),
    ] {
        request(&mut ui, docs, action);
    }
    let label = find(&tree, "intro").id;
    request(&mut ui, label, Action::SetText("x".into()));
    request(&mut ui, label, Action::SelectText(0..2));
    request(&mut ui, label, Action::RevealText(0..2));
    assert!(ui.component().clicks.is_empty());
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(find(&tree, "intro").name, "Read the docs or FAQ");

    // A link that is gone ignores requests.
    request(&mut ui, link_id(label, 2), Action::Click);
    assert!(ui.component().clicks.is_empty());
}
#[derive(Default)]
struct Status {
    count: usize,
    error: bool,
}

impl Component for Status {
    type Message = usize;

    fn update(&mut self, count: usize, _: &mut Context<Self>) {
        self.count = count;
        self.error = count > 2;
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let mut content = column()
            .child(
                label(format!("{} results", self.count))
                    .id("results")
                    .live(Politeness::Polite),
            )
            .child(label(format!("{} items", self.count)).id("plain"));
        if self.error {
            content = content.child(label("Too many").id("error").live(Politeness::Assertive));
        }
        content.into()
    }
}

/// The harness reads no live regions or events.
#[test]
fn live_elements_announce_when_they_appear_and_when_their_name_changes() {
    let mut ui = new_ui(Status::default());
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    let tree = ui.access(MAIN).unwrap();
    assert_eq!(find(&tree, "results").live, Some(Politeness::Polite));
    assert_eq!(find(&tree, "plain").live, None);
    let live = |events: &[AccessEvent]| {
        events
            .iter()
            .filter_map(|event| match event {
                AccessEvent::Live(id) => Some(*id),
                _ => None,
            })
            .collect::<Vec<_>>()
    };

    ui.queue(1);
    ui.update();
    let (tree, events) = present(&mut ui).unwrap();
    let results = find(&tree, "results").id;
    assert_eq!(live(&events), [results]);
    // The new name is reported before the announcement that reads it.
    let name = events.iter().position(|e| *e == AccessEvent::Name(results));
    let announce = events.iter().position(|e| *e == AccessEvent::Live(results));
    assert!(name < announce);

    ui.queue(1);
    ui.update();
    let (_, events) = present(&mut ui).unwrap();
    assert!(live(&events).is_empty());

    ui.queue(3);
    ui.update();
    let (tree, events) = present(&mut ui).unwrap();
    let error = find(&tree, "error");
    assert_eq!(error.live, Some(Politeness::Assertive));
    assert_eq!(live(&events), [results, error.id]);
}

#[test]
fn a_state_change_reports_only_the_state_that_changed() {
    let mut ui = fixed(|flag| {
        let value = if flag { 1.0 } else { 2.0 };
        column()
            .child(
                row()
                    .id("item")
                    .role(Role::Slider)
                    .toggled(Toggle::On)
                    .selected(true)
                    .range(RangeValue {
                        value,
                        min: 0.0,
                        max: 10.0,
                        small_change: 1.0,
                        large_change: 5.0,
                    }),
            )
            .into()
    });
    ui.access(MAIN).unwrap();
    ui.queue(false);
    ui.update();
    let (tree, events) = present(&mut ui).unwrap();
    assert_eq!(events, [AccessEvent::Range(find(&tree, "item").id)]);
}

/// UI Automation hears each property change once, from the value it last heard, and an item
/// selected again before clients heard it was deselected raises nothing.
#[cfg(feature = "accessibility")]
#[test]
fn clients_hear_a_property_change_from_the_value_they_last_heard() {
    let mut ui = fixed(|flag| {
        let toggle = if flag { Toggle::On } else { Toggle::Off };
        column()
            .child(
                row()
                    .id("item")
                    .role(Role::ListItem)
                    .toggled(toggle)
                    .selected(flag),
            )
            .into()
    });
    let heard = ui.access(MAIN).unwrap();
    let mut flip = |flag| {
        ui.queue(flag);
        ui.update();
        present(&mut ui).unwrap()
    };
    let (off, off_events) = flip(false);
    let (on, on_events) = flip(true);
    let id = find(&on, "item").id;
    let values = |notices: Vec<Notice>| {
        notices
            .into_iter()
            .map(|notice| match notice {
                Notice::Property(node, _, old, new) if node == id => (old, Some(new)),
                Notice::Event(node, _) if node == id => (None, None),
                notice => panic!("{notice:?}"),
            })
            .collect::<Vec<_>>()
    };

    // Each change carries the value clients last heard; there is none for a new element.
    assert_eq!(
        values(notices(&heard, &off, off_events.clone())),
        [
            (Some(Property::Int(1)), Some(Property::Int(0))),
            (Some(Property::Bool(true)), Some(Property::Bool(false))),
        ]
    );
    assert_eq!(
        values(notices(&AccessTree::default(), &off, off_events.clone())),
        [
            (None, Some(Property::Int(0))),
            (None, Some(Property::Bool(false)))
        ]
    );
    // Selecting again raises the property and ElementSelected, once however many frames
    // reported it.
    let reselected = [
        (Some(Property::Int(0)), Some(Property::Int(1))),
        (Some(Property::Bool(false)), Some(Property::Bool(true))),
        (None, None),
    ];
    assert_eq!(values(notices(&off, &on, on_events.clone())), reselected);
    let twice = [on_events.clone(), on_events.clone()].concat();
    assert_eq!(values(notices(&off, &on, twice)), reselected);
    // Back at what clients last heard, nothing is raised.
    let both = [off_events, on_events].concat();
    assert_eq!(values(notices(&heard, &on, both)), []);
}

#[test]
#[should_panic(expected = "more than 65,535 links")]
fn a_link_index_past_the_id_space_fails() {
    let label = NodeId(1);
    assert_eq!(split_link(link_id(label, 65_534)), Some((label, 65_534)));
    link_id(label, 65_535);
}
