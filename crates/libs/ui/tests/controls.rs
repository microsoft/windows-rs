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
}
