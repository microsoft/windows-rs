//! Compiles the stock controls and tree keys outside the crate, so they can use only what
//! applications can, and checks that the copies built here behave as the stock ones do.

#![allow(dead_code, unused_imports)]

use windows_ui::*;

#[path = "../src/controls/mod.rs"]
mod controls;

#[path = "../src/input/tree_keys.rs"]
mod tree_keys;

/// Keyboard behavior that controls attach with [`Framed::on_key_press`], driven through the copies
/// of the controls compiled here rather than the crate's.
#[cfg(feature = "testing")]
mod hooks {
    use super::*;
    use windows_ui::testing::*;

    struct Bar;

    impl Component for Bar {
        type Message = ();

        fn update(&mut self, _: (), _: &mut Context<Self>) {}

        fn view(&self, _: &mut ViewContext<Self>) -> Element {
            column()
                .child(
                    controls::menu_bar()
                        .menu(
                            "File",
                            [
                                controls::menu_item("New"),
                                controls::menu_item("Recent").submenu([controls::menu_item("One")]),
                            ],
                        )
                        .menu("Edit", [controls::menu_item("Cut")]),
                )
                .child(controls::button("Other"))
                .into()
        }
    }

    #[track_caller]
    fn focused<C: Component>(harness: &Harness<C>) -> String {
        harness.focused().unwrap().name().to_string()
    }

    #[test]
    fn a_menu_bar_built_outside_the_crate_takes_its_keys() {
        let mut harness = Harness::new(Bar);
        assert_eq!(focused(&harness), "File");
        harness.key(VirtualKey::Right);
        assert_eq!(focused(&harness), "Edit");
        harness.key(VirtualKey::Left);
        assert_eq!(focused(&harness), "File");
        harness.key(VirtualKey::Up);
        assert_eq!(focused(&harness), "File");
        assert_eq!(harness.find(Query::name("File")).expanded(), Some(false));

        harness.key(VirtualKey::Down);
        assert_eq!(focused(&harness), "New");
        harness.key(VirtualKey::Right);
        assert_eq!(focused(&harness), "Cut");
        harness.key(VirtualKey::Right);
        assert_eq!(focused(&harness), "New");

        harness.key(VirtualKey::Down);
        assert_eq!(focused(&harness), "Recent");
        harness.key(VirtualKey::Right);
        assert_eq!(focused(&harness), "One");
        harness.key(VirtualKey::Left);
        assert_eq!(focused(&harness), "Recent");
        assert_eq!(harness.find(Query::name("File")).expanded(), Some(true));

        harness.key(VirtualKey::Escape);
        assert_eq!(focused(&harness), "File");
        assert_eq!(harness.find(Query::name("File")).expanded(), Some(false));
    }

    #[test]
    fn a_menu_bar_built_outside_the_crate_switches_menus_on_hover() {
        let mut harness = Harness::new(Bar);
        harness.hover(Query::name("Edit"));
        assert_eq!(harness.find(Query::name("Edit")).expanded(), Some(false));
        harness.click(Query::name("File"));
        harness.hover(Query::name("Edit"));
        assert_eq!(focused(&harness), "Cut");
        assert_eq!(harness.find(Query::name("File")).expanded(), Some(false));
        assert_eq!(harness.find(Query::name("Edit")).expanded(), Some(true));
    }

    /// A tree list of a parent and, while expanded, its child. Only the tree keys compiled here
    /// are told how to expand, so expanding shows that they, not the list's own, took the key.
    struct Tree {
        expanded: bool,
        selected: usize,
    }

    enum Message {
        Expand(bool),
        Select(usize),
    }

    impl Component for Tree {
        type Message = Message;

        fn update(&mut self, message: Message, _: &mut Context<Self>) {
            match message {
                Message::Expand(expanded) => self.expanded = expanded,
                Message::Select(index) => self.selected = index,
            }
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let expanded = self.expanded;
            let on_expand = cx.callback(|(_, expanded)| Message::Expand(expanded));
            cx.list(1 + expanded as usize, 30.0, |_, index, _| {
                label(["Parent", "Child"][index]).into()
            })
            .tree(move |index| TreeItem {
                depth: index,
                expanded: (index == 0).then_some(expanded),
            })
            .selected(Some(self.selected))
            .on_select(cx.callback(Message::Select))
            .on_key_press(move |press| tree_keys::tree_keys(press, Some(&on_expand)))
            .into()
        }
    }

    #[test]
    fn tree_keys_built_outside_the_crate_take_their_keys() {
        let mut harness = Harness::new(Tree {
            expanded: false,
            selected: 0,
        });
        harness.key(VirtualKey::Right);
        assert!(harness.component().expanded);
        harness.key(VirtualKey::Right);
        assert_eq!(harness.component().selected, 1);
        harness.key(VirtualKey::Left);
        assert_eq!(harness.component().selected, 0);
        harness.key(VirtualKey::Left);
        assert!(!harness.component().expanded);
    }
}
