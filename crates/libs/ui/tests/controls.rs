//! Compiles the stock controls outside the crate, so they can use only what applications can, and
//! checks that the copies built here behave as the stock ones do.

#![allow(dead_code, unused_imports)]

use windows_ui::*;

#[path = "../src/controls/mod.rs"]
mod controls;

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
        harness.key(VirtualKey::Tab);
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

    /// A tree of A (with child A1) and B. The stock handler reports expansion to `Builtin`, and
    /// the one attached here to `Attached`.
    #[derive(Default)]
    struct Tree {
        expanded: bool,
        selected: Option<usize>,
        expands: Vec<(&'static str, usize, bool)>,
    }

    enum Message {
        Select(usize),
        Builtin(usize, bool),
        Attached(usize, bool),
    }

    impl Tree {
        fn rows(&self) -> &'static [(&'static str, usize)] {
            if self.expanded {
                &[("A", 0), ("A1", 1), ("B", 0)]
            } else {
                &[("A", 0), ("B", 0)]
            }
        }
    }

    impl Component for Tree {
        type Message = Message;

        fn update(&mut self, message: Message, _: &mut Context<Self>) {
            match message {
                Message::Select(index) => self.selected = Some(index),
                Message::Builtin(index, open) => self.expands.push(("builtin", index, open)),
                Message::Attached(index, open) => {
                    self.expands.push(("attached", index, open));
                    self.expanded = open;
                }
            }
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let rows = self.rows();
            let expanded = self.expanded;
            let attached = cx.callback(|(index, open)| Message::Attached(index, open));
            cx.list(rows.len(), 32.0, move |this: &Self, index, _| {
                label(this.rows()[index].0).into()
            })
            .selected(self.selected)
            .on_select(cx.callback(Message::Select))
            .tree(move |index| {
                let (name, depth) = rows[index];
                TreeItem {
                    depth,
                    expanded: (name == "A").then_some(expanded),
                }
            })
            .on_expand(cx.callback(|(index, open)| Message::Builtin(index, open)))
            .on_key_press(move |press| controls::tree_keys(press, Some(&attached)))
            .name("Tree")
            .into()
        }
    }

    #[test]
    fn a_tree_handler_attached_outside_the_crate_takes_the_tree_keys() {
        let mut harness = Harness::new(Tree::default());
        harness.click(Query::name("A"));
        assert_eq!(harness.component().selected, Some(0));

        harness.key(VirtualKey::Right);
        assert!(harness.component().expanded);
        harness.key(VirtualKey::Right);
        assert_eq!(harness.component().selected, Some(1));
        harness.key(VirtualKey::Left);
        assert_eq!(harness.component().selected, Some(0));
        harness.key(VirtualKey::Left);
        assert!(!harness.component().expanded);
        assert_eq!(
            harness.component().expands,
            [("attached", 0, true), ("attached", 0, false)]
        );
    }
}
