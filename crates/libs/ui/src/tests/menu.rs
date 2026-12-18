use super::*;

/// The context region "area" is at 0-200 by 0-100 with the button Inside at its top-left, Outside
/// is at 100-140, and the File menu button is at 140-180.
fn view(cx: &mut ViewContext<Popper>) -> Element {
    let area = column()
        .id("area")
        .width(Length::Fixed(200.0))
        .height(Length::Fixed(100.0))
        .child(
            button("Inside")
                .id("inside")
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(40.0))
                .on_click(cx.message(5)),
        );
    let items = [
        menu_item("Cut")
            .id("cut")
            .shortcut("Ctrl+X")
            .on_click(cx.message(1)),
        menu_item("Copy").enabled(false).on_click(cx.message(2)),
        menu_separator().id("separator"),
        menu_item("Wrap")
            .id("wrap")
            .checked(true)
            .on_click(cx.message(3)),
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
        .child(crate::menu(
            button("File")
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(40.0)),
            [menu_item("New").id("new").on_click(cx.message(4))],
        ))
        .into()
}

fn open_at(ui: &mut Ui<Popper>, point: Vector2) {
    send(ui, Event::ContextMenu(Some(point)));
    present(ui);
}

fn find<'a>(tree: &'a AccessTree, id: &str) -> &'a AccessNode {
    tree.nodes
        .iter()
        .find(|node| node.automation_id == Some(id))
        .unwrap_or_else(|| panic!("{id} is not exposed"))
}

#[test]
fn context_requests_open_the_menu_at_the_pointer() {
    let mut ui = popper(view);
    // Over the empty space of the region as well as over the button inside it.
    open_at(&mut ui, Vector2::new(120.0, 50.0));
    assert_eq!(open_popups(&ui), 1);
    let bounds = content_bounds(&ui);
    assert_eq!((bounds.left, bounds.top), (120.0, 50.0));
    assert_eq!(focused_label(&ui), "Cut");

    // A request outside the open menu only closes it, as a press does.
    open_at(&mut ui, Vector2::new(30.0, 20.0));
    assert_eq!(open_popups(&ui), 0);
    open_at(&mut ui, Vector2::new(30.0, 20.0));
    assert_eq!(open_popups(&ui), 1);
    let bounds = content_bounds(&ui);
    assert_eq!((bounds.left, bounds.top), (30.0, 20.0));
}

#[test]
fn context_requests_over_a_list_select_the_row_first() {
    let mut ui = popper(|cx| {
        let rows = cx
            .list(5, 30.0, |_: &Popper, index, _| {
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
    open_at(&mut ui, Vector2::new(50.0, 75.0));
    assert_eq!(ui.component().clicks, [102]);
    assert_eq!(open_popups(&ui), 1);

    // The keyboard request acts on the selection and does not select again.
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    send(&mut ui, Event::ContextMenu(None));
    present(&mut ui);
    assert_eq!(ui.component().clicks, [102]);
    assert_eq!(open_popups(&ui), 1);
}

#[test]
fn context_requests_outside_the_region_open_nothing() {
    let mut ui = popper(view);
    open_at(&mut ui, Vector2::new(50.0, 120.0));
    assert_eq!(open_popups(&ui), 0);
}

#[test]
fn invoking_the_region_does_not_open_its_menu() {
    let mut ui = popper(view);
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    present(&mut ui);
    assert_eq!(ui.component().clicks, [5]);
    assert_eq!(open_popups(&ui), 0);
}

#[test]
fn key_requests_open_the_menu_below_the_focused_element() {
    let mut ui = popper(view);
    send(&mut ui, Event::FocusIn);
    assert_eq!(focused_label(&ui), "Inside");
    send(&mut ui, Event::ContextMenu(None));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    let bounds = content_bounds(&ui);
    assert_eq!((bounds.left, bounds.top), (0.0, 40.0));

    // Focus moves past the disabled item and the separator; Escape returns it.
    key(&mut ui, VirtualKey::Down, false);
    let wrap = find(&ui.access(MAIN).unwrap(), "wrap").id;
    assert_eq!(ui.window(MAIN).input.focused(), Some(wrap));
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
    assert_eq!(focused_label(&ui), "Inside");

    // A request with focus outside any region opens nothing.
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused_label(&ui), "Outside");
    send(&mut ui, Event::ContextMenu(None));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
}

#[test]
fn choosing_an_item_closes_the_menu() {
    let mut ui = popper(view);
    open_at(&mut ui, Vector2::new(30.0, 20.0));
    // Each item is 32 high after 4 of padding; Copy is the second.
    click_at(&mut ui, Vector2::new(60.0, 20.0 + 4.0 + 34.0 + 16.0));
    present(&mut ui);
    assert_eq!(ui.component().clicks, [] as [u32; 0]);
    assert_eq!(open_popups(&ui), 1);

    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(ui.component().clicks, [1]);
    assert_eq!(open_popups(&ui), 0);
}

#[test]
fn disabled_regions_take_no_context_requests() {
    fn disabled(cx: &mut ViewContext<Popper>) -> Element {
        context_menu(
            column()
                .width(Length::Fixed(200.0))
                .height(Length::Fixed(100.0))
                .child(button("Inside").on_click(cx.message(5))),
            [menu_item("Cut")],
        )
        .enabled(false)
        .into()
    }
    let mut ui = popper(disabled);
    open_at(&mut ui, Vector2::new(150.0, 50.0));
    assert_eq!(open_popups(&ui), 0);
}

#[test]
fn menu_buttons_open_their_menu_below() {
    let mut ui = popper(view);
    click_at(&mut ui, Vector2::new(50.0, 160.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(content_bounds(&ui).top, 180.0 + theme::POPUP_GAP);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(ui.component().clicks, [4]);
}

#[test]
fn menus_expose_their_items() {
    let mut ui = popper(view);
    open_at(&mut ui, Vector2::new(30.0, 20.0));
    let tree = ui.access(MAIN).unwrap();
    // The region's content does not report the menu as something it expands.
    assert_eq!(find(&tree, "inside").expanded, None);
    let cut = find(&tree, "cut");
    assert_eq!(
        (cut.role, cut.name.as_str()),
        (Some(Role::MenuItem(None)), "Cut")
    );
    let list = &tree.nodes[cut.parent.unwrap()];
    assert_eq!(list.role, Some(Role::Menu));
    let items: Vec<_> = list
        .children
        .iter()
        .map(|&index| (tree.nodes[index].role, tree.nodes[index].name.as_str()))
        .collect();
    assert_eq!(
        items,
        [
            (Some(Role::MenuItem(None)), "Cut"),
            (Some(Role::MenuItem(None)), "Copy"),
            (Some(Role::Separator), ""),
            (Some(Role::MenuItem(Some(true))), "Wrap"),
        ]
    );
}

#[test]
fn key_requests_from_an_open_popup_do_not_reach_regions_beneath_it() {
    fn nested(cx: &mut ViewContext<Popper>) -> Element {
        let file = crate::menu(
            button("File"),
            [menu_item("New").id("new").on_click(cx.message(4))],
        );
        context_menu(
            column()
                .width(Length::Fixed(200.0))
                .height(Length::Fixed(100.0))
                .child(file),
            [menu_item("Cut")],
        )
        .into()
    }
    let mut ui = popper(nested);
    send(&mut ui, Event::FocusIn);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    send(&mut ui, Event::ContextMenu(None));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);

    // Closed, the menu button is in the region.
    key(&mut ui, VirtualKey::Escape, false);
    send(&mut ui, Event::ContextMenu(None));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "Cut");
}

/// A File menu button at the start or end of the window, whose first item opens a submenu.
fn submenus(cx: &mut ViewContext<Popper>, align: Align) -> Element {
    let recent = menu_item("Recent").id("recent").submenu([
        menu_item("One").id("one").on_click(cx.message(1)),
        menu_item("Two").on_click(cx.message(2)),
    ]);
    let file = crate::menu(
        button("File")
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(40.0)),
        [recent, menu_item("Exit").on_click(cx.message(3))],
    );
    column().align(align).child(file).into()
}

fn bounds_of(ui: &mut Ui<Popper>, id: &str) -> Rect {
    let id = find(&ui.access(MAIN).unwrap(), id).id;
    ui.root(MAIN).find(id).unwrap().bounds
}

fn open_file_menu(ui: &mut Ui<Popper>) {
    send(ui, Event::FocusIn);
    key(ui, VirtualKey::Tab, false);
    // Right opens only popups placed beside their anchor.
    key(ui, VirtualKey::Right, false);
    present(ui);
    assert_eq!(open_popups(ui), 0);
    key(ui, VirtualKey::Enter, false);
    present(ui);
    assert_eq!(focused_label(ui), "Recent");
}

#[test]
fn submenus_open_beside_their_item_with_right_and_close_with_left() {
    let mut ui = popper(|cx| submenus(cx, Align::Start));
    open_file_menu(&mut ui);
    assert_eq!(
        find(&ui.access(MAIN).unwrap(), "recent").expanded,
        Some(false)
    );

    key(&mut ui, VirtualKey::Right, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 2);
    assert_eq!(focused_label(&ui), "One");
    assert_eq!(
        find(&ui.access(MAIN).unwrap(), "recent").expanded,
        Some(true)
    );
    let item = bounds_of(&mut ui, "recent");
    let bounds = content_bounds(&ui);
    assert_eq!(
        (bounds.left, bounds.top),
        (item.right + theme::POPUP_GAP, item.top)
    );

    // Right does nothing more in the submenu; Left closes only it and returns focus.
    key(&mut ui, VirtualKey::Right, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 2);
    key(&mut ui, VirtualKey::Left, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "Recent");

    // Left in the top-level menu does not close it.
    key(&mut ui, VirtualKey::Left, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);

    // Escape also closes only the submenu.
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 2);
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "Recent");

    // Choosing a submenu item closes every menu.
    key(&mut ui, VirtualKey::Right, false);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(ui.component().clicks, [1]);
    assert_eq!(open_popups(&ui), 0);
}

#[test]
fn left_closes_a_submenu_with_nothing_to_focus() {
    let mut ui = popper(|cx| {
        let file = crate::menu(
            button("File"),
            [
                menu_item("Recent").submenu([]),
                menu_item("Exit").on_click(cx.message(3)),
            ],
        );
        column().child(file).into()
    });
    open_file_menu(&mut ui);
    key(&mut ui, VirtualKey::Right, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 2);
    assert_eq!(focused_label(&ui), "Recent");
    key(&mut ui, VirtualKey::Left, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "Recent");
}

#[test]
fn submenus_open_on_the_left_without_room_on_the_right() {
    let mut ui = popper(|cx| submenus(cx, Align::End));
    open_file_menu(&mut ui);
    key(&mut ui, VirtualKey::Right, false);
    present(&mut ui);
    let item = bounds_of(&mut ui, "recent");
    let bounds = content_bounds(&ui);
    assert_eq!(
        (bounds.right, bounds.top),
        (item.left - theme::POPUP_GAP, item.top)
    );
}

#[test]
fn clicking_a_submenu_item_keeps_its_menu_open() {
    let mut ui = popper(|cx| submenus(cx, Align::Start));
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    present(&mut ui);
    let item = bounds_of(&mut ui, "recent");
    click_at(&mut ui, Vector2::new(item.left + 20.0, item.top + 10.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 2);
    assert_eq!(focused_label(&ui), "One");

    // A press on the parent menu closes only the submenu.
    click_at(&mut ui, Vector2::new(item.left + 20.0, item.top + 10.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
}

#[test]
fn submenus_keep_their_state_with_their_item_key() {
    fn items(cx: &mut ViewContext<Popper>, first: bool) -> Element {
        let submenu = |name: &'static str, key: u32, cx: &mut ViewContext<Popper>| {
            menu_item(name)
                .key(key)
                .id(name)
                .submenu([menu_item("Inner").on_click(cx.message(1))])
        };
        let mut items = Vec::new();
        if first {
            items.push(submenu("a", 1, cx));
        }
        items.push(submenu("b", 2, cx));
        crate::menu(button("File"), items).into()
    }
    let mut ui = popper(|cx| items(cx, true));
    send(&mut ui, Event::FocusIn);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    key(&mut ui, VirtualKey::Down, false);
    key(&mut ui, VirtualKey::Right, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 2);
    assert_eq!(find(&ui.access(MAIN).unwrap(), "b").expanded, Some(true));

    // Removing the item before it leaves b's submenu open, and a's closed state does not move.
    ui.component_mut().view = |cx| items(cx, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 2);
    assert_eq!(focused_label(&ui), "Inner");
    key(&mut ui, VirtualKey::Left, false);
    present(&mut ui);
    assert_eq!(focused_label(&ui), "b");
}

/// A menu bar of File and Edit with an Other button below it.
fn bar(cx: &mut ViewContext<Popper>) -> Element {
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

fn title_bounds(ui: &mut Ui<Popper>, name: &str) -> Rect {
    let tree = ui.access(MAIN).unwrap();
    let id = tree
        .nodes
        .iter()
        .find(|node| node.name == name)
        .unwrap_or_else(|| panic!("{name} is not exposed"))
        .id;
    ui.root(MAIN).find(id).unwrap().bounds
}

fn focus_bar(ui: &mut Ui<Popper>) {
    send(ui, Event::FocusIn);
    assert_eq!(focused_label(ui), "File");
}

#[test]
fn menu_bar_titles_rove_and_down_opens_a_menu() {
    let mut ui = popper(bar);
    focus_bar(&mut ui);
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(focused_label(&ui), "Edit");
    key(&mut ui, VirtualKey::Left, false);
    assert_eq!(focused_label(&ui), "File");
    // Up neither moves nor opens.
    key(&mut ui, VirtualKey::Up, false);
    present(&mut ui);
    assert_eq!((open_popups(&ui), focused_label(&ui).as_str()), (0, "File"));
    // The titles are one Tab stop.
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused_label(&ui), "Other");
    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!(focused_label(&ui), "File");

    key(&mut ui, VirtualKey::Down, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "New");
}

#[test]
fn left_and_right_in_an_open_menu_bar_menu_switch_menus() {
    let mut ui = popper(bar);
    focus_bar(&mut ui);
    key(&mut ui, VirtualKey::Down, false);
    present(&mut ui);

    key(&mut ui, VirtualKey::Right, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "Cut");
    let edit = title_bounds(&mut ui, "Edit");
    assert_eq!(content_bounds(&ui).left, edit.left);

    // Left and Right wrap.
    key(&mut ui, VirtualKey::Right, false);
    present(&mut ui);
    assert_eq!(focused_label(&ui), "New");
    key(&mut ui, VirtualKey::Left, false);
    present(&mut ui);
    assert_eq!(focused_label(&ui), "Cut");

    // Escape returns focus to the title of the menu now open.
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
    assert_eq!(focused_label(&ui), "Edit");
}

#[test]
fn submenus_take_left_and_right_before_the_menu_bar() {
    let mut ui = popper(bar);
    focus_bar(&mut ui);
    key(&mut ui, VirtualKey::Down, false);
    key(&mut ui, VirtualKey::Down, false);
    assert_eq!(focused_label(&ui), "Recent");
    key(&mut ui, VirtualKey::Right, false);
    present(&mut ui);
    assert_eq!((open_popups(&ui), focused_label(&ui).as_str()), (2, "One"));
    key(&mut ui, VirtualKey::Left, false);
    present(&mut ui);
    assert_eq!(
        (open_popups(&ui), focused_label(&ui).as_str()),
        (1, "Recent")
    );

    // Right on an item without a submenu, even inside a submenu, opens the next menu.
    key(&mut ui, VirtualKey::Right, false);
    key(&mut ui, VirtualKey::Right, false);
    present(&mut ui);
    assert_eq!((open_popups(&ui), focused_label(&ui).as_str()), (1, "Cut"));
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(focused_label(&ui), "Edit");
}

#[test]
fn hovering_another_title_while_a_menu_is_open_switches_menus() {
    let mut ui = popper(bar);
    let file = title_bounds(&mut ui, "File");
    let edit = title_bounds(&mut ui, "Edit");
    let over = |rect: Rect| Vector2::new(rect.left + 5.0, rect.top + 5.0);

    // Without an open menu, hovering opens nothing.
    send(&mut ui, Event::PointerMove(over(edit)));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);

    click_at(&mut ui, over(file));
    present(&mut ui);
    assert_eq!(focused_label(&ui), "New");
    send(&mut ui, Event::PointerMove(over(edit)));
    present(&mut ui);
    assert_eq!((open_popups(&ui), focused_label(&ui).as_str()), (1, "Cut"));
    assert_eq!(content_bounds(&ui).left, edit.left);

    // Escape returns focus to the title hovered, not the one first clicked.
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!((open_popups(&ui), focused_label(&ui).as_str()), (0, "Edit"));
    click_at(&mut ui, over(file));
    send(&mut ui, Event::PointerMove(over(edit)));
    present(&mut ui);

    // Back over the title whose menu is open, and past the end of the bar, nothing changes.
    send(&mut ui, Event::PointerMove(over(edit)));
    send(
        &mut ui,
        Event::PointerMove(Vector2::new(edit.right + 20.0, edit.top + 5.0)),
    );
    present(&mut ui);
    assert_eq!((open_popups(&ui), focused_label(&ui).as_str()), (1, "Cut"));

    // Over the open menu's own title, its focus stays where it is.
    send(&mut ui, Event::PointerMove(over(file)));
    present(&mut ui);
    assert_eq!(focused_label(&ui), "New");
    key(&mut ui, VirtualKey::Down, false);
    assert_eq!(focused_label(&ui), "Recent");
    send(&mut ui, Event::PointerMove(over(edit)));
    send(&mut ui, Event::PointerMove(over(file)));
    present(&mut ui);
    assert_eq!(focused_label(&ui), "New");
    key(&mut ui, VirtualKey::Down, false);
    send(&mut ui, Event::PointerMove(over(file)));
    present(&mut ui);
    assert_eq!(focused_label(&ui), "Recent");

    // A press in progress keeps its menu.
    let new = title_bounds(&mut ui, "New");
    send(
        &mut ui,
        Event::PointerDown {
            point: over(new),
            clicks: 1,
            shift: false,
            drag_distance: Vector2::new(4.0, 4.0),
        },
    );
    send(&mut ui, Event::PointerMove(over(edit)));
    present(&mut ui);
    assert_eq!(focused_label(&ui), "New");
    assert_eq!(content_bounds(&ui).left, file.left);
}

#[test]
fn hovering_another_title_while_a_key_presses_a_menu_item_keeps_its_menu() {
    let mut ui = popper(bar);
    let file = title_bounds(&mut ui, "File");
    let edit = title_bounds(&mut ui, "Edit");
    let over = |rect: Rect| Vector2::new(rect.left + 5.0, rect.top + 5.0);
    click_at(&mut ui, over(file));
    present(&mut ui);
    assert_eq!(focused_label(&ui), "New");
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Space,
            shift: false,
            ctrl: false,
            alt: false,
        },
    );
    send(&mut ui, Event::PointerMove(over(edit)));
    present(&mut ui);
    assert_eq!((open_popups(&ui), focused_label(&ui).as_str()), (1, "New"));
    assert_eq!(content_bounds(&ui).left, file.left);
}

#[test]
fn hovering_a_title_under_an_open_submenu_does_not_switch_menus() {
    fn tall(cx: &mut ViewContext<Popper>) -> Element {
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
    }
    let mut ui = popper(tall);
    let help = title_bounds(&mut ui, "Help");
    let point = Vector2::new(help.right - 5.0, help.top + 5.0);
    focus_bar(&mut ui);
    key(&mut ui, VirtualKey::Down, false);
    key(&mut ui, VirtualKey::Right, false);
    present(&mut ui);
    // The submenu is taller than the window, so it covers the bar.
    let submenu = content_bounds(&ui);
    assert!(submenu.left <= point.x && submenu.top <= point.y);
    send(&mut ui, Event::PointerMove(point));
    present(&mut ui);
    assert_eq!(
        (open_popups(&ui), focused_label(&ui).as_str()),
        (2, "Item 0")
    );
}

#[test]
fn hovering_outside_a_menu_bar_does_not_switch_menus() {
    fn row_of_menus(cx: &mut ViewContext<Popper>) -> Element {
        // Roving focus alone does not make a menu bar.
        row()
            .roving(Roving::Focus)
            .child(crate::menu(
                button("A"),
                [menu_item("One").on_click(cx.message(1))],
            ))
            .child(crate::menu(
                button("B"),
                [menu_item("Two").on_click(cx.message(2))],
            ))
            .into()
    }
    let mut ui = popper(row_of_menus);
    let a = title_bounds(&mut ui, "A");
    let b = title_bounds(&mut ui, "B");
    click_at(&mut ui, Vector2::new(a.left + 5.0, a.top + 5.0));
    present(&mut ui);
    send(
        &mut ui,
        Event::PointerMove(Vector2::new(b.left + 5.0, b.top + 5.0)),
    );
    present(&mut ui);
    assert_eq!((open_popups(&ui), focused_label(&ui).as_str()), (1, "One"));
}

#[test]
fn context_menus_around_a_menu_bar_are_not_its_menus() {
    fn around(cx: &mut ViewContext<Popper>) -> Element {
        let content = column()
            .width(Length::Fixed(300.0))
            .height(Length::Fixed(200.0))
            .child(bar(cx));
        context_menu(content, [menu_item("Paste").on_click(cx.message(4))]).into()
    }
    let mut ui = popper(around);
    let edit = title_bounds(&mut ui, "Edit");
    open_at(&mut ui, Vector2::new(250.0, 150.0));
    assert_eq!(focused_label(&ui), "Paste");
    key(&mut ui, VirtualKey::Right, false);
    send(
        &mut ui,
        Event::PointerMove(Vector2::new(edit.left + 5.0, edit.top + 5.0)),
    );
    present(&mut ui);
    assert_eq!(
        (open_popups(&ui), focused_label(&ui).as_str()),
        (1, "Paste")
    );
}

#[test]
fn hovering_switches_menus_of_a_menu_bar_in_a_modal() {
    let mut ui = popper(|cx| modal(bar(cx)).into());
    let file = title_bounds(&mut ui, "File");
    let edit = title_bounds(&mut ui, "Edit");
    click_at(&mut ui, Vector2::new(file.left + 5.0, file.top + 5.0));
    present(&mut ui);
    assert_eq!(focused_label(&ui), "New");
    send(
        &mut ui,
        Event::PointerMove(Vector2::new(edit.left + 5.0, edit.top + 5.0)),
    );
    present(&mut ui);
    assert_eq!((open_popups(&ui), focused_label(&ui).as_str()), (2, "Cut"));
}

#[test]
fn menu_bars_expose_their_titles() {
    let mut ui = popper(bar);
    focus_bar(&mut ui);
    key(&mut ui, VirtualKey::Down, false);
    present(&mut ui);
    let tree = ui.access(MAIN).unwrap();
    let bar = tree
        .nodes
        .iter()
        .find(|node| node.role == Some(Role::MenuBar))
        .unwrap();
    let titles: Vec<_> = bar
        .children
        .iter()
        .map(|&index| {
            let node = &tree.nodes[index];
            (node.role, node.name.as_str(), node.expanded)
        })
        .collect();
    assert_eq!(
        titles,
        [
            (Some(Role::MenuItem(None)), "File", Some(true)),
            // An open menu follows the element that opens it, as for a menu button.
            (Some(Role::Menu), "", None),
            (Some(Role::MenuItem(None)), "Edit", Some(false)),
        ]
    );
}
