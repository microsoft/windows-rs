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
fn roles_names_and_values_come_from_controls_and_content() {
    let mut ui = form();
    let tree = ui.access(MAIN).unwrap();

    // A clickable stack is a button named by its text, without its icon; the labels inside it
    // are not exposed separately.
    let save = find(&tree, "save");
    assert_eq!(save.role, Some(Role::Button));
    assert_eq!(save.name, "Save draft");
    assert!(save.children.is_empty());
    assert!(save.focusable);

    // Without text, the tooltip names the element; with text, it is the help.
    let search = find(&tree, "search");
    assert_eq!((search.name.as_str(), search.help.as_str()), ("Search", ""));
    let open = find(&tree, "open");
    assert_eq!(
        (open.name.as_str(), open.help.as_str()),
        ("Open", "Opens a file")
    );

    assert_eq!(find(&tree, "check").role, Some(Role::CheckBox(false)));
    assert_eq!(find(&tree, "check").name, "Remember me");
    assert_eq!(find(&tree, "switch").role, Some(Role::Switch(true)));

    // A declared name replaces the content name, and the slider accepts values.
    let volume = find(&tree, "volume");
    assert_eq!(volume.name, "Volume");
    let Some(Role::Slider(range)) = volume.role else {
        panic!("{:?}", volume.role);
    };
    assert_eq!((range.value, range.min, range.max), (30.0, 0.0, 100.0));
    assert!(volume.settable);

    let status = find(&tree, "status");
    assert_eq!(
        (status.role, status.name.as_str()),
        (Some(Role::Text), "Saved 0")
    );

    // List rows are items of the list, and their labels are their content.
    let rows = find(&tree, "rows");
    assert_eq!(rows.role, Some(Role::List));
    let items: Vec<_> = rows
        .children
        .iter()
        .map(|&index| (tree.nodes[index].role, tree.nodes[index].name.as_str()))
        .collect();
    assert_eq!(
        items,
        [
            (Some(Role::ListItem(false)), "Row 0"),
            (Some(Role::ListItem(false)), "Row 1"),
            (Some(Role::ListItem(false)), "Row 2"),
        ]
    );
}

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
    assert_eq!(events, [AccessEvent::State(find(&tree, "check").id)]);
}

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

#[test]
fn a_focused_list_reports_focus_on_its_selected_row() {
    let mut ui = form();
    ui.access(MAIN).unwrap();
    send(&mut ui, Event::FocusIn);
    act(&mut ui, "rows", Action::Focus);
    let (tree, _) = present(&mut ui).unwrap();
    let rows = find(&tree, "rows");
    assert_eq!(tree.focus, Some(rows.id), "without a selection, the list");
    assert!(
        rows.children
            .iter()
            .all(|&index| tree.nodes[index].focusable)
    );

    // Arrow keys move focus with the selection, as they do in WinUI's ListView.
    key(&mut ui, VirtualKey::Down, false);
    let (tree, events) = present(&mut ui).unwrap();
    let first = tree.nodes[find(&tree, "rows").children[0]].id;
    assert_eq!(tree.focus, Some(first));
    assert_eq!(events.first(), Some(&AccessEvent::Focus(first)));
    key(&mut ui, VirtualKey::Down, false);
    let (tree, events) = present(&mut ui).unwrap();
    let second = tree.nodes[find(&tree, "rows").children[1]].id;
    assert_eq!(tree.focus, Some(second));
    assert_eq!(events.first(), Some(&AccessEvent::Focus(second)));

    // Focusing a row selects it, since focus follows the selection.
    let third = tree.nodes[find(&tree, "rows").children[2]].id;
    send(
        &mut ui,
        Event::Action {
            id: third,
            action: Action::Focus,
        },
    );
    assert_eq!(ui.component().selected, Some(2));
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(tree.focus, Some(third));

    // A selection seen while focus is elsewhere does not take focus.
    act(&mut ui, "open", Action::Focus);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(tree.focus, Some(find(&tree, "open").id));
}

fn center(tree: &AccessTree, id: &str) -> Vector2 {
    let bounds = find(tree, id).bounds;
    Vector2::new(
        (bounds.left + bounds.right) / 2.0,
        (bounds.top + bounds.bottom) / 2.0,
    )
}

#[test]
fn actions_go_through_the_same_paths_as_input() {
    let mut ui = form();
    ui.access(MAIN).unwrap();

    act(&mut ui, "check", Action::Click);
    act(&mut ui, "switch", Action::Click);
    act(&mut ui, "volume", Action::SetValue(55.0));
    assert!(ui.component().checked);
    assert!(!ui.component().on);
    assert_eq!(ui.component().value, 55.0);

    // Selecting a row selects it in its list.
    present(&mut ui);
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
    assert_eq!(
        tree.nodes[rows.children[1]].role,
        Some(Role::ListItem(true))
    );
    assert_eq!(
        tree.nodes[rows.children[0]].role,
        Some(Role::ListItem(false))
    );
    // Rows of a list without an invoke handler do not open.
    assert!(!tree.nodes[rows.children[0]].invokable);

    // Elements that cannot take focus ignore requests for it.
    send(&mut ui, Event::FocusIn);
    let (tree, _) = present(&mut ui).unwrap();
    let first = tree.focus;
    act(&mut ui, "status", Action::Focus);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(tree.focus, first);

    act(&mut ui, "open", Action::Focus);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(tree.focus, Some(find(&tree, "open").id));

    // Disabled and removed elements ignore requests.
    ui.queue(Change::Disable);
    ui.update();
    present(&mut ui);
    act(&mut ui, "save", Action::Click);
    act(&mut ui, "save", Action::Focus);
    act(&mut ui, "volume", Action::SetValue(10.0));
    assert_eq!(ui.component().saves, 0);
    assert_eq!(ui.component().value, 55.0);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(tree.focus, Some(find(&tree, "open").id));
    send(
        &mut ui,
        Event::Action {
            id: NodeId(u64::MAX),
            action: Action::Click,
        },
    );
    assert_eq!(ui.component().saves, 0);
}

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
            AccessEvent::State(small),
            AccessEvent::State(medium),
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
/// stop or by assistive technology, scrolls to the row and reports focus on it, as WinUI's
/// ListView does.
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

    // An index past the rows selects nothing, so the list stays at its top.
    let mut ui = long(30);
    send(&mut ui, Event::FocusIn);
    let (tree, _) = present(&mut ui).unwrap();
    assert!(tree.nodes.iter().any(|node| node.name == "Row 0"));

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

/// Reactor #5615: a row built from stacks is named by its text, so a screen reader reads more
/// than its position.
#[test]
fn rows_of_stacks_are_named_by_their_text() {
    struct People;
    impl Component for People {
        type Message = ();
        fn update(&mut self, _: (), _: &mut Context<Self>) {}
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            cx.list(1, 40.0, |_: &Self, _, _| {
                row()
                    .child(column().child(label("Alice")).child(label("2 unread")))
                    .into()
            })
            .height(Length::Fixed(60.0))
            .into()
        }
    }
    let mut ui = new_ui(People);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    let tree = ui.access(MAIN).unwrap();
    let row = tree
        .nodes
        .iter()
        .find(|node| node.role == Some(Role::ListItem(false)))
        .unwrap();
    assert_eq!(row.name, "Alice 2 unread");
}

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
            .map(|node| (node.id, node.role))
    };

    // End selects a row that is built only once the list scrolls to it.
    key(&mut ui, VirtualKey::End, false);
    let (tree, events) = present(&mut ui).unwrap();
    let (last, role) = row(&tree, "Row 29").unwrap();
    assert_eq!(role, Some(Role::ListItem(true)));
    assert!(events.contains(&AccessEvent::State(last)), "{events:?}");
    assert_eq!(tree.focus, Some(last));

    // Scrolled away and back, the row is built again, still selected but not newly selected.
    // Focus is reported on the list while the row is not built, but scrolling moves no focus, so
    // a screen reader announces nothing.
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
    let (last, role) = row(&tree, "Row 29").unwrap();
    assert_eq!(role, Some(Role::ListItem(true)));
    assert!(!events.contains(&AccessEvent::State(last)), "{events:?}");
    assert_eq!(tree.focus, Some(last));
    assert!(!events.contains(&AccessEvent::Focus(last)), "{events:?}");

    // Removing the rows above it moves it into view at another index, and it is still the
    // selected item.
    wheel_at(&mut ui, point, 30.0);
    ui.queue(Rows::Drop(27));
    ui.update();
    let (tree, events) = present(&mut ui).unwrap();
    let (last, role) = row(&tree, "Row 29").unwrap();
    assert_eq!(role, Some(Role::ListItem(true)));
    assert!(!events.contains(&AccessEvent::State(last)), "{events:?}");

    // Another item at the same index is a new selection.
    ui.queue(Rows::Shift);
    ui.update();
    let (tree, events) = present(&mut ui).unwrap();
    let (next, role) = row(&tree, "Row 30").unwrap();
    assert_eq!(role, Some(Role::ListItem(true)));
    assert!(events.contains(&AccessEvent::State(next)), "{events:?}");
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

#[test]
fn links_are_elements_of_their_label() {
    let mut ui = new_ui(Links {
        clicks: Vec::new(),
        enabled: true,
    });
    ui.resize(MAIN, Vector2::new(300.0, 100.0));
    let tree = ui.access(MAIN).unwrap();

    // The label is read as a whole; its links are children that take focus instead of it.
    let intro = find(&tree, "intro");
    assert_eq!(
        (intro.role, intro.name.as_str(), intro.focusable),
        (Some(Role::Text), "Read the docs or FAQ", false)
    );
    let links: Vec<_> = intro.children.iter().map(|&i| &tree.nodes[i]).collect();
    let names: Vec<_> = links
        .iter()
        .map(|link| (link.role, link.name.as_str(), link.focusable))
        .collect();
    assert_eq!(
        names,
        [
            (Some(Role::Link), "docs", true),
            (Some(Role::Link), "FAQ", true)
        ]
    );
    let (docs, faq) = (links[0].id, links[1].id);
    let (a, b) = (links[0].bounds, links[1].bounds);
    let inside = |r: Rect| r.top >= intro.bounds.top && r.bottom <= intro.bounds.bottom;
    assert!(a.left > intro.bounds.left && a.right < b.left && b.right <= intro.bounds.right);
    assert!(inside(a) && inside(b), "{a:?} {b:?} {:?}", intro.bounds);
    let middle = |r: Rect| Vector2::new((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
    assert_eq!(tree.hit(middle(b)), Some(faq));

    // Tab reaches each link in turn, and focus is reported on the link.
    send(&mut ui, Event::FocusIn);
    let (tree, events) = present(&mut ui).unwrap();
    assert_eq!(tree.focus, Some(docs));
    assert!(events.contains(&AccessEvent::Focus(docs)), "{events:?}");

    // Requests reach the link they name, and focus moves to it.
    let request = |ui: &mut Ui<Links>, id, action| send(ui, Event::Action { id, action });
    request(&mut ui, faq, Action::Focus);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(tree.focus, Some(faq));
    key(&mut ui, VirtualKey::Tab, true);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(tree.focus, Some(docs));
    request(&mut ui, faq, Action::Click);
    request(&mut ui, docs, Action::Click);
    assert_eq!(ui.component().clicks, [1, 0]);

    // Links only take focus and clicks; text requests on the label do nothing.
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
    assert_eq!(ui.component().clicks, [1, 0]);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(find(&tree, "intro").name, "Read the docs or FAQ");

    // A link that is gone, or in a disabled label, ignores requests.
    request(&mut ui, link_id(label, 2), Action::Click);
    ui.queue(None);
    ui.update();
    request(&mut ui, faq, Action::Click);
    request(&mut ui, faq, Action::Focus);
    assert_eq!(ui.component().clicks, [1, 0]);
    let (tree, _) = present(&mut ui).unwrap();
    assert_ne!(tree.focus, Some(faq));
}

/// Controls an application builds from stacks and the access builders, as the crate's own
/// controls are built.
#[derive(Default)]
struct Custom {
    stars: f64,
    pinned: bool,
    open: bool,
}

#[derive(Clone)]
enum Tweak {
    Stars(f64),
    Pin,
    Open,
}

impl Component for Custom {
    type Message = Tweak;

    fn update(&mut self, tweak: Tweak, _: &mut Context<Self>) {
        match tweak {
            Tweak::Stars(stars) => self.stars = stars.round().clamp(0.0, 5.0),
            Tweak::Pin => self.pinned = !self.pinned,
            Tweak::Open => self.open = !self.open,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let stars = RangeValue {
            value: self.stars,
            min: 0.0,
            max: 5.0,
            small_change: 1.0,
            large_change: 1.0,
        };
        let mut details = column().child(
            row()
                .id("details")
                .expanded(self.open)
                .on_click(cx.message(Tweak::Open))
                .child(label("Details")),
        );
        if self.open {
            details = details.child(label("More").id("more"));
        }
        column()
            .child(
                row()
                    .id("rating")
                    .name("Rating")
                    .focusable(true)
                    .role(Role::Slider(stars))
                    .on_set_value(cx.callback(Tweak::Stars))
                    .children((0..5).map(|_| icon('\u{E734}'))),
            )
            .child(
                row()
                    .id("count")
                    .name("Count")
                    .role(Role::Spinner(stars))
                    .child(text_field("4").id("count-text")),
            )
            .child(
                row()
                    .id("pin")
                    .role(Role::Switch(self.pinned))
                    .on_click(cx.message(Tweak::Pin))
                    .child(label("Pin")),
            )
            .child(details)
            .into()
    }
}

#[test]
fn application_controls_get_patterns_from_roles_and_hooks() {
    let mut ui = new_ui(Custom::default());
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    let tree = ui.access(MAIN).unwrap();
    let rating = find(&tree, "rating");
    assert_eq!(rating.name, "Rating");
    assert!(rating.settable && rating.focusable);
    assert!(matches!(rating.role, Some(Role::Slider(range)) if range.max == 5.0));
    // A spinner shows the field it is edited with, as WinUI's NumberBox does.
    let count = find(&tree, "count-text").parent.map(|i| tree.nodes[i].id);
    assert_eq!(count, Some(find(&tree, "count").id));
    assert_eq!(find(&tree, "pin").role, Some(Role::Switch(false)));
    let details = find(&tree, "details");
    assert_eq!(
        (details.role, details.expanded),
        (Some(Role::Button), Some(false))
    );

    let act = |ui: &mut Ui<Custom>, id: &str, action: Action| {
        let id = find(&ui.access(MAIN).unwrap(), id).id;
        send(ui, Event::Action { id, action });
    };
    act(&mut ui, "rating", Action::SetValue(3.6));
    act(&mut ui, "pin", Action::Click);
    act(&mut ui, "details", Action::Expand(true));
    // Expanding what is already shown does nothing, as for the crate's expander.
    act(&mut ui, "details", Action::Expand(true));
    let custom = ui.component();
    assert_eq!(
        (custom.stars, custom.pinned, custom.open),
        (4.0, true, true)
    );

    let (tree, _) = present(&mut ui).unwrap();
    assert!(matches!(find(&tree, "rating").role, Some(Role::Slider(range)) if range.value == 4.0));
    assert_eq!(find(&tree, "pin").role, Some(Role::Switch(true)));
    assert_eq!(find(&tree, "details").expanded, Some(true));
    find(&tree, "more");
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
