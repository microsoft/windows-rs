use super::*;

struct Form {
    checked: bool,
    on: bool,
    value: f64,
    saves: usize,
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
        column()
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
            .child(rows)
            .into()
    }
}

fn form() -> Harness<Form> {
    Harness::new(Form {
        checked: false,
        on: true,
        value: 30.0,
        saves: 0,
        enabled: true,
        selected: None,
    })
    .size(300.0, 300.0)
}

/// Any element.
fn any() -> Query {
    Query::matching("any element", |_| true)
}

/// The role and name of each element directly inside the one `parent` matches.
fn children<C: Component>(harness: &Harness<C>, parent: Query) -> Vec<(Option<Role>, String)> {
    let parent = harness.find(parent);
    let key = |found: &Found| (found.role(), found.name().to_string(), found.bounds());
    let nested: Vec<_> = (harness
        .find_all(&any().inside(any().inside(&parent)))
        .iter())
    .map(key)
    .collect();
    (harness.find_all(&any().inside(&parent)).iter())
        .map(key)
        .filter(|found| !nested.contains(found))
        .map(|(role, name, _)| (role, name))
        .collect()
}

#[track_caller]
fn focused_id<C: Component>(harness: &Harness<C>) -> Option<String> {
    let focused = harness.focused().expect("nothing is focused");
    focused.automation_id().map(str::to_string)
}

#[test]
fn tooltips_are_help_or_names_and_controls_report_what_they_take() {
    let harness = form();
    assert!(harness.find(Query::id("save")).is_focusable());
    // Without text, the tooltip names the element; with text, it is the help.
    let search = harness.find(Query::id("search"));
    assert_eq!((search.name(), search.help_text()), ("Search", ""));
    let open = harness.find(Query::id("open"));
    assert_eq!((open.name(), open.help_text()), ("Open", "Opens a file"));
    assert!(harness.find(Query::id("volume")).is_settable());
    assert!(!harness.find(Query::id("status")).is_settable());
}

#[test]
fn roles_names_and_values_come_from_controls_and_content() {
    let harness = form();

    // A clickable stack is a button named by its text, without its icon; the labels inside it
    // are not exposed separately.
    let save = harness.find(Query::id("save"));
    assert_eq!(save.role(), Some(Role::Button));
    assert_eq!(save.name(), "Save draft");
    assert!(harness.find_all(&any().inside(&save)).is_empty());

    // Without text, the tooltip names the element.
    assert_eq!(harness.find(Query::id("search")).name(), "Search");
    assert_eq!(harness.find(Query::id("open")).name(), "Open");

    let check = harness.find(Query::id("check"));
    assert_eq!(
        (check.role(), check.toggled()),
        (Some(Role::CheckBox), Some(Toggle::Off))
    );
    assert_eq!(check.name(), "Remember me");
    let switch = harness.find(Query::id("switch"));
    assert_eq!(
        (switch.role(), switch.toggled()),
        (Some(Role::Switch), Some(Toggle::On))
    );

    // A declared name replaces the content name.
    let volume = harness.find(Query::id("volume"));
    assert_eq!(volume.name(), "Volume");
    assert_eq!(volume.role(), Some(Role::Slider));
    let range = volume.range().unwrap();
    assert_eq!((range.value, range.min, range.max), (30.0, 0.0, 100.0));

    let status = harness.find(Query::id("status"));
    assert_eq!(
        (status.role(), status.name()),
        (Some(Role::Text), "Saved 0")
    );

    // List rows are items of the list, and their labels are their content.
    let rows = harness.find(Query::id("rows"));
    assert_eq!(rows.role(), Some(Role::List));
    let item = |name: &str| (Some(Role::ListItem), name.to_string());
    assert_eq!(
        children(&harness, Query::id("rows")),
        [item("Row 0"), item("Row 1"), item("Row 2")]
    );
    let selected = Query::selected(false).inside(Query::id("rows"));
    assert_eq!(harness.find_all(&selected).len(), 3);
}

#[test]
fn a_focused_list_reports_focus_on_its_selected_row() {
    let mut harness = form();
    harness.focus(Query::id("rows"));
    // Without a selection, the list.
    assert_eq!(focused_id(&harness).as_deref(), Some("rows"));

    // Arrow keys move focus with the selection, as they do in WinUI's ListView.
    harness.key(VirtualKey::Down);
    assert_eq!(focused(&harness), "Row 0");
    harness.key(VirtualKey::Down);
    assert_eq!(focused(&harness), "Row 1");

    // Focusing a row selects it, since focus follows the selection.
    harness.focus(Query::name("Row 2"));
    assert_eq!(harness.component().selected, Some(2));
    assert_eq!(focused(&harness), "Row 2");

    // A selection seen while focus is elsewhere does not take focus.
    harness.focus(Query::id("open"));
    assert_eq!(focused_id(&harness).as_deref(), Some("open"));
}

#[test]
fn actions_go_through_the_same_paths_as_input() {
    let mut harness = form();
    harness.invoke(Query::id("check"));
    harness.invoke(Query::id("switch"));
    harness.set_value(Query::id("volume"), 55.0);
    {
        let form = harness.component();
        assert!(form.checked);
        assert!(!form.on);
        assert_eq!(form.value, 55.0);
    }

    // Elements that cannot take focus ignore requests for it.
    assert_eq!(focused_id(&harness).as_deref(), Some("save"));
    harness.focus(Query::id("status"));
    assert_eq!(focused_id(&harness).as_deref(), Some("save"));

    harness.focus(Query::id("open"));
    assert_eq!(focused_id(&harness).as_deref(), Some("open"));

    // Disabled elements ignore requests.
    harness.send(Change::Disable);
    harness.invoke(Query::id("save"));
    harness.focus(Query::id("save"));
    harness.set_value(Query::id("volume"), 10.0);
    assert_eq!(harness.component().saves, 0);
    assert_eq!(harness.component().value, 55.0);
    assert_eq!(focused_id(&harness).as_deref(), Some("open"));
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
        // In a column, so the list is 60 high; alone it would fill the window, which holds all
        // 30 rows.
        let list = cx
            .list(self.count, 20.0, |long: &Self, index, _| {
                let item = long.first + index;
                label(format!("Row {item}")).key(item as u64).into()
            })
            .id("rows")
            .height(Length::Fixed(60.0))
            .selected(self.selected)
            .on_select(cx.callback(Rows::Select));
        column().child(list).into()
    }
}

fn long(selected: Option<usize>) -> Harness<Long> {
    Harness::new(Long {
        first: 0,
        count: 30,
        selected,
    })
}

/// Reactor #5615: focusing a list whose selected row is out of view, as the window's first Tab
/// stop, scrolls to the row and puts focus on it, as WinUI's ListView does.
#[test]
fn focusing_a_list_shows_its_selected_row() {
    let harness = long(Some(29));
    assert_eq!(focused(&harness), "Row 29");

    // An index past the rows selects nothing, so the list stays at its top.
    let harness = long(Some(30));
    harness.find(Query::name("Row 0"));
}

#[test]
fn items_report_their_position_in_the_set() {
    // A list's rows are positioned by the list, from one.
    let harness = long(None);
    assert_eq!(harness.find(Query::name("Row 1")).position(), Some((2, 30)));

    // Items an application lays out declare it, as a virtualized grid's tiles would.
    let harness = flag(|_| {
        column()
            .role(Role::List)
            .children((0..3).map(|index| {
                column()
                    .name(format!("Item {index}"))
                    .role(Role::ListItem)
                    .position_in_set(index + 10, 100)
            }))
            .into()
    });
    assert_eq!(
        harness.find(Query::name("Item 2")).position(),
        Some((13, 100))
    );
    assert_eq!(harness.find(Query::role(Role::List)).position(), None);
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
    let harness = Harness::new(People).size(300.0, 300.0);
    let row = harness.find(Query::role(Role::ListItem).and(Query::selected(false)));
    assert_eq!(row.name(), "Alice 2 unread");
}

#[test]
fn rows_built_selected_stay_selected() {
    let mut harness = long(None);
    assert_eq!(focused_id(&harness).as_deref(), Some("rows"));
    let role = |harness: &Harness<Long>, name: &str| {
        harness
            .try_find(Query::name(name))
            .map(|row| (row.role(), row.selected()))
    };

    // End selects a row that is built only once the list scrolls to it.
    harness.key(VirtualKey::End);
    assert_eq!(
        role(&harness, "Row 29"),
        Some((Some(Role::ListItem), Some(true)))
    );
    assert_eq!(focused(&harness), "Row 29");

    // Scrolled away and back, the row is built again, still selected. Focus is on the list while
    // the row is not built.
    harness.wheel(Query::id("rows"), 10.0);
    assert_eq!(role(&harness, "Row 29"), None);
    assert_eq!(focused_id(&harness).as_deref(), Some("rows"));
    harness.wheel(Query::id("rows"), -10.0);
    assert_eq!(
        role(&harness, "Row 29"),
        Some((Some(Role::ListItem), Some(true)))
    );
    assert_eq!(focused(&harness), "Row 29");

    // Removing the rows above it moves it into view at another index, and it is still the
    // selected item.
    harness.wheel(Query::id("rows"), 10.0);
    harness.send(Rows::Drop(27));
    assert_eq!(
        role(&harness, "Row 29"),
        Some((Some(Role::ListItem), Some(true)))
    );

    // Another item at the same index is selected.
    harness.send(Rows::Shift);
    assert_eq!(
        role(&harness, "Row 30"),
        Some((Some(Role::ListItem), Some(true)))
    );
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
fn accessibility_focus_cannot_enter_a_clipped_list_or_link() {
    let mut ui = app(|cx| {
        column()
            .clip_overflow()
            .child(sized("visible", 80.0, 40.0).on_click(cx.message(1)))
            .child(
                cx.list(1, 20.0, |_, _, _| label("row").into())
                    .height(Length::Fixed(20.0))
                    .on_select(cx.callback(|_| 2)),
            )
            .child(label("Read ").span(span("link").on_click(cx.message(3))))
            .into()
    })
    .size(100.0, 40.0);
    for name in ["link", "row"] {
        let target = ui.find(Query::name(name));
        assert!(!target.is_visible());
        ui.focus(Query::name(name));
        assert_eq!(focused(&ui), "visible");
        assert!(ui.component().clicks.is_empty());
        assert!(!target.is_focusable());
    }
}

#[test]
fn links_are_elements_of_their_label() {
    let mut harness = Harness::new(Links {
        clicks: Vec::new(),
        enabled: true,
    })
    .size(300.0, 100.0);

    // The label is read as a whole; its links are children.
    let intro = harness.find(Query::id("intro"));
    assert_eq!(
        (intro.role(), intro.name()),
        (Some(Role::Text), "Read the docs or FAQ")
    );
    let link = |name: &str| (Some(Role::Link), name.to_string());
    assert_eq!(
        children(&harness, Query::id("intro")),
        [link("docs"), link("FAQ")]
    );
    let (a, b) = (
        harness.find(Query::name("docs")).bounds(),
        harness.find(Query::name("FAQ")).bounds(),
    );
    let outer = intro.bounds();
    let inside = |r: Rect| r.top >= outer.top && r.bottom <= outer.bottom;
    assert!(a.left > outer.left && a.right < b.left && b.right <= outer.right);
    assert!(inside(a) && inside(b), "{a:?} {b:?} {outer:?}");

    // Links take focus instead of their label.
    assert!(!intro.is_focusable());
    assert!(harness.find(Query::name("docs")).is_focusable());
    assert!(harness.find(Query::name("FAQ")).is_focusable());

    // The first Tab stop is the first link.
    assert_eq!(focused(&harness), "docs");
    assert_eq!(harness.focused().unwrap().role(), Some(Role::Link));

    // Requests reach the link they name, and focus moves to it.
    harness.focus(Query::name("FAQ"));
    assert_eq!(focused(&harness), "FAQ");
    harness.key(Shortcut::new(VirtualKey::Tab).shift());
    assert_eq!(focused(&harness), "docs");
    harness.invoke(Query::name("FAQ"));
    harness.invoke(Query::name("docs"));
    assert_eq!(harness.component().clicks, [1, 0]);

    // A link in a disabled label ignores requests.
    harness.send(None);
    harness.invoke(Query::name("FAQ"));
    harness.focus(Query::name("FAQ"));
    assert_eq!(harness.component().clicks, [1, 0]);
    assert!(!harness.find(Query::name("FAQ")).is_focused());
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
                    .role(Role::Slider)
                    .range(stars)
                    .on_set_value(cx.callback(Tweak::Stars))
                    .children((0..5).map(|_| icon('\u{E734}'))),
            )
            .child(
                row()
                    .id("count")
                    .name("Count")
                    .role(Role::Spinner)
                    .range(stars)
                    .child(text_field("4").id("count-text")),
            )
            .child(
                row()
                    .id("pin")
                    .role(Role::Switch)
                    .toggled(self.pinned)
                    .on_click(cx.message(Tweak::Pin))
                    .child(label("Pin")),
            )
            .child(details)
            .into()
    }
}

#[test]
fn application_controls_get_patterns_from_roles_and_hooks() {
    let mut harness = Harness::new(Custom::default()).size(300.0, 300.0);
    let slider = |harness: &Harness<Custom>| harness.find(Query::id("rating")).range().unwrap();
    let rating = harness.find(Query::id("rating"));
    assert_eq!(rating.name(), "Rating");
    assert!(rating.is_settable() && rating.is_focusable());
    assert_eq!(slider(&harness).max, 5.0);
    // A spinner shows the field it is edited with, as WinUI's NumberBox does.
    let fields = children(&harness, Query::id("count"));
    let field = harness.find(Query::id("count-text"));
    assert_eq!(fields, [(field.role(), field.name().to_string())]);
    let pin = harness.find(Query::id("pin"));
    assert_eq!(
        (pin.role(), pin.toggled()),
        (Some(Role::Switch), Some(Toggle::Off))
    );
    let details = harness.find(Query::id("details"));
    assert_eq!(
        (details.role(), details.expanded()),
        (Some(Role::Button), Some(false))
    );

    harness.set_value(Query::id("rating"), 3.6);
    harness.invoke(Query::id("pin"));
    harness.invoke(Query::id("details"));
    {
        let custom = harness.component();
        assert_eq!(
            (custom.stars, custom.pinned, custom.open),
            (4.0, true, true)
        );
    }

    assert_eq!(slider(&harness).value, 4.0);
    let pin = harness.find(Query::id("pin")).toggled();
    assert_eq!(pin, Some(Toggle::On));
    assert_eq!(harness.find(Query::id("details")).expanded(), Some(true));
    harness.find(Query::id("more"));

    // Expanding what is already shown does nothing, as for the crate's expander.
    harness.expand(Query::id("details"), true);
    assert!(harness.component().open);
    assert_eq!(harness.find(Query::id("details")).expanded(), Some(true));
}
