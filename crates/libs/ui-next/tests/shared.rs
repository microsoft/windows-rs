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
