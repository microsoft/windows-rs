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
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused_label(&ui), "Inside");
    send(&mut ui, Event::ContextMenu(None));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    let bounds = content_bounds(&ui);
    assert_eq!((bounds.left, bounds.top), (0.0, 40.0));

    // Focus moves past the disabled item and the separator; Escape returns it.
    key(&mut ui, VirtualKey::Down, false);
    let wrap = find(&ui.access(MAIN).unwrap(), "wrap").id;
    assert_eq!(ui.window(MAIN).input.focused, Some(wrap));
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
