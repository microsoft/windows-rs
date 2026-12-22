//! Wrapping checks on the internal scroll state, scrollbar track and thumb, caret rects, document
//! lines, and horizontal UI Automation scrolling. The rest are in `tests/behavior/wrap.rs`.

use super::*;

/// A text area that wraps or not, in a scroll view that scrolls horizontally when it does not.
struct Wide {
    value: Rope,
    wrap: bool,
    height: f32,
    session: Option<TextSession>,
}

#[derive(Clone)]
enum WideMessage {
    Changed(Rope),
    Wrap(bool),
    Select(Range<usize>),
    Session(Option<TextSession>),
}

impl Component for Wide {
    type Message = WideMessage;

    fn update(&mut self, message: WideMessage, cx: &mut Context<Self>) {
        match message {
            WideMessage::Changed(value) => self.value = value,
            WideMessage::Wrap(wrap) => self.wrap = wrap,
            WideMessage::Select(range) => cx.select_text("area", range),
            WideMessage::Session(session) => self.session = session,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut area = text_area(self.value.clone())
            .id("area")
            .wrap(self.wrap)
            .on_change(cx.callback(WideMessage::Changed));
        if let Some(session) = &self.session {
            area = area.session(session);
        }
        column()
            .child(
                scroll_view(area)
                    .horizontal(!self.wrap)
                    .height(Length::Fixed(self.height)),
            )
            .child(button("After"))
            .into()
    }
}

/// A long first line ending in "end", then a short one.
fn long_text() -> String {
    format!("{}end\nshort", "word ".repeat(60))
}

/// An unwrapped area holding [`long_text`], focused with the caret at the start.
fn wide() -> Ui<Wide> {
    wide_with(long_text(), 100.0)
}

/// An unwrapped area holding `text` in a view `height` DIPs tall, focused at the start.
fn wide_with(text: String, height: f32) -> Ui<Wide> {
    let mut ui = unwrapped_area(text, height);
    click_at(&mut ui, Vector2::new(2.0, 2.0));
    present(&mut ui);
    ui
}

fn unwrapped_area(text: String, height: f32) -> Ui<Wide> {
    let mut ui = new_ui(Wide {
        value: text.into(),
        wrap: false,
        height,
        session: None,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
}

fn view_node(ui: &Ui<Wide>) -> &Node {
    &ui.root(MAIN).children[0]
}

fn scroll_state(ui: &Ui<Wide>) -> &ScrollState {
    match &view_node(ui).kind {
        NodeKind::Scroll(scroll) => scroll,
        _ => panic!(),
    }
}

fn area_bounds(ui: &Ui<Wide>) -> Rect {
    view_node(ui).children[0].bounds
}

fn deliver(ui: &mut Ui<Wide>, message: WideMessage) {
    ui.queue(message);
    ui.update();
    while let Some(effects) = ui.resolve_requests() {
        for call in effects.calls {
            call();
        }
        ui.update();
    }
    present(ui);
}

#[test]
fn an_unwrapped_area_grows_as_idle_ticks_reach_a_wide_line() {
    // The wide line is past the initial measurement but within the first idle batch.
    let mut text = "short\n".repeat(2000);
    text.push_str(&long_text());
    let mut ui = wide_with(text, 100.0);
    assert!(scroll_state(&ui).scrollbar_x().is_none());
    assert!(ui.animating());
    ui.tick(base() + Duration::from_millis(16));
    present(&mut ui);
    assert!(!ui.animating());
    let scroll = scroll_state(&ui);
    assert!(scroll.scrollbar_x().is_some());
    assert_eq!(scroll.extent_x, area_bounds(&ui).width());
    assert_eq!(scroll.offset_x, 0.0);
}

#[test]
fn unwrapped_text_area_scrolls_horizontally_under_a_scrollbar() {
    let mut ui = wide();
    assert_eq!(painted_lines(&mut ui), 2);
    let area = area_bounds(&ui);
    let scroll = scroll_state(&ui);
    assert_eq!(scroll.extent_x, area.width());
    // The horizontal scrollbar takes space under the viewport.
    let bounds = view_node(&ui).bounds;
    assert_eq!(
        scroll.viewport.bottom,
        bounds.bottom - theme::SCROLLBAR_WIDTH
    );
    assert_eq!(scroll.viewport.width(), bounds.width());
    assert!(scroll.scrollbar_x().is_some());

    // Wrapping again fits the viewport to the view and drops the bar.
    deliver(&mut ui, WideMessage::Wrap(true));
    let scroll = scroll_state(&ui);
    assert_eq!(scroll.viewport, view_node(&ui).bounds);
    assert_eq!(scroll.offset_x, 0.0);
    assert!(scroll.scrollbar_x().is_none());
    assert!(painted_lines(&mut ui) > 5);

    deliver(&mut ui, WideMessage::Wrap(false));
    assert_eq!(painted_lines(&mut ui), 2);
}

#[test]
fn an_unwrapped_rtl_area_starts_at_the_right_and_keeps_its_caret_in_view() {
    let mut ui = wide_with("אבג ".repeat(60) + "\nאבג", 100.0);
    deliver(&mut ui, WideMessage::Select(0..0));
    let scroll = scroll_state(&ui);
    assert!(scroll.max_offset_x() - scroll.offset_x < 1.0);
    key(&mut ui, VirtualKey::End, false);
    present(&mut ui);
    assert!(scroll_state(&ui).offset_x < 1.0);
    key(&mut ui, VirtualKey::Down, false);
    key(&mut ui, VirtualKey::Home, false);
    present(&mut ui);
    let scroll = scroll_state(&ui);
    assert!(scroll.max_offset_x() - scroll.offset_x < 1.0);
}

#[test]
fn measuring_a_wider_line_keeps_the_start_of_an_rtl_area_in_view() {
    let mut ui = wide_with("אבג\n".repeat(2000) + &"אבג ".repeat(60), 100.0);
    deliver(&mut ui, WideMessage::Select(0..0));
    assert!(scroll_state(&ui).scrollbar_x().is_none());
    ui.tick(base() + Duration::from_millis(16));
    present(&mut ui);
    let scroll = scroll_state(&ui);
    assert!(scroll.max_offset_x() > 0.0);
    assert!(scroll.max_offset_x() - scroll.offset_x < 1.0);
}

#[test]
fn resizing_preserves_the_readers_columns_in_an_unwrapped_rtl_area() {
    let mut ui = unwrapped_area("אבג ".repeat(60), 100.0);
    let scroll = scroll_state(&ui);
    assert!(scroll.max_offset_x() - scroll.offset_x < 1.0);
    click_at(&mut ui, Vector2::new(2.0, 2.0));
    present(&mut ui);
    let caret = ui.text_input(MAIN).unwrap().1;
    assert!(caret.left >= 9.0 && caret.left < 12.0);
    send(
        &mut ui,
        Event::Wheel {
            point: Vector2::new(100.0, 40.0),
            amount: WheelAmount::Lines(3.0),
            notches: 1.0,
            axis: Axis::Horizontal,
            ctrl: false,
        },
    );
    present(&mut ui);
    let right = area_bounds(&ui).right;
    assert!(right > 300.0 + 3.0 * theme::SCROLL_LINE);
    ui.resize(MAIN, Vector2::new(400.0, 300.0));
    present(&mut ui);
    assert_eq!(area_bounds(&ui).right, right + 100.0);
}

#[test]
fn restoring_an_rtl_session_keeps_the_distance_from_the_right() {
    let mut ui = unwrapped_area("אבג ".repeat(60), 100.0);
    let session = TextSession::new();
    deliver(&mut ui, WideMessage::Session(Some(session.clone())));
    deliver(&mut ui, WideMessage::Select(210..210));
    let right = area_bounds(&ui).right;
    assert!(right > 300.0);
    deliver(&mut ui, WideMessage::Session(None));
    ui.resize(MAIN, Vector2::new(400.0, 300.0));
    deliver(&mut ui, WideMessage::Session(Some(session)));
    assert_eq!(area_bounds(&ui).right, right + 100.0);
}

#[test]
fn resizing_during_an_rtl_glide_keeps_its_destination_in_range() {
    let mut ui = unwrapped_area("אבג ".repeat(60), 100.0);
    ui.set_animate(true);
    let wheel = |ui: &mut Ui<Wide>, lines: f32| {
        send(
            ui,
            Event::Wheel {
                point: Vector2::new(100.0, 40.0),
                amount: WheelAmount::Lines(lines),
                notches: lines.signum(),
                axis: Axis::Horizontal,
                ctrl: false,
            },
        );
    };
    wheel(&mut ui, 100.0);
    ui.tick(base());
    ui.tick(at(70));
    present(&mut ui);
    assert_eq!(scroll_state(&ui).glide_x.as_ref().unwrap().to, 0.0);
    ui.resize(MAIN, Vector2::new(650.0, 300.0));
    present(&mut ui);
    assert_eq!(scroll_state(&ui).offset_x, 0.0);
    ui.tick(at(86));
    present(&mut ui);
    assert_eq!(scroll_state(&ui).offset_x, 0.0);
    wheel(&mut ui, -1.0);
    present(&mut ui);
    assert_eq!(
        scroll_state(&ui).glide_x.as_ref().unwrap().to,
        theme::SCROLL_LINE as f64
    );
}

#[test]
fn caret_moves_scroll_an_unwrapped_area_horizontally() {
    let mut ui = wide();
    key(&mut ui, VirtualKey::End, false);
    ui.prepare();
    let scroll = scroll_state(&ui);
    let viewport = scroll.viewport;
    // The end of the longest line shows its margin at the right edge of the view; the area's
    // width is rounded up to a pixel.
    assert!(scroll.max_offset_x() - scroll.offset_x < 1.0);
    let (_, caret) = ui.text_input(MAIN).unwrap();
    assert!(caret.left >= viewport.left && caret.right <= viewport.right);

    // Typing keeps the caret in view as the line grows.
    send(&mut ui, Event::Char('s'));
    present(&mut ui);
    let scroll = scroll_state(&ui);
    assert!(scroll.max_offset_x() - scroll.offset_x < 1.0);
    let (_, caret) = ui.text_input(MAIN).unwrap();
    assert!(caret.right <= viewport.right);

    // The start of the next line is at the left edge.
    key(&mut ui, VirtualKey::Down, false);
    key(&mut ui, VirtualKey::Home, false);
    ui.prepare();
    assert_eq!(scroll_state(&ui).offset_x, 0.0);

    // Focusing the area, which spans the view, keeps the columns the reader scrolled to.
    key(&mut ui, VirtualKey::Up, false);
    key(&mut ui, VirtualKey::End, false);
    present(&mut ui);
    let offset = scroll_state(&ui).offset_x;
    assert!(offset > 0.0);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, true);
    present(&mut ui);
    assert_eq!(scroll_state(&ui).offset_x, offset);
}

#[test]
fn a_selection_ending_before_an_opposite_run_stays_visible() {
    let mut ui = wide_with(format!("abc {}", "אבג".repeat(100)), 100.0);
    key(&mut ui, VirtualKey::End, false);
    present(&mut ui);
    deliver(&mut ui, WideMessage::Select(0..4));
    assert_eq!(scroll_state(&ui).offset_x, 0.0);
}

#[test]
fn a_selection_crossing_directions_reveals_all_its_visual_runs() {
    let prefix = "אבג ".repeat(60);
    let run = "abcdefghijklmnop ";
    let mut ui = wide_with(format!("{prefix}{run}{}", "אבג ".repeat(60)), 100.0);
    key(&mut ui, VirtualKey::End, false);
    present(&mut ui);
    let range = prefix.len()..prefix.len() + run.len();
    deliver(&mut ui, WideMessage::Select(range.clone()));
    let area = &view_node(&ui).children[0];
    let NodeKind::TextField(field) = &area.kind else {
        panic!()
    };
    let doc = field.document().unwrap();
    let origin = field.origin(area.bounds, doc);
    for rect in doc.range_bounds(range) {
        assert!(
            rect.left + origin.x >= 0.0 && rect.right + origin.x <= 300.0,
            "{rect:?} {origin:?}"
        );
    }
}

#[test]
fn selecting_text_scrolls_an_unwrapped_area_to_it() {
    let mut ui = wide();
    let end = "word ".len() * 60;
    deliver(&mut ui, WideMessage::Select(end..end + 3));
    let scroll = scroll_state(&ui);
    assert!(scroll.offset_x > 0.0);
    let viewport = scroll.viewport;
    let (_, caret) = ui.text_input(MAIN).unwrap();
    assert!(caret.left >= viewport.left && caret.right <= viewport.right);

    // A range back at the start of the line scrolls back.
    deliver(&mut ui, WideMessage::Select(0..4));
    assert_eq!(scroll_state(&ui).offset_x, 0.0);
}

#[test]
fn horizontal_wheel_and_scrollbar_scroll_an_unwrapped_area() {
    let mut ui = wide();
    send(
        &mut ui,
        Event::Wheel {
            point: Vector2::new(100.0, 40.0),
            amount: WheelAmount::Lines(-3.0),
            notches: -1.0,
            axis: Axis::Horizontal,
            ctrl: false,
        },
    );
    present(&mut ui);
    assert_eq!(scroll_state(&ui).offset_x, 3.0 * theme::SCROLL_LINE as f64);

    // A press on the track after the thumb pages by the view's width.
    let scroll = scroll_state(&ui);
    let bar = scroll.scrollbar_x().unwrap();
    let y = (bar.track.top + bar.track.bottom) / 2.0;
    click_at(&mut ui, Vector2::new(bar.thumb.right + 20.0, y));
    present(&mut ui);
    let paged = 3.0 * theme::SCROLL_LINE as f64 + 300.0;
    assert_eq!(scroll_state(&ui).offset_x, paged);

    // Dragging the thumb to the end of the track scrolls to the end.
    let bar = scroll_state(&ui).scrollbar_x().unwrap();
    let start = Vector2::new((bar.thumb.left + bar.thumb.right) / 2.0, y);
    send(&mut ui, down(start));
    send(&mut ui, Event::PointerMove(Vector2::new(400.0, y)));
    send(&mut ui, Event::PointerUp(Vector2::new(400.0, y)));
    present(&mut ui);
    let scroll = scroll_state(&ui);
    assert_eq!(scroll.offset_x, scroll.max_offset_x());
}

#[test]
fn content_under_the_horizontal_scrollbar_takes_no_input() {
    let mut ui = wide();
    let caret = field_caret(&mut ui);
    // A press on the bar's track below the text pages rather than placing the caret.
    let bar = scroll_state(&ui).scrollbar_x().unwrap();
    click_at(
        &mut ui,
        Vector2::new(bar.thumb.right + 20.0, bar.track.bottom - 1.0),
    );
    present(&mut ui);
    assert_eq!(field_caret(&mut ui), caret);
    assert!(scroll_state(&ui).offset_x > 0.0);
}

#[test]
fn unwrapped_area_reports_and_takes_horizontal_scrolling_in_automation() {
    let mut ui = wide();
    let tree = ui.access(MAIN).unwrap();
    let view = tree
        .nodes
        .iter()
        .find(|node| node.role == Some(Role::ScrollView))
        .unwrap();
    let id = view.id;
    let scroll = view.scroll.unwrap();
    assert_eq!(scroll.horizontal.percent, Some(0.0));
    let extent = scroll_state(&ui).extent_x as f64;
    assert_eq!(scroll.horizontal.view, 300.0 / extent * 100.0);
    assert_eq!(scroll.vertical.percent, None);

    send(
        &mut ui,
        Event::Action {
            id,
            action: Action::Scroll(Axis::Horizontal, Scroll::Percent(100.0)),
        },
    );
    let (tree, _) = present(&mut ui).unwrap();
    let scroll = scroll_state(&ui);
    assert_eq!(scroll.offset_x, scroll.max_offset_x());
    let view = tree.nodes.iter().find(|node| node.id == id).unwrap();
    assert_eq!(view.scroll.unwrap().horizontal.percent, Some(100.0));

    // An area taller than the view is visible only above the horizontal scrollbar.
    deliver(
        &mut ui,
        WideMessage::Changed(format!("{}\n1\n2\n3\n4\n5", long_text()).into()),
    );
    let tree = ui.access(MAIN).unwrap();
    let area = tree
        .nodes
        .iter()
        .find(|node| node.automation_id == Some("area"))
        .unwrap();
    let viewport = scroll_state(&ui).viewport;
    assert!(area.bounds.bottom > viewport.bottom + theme::SCROLLBAR_WIDTH);
    assert_eq!(area.visible.bottom, viewport.bottom);

    // Nor is it drawn there: away from the thumb, the strip shows the window's background.
    let bar = scroll_state(&ui).scrollbar_x().unwrap();
    let x = ((bar.thumb.left - 20.0) as u32).max(10);
    let y = (bar.track.top + 2.0) as u32;
    let [strip, inside, background] = colors(&mut ui, [(x, y), (x, y - 6), (x, 290)]);
    assert_ne!(inside, background);
    assert_eq!(strip, background);
}

fn painted_lines(ui: &mut Ui<Wide>) -> usize {
    present(ui);
    match &view_node(ui).children[0].kind {
        NodeKind::TextField(field) => field.document().unwrap().lines().len(),
        _ => panic!(),
    }
}

fn painted_line_height(ui: &mut Ui<Wide>) -> f32 {
    present(ui);
    match &view_node(ui).children[0].kind {
        NodeKind::TextField(field) => field.document().unwrap().lines()[0].height,
        _ => panic!(),
    }
}

fn field_caret(ui: &mut Ui<Wide>) -> usize {
    ui.prepare();
    let id = view_node(ui).children[0].id;
    match &ui.root(MAIN).find(id).unwrap().kind {
        NodeKind::TextField(field) => field.caret,
        _ => panic!(),
    }
}

#[test]
fn page_down_in_an_unwrapped_area_pages_by_the_viewport_above_the_scrollbar() {
    // A height where the view's height and the viewport above the bar are different whole
    // numbers of lines.
    let mut ui = wide_with(format!("{}{}", long_text(), "\nline".repeat(40)), 110.0);
    let viewport = scroll_state(&ui).viewport.height();
    assert_eq!(viewport, 110.0 - theme::SCROLLBAR_WIDTH);
    let line = painted_line_height(&mut ui);
    key(&mut ui, VirtualKey::PageDown, false);
    present(&mut ui);
    // The caret, and the view with it, move by the nearest whole number of lines to what was
    // visible, so the line that was last is still shown.
    let offset = scroll_state(&ui).offset as f32;
    assert!(
        (offset - viewport).abs() <= line / 2.0,
        "{offset} for {viewport}"
    );
}
