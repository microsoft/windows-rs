use super::*;
use windows_ui::testing::*;

fn feed() -> Harness<Messages> {
    Harness::new(Messages::default()).size(480.0, 440.0)
}

fn message(index: usize) -> Query {
    Query::name(&format!("Message {}", index + 1))
}

fn rows(ui: &Harness<Messages>) -> Vec<Found> {
    ui.find_all(&Query::role(Role::ListItem))
}

fn viewport(ui: &Harness<Messages>) -> Rect {
    ui.find(Query::role(Role::ScrollView)).bounds()
}

fn assert_latest(ui: &Harness<Messages>) {
    let last = ui.find(message(ui.component().len() - 1));
    assert_eq!(last.bounds().bottom, viewport(ui).bottom);
    let rows = rows(ui);
    assert!(rows[0].bounds().top <= viewport(ui).top);
    for pair in rows.windows(2) {
        assert_eq!(pair[0].bounds().bottom, pair[1].bounds().top);
    }
}

#[test]
fn opens_at_the_latest_message_and_rewraps_from_the_bottom() {
    let ui = Harness::new(Messages::default());
    assert_latest(&ui);
    let ui = ui.size(360.0, 540.0);
    assert_latest(&ui);
    assert!(ui.try_find(message(0)).is_none());
    let rows = rows(&ui);
    assert!((2..20).contains(&rows.len()));
    assert!(
        rows.iter()
            .any(|row| row.bounds().height() != rows[0].bounds().height())
    );
}

#[test]
fn a_long_turn_stays_at_the_end_at_fractional_scale() {
    let mut ui = feed().scale(1.5);
    ui.send(Message::Draft("stream ".repeat(160)));
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.component().len(), HISTORY + 2);
    for _ in 0..12 {
        ui.advance(Duration::from_millis(360));
        let bottom = ui.find(message(HISTORY + 1)).bounds().bottom;
        assert!(
            (bottom - viewport(&ui).bottom).abs() < 0.1,
            "{bottom} {:?}",
            viewport(&ui)
        );
    }
}

#[test]
fn a_reference_opens_the_original_without_building_intervening_messages() {
    let mut ui = feed();
    ui.click(Query::name("Message #4627"));
    let original = ui.find(message(4626));
    assert_eq!(original.bounds().top, viewport(&ui).top);
    assert_eq!(original.selected(), Some(true));
    assert!(ui.try_find(message(HISTORY - 1)).is_none());
    ui.click(Query::name("Latest"));
    assert_latest(&ui);
}

#[test]
fn a_jump_from_history_can_move_in_either_direction() {
    let mut ui = feed();
    for number in [1, 7462, 315, 9999, 10_000] {
        ui.send(Message::Number(number.to_string()));
        ui.click(Query::name("Jump"));
        let row = ui.find(message(number - 1));
        assert!(row.is_visible(), "{number} {:?}", row.bounds());
        assert_eq!(row.selected(), Some(true));
        if number < 9999 {
            assert_eq!(row.bounds().top, viewport(&ui).top);
        }
    }
}

#[test]
fn resizing_while_reading_history_keeps_the_first_message() {
    let mut ui = feed();
    ui.send(Message::Number("4627".into()));
    ui.click(Query::name("Jump"));
    for _ in 0..8 {
        ui.wheel(Query::role(Role::ScrollView), -3.0);
    }
    let first = rows(&ui).remove(0);
    ui = ui.size(420.0, 440.0);
    assert_eq!(
        ui.find(Query::name(first.name())).bounds().top,
        first.bounds().top
    );
}

#[test]
fn scrolling_back_moves_the_previous_line_by_the_wheel_distance() {
    let mut ui = feed();
    for _ in 0..24 {
        let row = rows(&ui)
            .into_iter()
            .find(|row| {
                row.bounds().top >= viewport(&ui).top
                    && row.bounds().top < viewport(&ui).bottom - 48.0
            })
            .unwrap();
        ui.wheel(Query::role(Role::ScrollView), 1.0);
        assert_eq!(
            ui.find(Query::name(row.name())).bounds().top,
            row.bounds().top + 48.0
        );
        ui.send(Message::Draft("draft".into()));
        assert_eq!(
            ui.find(Query::name(row.name())).bounds().top,
            row.bounds().top + 48.0
        );
    }
}

#[test]
fn dragging_the_scrollbar_during_a_reply_can_leave_and_rejoin_the_end() {
    let mut ui = feed();
    ui.type_text("scroll");
    ui.key(VirtualKey::Enter);
    let view = viewport(&ui);
    let thumb = Vector2::new(view.right - 6.0, view.bottom - 12.0);
    let middle = Vector2::new(thumb.x, view.top + view.height() / 2.0);
    ui.pointer(Pointer::Down(thumb, 1));
    ui.pointer(Pointer::Move(middle));
    assert!(ui.try_find(message(HISTORY + 1)).is_none());
    let first = rows(&ui).remove(0);
    ui.advance(Duration::from_secs(1));
    assert_eq!(ui.find(Query::name(first.name())).bounds(), first.bounds());
    ui.pointer(Pointer::Move(thumb));
    ui.pointer(Pointer::Up(thumb));
    assert_latest(&ui);
    ui.advance(Duration::from_secs(2));
    assert_latest(&ui);
}

#[test]
fn jumping_to_a_question_after_its_reply_grew_offscreen() {
    let mut ui = feed().size(400.0, 340.0);
    ui.type_text("Compare 42 and 5000");
    ui.key(VirtualKey::Enter);
    ui.send(Message::Jump(Some(0)));
    ui.advance(Duration::from_secs(10));
    ui.send(Message::Jump(Some(HISTORY)));
    assert_eq!(ui.find(message(HISTORY)).bounds().top, viewport(&ui).top);
}

#[test]
fn revealing_the_end_cancels_a_glide_even_if_its_first_step_rounds_to_zero_pixels() {
    for (notches, request) in [
        (12.0, Message::Latest),
        (0.03, Message::Latest),
        (0.03, Message::Jump(Some(HISTORY - 1))),
    ] {
        let mut ui = feed();
        ui.set_animate(true);
        ui.wheel(Query::role(Role::ScrollView), notches);
        ui.send(request);
        ui.advance(Duration::from_secs(1));
        assert_latest(&ui);
    }
}

#[test]
fn a_glide_away_from_a_streaming_reply_stays_detached_until_scrolled_back() {
    let mut ui = feed();
    ui.set_animate(true);
    ui.type_text("scroll");
    ui.key(VirtualKey::Enter);
    ui.wheel(Query::role(Role::ScrollView), 12.0);
    ui.advance(Duration::from_millis(250));
    assert!(ui.try_find(message(HISTORY + 1)).is_none());
    let row = rows(&ui).remove(0);
    ui.advance(Duration::from_secs(1));
    assert_eq!(ui.find(Query::name(row.name())).bounds(), row.bounds());
    ui.wheel(Query::role(Role::ScrollView), -100.0);
    ui.advance(Duration::from_millis(250));
    assert_latest(&ui);
    ui.advance(Duration::from_secs(2));
    assert_latest(&ui);
}

#[test]
fn reading_history_during_a_reply_keeps_the_same_text_in_place() {
    let mut ui = feed();
    ui.focus(Query::id("draft"));
    ui.type_text("How does scrolling work?");
    ui.key(VirtualKey::Enter);
    assert_latest(&ui);
    ui.advance(Duration::from_secs(1));
    assert_latest(&ui);
    ui.wheel(Query::role(Role::ScrollView), 20.0);
    let row = rows(&ui).into_iter().find(|row| row.is_visible()).unwrap();
    ui.click(Query::name(row.name()));
    ui.advance(Duration::from_secs(1));
    let same = ui.find(Query::name(row.name()));
    assert_eq!(same.bounds(), row.bounds());
    assert_eq!(same.selected(), Some(true));
    ui.click(Query::name("Latest"));
    assert_latest(&ui);
    ui.advance(Duration::from_secs(20));
    assert_latest(&ui);
    ui.find(Query::name("Send"));
}

#[test]
fn the_reply_uses_the_requested_build_and_recovers_from_an_unknown_one() {
    let mut ui = feed();
    for question in ["Build 9000", "Compare builds 2314 and 5000"] {
        ui.type_text(question);
        ui.key(VirtualKey::Enter);
        ui.advance(Duration::from_secs(12));
    }
    assert!(ui.component().turns[0].answer.contains("9000"));
    let answer = ui.component().turns[1].answer.clone();
    assert!(answer.contains("2314") && answer.contains("5000"));
    ui.click(Query::name("Message #4627").inside(message(HISTORY + 3)));
    assert_eq!(ui.find(message(4626)).selected(), Some(true));
}

#[test]
fn stopping_immediately_keeps_a_partial_answer_and_allows_a_new_question() {
    let mut ui = feed();
    ui.type_text("scroll");
    ui.key(VirtualKey::Enter);
    ui.click(Query::name("Stop"));
    assert!(!ui.component().turns[0].answer.is_empty());
    ui.type_text("Compare builds 42 and 5000");
    ui.key(VirtualKey::Enter);
    ui.advance(Duration::from_secs(10));
    assert_eq!(
        ui.component().turns[1].answer,
        builds::reply("42 5000").text
    );
}

#[test]
fn jump_realizes_a_distant_message_and_stop_preserves_the_next_draft() {
    let mut ui = feed();
    ui.focus(Query::id("jump"));
    ui.type_text("4627");
    ui.key(VirtualKey::Enter);
    let target = ui.find(message(4626));
    assert!(target.is_visible() && target.bounds().top >= viewport(&ui).top);
    assert!(rows(&ui).len() < 20);
    ui.focus(Query::id("draft"));
    ui.type_text("Show me an example");
    ui.click(Query::name("Send"));
    assert_latest(&ui);
    ui.advance(Duration::from_millis(600));
    ui.type_text("Next question");
    ui.click(Query::name("Stop"));
    let partial = ui.component().turns.last().unwrap().answer.clone();
    assert!(!partial.is_empty());
    ui.advance(Duration::from_secs(10));
    assert_eq!(ui.component().turns.last().unwrap().answer, partial);
    assert_eq!(ui.find(Query::id("draft")).text(), Some("Next question"));
}
