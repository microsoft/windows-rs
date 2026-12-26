use std::cell::RefCell;
use windows_ui_next::{Event::*, *};

#[derive(Default)]
struct Chain {
    send: std::cell::OnceCell<Callback<usize>>,
    updates: usize,
    clicks: usize,
}

impl Component for Chain {
    type Message = usize;

    fn update(&mut self, left: usize, _: &mut Context<Self>) {
        self.updates += 1;
        if left == 1 {
            self.clicks += 1;
        }
        if left > 0 {
            self.send.get().unwrap().call(left - 1);
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        self.send.get_or_init(|| cx.callback(|left| left));
        if self.updates > self.clicks {
            label("done")
        } else {
            button("go").on_click(cx.message(1))
        }
    }
}

#[test]
fn follow_up_retires_a_button_before_the_next_click_in_the_batch() {
    let mut ui = Driver::new(Chain::default());
    ui.dispatch(Resize(200, 100));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    for event in [Down(30, 30), Up(30, 30), Down(30, 30), Up(30, 30)] {
        assert!(ui.inbox().post(event));
    }
    ui.drain();
    assert_eq!(ui.component().clicks, 1);
    assert_eq!(ui.component().updates, 2);
}

#[test]
fn external_updates_wait_behind_an_existing_callback_backlog() {
    let mut ui = Driver::new(Chain::default());
    for _ in 0..200 {
        ui.component().send.get().unwrap().call(0);
    }
    ui.update(1);
    assert_eq!(ui.component().clicks, 0);
    assert!(!ui.inbox().is_empty());
    ui.drain();
    ui.drain();
    assert_eq!(ui.component().updates, 202);
    assert_eq!(ui.component().clicks, 1);
    assert!(ui.inbox().is_empty());
}

#[test]
fn callback_work_is_visible_to_the_host_and_long_chains_yield() {
    let mut ui = Driver::new(Chain::default());
    let inbox = ui.inbox();
    ui.update(1);
    assert_eq!(ui.component().updates, 2);
    let send = ui.component().send.get().unwrap().clone();
    send.call(1000);
    assert!(!inbox.is_empty());
    ui.dispatch(Resize(200, 100));
    assert_eq!(ui.size(), (200, 100));
    assert!((3..1003).contains(&ui.component().updates));
    assert!(!inbox.is_empty());
    for _ in 0..1000 {
        if inbox.is_empty() {
            break;
        }
        ui.drain();
    }
    assert_eq!(ui.component().updates, 1003);
    assert!(inbox.is_empty());
    drop(ui);
    send.call(1);
    assert!(inbox.is_empty());
}

#[derive(Default)]
struct Editor {
    docs: [std::rc::Rc<String>; 2],
    current: usize,
    posts: RefCell<Option<Inbox>>,
    turns: usize,
}

#[derive(Clone)]
enum Edit {
    Change(TextEdit),
    Switch,
    Post,
}

impl Component for Editor {
    type Message = Edit;

    fn update(&mut self, message: Edit, _: &mut Context<Self>) {
        match message {
            Edit::Change(change) => change.apply(&mut self.docs[self.current]),
            Edit::Switch => self.current ^= 1,
            Edit::Post => {
                self.turns += 1;
                if self.turns < 10000 {
                    assert!(self.posts.borrow().as_ref().unwrap().post(Enter));
                }
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        field(
            &self.docs[self.current],
            cx.callback(Edit::Change),
            cx.message(Edit::Post),
        )
    }
}

#[test]
fn external_change_cannot_overtake_an_admitted_edit() {
    let mut ui = Driver::new(Editor::default());
    ui.dispatch(Tab { reverse: false });
    assert!(ui.inbox().post(Text('X')));
    ui.update(Edit::Switch);
    ui.drain();
    assert_eq!(
        ui.component().docs.each_ref().map(|s| s.as_str()),
        ["X", ""]
    );
}

#[test]
fn control_characters_never_reach_the_model() {
    let mut ui = Driver::new(Editor::default());
    ui.dispatch(Tab { reverse: false });
    for c in ['\r', '\n', '\t', '\0', '\u{7f}', 'a'] {
        ui.dispatch(Text(c));
    }
    assert_eq!(ui.component().docs[0].as_str(), "a");
}

#[test]
fn resize_burst_preserves_press_cancellation_and_later_input() {
    for width in [0, 40] {
        let mut ui = list();
        let inbox = ui.inbox();
        assert!(inbox.post(Down(25, 40)));
        assert!(inbox.post(Resize(width, 180)));
        for w in 100..1100 {
            assert!(inbox.post(Resize(w, 180)));
        }
        assert!(inbox.post(Up(25, 40)));
        ui.drain();
        assert_eq!(ui.size(), (1099, 180));
        assert!(ui.component().log.is_empty());
        assert!(ui.rows().next().unwrap().focused);
    }
}

#[test]
fn release_outside_a_smaller_client_cannot_click_the_old_bounds() {
    let mut ui = list();
    ui.dispatch(Down(220, 40));
    ui.dispatch(Resize(150, 180));
    ui.dispatch(Up(220, 40));
    assert!(ui.component().log.is_empty());
    assert!(!ui.rows().next().unwrap().pressed);
}

#[test]
fn edit_proposals_follow_the_accepted_line_within_a_batch() {
    #[derive(Default)]
    struct Line {
        text: std::rc::Rc<String>,
        proposals: usize,
    }
    impl Component for Line {
        type Message = Option<TextEdit>;
        fn update(&mut self, message: Self::Message, _: &mut Context<Self>) {
            self.proposals += 1;
            match message.unwrap() {
                TextEdit::Append('!') => (),
                TextEdit::Append(c) => {
                    TextEdit::Append(c.to_ascii_uppercase()).apply(&mut self.text);
                }
                change => change.apply(&mut self.text),
            }
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            field(&self.text, cx.callback(Some), cx.message(None))
        }
    }
    let mut ui = Driver::new(Line::default());
    ui.dispatch(Resize(240, 100));
    for event in [
        Tab { reverse: false },
        Backspace,
        Text('a'),
        Text('!'),
        Text('🍎'),
        Backspace,
        Text('b'),
    ] {
        assert!(ui.inbox().post(event));
    }
    ui.drain();
    assert_eq!(ui.component().proposals, 5);
    assert_eq!(ui.rows().next().unwrap().text, "AB");
}

#[test]
fn backlog_is_bounded_and_rejected_input_does_not_overtake_accepted_edits() {
    let mut ui = Driver::new(Editor::default());
    ui.dispatch(Tab { reverse: false });
    let inbox = ui.inbox();
    let admitted = (0..10000).take_while(|_| inbox.post(Text('x'))).count();
    assert!((1..=256).contains(&admitted));
    assert!(!inbox.post(Text('z')));
    ui.update(Edit::Switch);
    ui.dispatch(Text('y'));
    assert_eq!(ui.component().docs[0].as_str(), "x".repeat(admitted));
    assert_eq!(ui.component().docs[1].as_str(), "y");
}

#[test]
fn wheel_burst_preserves_direction_changes_at_scroll_limits() {
    let mut ui = list();
    ui.dispatch(Resize(200, 60));
    let inbox = ui.inbox();
    for _ in 0..100_000 {
        assert!(inbox.post(Scroll(1)));
    }
    assert!(inbox.post(Scroll(-10)));
    ui.drain();
    assert_eq!(ui.rows().last().unwrap().top, 6);
}

#[test]
fn a_reentrant_wheel_event_cannot_join_the_current_turn() {
    struct Feed(RefCell<Option<Inbox>>);
    impl Component for Feed {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Context<Self>) {
            assert!(self.0.borrow().as_ref().unwrap().post(Scroll(7)));
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            column()
                .child(button("post").on_click(cx.message(())))
                .child(label("tail"))
                .into()
        }
    }
    let mut ui = Driver::new(Feed(RefCell::default()));
    ui.dispatch(Resize(200, 60));
    ui.dispatch(Tab { reverse: false });
    let inbox = ui.inbox();
    ui.component().0.replace(Some(inbox.clone()));
    assert!(inbox.post(Enter));
    assert!(inbox.post(Scroll(3)));
    ui.drain();
    assert_eq!(ui.rows().next().unwrap().top, 13);
    ui.drain();
    assert_eq!(ui.rows().next().unwrap().top, 6);
}

#[test]
fn work_posted_by_an_update_yields_and_does_not_outlive_the_driver() {
    let mut ui = Driver::new(Editor::default());
    let inbox = ui.inbox();
    ui.component().posts.replace(Some(inbox.clone()));
    assert!(inbox.post(Tab { reverse: false }));
    assert!(inbox.post(Enter));
    ui.drain();
    assert_eq!(ui.component().turns, 1);
    assert!(!inbox.is_empty());
    ui.drain();
    assert_eq!(ui.component().turns, 2);
    drop(ui);
    assert!(!inbox.post(Enter));
    assert!(inbox.is_empty());
}

#[test]
fn a_held_press_tracks_the_sample_instance_not_the_row_or_reused_pid() {
    let mut ui = list();
    let sample = |start| {
        Message::Show(
            (start..start + 10000)
                .map(|id| (id, "process", true))
                .collect(),
        )
    };
    ui.update(sample(10));
    ui.dispatch(Scroll(52 * 4000));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Down(50, 40));
    ui.update(sample(11));
    assert_eq!(ui.rows().next().unwrap().top, -32);
    assert!(ui.rows().next().unwrap().pressed);
    ui.dispatch(Up(50, 40));
    assert_eq!(ui.component().log, ["process"]);
    ui.update(sample(10));
    ui.dispatch(Scroll(52 * 4000));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Down(50, 40));
    ui.update(sample(20000));
    ui.dispatch(Up(50, 40));
    assert_eq!(ui.component().log, ["process"]);
}

#[test]
fn a_stale_hit_does_not_blur_the_surviving_control() {
    let mut ui = list();
    ui.dispatch(Tab { reverse: true });
    ui.update(Message::Show(vec![(2, "other", true)]));
    ui.dispatch(Down(50, 40));
    ui.dispatch(Up(50, 40));
    assert!(ui.rows().next().unwrap().focused);
    assert!(ui.component().log.is_empty());
    ui.dispatch(Down(5, 5));
    assert!(!ui.rows().next().unwrap().focused);
}

#[test]
fn minimize_does_not_change_which_focus_a_resize_follows() {
    for minimized in [false, true] {
        let mut ui = list();
        ui.dispatch(Tab { reverse: true });
        if minimized {
            ui.dispatch(Resize(0, 0));
            ui.dispatch(Resize(0, 0));
        }
        ui.dispatch(Resize(300, 60));
        assert!(ui.rows().any(|r| r.focused && r.text == "other"));
        ui.dispatch(Scroll(-100));
        if minimized {
            ui.dispatch(Resize(0, 0));
        }
        ui.dispatch(Resize(300, 55));
        assert!(!ui.rows().any(|r| r.focused));
    }
}

#[test]
fn model_update_and_reentrant_post_have_a_total_order() {
    let mut ui = Driver::new(Editor::default());
    ui.component().posts.replace(Some(ui.inbox()));
    assert!(ui.inbox().post(Tab { reverse: false }));
    assert!(ui.inbox().post(Enter));
    ui.update(Edit::Switch);
    assert_eq!(ui.component().turns, 1);
    assert!(!ui.inbox().is_empty());
    ui.drain();
    assert_eq!(ui.component().turns, 2);
}

#[test]
fn resize_reveals_visible_focus_and_rejects_outside_presses() {
    let mut ui = list();
    ui.dispatch(Tab { reverse: true });
    ui.dispatch(Resize(300, 60));
    assert!(
        ui.rows()
            .any(|r| r.focused && r.top >= 0 && r.top + r.height <= 60)
    );
    ui.dispatch(Resize(0, 0));
    ui.dispatch(Down(50, 40));
    ui.dispatch(Up(50, 40));
    assert!(ui.component().log.is_empty());
}

#[test]
fn no_content_width_cancels_old_hits_and_held_presses() {
    for held in [false, true] {
        let mut ui = list();
        if held {
            ui.dispatch(Down(25, 40));
        }
        ui.dispatch(Resize(40, 180));
        assert_eq!(ui.rows().count(), 0);
        if !held {
            ui.dispatch(Down(25, 40));
        }
        ui.dispatch(Resize(300, 180));
        ui.dispatch(Up(25, 40));
        assert!(ui.component().log.is_empty());
    }
}

#[derive(Default)]
struct List {
    items: Vec<(u64, &'static str, bool)>,
    log: Vec<&'static str>,
}

#[derive(Clone)]
enum Message {
    Show(Vec<(u64, &'static str, bool)>),
    Click(&'static str),
}

impl Component for List {
    type Message = Message;

    fn update(&mut self, msg: Message, _: &mut Context<Self>) {
        match msg {
            Message::Show(items) => self.items = items,
            Message::Click(name) => {
                self.log.push(name);
                self.items.retain(|item| item.1 != name);
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .children(self.items.iter().map(|&(key, name, enabled)| {
                button(name)
                    .key(key)
                    .on_click(cx.message(Message::Click(name)))
                    .enabled(enabled)
            }))
            .into()
    }
}

fn list() -> Driver<List> {
    let mut ui = Driver::new(List::default());
    ui.dispatch(Resize(300, 180));
    ui.update(Message::Show(vec![(1, "old", true), (2, "other", true)]));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui
}

#[test]
#[should_panic(expected = "duplicate sibling key")]
fn duplicate_keys_are_invalid_even_when_disabled() {
    list().update(Message::Show(vec![(1, "old", true), (1, "other", false)]));
}

#[test]
fn lost_submission_uses_old_positions_but_current_actions() {
    let mut ui = list();
    ui.dispatch(Down(50, 40));
    ui.update(Message::Show(vec![(2, "other", true), (1, "new", true)]));
    assert!(ui.rows().last().unwrap().pressed);
    ui.render(|_| Ok::<_, ()>(false)).unwrap();
    assert_eq!(ui.render(|_| Err("draw failed")), Err("draw failed"));
    ui.dispatch(Up(50, 40));
    assert_eq!(ui.component().log, ["new"]);
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Down(50, 40));
    ui.dispatch(Up(50, 40));
    assert_eq!(ui.component().log, ["new", "other"]);
}

#[test]
fn removal_and_return_do_not_resurrect_submitted_hits() {
    let mut ui = list();
    ui.dispatch(Down(50, 40));
    ui.update(Message::Show(vec![]));
    ui.update(Message::Show(vec![(1, "new", true)]));
    ui.dispatch(Up(50, 40));
    ui.dispatch(Down(50, 40));
    assert!(!ui.rows().next().unwrap().pressed);
    ui.dispatch(Up(50, 40));
    assert!(ui.component().log.is_empty());
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Down(50, 40));
    ui.dispatch(Up(50, 40));
    assert_eq!(ui.component().log, ["new"]);
}

#[test]
fn disabling_cancels_and_cannot_arm_a_future_action() {
    let mut ui = list();
    for acquire in [true, false] {
        if acquire {
            ui.dispatch(Down(50, 40));
        }
        ui.update(Message::Show(vec![(1, "old", false)]));
        if !acquire {
            ui.dispatch(Down(50, 40));
        }
        ui.update(Message::Show(vec![(1, "old", true)]));
        ui.dispatch(Up(50, 40));
        assert!(!ui.rows().next().unwrap().focused);
        assert!(ui.component().log.is_empty());
    }
}

#[test]
fn settle_each_action_before_the_next_key_without_an_intervening_frame() {
    let mut ui = list();
    for event in [
        Tab { reverse: false },
        Enter,
        Enter,
        Tab { reverse: true },
        Enter,
    ] {
        ui.dispatch(event);
    }
    assert_eq!(ui.component().log, ["old", "other"]);
    assert_eq!(ui.rows().count(), 0);
}

#[test]
fn capture_loss_cancels_a_click_without_removing_keyboard_focus() {
    let mut ui = list();
    for event in [Down(50, 40), Cancel, Up(50, 40)] {
        ui.dispatch(event);
    }
    assert!(ui.component().log.is_empty());
    ui.dispatch(Enter);
    assert_eq!(ui.component().log, ["old"]);
}

#[test]
fn input_received_during_submission_stays_bound_to_the_preceding_frame() {
    let mut ui = list();
    ui.update(Message::Show(vec![(2, "other", true), (1, "new", true)]));
    let inbox = ui.inbox();
    ui.render(|frame| {
        assert!(inbox.post(Down(50, 40)));
        assert!(inbox.post(Up(50, 40)));
        assert!(frame.component().log.is_empty());
        Ok::<_, ()>(true)
    })
    .unwrap();
    assert!(ui.component().log.is_empty());
    ui.drain();
    assert_eq!(ui.component().log, ["new"]);
}

#[test]
fn tab_skips_disabled_rows_and_reveals_the_destination_after_restore() {
    let mut ui = list();
    ui.update(Message::Show(vec![
        (1, "old", true),
        (2, "skip", false),
        (3, "end", true),
    ]));
    ui.dispatch(Resize(0, 0));
    ui.dispatch(Tab { reverse: false });
    ui.dispatch(Tab { reverse: false });
    assert_eq!(ui.rows().count(), 0);
    ui.dispatch(Resize(320, 80));
    assert!(
        ui.rows()
            .any(|r| r.focused && r.text == "end" && r.top + r.height <= 80)
    );
}
