use std::cell::OnceCell;
use ui::testing::*;
use ui::*;
use windows_ui_next as ui;

#[derive(Default)]
struct Follow {
    gone: bool,
    later: OnceCell<Callback<()>>,
}

impl Component for Follow {
    type Message = bool;

    fn update(&mut self, remove: bool, _: &mut Context<Self>) {
        if remove {
            self.gone = true;
        } else {
            self.later.get().unwrap().call(());
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        self.later.get_or_init(|| cx.message(true));
        column()
            .child(button("go").on_click(cx.message(false)))
            .into()
    }
}

#[test]
fn a_follow_up_message_settles_with_the_click_that_caused_it() {
    let mut h = Harness::new(Follow::default()).size(300.0, 240.0);
    h.click(Query::name("go"));
    assert!(h.component().gone);
}

struct Nested(Vec<(usize, usize)>);

impl Component for Nested {
    type Message = (usize, usize);

    fn update(&mut self, message: Self::Message, _: &mut Context<Self>) {
        self.0.push(message);
    }

    #[allow(
        clippy::useless_conversion,
        reason = "windows-ui returns List, ui-next returns Element"
    )]
    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        cx.list(10, 100.0, |_, outer, cx| {
            cx.list(1, 100.0, move |_, inner, cx| {
                column()
                    .child(button(format!("{outer}:{inner}")).on_click(cx.message((outer, inner))))
                    .child(label("."))
                    .into()
            })
            .height(Length::Fixed(100.0))
            .into()
        })
        .height(Length::Fixed(200.0))
        .into()
    }
}

#[test]
fn wheel_moves_the_outer_list_when_the_inner_one_cannot_scroll() {
    let mut h = Harness::new(Nested(vec![])).size(300.0, 240.0);
    h.wheel(Query::name("0:0"), -0.5);
    h.click(Query::name("2:0"));
    assert_eq!(h.component().0, [(2, 0)]);
}

#[derive(Default)]
struct Flyout {
    root: bool,
    open: bool,
    picks: usize,
}

#[derive(Clone)]
enum Action {
    Open(bool),
    Pick,
}

impl Component for Flyout {
    type Message = Action;
    fn update(&mut self, message: Action, _: &mut Context<Self>) {
        match message {
            Action::Open(open) => self.open = open,
            Action::Pick => self.picks += 1,
        }
    }

    #[allow(
        clippy::useless_conversion,
        reason = "windows-ui returns Popup, ui-next returns Element"
    )]
    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let flyout = popup(
            button("Open"),
            column()
                .child(button("Pick").on_click(cx.message(Action::Pick)))
                .child(button("Close").on_click(cx.message(Action::Open(false)))),
        )
        .open(self.open, cx.callback(Action::Open));
        if self.root {
            flyout.into()
        } else {
            column().child(flyout).into()
        }
    }
}

#[test]
fn invoking_controlled_content_does_not_implicitly_close_it() {
    exercise_flyout(false);
}

#[test]
fn root_popup_content_stays_in_the_client() {
    exercise_flyout(true);
}

fn exercise_flyout(root: bool) {
    let mut h = Harness::new(Flyout {
        root,
        ..Default::default()
    })
    .size(320.0, 300.0);
    for count in 1..=10 {
        h.click(Query::name("Open"));
        h.click(Query::name("Pick"));
        assert!(h.component().open);
        assert_eq!(h.component().picks, count);
        h.click(Query::name("Close"));
        assert!(!h.component().open);
    }
}
