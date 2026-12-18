//! Menu behavior the public harness cannot drive: a key held down across pointer input.

use super::*;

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
