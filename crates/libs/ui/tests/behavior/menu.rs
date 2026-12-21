use super::*;

/// A context region named Area, 240 by 100, with the button Inside at its top-left, then the
/// button Outside, then the File menu button.
fn view(cx: &mut ViewContext<App>) -> Element {
    let area = column()
        .name("Area")
        .width(Length::Fixed(240.0))
        .height(Length::Fixed(100.0))
        .child(
            button("Inside")
                .id("inside")
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(40.0))
                .on_click(cx.message(5)),
        );
    let items = [
        menu_item("Cut").shortcut("Ctrl+X").on_click(cx.message(1)),
        menu_item("Copy").enabled(false).on_click(cx.message(2)),
        menu_separator(),
        menu_item("Wrap").checked(true).on_click(cx.message(3)),
    ];
    column()
        .align(Align::Start)
        .child(context_menu(area, items))
        .child(
            button("Outside")
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(40.0))
                .on_click(cx.message(9)),
        )
        .child(menu(
            button("File")
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(40.0)),
            [menu_item("New").on_click(cx.message(4))],
        ))
        .into()
}

fn center(rect: Rect) -> (f32, f32) {
    (
        (rect.left + rect.right) / 2.0,
        (rect.top + rect.bottom) / 2.0,
    )
}

#[test]
fn context_requests_open_the_menu_at_the_pointer() {
    let mut harness = app(view);
    // Over the empty space of the region as well as over the button inside it.
    let area = harness.find(Query::name("Area")).bounds();
    let inside = harness.find(Query::name("Inside")).bounds();
    assert!(center(area).0 > inside.right);
    harness.right_click(Query::name("Area"));
    assert_eq!(menus(&harness).len(), 1);
    let bounds = top_menu(&harness);
    assert_eq!((bounds.left, bounds.top), center(area));
    assert_eq!(focused(&harness), "Cut");

    // A request outside the open menu only closes it, as a press does.
    harness.right_click(Query::name("Inside"));
    assert!(menus(&harness).is_empty());
    harness.right_click(Query::name("Inside"));
    let bounds = top_menu(&harness);
    assert_eq!((bounds.left, bounds.top), center(inside));
}

#[test]
fn context_requests_over_a_list_select_the_row_first() {
    let mut harness = app(|cx| {
        let rows = cx
            .list(5, 30.0, |_: &App, index, _| {
                label(format!("Row {index}")).into()
            })
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(150.0))
            .on_select(cx.callback(|index: usize| 100 + index as u32));
        column()
            .align(Align::Start)
            .child(context_menu(
                rows,
                [menu_item("End task").on_click(cx.message(1))],
            ))
            .into()
    });
    harness.right_click(Query::name("Row 2"));
    assert_eq!(harness.component().clicks, [102]);
    assert_eq!(menus(&harness).len(), 1);

    // The keyboard request acts on the selection and does not select again.
    harness.key(VirtualKey::Escape);
    harness.key(shift_f10());
    assert_eq!(harness.component().clicks, [102]);
    assert_eq!(menus(&harness).len(), 1);
}

#[test]
fn context_requests_over_a_row_region_select_the_row_first() {
    let mut harness = app(|cx| {
        cx.list(5, 30.0, |_: &App, index, cx| {
            context_menu(
                label(format!("Row {index}")),
                [menu_item("Open").on_click(cx.message(1))],
            )
            .into()
        })
        .width(Length::Fixed(200.0))
        .height(Length::Fixed(150.0))
        .on_select(cx.callback(|index: usize| 100 + index as u32))
        .into()
    });
    harness.right_click(Query::name("Row 2").and(Query::role(Role::Text)));
    assert_eq!(harness.component().clicks, [102]);
    assert_eq!(menus(&harness).len(), 1);
}

#[test]
fn context_requests_outside_the_region_open_nothing() {
    let mut harness = app(view);
    harness.right_click(Query::name("Outside"));
    assert!(menus(&harness).is_empty());
}

// As WM_CONTEXTMENU goes to the window under the pointer and then its parents, a request over an
// element drawn on top of a region, but not inside it, does not open the region's menu.
#[test]
fn context_requests_over_an_element_on_top_of_a_region_open_nothing() {
    let mut harness = app(|cx| {
        let area = column()
            .name("Area")
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(100.0));
        grid()
            .columns([Length::Auto])
            .rows([Length::Auto])
            .cell(0, 0, context_menu(area, [menu_item("Cut")]))
            .cell(
                0,
                0,
                button("Over")
                    .width(Length::Fixed(80.0))
                    .height(Length::Fixed(40.0))
                    .on_click(cx.message(5)),
            )
            .into()
    });
    let (area, over) = (
        harness.find(Query::name("Area")).bounds(),
        harness.find(Query::name("Over")).bounds(),
    );
    assert!(
        area.left <= over.left && over.right <= area.right,
        "{area:?} {over:?}"
    );
    harness.right_click(Query::name("Over"));
    assert!(menus(&harness).is_empty());
    harness.click(Query::name("Over"));
    assert_eq!(harness.component().clicks, [5]);
}

#[test]
fn invoking_the_region_does_not_open_its_menu() {
    let mut harness = app(view);
    harness.click(Query::name("Inside"));
    assert_eq!(harness.component().clicks, [5]);
    assert!(menus(&harness).is_empty());
}

#[test]
fn key_requests_open_the_menu_below_the_focused_element() {
    let mut harness = app(view);
    assert_eq!(focused(&harness), "Inside");
    harness.key(shift_f10());
    assert_eq!(menus(&harness).len(), 1);
    let inside = harness.find(Query::name("Inside")).bounds();
    let bounds = top_menu(&harness);
    assert_eq!((bounds.left, bounds.top), (inside.left, inside.bottom));

    // Focus moves past the disabled item and the separator; Escape returns it.
    harness.key(VirtualKey::Down);
    assert_eq!(focused(&harness), "Wrap");
    harness.key(VirtualKey::Escape);
    assert!(menus(&harness).is_empty());
    assert_eq!(focused(&harness), "Inside");

    // A request with focus outside any region opens nothing.
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Outside");
    harness.key(shift_f10());
    assert!(menus(&harness).is_empty());
}

#[test]
fn choosing_an_item_closes_the_menu() {
    let mut harness = app(view);
    harness.right_click(Query::name("Inside"));
    harness.click(Query::name("Copy"));
    assert_eq!(harness.component().clicks, [] as [u32; 0]);
    assert_eq!(menus(&harness).len(), 1);

    harness.key(VirtualKey::Enter);
    assert_eq!(harness.component().clicks, [1]);
    assert!(menus(&harness).is_empty());
}

#[test]
fn disabled_regions_take_no_context_requests() {
    let mut harness = app(|cx| {
        context_menu(
            column()
                .name("Area")
                .width(Length::Fixed(200.0))
                .height(Length::Fixed(100.0))
                .child(button("Inside").on_click(cx.message(5))),
            [menu_item("Cut")],
        )
        .enabled(false)
        .into()
    });
    harness.right_click(Query::name("Area"));
    harness.right_click(Query::name("Inside"));
    harness.key(shift_f10());
    assert!(menus(&harness).is_empty());
}

#[test]
fn menu_buttons_open_their_menu_below() {
    let mut harness = app(view);
    harness.click(Query::name("File"));
    assert_eq!(menus(&harness).len(), 1);
    let file = harness.find(Query::name("File")).bounds();
    assert_eq!(top_menu(&harness).top, file.bottom + GAP);
    harness.key(VirtualKey::Enter);
    assert_eq!(harness.component().clicks, [4]);
}

#[test]
fn menus_expose_their_items() {
    let mut harness = app(view);
    harness.right_click(Query::name("Inside"));
    // The region's content does not report the menu as something it expands.
    assert_eq!(harness.find(Query::name("Inside")).expanded(), None);
    let all = Query::matching("any element", |_| true);
    let items: Vec<_> = harness
        .find_all(&all.inside(Query::role(Role::Menu)))
        .iter()
        .map(|item| (item.role(), item.name().to_string(), item.toggled()))
        .collect();
    assert_eq!(
        items,
        [
            (Some(Role::MenuItem), "Cut".to_string(), None),
            (Some(Role::MenuItem), "Copy".to_string(), None),
            (Some(Role::Separator), String::new(), None),
            (Some(Role::MenuItem), "Wrap".to_string(), Some(Toggle::On)),
        ]
    );
}

#[test]
fn requests_from_an_open_popup_do_not_reach_regions_beneath_it() {
    let mut harness = app(|cx| {
        let file = menu(button("File"), [menu_item("New").on_click(cx.message(4))]);
        context_menu(
            column()
                .width(Length::Fixed(200.0))
                .height(Length::Fixed(100.0))
                .child(file),
            [menu_item("Cut")],
        )
        .into()
    });
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Enter);
    assert_eq!(focused(&harness), "New");
    harness.key(shift_f10());
    assert_eq!(menus(&harness).len(), 1);
    assert_eq!(focused(&harness), "New");
    harness.right_click(Query::name("New"));
    assert_eq!(menus(&harness).len(), 1);
    assert_eq!(focused(&harness), "New");

    // Closed, the menu button is in the region.
    harness.key(VirtualKey::Escape);
    harness.key(shift_f10());
    assert_eq!(menus(&harness).len(), 1);
    assert_eq!(focused(&harness), "Cut");
}

/// A File menu button at the start or end of the window, whose first item opens a submenu.
fn submenus(cx: &mut ViewContext<App>, align: Align) -> Element {
    let recent = menu_item("Recent").submenu([
        menu_item("One").on_click(cx.message(1)),
        menu_item("Two").on_click(cx.message(2)),
    ]);
    let file = menu(
        button("File")
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(40.0)),
        [recent, menu_item("Exit").on_click(cx.message(3))],
    );
    column().align(align).child(file).into()
}

#[track_caller]
fn open_file_menu(harness: &mut Harness<App>) {
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(harness), "File");
    // Right opens only popups placed beside their anchor.
    harness.key(VirtualKey::Right);
    assert!(menus(harness).is_empty());
    harness.key(VirtualKey::Enter);
    assert_eq!(focused(harness), "Recent");
}

#[test]
fn submenus_open_beside_their_item_with_right_and_close_with_left() {
    let mut harness = app(|cx| submenus(cx, Align::Start));
    open_file_menu(&mut harness);
    assert_eq!(harness.find(Query::name("Recent")).expanded(), Some(false));

    harness.key(VirtualKey::Right);
    assert_eq!(menus(&harness).len(), 2);
    assert_eq!(focused(&harness), "One");
    let recent = harness.find(Query::name("Recent"));
    assert_eq!(recent.expanded(), Some(true));
    let item = recent.bounds();
    let bounds = top_menu(&harness);
    assert_eq!((bounds.left, bounds.top), (item.right + GAP, item.top));

    // Right does nothing more in the submenu; Left closes only it and returns focus.
    harness.key(VirtualKey::Right);
    assert_eq!(menus(&harness).len(), 2);
    harness.key(VirtualKey::Left);
    assert_eq!(menus(&harness).len(), 1);
    assert_eq!(focused(&harness), "Recent");

    // Left in the top-level menu does not close it.
    harness.key(VirtualKey::Left);
    assert_eq!(menus(&harness).len(), 1);

    // Escape also closes only the submenu.
    harness.key(VirtualKey::Enter);
    assert_eq!(menus(&harness).len(), 2);
    harness.key(VirtualKey::Escape);
    assert_eq!(menus(&harness).len(), 1);
    assert_eq!(focused(&harness), "Recent");

    // Choosing a submenu item closes every menu.
    harness.key(VirtualKey::Right);
    harness.key(VirtualKey::Enter);
    assert_eq!(harness.component().clicks, [1]);
    assert!(menus(&harness).is_empty());
}

#[test]
fn left_closes_a_submenu_with_nothing_to_focus() {
    let mut harness = app(|cx| {
        let file = menu(
            button("File"),
            [
                menu_item("Recent").submenu([]),
                menu_item("Exit").on_click(cx.message(3)),
            ],
        );
        column().child(file).into()
    });
    open_file_menu(&mut harness);
    harness.key(VirtualKey::Right);
    assert_eq!(menus(&harness).len(), 2);
    assert_eq!(focused(&harness), "Recent");
    harness.key(VirtualKey::Left);
    assert_eq!(menus(&harness).len(), 1);
    assert_eq!(focused(&harness), "Recent");
}

#[test]
fn submenus_open_on_the_left_without_room_on_the_right() {
    let mut harness = app(|cx| submenus(cx, Align::End));
    open_file_menu(&mut harness);
    harness.key(VirtualKey::Right);
    let item = harness.find(Query::name("Recent")).bounds();
    let bounds = top_menu(&harness);
    assert_eq!((bounds.right, bounds.top), (item.left - GAP, item.top));
}

#[test]
fn clicking_a_submenu_item_keeps_its_menu_open() {
    let mut harness = app(|cx| submenus(cx, Align::Start));
    harness.click(Query::name("File"));
    harness.click(Query::name("Recent"));
    assert_eq!(menus(&harness).len(), 2);
    assert_eq!(focused(&harness), "One");

    // A press on the parent menu closes only the submenu.
    harness.click_over(Query::name("Recent"));
    assert_eq!(menus(&harness).len(), 1);
}

/// A File menu whose items a and b each open a submenu; a is declared only while `first`.
struct Keyed {
    first: bool,
    clicks: u32,
}

impl Component for Keyed {
    type Message = Option<bool>;

    fn update(&mut self, message: Option<bool>, _: &mut Context<Self>) {
        match message {
            Some(first) => self.first = first,
            None => self.clicks += 1,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let submenu = |name: &'static str, key: u32| {
            menu_item(name)
                .key(key)
                .submenu([menu_item("Inner").on_click(cx.message(None))])
        };
        let mut items = Vec::new();
        if self.first {
            items.push(submenu("a", 1));
        }
        items.push(submenu("b", 2));
        menu(button("File"), items).into()
    }
}

#[test]
fn submenus_keep_their_state_with_their_item_key() {
    let mut harness = Harness::new(Keyed {
        first: true,
        clicks: 0,
    });
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Enter);
    harness.key(VirtualKey::Down);
    harness.key(VirtualKey::Right);
    assert_eq!(menus(&harness).len(), 2);
    assert_eq!(harness.find(Query::name("b")).expanded(), Some(true));

    // Removing the item before it leaves b's submenu open, and a's closed state does not move.
    harness.send(Some(false));
    assert_eq!(menus(&harness).len(), 2);
    assert_eq!(focused(&harness), "Inner");
    harness.key(VirtualKey::Left);
    assert_eq!(focused(&harness), "b");
}

/// A menu bar of File and Edit with an Other button below it.
fn bar(cx: &mut ViewContext<App>) -> Element {
    column()
        .align(Align::Start)
        .child(
            menu_bar()
                .menu(
                    "File",
                    [
                        menu_item("New").on_click(cx.message(1)),
                        menu_item("Recent").submenu([menu_item("One").on_click(cx.message(2))]),
                    ],
                )
                .menu("Edit", [menu_item("Cut").on_click(cx.message(3))]),
        )
        .child(button("Other").on_click(cx.message(9)))
        .into()
}

#[test]
fn menu_bar_titles_rove_and_down_opens_a_menu() {
    let mut harness = app(bar);
    assert_eq!(focused(&harness), "File");
    harness.key(VirtualKey::Right);
    assert_eq!(focused(&harness), "Edit");
    harness.key(VirtualKey::Left);
    assert_eq!(focused(&harness), "File");
    // Up neither moves nor opens.
    harness.key(VirtualKey::Up);
    assert!(menus(&harness).is_empty());
    assert_eq!(focused(&harness), "File");
    // The titles are one Tab stop.
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Other");
    harness.key(Shortcut::new(VirtualKey::Tab).shift());
    assert_eq!(focused(&harness), "File");

    harness.key(VirtualKey::Down);
    assert_eq!(menus(&harness).len(), 1);
    assert_eq!(focused(&harness), "New");
}

#[test]
fn left_and_right_in_an_open_menu_bar_menu_switch_menus() {
    let mut harness = app(bar);
    harness.key(VirtualKey::Down);

    harness.key(VirtualKey::Right);
    assert_eq!(menus(&harness).len(), 1);
    assert_eq!(focused(&harness), "Cut");
    let edit = harness.find(Query::name("Edit")).bounds();
    assert_eq!(top_menu(&harness).left, edit.left);

    // Left and Right wrap.
    harness.key(VirtualKey::Right);
    assert_eq!(focused(&harness), "New");
    harness.key(VirtualKey::Left);
    assert_eq!(focused(&harness), "Cut");

    // Escape returns focus to the title of the menu now open.
    harness.key(VirtualKey::Escape);
    assert!(menus(&harness).is_empty());
    assert_eq!(focused(&harness), "Edit");
}

#[test]
fn submenus_take_left_and_right_before_the_menu_bar() {
    let mut harness = app(bar);
    harness.key(VirtualKey::Down);
    harness.key(VirtualKey::Down);
    assert_eq!(focused(&harness), "Recent");
    harness.key(VirtualKey::Right);
    assert_eq!(
        (menus(&harness).len(), focused(&harness)),
        (2, "One".into())
    );
    harness.key(VirtualKey::Left);
    assert_eq!(
        (menus(&harness).len(), focused(&harness)),
        (1, "Recent".into())
    );

    // Right on an item without a submenu, even inside a submenu, opens the next menu.
    harness.key(VirtualKey::Right);
    harness.key(VirtualKey::Right);
    assert_eq!(
        (menus(&harness).len(), focused(&harness)),
        (1, "Cut".into())
    );
    harness.key(VirtualKey::Escape);
    assert_eq!(focused(&harness), "Edit");
}

#[test]
fn hovering_another_title_while_a_menu_is_open_switches_menus() {
    // A label past the end of the bar.
    let mut harness = app(|cx| {
        row()
            .align(Align::Start)
            .child(bar(cx))
            .child(label("Past"))
            .into()
    });
    let file = harness.find(Query::name("File")).bounds();
    let edit = harness.find(Query::name("Edit")).bounds();

    // Without an open menu, hovering opens nothing.
    harness.hover(Query::name("Edit"));
    assert!(menus(&harness).is_empty());

    harness.click(Query::name("File"));
    assert_eq!(focused(&harness), "New");
    harness.hover(Query::name("Edit"));
    assert_eq!(
        (menus(&harness).len(), focused(&harness)),
        (1, "Cut".into())
    );
    assert_eq!(top_menu(&harness).left, edit.left);

    // Escape returns focus to the title hovered, not the one first clicked.
    harness.key(VirtualKey::Escape);
    assert!(menus(&harness).is_empty());
    assert_eq!(focused(&harness), "Edit");
    harness.click(Query::name("File"));
    harness.hover(Query::name("Edit"));

    // Back over the title whose menu is open, and past the end of the bar, nothing changes.
    let past = harness.find(Query::name("Past")).bounds();
    assert!(past.left >= edit.right && past.bottom <= top_menu(&harness).top);
    harness.hover(Query::name("Past"));
    assert_eq!(
        (menus(&harness).len(), focused(&harness)),
        (1, "Cut".into())
    );

    // Over the open menu's own title, its focus stays where it is.
    harness.hover(Query::name("File"));
    assert_eq!(focused(&harness), "New");
    harness.key(VirtualKey::Down);
    assert_eq!(focused(&harness), "Recent");
    harness.hover(Query::name("Edit"));
    harness.hover(Query::name("File"));
    assert_eq!(focused(&harness), "New");
    harness.key(VirtualKey::Down);
    harness.hover(Query::name("File"));
    assert_eq!(focused(&harness), "Recent");

    // A press in progress keeps its menu.
    harness.drag(Query::name("New"), Query::name("Edit"));
    assert_eq!(focused(&harness), "New");
    assert_eq!(top_menu(&harness).left, file.left);
}

#[test]
fn a_key_press_in_a_menu_keeps_it_while_another_title_is_hovered() {
    let mut harness = app(bar);
    let file = harness.find(Query::name("File")).bounds();
    harness.click(Query::name("File"));
    assert_eq!(focused(&harness), "New");
    harness.keyboard(Keyboard::Down(VirtualKey::Space.into()));
    harness.hover(Query::name("Edit"));
    assert_eq!(
        (menus(&harness).len(), focused(&harness)),
        (1, "New".into())
    );
    assert_eq!(top_menu(&harness).left, file.left);
    harness.keyboard(Keyboard::Up(VirtualKey::Space));
    assert_eq!(harness.component().clicks, [1]);
}

#[test]
fn hovering_a_title_under_an_open_submenu_does_not_switch_menus() {
    let mut harness = app(|cx| {
        // Separators at the top of the submenu, where it covers the bar, take no input.
        let separators = (0..8).map(|_| menu_separator());
        let items =
            (0..12).map(|index| menu_item(format!("Item {index}")).on_click(cx.message(index)));
        let many = separators.chain(items);
        menu_bar()
            .menu("File", [menu_item("Recent").submenu(many)])
            .menu("Edit", [menu_item("Cut")])
            .menu("View", [menu_item("Zoom")])
            .menu("Help", [menu_item("About")])
            .into()
    });
    harness.key(VirtualKey::Down);
    harness.key(VirtualKey::Right);
    // The submenu is taller than the window, so it covers the bar.
    let help = harness.find(Query::name("Help")).bounds();
    let submenu = top_menu(&harness);
    assert!(submenu.left <= center(help).0 && submenu.top <= center(help).1);
    harness.hover(Query::name("Help"));
    assert_eq!(
        (menus(&harness).len(), focused(&harness)),
        (2, "Item 0".into())
    );
}

#[test]
fn hovering_outside_a_menu_bar_does_not_switch_menus() {
    let mut harness = app(|cx| {
        // Roving focus alone does not make a menu bar.
        row()
            .roving(Roving::Focus)
            .child(menu(
                button("A"),
                [menu_item("One").on_click(cx.message(1))],
            ))
            .child(menu(
                button("B"),
                [menu_item("Two").on_click(cx.message(2))],
            ))
            .into()
    });
    harness.click(Query::name("A"));
    harness.hover(Query::name("B"));
    assert_eq!(
        (menus(&harness).len(), focused(&harness)),
        (1, "One".into())
    );
}

#[test]
fn context_menus_around_a_menu_bar_are_not_its_menus() {
    let mut harness = app(|cx| {
        let content = column()
            .width(Length::Fixed(300.0))
            .height(Length::Fixed(200.0))
            .child(bar(cx))
            .child(label("Empty").height(Length::Fill(1.0)));
        context_menu(content, [menu_item("Paste").on_click(cx.message(4))]).into()
    });
    harness.right_click(Query::name("Empty"));
    assert_eq!(focused(&harness), "Paste");
    harness.key(VirtualKey::Right);
    harness.hover(Query::name("Edit"));
    assert_eq!(
        (menus(&harness).len(), focused(&harness)),
        (1, "Paste".into())
    );
}

#[test]
fn hovering_switches_menus_of_a_menu_bar_in_a_modal() {
    let mut harness = app(|cx| modal(bar(cx)).into());
    harness.click(Query::name("File"));
    assert_eq!(focused(&harness), "New");
    harness.hover(Query::name("Edit"));
    assert_eq!(
        (menus(&harness).len(), focused(&harness)),
        (1, "Cut".into())
    );
}

#[test]
fn menu_bars_expose_their_titles() {
    let mut harness = app(bar);
    harness.key(VirtualKey::Down);
    let all = || Query::matching("any element", |_| true);
    let describe = |found: &[Found]| -> Vec<_> {
        found
            .iter()
            .map(|element| {
                (
                    element.role(),
                    element.name().to_string(),
                    element.expanded(),
                )
            })
            .collect()
    };
    // The bar's children: everything in it except what is in the open menu.
    let items = describe(&harness.find_all(&all().inside(Query::role(Role::Menu))));
    let mut titles = describe(&harness.find_all(&all().inside(Query::role(Role::MenuBar))));
    titles.retain(|element| !items.contains(element));
    // An open menu follows the element that opens it, as for a menu button, rather than being
    // inside it.
    let nested = Query::role(Role::Menu).inside(Query::name("File"));
    assert!(harness.find_all(&nested).is_empty());
    assert_eq!(
        titles,
        [
            (Some(Role::MenuItem), "File".into(), Some(true)),
            (Some(Role::Menu), String::new(), None),
            (Some(Role::MenuItem), "Edit".into(), Some(false)),
        ]
    );
    assert_eq!(
        items,
        [
            (Some(Role::MenuItem), "New".into(), None),
            (Some(Role::MenuItem), "Recent".into(), Some(false)),
        ]
    );
}

/// A context region Outer holding, at its left, a context region Inner, which holds Button.
struct Nested {
    inner: bool,
    clicks: Vec<&'static str>,
}

impl Component for Nested {
    /// An item's name, or `None` to disable Inner.
    type Message = Option<&'static str>;

    fn update(&mut self, message: Option<&'static str>, _: &mut Context<Self>) {
        match message {
            Some(item) => self.clicks.push(item),
            None => self.inner = false,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let inner = context_menu(
            column().name("Inner").padding(20.0).child(button("Button")),
            [menu_item("Inner item").on_click(cx.message(Some("inner")))],
        )
        .enabled(self.inner);
        let outer = column()
            .name("Outer")
            .width(Length::Fixed(600.0))
            .align(Align::Start)
            .padding(40.0)
            .child(inner);
        column()
            .align(Align::Start)
            .child(context_menu(
                outer,
                [menu_item("Outer item").on_click(cx.message(Some("outer")))],
            ))
            .into()
    }
}

#[test]
fn context_requests_open_the_innermost_enabled_region() {
    let mut harness = Harness::new(Nested {
        inner: true,
        clicks: Vec::new(),
    });
    harness.right_click(Query::name("Inner"));
    harness.invoke(Query::role(Role::MenuItem));
    harness.key(shift_f10());
    harness.invoke(Query::role(Role::MenuItem));
    harness.right_click(Query::name("Outer"));
    harness.invoke(Query::role(Role::MenuItem));
    assert_eq!(harness.component().clicks, ["inner", "inner", "outer"]);

    // A disabled region passes requests to the region around it.
    harness.send(None);
    harness.right_click(Query::name("Inner"));
    harness.invoke(Query::role(Role::MenuItem));
    assert_eq!(
        harness.component().clicks,
        ["inner", "inner", "outer", "outer"]
    );
}
