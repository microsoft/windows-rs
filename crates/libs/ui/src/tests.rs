use super::*;
use windows_canvas::*;

struct Fixture {
    items: Vec<u64>,
    clicks: Vec<u64>,
    disabled: Vec<u64>,
    fill: bool,
}

#[derive(Clone)]
enum Message {
    Click(u64),
    Set(Vec<u64>),
    Disable(Vec<u64>),
}

impl Component for Fixture {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Click(item) => self.clicks.push(item),
            Message::Set(items) => self.items = items,
            Message::Disable(items) => self.disabled = items,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        if self.fill {
            return row()
                .child(label("fixed").width(Length::Fixed(100.0)))
                .child(label("one").width(Length::Fill(1.0)))
                .child(label("two").width(Length::Fill(2.0)))
                .into();
        }

        column()
            .children(self.items.iter().map(|item| {
                button(format!("Item {item}"))
                    .key(*item)
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0))
                    .enabled(!self.disabled.contains(item))
                    .on_click(cx.message(Message::Click(*item)))
            }))
            .into()
    }
}

fn fixture(items: &[u64]) -> Ui<Fixture> {
    let mut ui = new_ui(Fixture {
        items: items.to_vec(),
        clicks: Vec::new(),
        disabled: Vec::new(),
        fill: false,
    });
    ui.resize(Vector2::new(300.0, 300.0));
    ui
}

/// A window core whose clock starts at the returned base and whose waker does nothing.
fn new_ui<C: Component>(component: C) -> Ui<C> {
    Ui::new(TextSystem, component, base(), Waker::noop().clone())
}

/// A fixed clock origin for tests, so timer deadlines are relative to it.
fn base() -> Instant {
    static BASE: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *BASE.get_or_init(Instant::now)
}

fn present(ui: &mut Ui<impl Component>) {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    target
        .draw(|session| Direct2D::new(session).map(|surface| ui.paint(&surface)))
        .unwrap();
    ui.submitted();
}

fn send(ui: &mut Ui<impl Component>, event: Event) {
    for call in ui.event(event).calls {
        call();
    }
    ui.update();
}

fn down(point: Vector2) -> Event {
    Event::PointerDown {
        point,
        clicks: 1,
        shift: false,
    }
}

fn click_at(ui: &mut Ui<impl Component>, point: Vector2) {
    send(ui, down(point));
    send(ui, Event::PointerUp(point));
}

fn key(ui: &mut Ui<impl Component>, key: VirtualKey, shift: bool) {
    send(
        ui,
        Event::KeyDown {
            key,
            shift,
            ctrl: false,
        },
    );
    send(ui, Event::KeyUp { key });
}

fn id_of(ui: &Ui<Fixture>, key: u64) -> NodeId {
    ui.root()
        .children
        .iter()
        .find(|node| node.key == Some(Key(key)))
        .unwrap()
        .id
}

fn queue(ui: &Ui<Fixture>, message: Message) {
    ui.queue(message);
}

#[test]
fn keyed_children_keep_identity_and_focus_when_reordered() {
    let mut ui = fixture(&[1, 2, 3]);
    present(&mut ui);
    let ids = [id_of(&ui, 1), id_of(&ui, 2), id_of(&ui, 3)];
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.input.focused, Some(ids[1]));

    queue(&ui, Message::Set(vec![3, 2, 1]));
    ui.update();
    ui.prepare();

    let order: Vec<_> = ui.root().children.iter().map(|node| node.id).collect();
    assert_eq!(order, [ids[2], ids[1], ids[0]]);
    assert_eq!(ui.input.focused, Some(ids[1]));

    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.input.focused, Some(ids[0]));
}

#[test]
fn removing_focused_or_pressed_node_clears_input_state() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);
    send(&mut ui, down(Vector2::new(10.0, 50.0)));
    assert_eq!(ui.input.focused, Some(id_of(&ui, 2)));
    assert!(ui.input.pressed.is_some());

    queue(&ui, Message::Set(vec![1]));
    ui.update();
    ui.prepare();
    assert_eq!(ui.input.focused, None);
    assert_eq!(ui.input.pressed, None);

    send(&mut ui, Event::PointerUp(Vector2::new(10.0, 50.0)));
    assert!(ui.component().clicks.is_empty());
}

#[test]
fn fill_divides_remaining_space_by_weight() {
    let mut ui = fixture(&[]);
    ui.component_mut().fill = true;
    ui.prepare();

    let widths: Vec<_> = ui
        .root()
        .children
        .iter()
        .map(|node| node.bounds.width())
        .collect();
    assert_eq!(widths[0], 100.0);
    assert!((widths[1] - 200.0 / 3.0).abs() < 0.01);
    assert!((widths[2] - 400.0 / 3.0).abs() < 0.01);
}

#[test]
fn tab_traverses_in_tree_order_and_wraps() {
    let mut ui = fixture(&[1, 2, 3]);
    present(&mut ui);
    let ids = [id_of(&ui, 1), id_of(&ui, 2), id_of(&ui, 3)];

    let mut forward = Vec::new();
    for _ in 0..4 {
        key(&mut ui, VirtualKey::Tab, false);
        forward.push(ui.input.focused.unwrap());
    }
    assert_eq!(forward, [ids[0], ids[1], ids[2], ids[0]]);
    assert!(ui.input.focus_visible);

    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!(ui.input.focused, Some(ids[2]));
}

#[test]
fn enter_clicks_on_key_down_and_space_on_key_up() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);

    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Enter,
            shift: false,
            ctrl: false,
        },
    );
    assert_eq!(ui.component().clicks, [1]);

    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Space,
            shift: false,
            ctrl: false,
        },
    );
    assert_eq!(ui.component().clicks, [1]);
    assert!(ui.input.is_pressed(id_of(&ui, 1)));
    send(
        &mut ui,
        Event::KeyUp {
            key: VirtualKey::Space,
        },
    );
    assert_eq!(ui.component().clicks, [1, 1]);
}

#[test]
fn space_press_is_cancelled_by_focus_moving_away() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Space,
            shift: false,
            ctrl: false,
        },
    );
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Tab,
            shift: false,
            ctrl: false,
        },
    );
    send(
        &mut ui,
        Event::KeyUp {
            key: VirtualKey::Space,
        },
    );
    assert!(ui.component().clicks.is_empty());
}

#[test]
fn pointer_click_requires_release_over_pressed_button() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);

    send(&mut ui, down(Vector2::new(10.0, 10.0)));
    send(&mut ui, Event::PointerUp(Vector2::new(10.0, 50.0)));
    assert!(ui.component().clicks.is_empty());

    send(&mut ui, down(Vector2::new(10.0, 10.0)));
    send(&mut ui, Event::PointerCancel);
    send(&mut ui, Event::PointerUp(Vector2::new(10.0, 10.0)));
    assert!(ui.component().clicks.is_empty());

    click_at(&mut ui, Vector2::new(10.0, 50.0));
    assert_eq!(ui.component().clicks, [2]);
    assert!(!ui.input.focus_visible);
}

#[test]
fn pointer_resolves_against_submitted_geometry() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);

    queue(&ui, Message::Set(vec![2, 1]));
    ui.update();
    ui.prepare();

    // The reordered layout has not been submitted, so the top slot still shows item 1.
    click_at(&mut ui, Vector2::new(10.0, 10.0));
    assert_eq!(ui.component().clicks, [1]);

    present(&mut ui);
    click_at(&mut ui, Vector2::new(10.0, 10.0));
    assert_eq!(ui.component().clicks, [1, 2]);
}

#[test]
fn hover_follows_submitted_geometry_under_a_stationary_pointer() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);
    send(&mut ui, Event::PointerMove(Vector2::new(10.0, 10.0)));
    assert_eq!(ui.input.hovered, Some(id_of(&ui, 1)));

    queue(&ui, Message::Set(vec![2, 1]));
    ui.update();
    ui.prepare();
    assert_eq!(ui.input.hovered, Some(id_of(&ui, 1)));

    present(&mut ui);
    assert_eq!(ui.input.hovered, Some(id_of(&ui, 2)));
}

#[test]
fn discarded_frame_does_not_publish_geometry() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);

    queue(&ui, Message::Set(vec![2, 1]));
    ui.update();
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    target
        .draw(|session| Direct2D::new(session).map(|surface| ui.paint(&surface)))
        .unwrap();
    ui.discard();
    assert!(ui.needs_frame());

    click_at(&mut ui, Vector2::new(10.0, 10.0));
    assert_eq!(ui.component().clicks, [1]);
}

struct Rows {
    count: usize,
    selected: Option<usize>,
    built: Rc<Cell<usize>>,
    buttons: bool,
}

impl Component for Rows {
    type Message = usize;

    fn update(&mut self, index: usize, _: &mut Context<Self>) {
        self.selected = Some(index);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let built = Rc::clone(&self.built);
        cx.list(self.count, 30.0, move |this: &Self, index, _| {
            built.set(built.get() + 1);
            if this.buttons {
                button(format!("Row {index}"))
                    .width(Length::Fill(1.0))
                    .into()
            } else {
                label(format!("Row {index}")).into()
            }
        })
        .height(Length::Fill(1.0))
        .width(Length::Fill(1.0))
        .selected(self.selected)
        .on_select(cx.callback(|index| index))
        .into()
    }
}

fn rows(count: usize) -> Ui<Rows> {
    let mut ui = new_ui(Rows {
        count,
        selected: None,
        built: Rc::default(),
        buttons: false,
    });
    ui.resize(Vector2::new(300.0, 300.0));
    ui
}

fn list(ui: &Ui<Rows>) -> &ListState {
    match &ui.root().kind {
        NodeKind::List(list) => list,
        _ => panic!(),
    }
}

fn row_ids(ui: &Ui<Rows>) -> Vec<(Key, NodeId)> {
    ui.root()
        .children
        .iter()
        .map(|node| (node.key.unwrap(), node.id))
        .collect()
}

fn wheel(ui: &mut Ui<Rows>, amount: Wheel) {
    send(
        ui,
        Event::Wheel {
            point: Vector2::new(100.0, 100.0),
            amount,
        },
    );
}

#[test]
fn list_builds_and_arranges_only_visible_rows() {
    for count in [10_000, 1_000_000] {
        let mut ui = rows(count);
        present(&mut ui);
        assert_eq!(ui.root().children.len(), 10);
        assert_eq!(ui.component().built.get(), 10);

        key(&mut ui, VirtualKey::Tab, false);
        key(&mut ui, VirtualKey::End, false);
        present(&mut ui);
        assert_eq!(ui.component().selected, Some(count - 1));
        assert_eq!(list(&ui).offset, (count * 30 - 300) as f64);
        let last = ui.root().children.last().unwrap();
        assert_eq!(last.key, Some(Key((count - 1) as u64)));
        assert_eq!(last.bounds.bottom, 300.0);
        // Selecting rebuilds the view, then the new range is built: one viewport each.
        assert!(ui.component().built.get() <= 30);
    }
}

#[test]
fn wheel_scrolls_by_lines_or_pages_and_clamps() {
    let mut ui = rows(100);
    present(&mut ui);

    wheel(&mut ui, Wheel::Lines(-3.0));
    assert_eq!(list(&ui).offset, 90.0);
    wheel(&mut ui, Wheel::Pages(-1.0));
    assert_eq!(list(&ui).offset, 390.0);
    wheel(&mut ui, Wheel::Lines(30.0));
    assert_eq!(list(&ui).offset, 0.0);
    wheel(&mut ui, Wheel::Pages(-100.0));
    assert_eq!(list(&ui).offset, 2700.0);
}

#[test]
fn keyboard_moves_selection_and_reveals_it() {
    let mut ui = rows(100);
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);

    key(&mut ui, VirtualKey::Down, false);
    assert_eq!(ui.component().selected, Some(0));
    key(&mut ui, VirtualKey::PageDown, false);
    assert_eq!(ui.component().selected, Some(10));
    ui.prepare();
    assert_eq!(list(&ui).offset, 30.0);

    key(&mut ui, VirtualKey::Up, false);
    key(&mut ui, VirtualKey::Up, false);
    assert_eq!(ui.component().selected, Some(8));
    assert_eq!(list(&ui).offset, 30.0);

    key(&mut ui, VirtualKey::PageUp, false);
    assert_eq!(ui.component().selected, Some(0));
    assert_eq!(list(&ui).offset, 0.0);
}

#[test]
fn row_click_resolves_against_submitted_offset() {
    let mut ui = rows(100);
    present(&mut ui);

    wheel(&mut ui, Wheel::Lines(-3.0));
    click_at(&mut ui, Vector2::new(100.0, 15.0));
    assert_eq!(ui.component().selected, Some(0));

    present(&mut ui);
    click_at(&mut ui, Vector2::new(100.0, 15.0));
    assert_eq!(ui.component().selected, Some(3));
}

#[test]
fn scrollbar_track_pages_and_thumb_drags() {
    for buttons in [false, true] {
        let mut ui = rows(100);
        ui.component_mut().buttons = buttons;
        present(&mut ui);
        scrollbar_track_pages_and_thumb_drags_over(ui);
    }
}

fn scrollbar_track_pages_and_thumb_drags_over(mut ui: Ui<Rows>) {
    // The thumb is 30 high at the top of the track; pressing below it pages down.
    click_at(&mut ui, Vector2::new(294.0, 200.0));
    assert_eq!(list(&ui).offset, 300.0);
    assert_eq!(ui.component().selected, None);

    present(&mut ui);
    // Thumb top is 300 / 2700 * 270 = 30. Grab it 5 below its top and drag to the middle.
    send(&mut ui, down(Vector2::new(294.0, 35.0)));
    send(&mut ui, Event::PointerMove(Vector2::new(294.0, 140.0)));
    assert_eq!(list(&ui).offset, 1350.0);
    send(&mut ui, Event::PointerMove(Vector2::new(294.0, 1000.0)));
    assert_eq!(list(&ui).offset, 2700.0);
    send(&mut ui, Event::PointerUp(Vector2::new(294.0, 1000.0)));
    assert_eq!(ui.input.pressed, None);
    assert_eq!(ui.component().selected, None);
}

#[test]
fn rows_keep_identity_across_small_scrolls() {
    let mut ui = rows(100);
    present(&mut ui);
    let before = row_ids(&ui);

    wheel(&mut ui, Wheel::Lines(-1.0));
    ui.prepare();
    let after = row_ids(&ui);
    assert_eq!(after.first().unwrap().0, Key(1));
    assert_eq!(before[1..], after[..9]);
}

#[test]
fn hovered_row_follows_submitted_offset_under_a_stationary_pointer() {
    let mut ui = rows(100);
    present(&mut ui);
    let id = ui.root().id;
    send(&mut ui, Event::PointerMove(Vector2::new(100.0, 15.0)));
    assert_eq!(ui.input.hovered_row, Some((id, 0)));

    wheel(&mut ui, Wheel::Lines(-1.0));
    ui.prepare();
    assert_eq!(ui.input.hovered_row, Some((id, 0)));

    present(&mut ui);
    assert_eq!(ui.input.hovered_row, Some((id, 1)));
}

#[derive(Clone, Copy, PartialEq)]
enum Policy {
    Accept,
    Digits,
    Upper,
}

struct Form {
    value: String,
    policy: Policy,
    changes: usize,
    /// A text area in a scroll view of this height instead of a single-line field.
    area: Option<f32>,
}

#[derive(Clone)]
enum FormMessage {
    Changed(String),
    Set(String),
}

impl Component for Form {
    type Message = FormMessage;

    fn update(&mut self, message: FormMessage, _: &mut Context<Self>) {
        match message {
            FormMessage::Changed(value) => {
                self.changes += 1;
                match self.policy {
                    Policy::Accept => self.value = value,
                    Policy::Digits => {
                        if value.chars().all(|ch| ch.is_ascii_digit()) {
                            self.value = value;
                        }
                    }
                    Policy::Upper => self.value = value.to_uppercase(),
                }
            }
            FormMessage::Set(value) => self.value = value,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let on_change = cx.callback(FormMessage::Changed);
        let editor: Element = match self.area {
            Some(height) => scroll_view(text_area(self.value.clone()).on_change(on_change))
                .height(Length::Fixed(height))
                .into(),
            None => text_field(self.value.clone()).on_change(on_change).into(),
        };
        column().child(editor).child(button("Next")).into()
    }
}

fn form(policy: Policy) -> Ui<Form> {
    form_with(policy, None)
}

/// A focused text area in a scroll view of the given height.
fn notes(height: f32) -> Ui<Form> {
    form_with(Policy::Accept, Some(height))
}

fn form_with(policy: Policy, area: Option<f32>) -> Ui<Form> {
    let mut ui = new_ui(Form {
        value: String::new(),
        policy,
        changes: 0,
        area,
    });
    ui.resize(Vector2::new(300.0, 300.0));
    present(&mut ui);
    let bounds = ui.root().children[0].bounds;
    click_at(&mut ui, Vector2::new(bounds.left + 2.0, bounds.top + 2.0));
    ui
}

/// The field after reconciling the latest declaration, as the next frame would.
fn field(ui: &mut Ui<Form>) -> &FieldState {
    ui.prepare();
    match &field_node(ui).kind {
        NodeKind::TextField(field) => field,
        _ => panic!(),
    }
}

/// The first text field in tree order.
fn field_node(ui: &Ui<Form>) -> &Node {
    fn find(node: &Node) -> Option<&Node> {
        if let NodeKind::TextField(_) = node.kind {
            return Some(node);
        }
        node.children.iter().find_map(find)
    }
    find(ui.root()).unwrap()
}

/// The lines of the field's text as painted in a new frame.
fn field_lines(ui: &mut Ui<Form>) -> Vec<LineBox> {
    present(ui);
    field(ui).painted.as_ref().unwrap().lines()
}

/// The caret in window coordinates relative to the top left of the field's text.
fn caret_in_text(ui: &mut Ui<Form>) -> Rect {
    let (_, caret) = ui.text_input().unwrap();
    let bounds = field_node(ui).bounds;
    caret.offset(
        -(bounds.left + theme::FIELD_PADDING_X),
        -(bounds.top + theme::FIELD_PADDING_Y),
    )
}

fn scroll_offset(ui: &Ui<Form>) -> f64 {
    let mut offset = None;
    ui.root().visit(&mut |node| {
        if let NodeKind::Scroll(scroll) = &node.kind {
            offset = Some(scroll.offset);
        }
    });
    offset.unwrap()
}

fn viewport(ui: &Ui<Form>) -> Rect {
    ui.root().children[0].bounds
}

#[test]
fn text_area_wraps_and_grows_with_its_lines() {
    let mut ui = notes(40.0);
    let empty = field_node(&ui).bounds.height();
    let line = field_lines(&mut ui)[0].height;
    assert!((empty - (line * theme::AREA_LINES as f32 + 2.0 * theme::FIELD_PADDING_Y)).abs() < 0.5);

    type_text(&mut ui, &"word ".repeat(60));
    let lines = field_lines(&mut ui);
    assert!(lines.len() > theme::AREA_LINES);
    let bounds = field_node(&ui).bounds;
    let last = lines.last().unwrap();
    assert!(
        (bounds.height() - (last.top + last.height + 2.0 * theme::FIELD_PADDING_Y)).abs() < 0.5
    );
    let wrap = bounds.width() - 2.0 * theme::FIELD_PADDING_X;
    let layout = field(&mut ui).painted.clone().unwrap();
    // Trailing spaces hang past the wrap width, as in other editors.
    let text = layout.text();
    for line in &lines {
        let visible = text[line.range.clone()].trim_end().len();
        for rect in layout.range_bounds(line.range.start..line.range.start + visible) {
            assert!(rect.right <= wrap + 0.5);
        }
    }
}

#[test]
fn enter_inserts_a_newline_and_vertical_moves_keep_the_column() {
    let mut ui = notes(200.0);
    type_text(&mut ui, "abcdef");
    key(&mut ui, VirtualKey::Enter, false);
    type_text(&mut ui, "xy");
    key(&mut ui, VirtualKey::Enter, false);
    type_text(&mut ui, "abcdefgh");
    assert_eq!(ui.component().value, "abcdef\nxy\nabcdefgh");
    assert_eq!(field_lines(&mut ui).len(), 3);

    key(&mut ui, VirtualKey::Up, false);
    assert_eq!(field(&mut ui).caret, 9);
    key(&mut ui, VirtualKey::Up, false);
    assert_eq!(field(&mut ui).caret, 6);
    key(&mut ui, VirtualKey::Down, false);
    key(&mut ui, VirtualKey::Down, false);
    assert_eq!(field(&mut ui).caret, 18);

    // Past the first or last line goes to the start or end of the text.
    key(&mut ui, VirtualKey::Up, false);
    key(&mut ui, VirtualKey::Up, false);
    key(&mut ui, VirtualKey::Up, false);
    assert_eq!(field(&mut ui).caret, 0);
    key(&mut ui, VirtualKey::Right, false);
    key(&mut ui, VirtualKey::Down, true);
    key(&mut ui, VirtualKey::Down, true);
    key(&mut ui, VirtualKey::Down, true);
    assert_eq!(field(&mut ui).selection(), 1..18);
}

#[test]
fn end_of_a_wrapped_line_keeps_the_caret_on_that_line() {
    let mut ui = notes(200.0);
    type_text(&mut ui, &"word ".repeat(60));
    let lines = field_lines(&mut ui);
    ctrl(&mut ui, VirtualKey::Home);
    key(&mut ui, VirtualKey::End, false);
    assert_eq!(field(&mut ui).caret, lines[0].range.end);
    assert!(field(&mut ui).upstream);
    let caret = caret_in_text(&mut ui);
    assert!(caret.top < lines[0].top + lines[0].height / 2.0);
    assert!(caret.left > 0.0);

    // The same offset reached from the next line is at its start.
    key(&mut ui, VirtualKey::Down, false);
    key(&mut ui, VirtualKey::Home, false);
    assert_eq!(field(&mut ui).caret, lines[1].range.start);
    assert!(!field(&mut ui).upstream);
    let caret = caret_in_text(&mut ui);
    assert!(caret.top >= lines[1].top - 0.5);
    assert!(caret.left < 1.0);
}

#[test]
fn clicking_past_a_line_end_places_the_caret_on_that_line() {
    let mut ui = notes(200.0);
    type_text(&mut ui, &"word ".repeat(20));
    key(&mut ui, VirtualKey::Enter, false);
    type_text(&mut ui, "xy");
    let lines = field_lines(&mut ui);
    let bounds = field_node(&ui).bounds;
    let text = bounds.top + theme::FIELD_PADDING_Y;
    let right = bounds.right - 2.0;

    // A wrapped line ends upstream of its break.
    click_at(&mut ui, Vector2::new(right, text + lines[0].top + 2.0));
    assert_eq!(field(&mut ui).caret, lines[0].range.end);
    assert!(field(&mut ui).upstream);
    assert!(caret_in_text(&mut ui).top < lines[0].top + lines[0].height / 2.0);

    // A line ending in a newline ends before it.
    let last = lines.len() - 2;
    click_at(&mut ui, Vector2::new(right, text + lines[last].top + 2.0));
    assert_eq!(field(&mut ui).caret, lines[last].range.end - 1);
    assert!(!field(&mut ui).upstream);
}

/// The window position over the middle of the character at `offset` in the painted field.
fn char_point(ui: &mut Ui<Form>, offset: usize) -> Vector2 {
    present(ui);
    let bounds = field_node(ui).bounds;
    let field = field(ui);
    let layout = field.painted.clone().unwrap();
    let origin = field.origin(bounds, &layout);
    let caret = layout.caret(offset, false);
    let next = layout.caret(offset, true);
    Vector2::new(
        origin.x + (caret.left + next.left) / 2.0,
        origin.y + (caret.top + caret.bottom) / 2.0,
    )
}

/// The window position just inside the leading edge of the character at `offset`.
fn before_char(ui: &mut Ui<Form>, offset: usize) -> Vector2 {
    let middle = char_point(ui, offset);
    let field = field(ui);
    let layout = field.painted.clone().unwrap();
    let width = layout.caret(offset, true).left - layout.caret(offset, false).left;
    Vector2::new(middle.x - width / 2.0 + 1.0, middle.y)
}

fn press(ui: &mut Ui<Form>, point: Vector2, clicks: u32, shift: bool) {
    send(
        ui,
        Event::PointerDown {
            point,
            clicks,
            shift,
        },
    );
    send(ui, Event::PointerUp(point));
}

#[test]
fn repeated_clicks_select_words_and_lines() {
    let mut ui = notes(200.0);
    set_value(&mut ui, "hello world\nsecond line here");
    let world = char_point(&mut ui, 7);
    press(&mut ui, world, 1, false);
    press(&mut ui, world, 2, false);
    assert_eq!(field(&mut ui).selection(), 6..11);
    press(&mut ui, world, 3, false);
    assert_eq!(field(&mut ui).selection(), 0..11);

    let space = char_point(&mut ui, 5);
    press(&mut ui, space, 2, false);
    assert_eq!(field(&mut ui).selection(), 5..6);

    // Past the end of a line selects the word before the newline.
    let end = Vector2::new(field_node(&ui).bounds.right - 2.0, world.y);
    press(&mut ui, end, 2, false);
    assert_eq!(field(&mut ui).selection(), 6..11);

    let line = char_point(&mut ui, 20);
    press(&mut ui, line, 3, false);
    assert_eq!(field(&mut ui).selection(), 12..28);

    press(&mut ui, line, 1, false);
    assert!(field(&mut ui).selection().is_empty());

    // Whitespace before a newline stops at the newline.
    set_value(&mut ui, "one two  \n  three");
    let space = char_point(&mut ui, 8);
    press(&mut ui, space, 2, false);
    assert_eq!(field(&mut ui).selection(), 7..9);
}

#[test]
fn dragging_after_a_double_click_extends_by_words() {
    let mut ui = notes(200.0);
    set_value(&mut ui, "hello world\nsecond line here");
    let world = char_point(&mut ui, 7);
    let here = char_point(&mut ui, 25);
    let hello = char_point(&mut ui, 1);
    press(&mut ui, world, 1, false);
    send(
        &mut ui,
        Event::PointerDown {
            point: world,
            clicks: 2,
            shift: false,
        },
    );
    send(&mut ui, Event::PointerMove(here));
    let field_state = field(&mut ui);
    assert_eq!((field_state.anchor, field_state.caret), (6, 28));

    // Moving before the first word keeps all of it selected, with the caret at the start.
    send(&mut ui, Event::PointerMove(hello));
    let field_state = field(&mut ui);
    assert_eq!((field_state.anchor, field_state.caret), (11, 0));
    send(&mut ui, Event::PointerUp(hello));

    // Shift+double-click inside a selected line keeps the line, caret at the end.
    press(&mut ui, world, 3, false);
    press(&mut ui, hello, 2, true);
    let field_state = field(&mut ui);
    assert_eq!((field_state.anchor, field_state.caret), (0, 11));
}

#[test]
fn shift_click_extends_the_selection() {
    let mut ui = form(Policy::Accept);
    type_text(&mut ui, "hello world");
    let point = before_char(&mut ui, 2);
    press(&mut ui, point, 1, false);
    let point = before_char(&mut ui, 8);
    press(&mut ui, point, 1, true);
    let field_state = field(&mut ui);
    assert_eq!((field_state.anchor, field_state.caret), (2, 8));
    let point = before_char(&mut ui, 0);
    press(&mut ui, point, 1, true);
    let field_state = field(&mut ui);
    assert_eq!((field_state.anchor, field_state.caret), (2, 0));
}

#[test]
fn clicks_count_presses_close_in_time_and_place() {
    let mut clicks = Clicks::default();
    let press = |clicks: &mut Clicks, time, point| clicks.press(time, point, 500, (4, 4));
    assert_eq!(press(&mut clicks, 1000, (10, 10)), 1);
    assert_eq!(press(&mut clicks, 1500, (12, 8)), 2);
    assert_eq!(press(&mut clicks, 1600, (12, 8)), 3);
    assert_eq!(press(&mut clicks, 2101, (12, 8)), 1);
    assert_eq!(press(&mut clicks, 2200, (15, 8)), 1);
    assert_eq!(press(&mut clicks, 2300, (15, 11)), 1);

    // Message times wrap after about 49.7 days.
    let mut clicks = Clicks::default();
    assert_eq!(press(&mut clicks, u32::MAX - 100, (0, 0)), 1);
    assert_eq!(press(&mut clicks, 100, (0, 0)), 2);
    assert_eq!(press(&mut clicks, 601, (0, 0)), 1);
    let mut clicks = Clicks::default();
    assert_eq!(press(&mut clicks, u32::MAX - 100, (0, 0)), 1);
    assert_eq!(press(&mut clicks, 500, (0, 0)), 1);
}

#[test]
fn caret_after_a_trailing_newline_is_on_the_last_line() {
    let mut ui = notes(200.0);
    type_text(&mut ui, "ab");
    key(&mut ui, VirtualKey::Enter, false);
    let lines = field_lines(&mut ui);
    assert_eq!(lines.len(), 2);
    let caret = caret_in_text(&mut ui);
    assert!((caret.top - lines[1].top).abs() < 0.5);
    assert!(caret.left < 1.0);
}

#[test]
fn page_keys_move_the_caret_and_scroll_the_view_with_it() {
    let mut ui = notes(100.0);
    set_value(
        &mut ui,
        &(0..30)
            .map(|line| format!("line {line}\n"))
            .collect::<String>(),
    );
    present(&mut ui);
    let before = caret_in_text(&mut ui);
    key(&mut ui, VirtualKey::PageDown, false);
    let offset = scroll_offset(&ui);
    let after = caret_in_text(&mut ui);
    assert!(offset > 0.0);
    // The caret moves by about a page and stays where it was in the viewport.
    assert!((after.top - before.top - 100.0).abs() < field_lines(&mut ui)[0].height);
    assert!(((after.top - before.top) as f64 - offset).abs() < 0.5);

    key(&mut ui, VirtualKey::PageUp, false);
    assert_eq!(field(&mut ui).caret, 0);
    assert_eq!(scroll_offset(&ui), 0.0);
}

#[test]
fn editing_reveals_the_caret_in_the_scroll_view() {
    let mut ui = notes(100.0);
    set_value(&mut ui, &"line\n".repeat(30));
    present(&mut ui);
    ctrl(&mut ui, VirtualKey::End);
    type_text(&mut ui, "end");
    let (_, caret) = ui.text_input().unwrap();
    let view = viewport(&ui);
    assert!(scroll_offset(&ui) > 0.0);
    assert!(caret.top >= view.top && caret.bottom <= view.bottom);

    ctrl(&mut ui, VirtualKey::Home);
    ui.prepare();
    assert_eq!(scroll_offset(&ui), 0.0);
}

#[test]
fn paste_keeps_lines_in_a_text_area() {
    let mut ui = notes(200.0);
    ui.clipboard.set("one\r\ntwo\rthree");
    ctrl(&mut ui, VirtualKey::Letter(b'V'));
    assert_eq!(ui.component().value, "one\ntwo\nthree");
}

#[test]
fn single_line_fields_ignore_vertical_keys() {
    let mut ui = form(Policy::Accept);
    type_text(&mut ui, "abc");
    key(&mut ui, VirtualKey::Left, false);
    for key_code in [
        VirtualKey::Up,
        VirtualKey::Down,
        VirtualKey::PageUp,
        VirtualKey::PageDown,
    ] {
        key(&mut ui, key_code, false);
        assert_eq!(field(&mut ui).caret, 2);
    }
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.component().value, "abc");
}

fn type_text(ui: &mut Ui<Form>, text: &str) {
    for ch in text.chars() {
        send(ui, Event::Char(ch));
    }
}

fn ctrl(ui: &mut Ui<Form>, key: VirtualKey) {
    send(
        ui,
        Event::KeyDown {
            key,
            shift: false,
            ctrl: true,
        },
    );
}

/// Changes the value from outside the field, in a later frame than any edit.
fn set_value(ui: &mut Ui<Form>, value: &str) {
    ui.prepare();
    ui.queue(FormMessage::Set(value.to_string()));
    ui.update();
    ui.prepare();
}

#[test]
fn typing_reports_each_edit_and_the_declaration_decides_the_text() {
    let mut ui = form(Policy::Accept);
    assert_eq!(ui.input.focused, Some(ui.root().children[0].id));
    type_text(&mut ui, "ab");
    assert_eq!(ui.component().value, "ab");
    assert_eq!(ui.component().changes, 2);
    assert_eq!(field(&mut ui).text, "ab");
    assert_eq!(field(&mut ui).caret, 2);
}

#[test]
fn rejected_edit_restores_text_and_caret() {
    let mut ui = form(Policy::Digits);
    type_text(&mut ui, "12");
    key(&mut ui, VirtualKey::Left, false);
    type_text(&mut ui, "a");
    assert_eq!(ui.component().changes, 3);
    assert_eq!(field(&mut ui).text, "12");
    assert_eq!(field(&mut ui).caret, 1);

    // The rejected edit is not an undo step.
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(ui.component().value, "");
}

#[test]
fn normalized_edit_keeps_the_caret() {
    let mut ui = form(Policy::Upper);
    type_text(&mut ui, "ab");
    assert_eq!(field(&mut ui).text, "AB");
    assert_eq!(field(&mut ui).caret, 2);
    type_text(&mut ui, "c");
    assert_eq!(ui.component().value, "ABC");

    // Normalizing to text as long as the text before the edit is not a rejection.
    key(&mut ui, VirtualKey::Left, true);
    type_text(&mut ui, "d");
    assert_eq!(field(&mut ui).text, "ABD");
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(ui.component().value, "ABC");
}

#[test]
fn undo_coalesces_typing_and_external_changes_clear_history() {
    let mut ui = form(Policy::Accept);
    type_text(&mut ui, "abc");
    key(&mut ui, VirtualKey::Backspace, false);
    key(&mut ui, VirtualKey::Backspace, false);
    assert_eq!(ui.component().value, "a");

    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(ui.component().value, "abc");
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(ui.component().value, "");
    ctrl(&mut ui, VirtualKey::Letter(b'Y'));
    assert_eq!(ui.component().value, "abc");

    // Undo restores the selection the edit replaced, and redo the caret after it.
    key(&mut ui, VirtualKey::End, false);
    key(&mut ui, VirtualKey::Left, true);
    key(&mut ui, VirtualKey::Left, true);
    type_text(&mut ui, "x");
    assert_eq!(ui.component().value, "ax");
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    let state = field(&mut ui);
    assert_eq!(
        (state.text.as_str(), state.anchor, state.caret),
        ("abc", 3, 1)
    );
    ctrl(&mut ui, VirtualKey::Letter(b'Y'));
    let state = field(&mut ui);
    assert_eq!(
        (state.text.as_str(), state.anchor, state.caret),
        ("ax", 2, 2)
    );

    set_value(&mut ui, "xyz");
    let changes = ui.component().changes;
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(ui.component().value, "xyz");
    assert_eq!(ui.component().changes, changes);
}

#[test]
fn deletion_removes_whole_clusters_and_words() {
    let mut ui = form(Policy::Accept);
    set_value(&mut ui, "ae\u{301}\u{1f44d}");
    key(&mut ui, VirtualKey::End, false);
    key(&mut ui, VirtualKey::Backspace, false);
    assert_eq!(ui.component().value, "ae\u{301}");
    key(&mut ui, VirtualKey::Backspace, false);
    assert_eq!(ui.component().value, "a");

    set_value(&mut ui, "one two");
    key(&mut ui, VirtualKey::End, false);
    ctrl(&mut ui, VirtualKey::Backspace);
    assert_eq!(ui.component().value, "one ");
}

#[test]
fn selection_and_clipboard() {
    let mut ui = form(Policy::Accept);
    type_text(&mut ui, "hello world");
    key(&mut ui, VirtualKey::Home, false);
    for _ in 0..5 {
        key(&mut ui, VirtualKey::Right, true);
    }
    ctrl(&mut ui, VirtualKey::Letter(b'C'));
    assert_eq!(ui.clipboard.get().as_deref(), Some("hello"));

    // Typing replaces the selection.
    type_text(&mut ui, "J");
    assert_eq!(ui.component().value, "J world");

    ctrl(&mut ui, VirtualKey::Letter(b'A'));
    ctrl(&mut ui, VirtualKey::Letter(b'X'));
    assert_eq!(ui.component().value, "");
    assert_eq!(ui.clipboard.get().as_deref(), Some("J world"));

    ui.clipboard.set("one\ntwo");
    ctrl(&mut ui, VirtualKey::Letter(b'V'));
    assert_eq!(ui.component().value, "one");
}

#[test]
fn composition_is_displayed_until_committed() {
    let mut ui = form(Policy::Accept);
    type_text(&mut ui, "ab");
    key(&mut ui, VirtualKey::Left, true);
    send(
        &mut ui,
        Event::Compose {
            text: "\u{304b}".to_string(),
            cursor: 3,
        },
    );
    assert_eq!(ui.component().changes, 2);
    assert_eq!(ui.component().value, "ab");
    send(&mut ui, Event::Commit("\u{53ef}".to_string()));
    assert_eq!(ui.component().value, "a\u{53ef}");

    send(
        &mut ui,
        Event::Compose {
            text: "x".to_string(),
            cursor: 1,
        },
    );
    let effects = ui.event(Event::KeyDown {
        key: VirtualKey::Tab,
        shift: false,
        ctrl: false,
    });
    assert!(effects.cancel_composition);
    for call in effects.calls {
        call();
    }
    ui.update();
    assert_eq!(ui.component().value, "a\u{53ef}x");
    assert!(field(&mut ui).composition.is_none());
}

#[test]
fn pointer_drag_selects_against_the_submitted_layout() {
    let mut ui = form(Policy::Accept);
    type_text(&mut ui, "abcdef");
    present(&mut ui);
    let field_bounds = ui.root().children[0].bounds;
    let y = field_bounds.top + field_bounds.height() / 2.0;
    send(&mut ui, down(Vector2::new(field_bounds.left + 2.0, y)));
    send(
        &mut ui,
        Event::PointerMove(Vector2::new(field_bounds.right - 2.0, y)),
    );
    send(
        &mut ui,
        Event::PointerUp(Vector2::new(field_bounds.right - 2.0, y)),
    );
    assert_eq!(field(&mut ui).selection(), 0..6);

    // Before the next frame, the pointer resolves against what is on screen.
    set_value(&mut ui, "abcdefghijklmnopqrstuvwxyz");
    click_at(&mut ui, Vector2::new(field_bounds.right - 2.0, y));
    assert_eq!(field(&mut ui).caret, 6);
}

#[test]
fn long_text_scrolls_to_keep_the_caret_visible() {
    let mut ui = form(Policy::Accept);
    type_text(&mut ui, &"x".repeat(100));
    let (_, caret) = ui.text_input().unwrap();
    let bounds = ui.root().children[0].bounds;
    assert!(field(&mut ui).scroll > 0.0);
    assert!(caret.left > bounds.left + theme::FIELD_PADDING_X);
    assert!(caret.left <= bounds.right - theme::FIELD_PADDING_X);

    key(&mut ui, VirtualKey::Home, false);
    ui.prepare();
    assert_eq!(field(&mut ui).scroll, 0.0);
}

#[test]
fn disabled_buttons_ignore_input() {
    let mut ui = fixture(&[1, 2]);
    queue(&ui, Message::Disable(vec![2]));
    ui.update();
    present(&mut ui);

    click_at(&mut ui, Vector2::new(10.0, 50.0));
    assert_eq!(ui.input.hovered, None);
    assert_eq!(ui.input.focused, None);

    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.input.focused, Some(id_of(&ui, 1)));
    key(&mut ui, VirtualKey::Space, false);
    assert_eq!(ui.component().clicks, [1]);

    // A pointer press uses the submitted geometry, which predates disabling the first button.
    queue(&ui, Message::Disable(vec![1, 2]));
    ui.update();
    click_at(&mut ui, Vector2::new(10.0, 10.0));
    assert_eq!(ui.component().clicks, [1]);
    assert_eq!(ui.input.focused, None);
}

#[test]
fn disabling_a_pressed_button_cancels_the_click() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);
    send(&mut ui, down(Vector2::new(10.0, 50.0)));
    assert!(ui.input.pressed.is_some());

    queue(&ui, Message::Disable(vec![2]));
    ui.update();
    ui.prepare();
    assert_eq!(ui.input.pressed, None);

    let effects = ui.event(Event::PointerUp(Vector2::new(10.0, 50.0)));
    assert_eq!(effects.capture, Some(false));
    assert!(effects.calls.is_empty());

    queue(&ui, Message::Disable(vec![1]));
    ui.update();
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Space,
            shift: false,
            ctrl: false,
        },
    );
    queue(&ui, Message::Disable(vec![2]));
    ui.update();
    send(
        &mut ui,
        Event::KeyUp {
            key: VirtualKey::Space,
        },
    );
    assert!(ui.component().clicks.is_empty());
}

#[test]
fn disabling_the_focused_button_moves_focus() {
    let mut ui = fixture(&[1, 2, 3]);
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.input.focused, Some(id_of(&ui, 2)));

    queue(&ui, Message::Disable(vec![2]));
    ui.update();
    ui.prepare();
    assert_eq!(ui.input.focused, Some(id_of(&ui, 3)));

    queue(&ui, Message::Disable(vec![2, 3]));
    ui.update();
    ui.prepare();
    assert_eq!(ui.input.focused, Some(id_of(&ui, 1)));

    queue(&ui, Message::Disable(vec![1, 2, 3]));
    ui.update();
    ui.prepare();
    assert_eq!(ui.input.focused, None);
}

struct Nested {
    align: Option<Align>,
}

impl Component for Nested {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let mut column = column();
        if let Some(align) = self.align {
            column = column.align(align);
        }
        column
            .child(row().child(label("fill").width(Length::Fill(1.0))))
            .child(label("fixed").width(Length::Fixed(50.0)))
            .into()
    }
}

#[test]
fn stacks_stretch_auto_children_across_by_default() {
    for align in [None, Some(Align::Stretch), Some(Align::Start)] {
        let mut ui = new_ui(Nested { align });
        ui.resize(Vector2::new(300.0, 300.0));
        ui.prepare();
        let root = ui.root();
        let row = &root.children[0];
        let width = if align == Some(Align::Start) {
            row.desired.x
        } else {
            300.0
        };
        assert!(row.desired.x < 300.0);
        assert_eq!(row.bounds.width(), width);
        assert_eq!(row.children[0].bounds.width(), width);
        assert_eq!(root.children[1].bounds.width(), 50.0);
    }
}

/// Declares a view from a flag that messages set.
struct Static {
    flag: bool,
    view: fn(bool) -> Element,
}

impl Component for Static {
    type Message = bool;

    fn update(&mut self, flag: bool, _: &mut Context<Self>) {
        self.flag = flag;
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        (self.view)(self.flag)
    }
}

fn fixed(ui_view: fn(bool) -> Element) -> Ui<Static> {
    let mut ui = new_ui(Static {
        flag: true,
        view: ui_view,
    });
    ui.resize(Vector2::new(300.0, 300.0));
    ui
}

/// Presents a frame and returns the RGB color of each requested pixel.
fn colors<const N: usize>(ui: &mut Ui<impl Component>, points: [(u32, u32); N]) -> [[u8; 3]; N] {
    let pixels = frame(ui);
    points.map(|(x, y)| pixels[(y * 300 + x) as usize])
}

/// Presents a 300 by 300 frame and returns the RGB color of each pixel, row by row.
fn frame(ui: &mut Ui<impl Component>) -> Vec<[u8; 3]> {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    target
        .draw(|session| Direct2D::new(session).map(|surface| ui.paint(&surface)))
        .unwrap();
    ui.submitted();
    let pixels = target.read_pixels().unwrap();
    let (pixels, _) = pixels.as_chunks::<4>();
    pixels
        .iter()
        .map(|pixel| [pixel[2], pixel[1], pixel[0]])
        .collect()
}

#[test]
fn state_styles_resolve_from_the_nearest_pressable_stack() {
    let mut ui = fixed(|enabled| {
        column()
            .align(Align::Start)
            .child(
                row()
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0))
                    .padding(5.0)
                    .align(Align::Start)
                    .style(Style::new().fill(Color::rgb(255, 0, 0)))
                    .hover(Style::new().fill(Color::rgb(0, 255, 0)))
                    .pressed(Style::new().fill(Color::rgb(0, 0, 255)))
                    .disabled(Style::new().fill(Color::rgb(40, 40, 40)))
                    .on_click(Callback::new(|()| {}))
                    .enabled(enabled)
                    .child(
                        row()
                            .width(Length::Fixed(20.0))
                            .height(Length::Fixed(20.0))
                            .style(Style::new().fill(Color::rgb(255, 255, 0)))
                            .hover(Style::new().fill(Color::rgb(0, 255, 255))),
                    ),
            )
            .into()
    });
    let points = [(90, 30), (15, 15)];
    let (red, green, blue) = ([255, 0, 0], [0, 255, 0], [0, 0, 255]);
    let (yellow, cyan) = ([255, 255, 0], [0, 255, 255]);

    assert_eq!(colors(&mut ui, points), [red, yellow]);
    send(&mut ui, Event::PointerMove(Vector2::new(90.0, 30.0)));
    assert_eq!(colors(&mut ui, points), [green, cyan]);
    // The inner stack has no pressed style, so it shows its resting style.
    send(&mut ui, down(Vector2::new(90.0, 30.0)));
    assert_eq!(colors(&mut ui, points), [blue, yellow]);
    send(&mut ui, Event::PointerUp(Vector2::new(90.0, 30.0)));

    ui.queue(false);
    ui.update();
    assert_eq!(colors(&mut ui, points), [[40, 40, 40], yellow]);
}

#[derive(Clone, Debug, PartialEq)]
enum Choice {
    Check(bool),
    Switch(bool),
    Radio,
}

struct Choices {
    checked: bool,
    on: bool,
    selections: usize,
    enabled: bool,
}

impl Component for Choices {
    type Message = Choice;

    fn update(&mut self, message: Choice, _: &mut Context<Self>) {
        match message {
            Choice::Check(checked) => self.checked = checked,
            Choice::Switch(on) => self.on = on,
            Choice::Radio => self.selections += 1,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(
                check_box(self.checked, "Check")
                    .enabled(self.enabled)
                    .on_change(cx.callback(Choice::Check)),
            )
            .child(
                toggle_switch(self.on, "Switch")
                    .enabled(self.enabled)
                    .on_change(cx.callback(Choice::Switch)),
            )
            .child(
                radio_button(false, "Radio")
                    .enabled(self.enabled)
                    .on_select(cx.message(Choice::Radio)),
            )
            .into()
    }
}

fn choices(enabled: bool) -> Ui<Choices> {
    let mut ui = new_ui(Choices {
        checked: false,
        on: false,
        selections: 0,
        enabled,
    });
    ui.resize(Vector2::new(300.0, 300.0));
    ui
}

#[test]
fn selection_controls_report_changes_from_pointer_and_keyboard() {
    let mut ui = choices(true);
    present(&mut ui);
    let centers: Vec<_> = ui
        .root()
        .children
        .iter()
        .map(|node| {
            let bounds = node.bounds;
            Vector2::new(bounds.left + 10.0, (bounds.top + bounds.bottom) / 2.0)
        })
        .collect();

    // Clicking the label selects as well as clicking the indicator.
    click_at(&mut ui, centers[0]);
    click_at(&mut ui, centers[1]);
    click_at(&mut ui, centers[2]);
    let state = ui.component();
    assert_eq!((state.checked, state.on, state.selections), (true, true, 1));

    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, true);
    key(&mut ui, VirtualKey::Space, false);
    key(&mut ui, VirtualKey::Tab, true);
    key(&mut ui, VirtualKey::Space, false);
    key(&mut ui, VirtualKey::Tab, true);
    key(&mut ui, VirtualKey::Space, false);
    let state = ui.component();
    assert_eq!(
        (state.checked, state.on, state.selections),
        (false, false, 2)
    );
}

#[test]
fn disabled_selection_controls_ignore_input() {
    let mut ui = choices(false);
    present(&mut ui);
    for index in 0..3 {
        let bounds = ui.root().children[index].bounds;
        click_at(&mut ui, Vector2::new(bounds.left + 10.0, bounds.top + 10.0));
    }
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Space, false);
    let state = ui.component();
    assert_eq!(
        (state.checked, state.on, state.selections),
        (false, false, 0)
    );
    assert_eq!(ui.input.focused, None);
}

#[test]
fn stacks_justify_pad_and_keep_min_sizes() {
    let mut ui = fixed(|fill| {
        let inner = label("x").min_width(50.0).min_height(20.0);
        let justified = row()
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(100.0))
            .padding_xy(10.0, 5.0)
            .justify(Align::Center)
            .align(Align::End)
            .child(inner);
        let justified = if fill {
            justified.child(label("y").width(Length::Fill(1.0)))
        } else {
            justified
        };
        column()
            .align(Align::Start)
            .child(justified)
            .child(
                row()
                    .padding_xy(10.0, 5.0)
                    .child(label("x").min_width(50.0).min_height(20.0)),
            )
            .into()
    });

    ui.queue(false);
    ui.update();
    ui.prepare();
    let root = ui.root();
    let child = root.children[0].children[0].bounds;
    assert_eq!(
        (child.left, child.top, child.width(), child.height()),
        (75.0, 75.0, 50.0, 20.0)
    );
    assert_eq!(root.children[1].desired, Vector2::new(70.0, 30.0));

    // Justification only places children that do not fill the stack.
    ui.queue(true);
    ui.update();
    ui.prepare();
    let child = ui.root().children[0].children[0].bounds;
    assert_eq!(child.left, 10.0);
}

struct Scroller {
    nested: bool,
    count: usize,
    clicks: Vec<usize>,
}

#[derive(Clone)]
enum ScrollerMessage {
    Click(usize),
    Count(usize),
}

impl Component for Scroller {
    type Message = ScrollerMessage;

    fn update(&mut self, message: ScrollerMessage, _: &mut Context<Self>) {
        match message {
            ScrollerMessage::Click(item) => self.clicks.push(item),
            ScrollerMessage::Count(count) => self.count = count,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let items = |range: Range<usize>, cx: &mut ViewContext<Self>| {
            column().children(range.map(|item| {
                button(format!("Item {item}"))
                    .key(item as u64)
                    .height(Length::Fixed(40.0))
                    .on_click(cx.message(ScrollerMessage::Click(item)))
            }))
        };
        let content = if self.nested {
            column()
                .child(items(0..10, cx))
                .child(scroll_view(items(100..105, cx)).height(Length::Fixed(100.0)))
                .child(items(10..20, cx))
        } else {
            items(0..self.count, cx)
        };
        column()
            .child(scroll_view(content).height(Length::Fixed(200.0)))
            .child(button("After").on_click(cx.message(ScrollerMessage::Click(99))))
            .into()
    }
}

fn scroller(nested: bool) -> Ui<Scroller> {
    let mut ui = new_ui(Scroller {
        nested,
        count: 20,
        clicks: Vec::new(),
    });
    ui.resize(Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
}

fn offsets(ui: &Ui<Scroller>) -> Vec<f64> {
    let mut offsets = Vec::new();
    ui.root().visit(&mut |node| {
        if let NodeKind::Scroll(scroll) = &node.kind {
            offsets.push(scroll.offset);
        }
    });
    offsets
}

fn wheel_at(ui: &mut Ui<impl Component>, point: Vector2, lines: f32) {
    send(
        ui,
        Event::Wheel {
            point,
            amount: Wheel::Lines(lines),
        },
    );
    present(ui);
}

#[test]
fn scroll_view_clips_content_and_input_follows_the_submitted_offset() {
    let mut ui = scroller(false);

    // Items 5 and 6 are laid out under and below the button that follows the view, but clipped.
    click_at(&mut ui, Vector2::new(50.0, 210.0));
    click_at(&mut ui, Vector2::new(50.0, 250.0));
    assert_eq!(ui.component().clicks, [99]);

    wheel_at(&mut ui, Vector2::new(50.0, 100.0), -3.0);
    assert_eq!(offsets(&ui), [3.0 * theme::SCROLL_LINE as f64]);
    click_at(&mut ui, Vector2::new(50.0, 100.0));
    assert_eq!(ui.component().clicks, [99, 3]);

    wheel_at(&mut ui, Vector2::new(50.0, 100.0), -100.0);
    assert_eq!(offsets(&ui), [600.0]);

    // Removing content keeps the offset within the shorter content.
    ui.queue(ScrollerMessage::Count(10));
    ui.update();
    ui.prepare();
    assert_eq!(offsets(&ui), [200.0]);
}

#[test]
fn keyboard_focus_scrolls_into_view() {
    let mut ui = scroller(false);
    for _ in 0..6 {
        key(&mut ui, VirtualKey::Tab, false);
    }
    ui.prepare();
    assert_eq!(offsets(&ui), [40.0]);

    // Wrapping from the button after the view back to the first item.
    for _ in 0..15 {
        key(&mut ui, VirtualKey::Tab, false);
    }
    ui.prepare();
    assert_eq!(offsets(&ui), [600.0]);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    ui.prepare();
    assert_eq!(offsets(&ui), [0.0]);
}

#[test]
fn keyboard_focus_scrolls_nested_views_innermost_first() {
    let mut ui = scroller(true);
    // The inner view spans 400 to 500 in the outer content. Its last item is at 160 to 200
    // in its own content, so it scrolls by 100 and the outer view then shows 300 to 500.
    for _ in 0..15 {
        key(&mut ui, VirtualKey::Tab, false);
    }
    ui.prepare();
    assert_eq!(offsets(&ui), [300.0, 100.0]);
}

#[test]
fn scroll_view_scrollbar_pages_and_drags() {
    let mut ui = scroller(false);
    // The 50-pixel thumb starts at the top of the 200-pixel track.
    click_at(&mut ui, Vector2::new(295.0, 190.0));
    present(&mut ui);
    assert_eq!(offsets(&ui), [200.0]);

    // At offset 200, the thumb spans 50 to 100. Each move lays out again.
    send(&mut ui, down(Vector2::new(295.0, 60.0)));
    send(&mut ui, Event::PointerMove(Vector2::new(295.0, 85.0)));
    ui.prepare();
    assert_eq!(offsets(&ui), [300.0]);
    send(&mut ui, Event::PointerMove(Vector2::new(295.0, 160.0)));
    send(&mut ui, Event::PointerUp(Vector2::new(295.0, 160.0)));
    ui.prepare();
    assert_eq!(offsets(&ui), [600.0]);
    assert!(ui.component().clicks.is_empty());
    assert_eq!(ui.input.focused, None);
}

#[test]
fn wheel_passes_to_the_outer_view_at_the_inner_end() {
    let mut ui = scroller(true);
    // At outer offset 400, the 100-pixel inner view fills the top half of the outer view.
    wheel_at(&mut ui, Vector2::new(50.0, 150.0), -25.0);
    assert_eq!(offsets(&ui), [400.0, 0.0]);

    // The inner view is at its start, so scrolling up over it moves the outer view.
    wheel_at(&mut ui, Vector2::new(50.0, 50.0), 1.0);
    assert_eq!(offsets(&ui), [384.0, 0.0]);
    wheel_at(&mut ui, Vector2::new(50.0, 50.0), -1.0);
    assert_eq!(offsets(&ui), [384.0, 16.0]);
}

struct Popper {
    view: fn(&mut ViewContext<Self>) -> Element,
    clicks: Vec<u32>,
}

impl Component for Popper {
    type Message = u32;

    fn update(&mut self, message: u32, _: &mut Context<Self>) {
        self.clicks.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        (self.view)(cx)
    }
}

fn popper(view: fn(&mut ViewContext<Popper>) -> Element) -> Ui<Popper> {
    let mut ui = new_ui(Popper {
        view,
        clicks: Vec::new(),
    });
    ui.resize(Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
}

fn item(text: &str, message: u32, cx: &mut ViewContext<Popper>) -> Element {
    button(text)
        .width(Length::Fixed(120.0))
        .height(Length::Fixed(40.0))
        .on_click(cx.message(message))
        .into()
}

fn anchor() -> Element {
    button("Open")
        .width(Length::Fixed(100.0))
        .height(Length::Fixed(40.0))
        .into()
}

/// Before at 0-40, Open at 40-80, Beneath at 80-120. The menu opens below Open with A at 84-124,
/// B at 124-164, and More at 164-204, whose own menu has Deep at 208-248.
fn menu(cx: &mut ViewContext<Popper>) -> Element {
    let more = popup(item("More", 12, cx), item("Deep", 20, cx));
    column()
        .align(Align::Start)
        .child(item("Before", 1, cx))
        .child(popup(
            anchor(),
            column()
                .child(item("A", 10, cx))
                .child(item("B", 11, cx))
                .child(more),
        ))
        .child(item("Beneath", 2, cx))
        .into()
}

fn open_popups(ui: &Ui<Popper>) -> usize {
    ui.root().open_popups().len()
}

fn label_of(node: &Node) -> String {
    let mut found = None;
    node.visit(&mut |node| {
        if found.is_none()
            && let NodeKind::Label { text, .. } = &node.kind
        {
            found = Some(text.string.clone());
        }
    });
    found.unwrap_or_default()
}

fn focused_label(ui: &Ui<Popper>) -> String {
    label_of(ui.root().find(ui.input.focused.unwrap()).unwrap())
}

fn content_bounds(ui: &Ui<Popper>) -> Rect {
    let id = *ui.root().open_popups().last().unwrap();
    ui.root().find(id).unwrap().popup_content().unwrap().bounds
}

#[test]
fn popup_opens_from_its_anchor_and_closes_when_an_item_is_invoked() {
    let mut ui = popper(menu);
    click_at(&mut ui, Vector2::new(50.0, 60.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "A");

    // A is drawn over Beneath, so it takes the pointer.
    send(&mut ui, Event::PointerMove(Vector2::new(50.0, 100.0)));
    let hovered = ui.root().find(ui.input.hovered.unwrap()).unwrap();
    assert_eq!(label_of(hovered), "A");

    click_at(&mut ui, Vector2::new(50.0, 140.0));
    present(&mut ui);
    assert_eq!(ui.component().clicks, [11]);
    assert_eq!(open_popups(&ui), 0);
    assert_eq!(focused_label(&ui), "Open");
}

#[test]
fn press_outside_a_popup_only_closes_it() {
    let mut ui = popper(menu);
    click_at(&mut ui, Vector2::new(50.0, 60.0));
    present(&mut ui);

    // Between the anchor and the menu, over Beneath.
    click_at(&mut ui, Vector2::new(50.0, 82.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
    assert!(ui.component().clicks.is_empty());
    click_at(&mut ui, Vector2::new(50.0, 82.0));
    assert_eq!(ui.component().clicks, [2]);

    // Pressing the anchor closes the popup rather than opening it again.
    click_at(&mut ui, Vector2::new(50.0, 60.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    click_at(&mut ui, Vector2::new(50.0, 60.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);

    // Losing window focus closes the popup.
    click_at(&mut ui, Vector2::new(50.0, 60.0));
    present(&mut ui);
    send(&mut ui, Event::FocusOut);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
    assert_eq!(ui.component().clicks, [2]);
}

#[test]
fn popup_keeps_keyboard_focus_until_it_closes() {
    let mut ui = popper(menu);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "A");
    assert!(ui.input.focus_visible);

    let mut order = Vec::new();
    for _ in 0..3 {
        key(&mut ui, VirtualKey::Tab, false);
        order.push(focused_label(&ui));
    }
    key(&mut ui, VirtualKey::Up, false);
    order.push(focused_label(&ui));
    key(&mut ui, VirtualKey::Down, false);
    order.push(focused_label(&ui));
    assert_eq!(order, ["B", "More", "A", "More", "A"]);

    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
    assert_eq!(focused_label(&ui), "Open");
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused_label(&ui), "Beneath");
    assert!(ui.component().clicks.is_empty());
}

#[test]
fn nested_popups_close_innermost_first() {
    let mut ui = popper(menu);
    click_at(&mut ui, Vector2::new(50.0, 60.0));
    present(&mut ui);
    click_at(&mut ui, Vector2::new(50.0, 184.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 2);
    assert_eq!(focused_label(&ui), "Deep");

    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "More");

    // A press in the outer menu closes only the inner one.
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 2);
    click_at(&mut ui, Vector2::new(50.0, 100.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);

    // Invoking an item in the inner menu closes both.
    click_at(&mut ui, Vector2::new(50.0, 184.0));
    present(&mut ui);
    click_at(&mut ui, Vector2::new(50.0, 228.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
    assert_eq!(focused_label(&ui), "Open");
    assert_eq!(ui.component().clicks, [12, 12, 12, 20]);
}

#[test]
fn popup_content_is_drawn_over_scroll_views_and_blocks_input_beneath() {
    // The scroll view ends at 60, Beneath is at 60-100, and the red content at 44-164 ends with
    // items at 84-124 and 124-164.
    let mut ui = popper(|cx| {
        let content = column()
            .width(Length::Fixed(80.0))
            .height(Length::Fixed(120.0))
            .style(Style::new().fill(Color::rgb(255, 0, 0)))
            .justify(Align::End)
            .child(item("One", 3, cx))
            .child(item("Two", 4, cx));
        let scrolled = column()
            .align(Align::Start)
            .child(popup(anchor(), content))
            .child(row().height(Length::Fixed(100.0)));
        column()
            .align(Align::Start)
            .child(scroll_view(scrolled).height(Length::Fixed(60.0)))
            .child(item("Beneath", 2, cx))
            .into()
    });
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    let [inside, outside] = colors(&mut ui, [(40, 70), (90, 70)]);
    assert_eq!(content_bounds(&ui), Rect::new(0.0, 44.0, 80.0, 164.0));
    assert_eq!(inside, [255, 0, 0]);
    assert_ne!(outside, [255, 0, 0]);

    click_at(&mut ui, Vector2::new(40.0, 70.0));
    send(&mut ui, Event::PointerMove(Vector2::new(40.0, 70.0)));
    assert_eq!(ui.input.hovered, None);
    assert!(ui.component().clicks.is_empty());
    assert_eq!(open_popups(&ui), 1);

    // Focus within the content does not scroll the view around the popup.
    key(&mut ui, VirtualKey::Tab, false);
    ui.prepare();
    assert_eq!(focused_label(&ui), "Two");
    let scroll = ui.root().children[0].id;
    let Some(NodeKind::Scroll(state)) = ui.root().find(scroll).map(|node| &node.kind) else {
        panic!();
    };
    assert_eq!(state.offset, 0.0);
}

#[test]
fn popup_opens_above_when_there_is_more_room_and_stays_in_the_window() {
    // The anchor is at 250-350 by 220-260; 36 pixels remain below it and 216 above.
    let mut ui = popper(|_| {
        let content = row()
            .width(Length::Fixed(80.0))
            .height(Length::Fixed(120.0));
        column()
            .align(Align::Start)
            .child(row().height(Length::Fixed(220.0)))
            .child(
                row()
                    .child(row().width(Length::Fixed(250.0)))
                    .child(popup(anchor(), content)),
            )
            .into()
    });
    click_at(&mut ui, Vector2::new(270.0, 240.0));
    present(&mut ui);
    assert_eq!(content_bounds(&ui), Rect::new(220.0, 96.0, 300.0, 216.0));
}

#[test]
fn combo_box_lists_its_items_at_least_as_wide_as_itself() {
    let mut ui = popper(|cx| {
        column()
            .align(Align::Start)
            .child(
                combo_box(["Red", "Green", "Blue"], Some(0))
                    .width(Length::Fixed(200.0))
                    .on_select(cx.callback(|index: usize| 30 + index as u32)),
            )
            .into()
    });
    click_at(&mut ui, Vector2::new(50.0, 16.0));
    present(&mut ui);
    let bounds = content_bounds(&ui);
    assert_eq!(
        (bounds.left, bounds.top, bounds.width()),
        (0.0, 36.0, 200.0)
    );
    assert_eq!(focused_label(&ui), "Red");

    // Items are 32 high with 2 between, after 4 of padding: Blue is at 108-140.
    click_at(&mut ui, Vector2::new(50.0, 120.0));
    present(&mut ui);
    assert_eq!(ui.component().clicks, [32]);
    assert_eq!(open_popups(&ui), 0);
}

struct Clock {
    start: Vec<u64>,
    tasks: Vec<Task>,
    log: Vec<u64>,
}

enum ClockMessage {
    Fired(u64),
    /// Starts a task that fires after the given milliseconds.
    After(u64),
    Detach(u64),
    Cancel,
    Background(u64),
}

impl Clock {
    fn after(context: &Context<Self>, ms: u64) -> Task {
        let timer = context.timer(Duration::from_millis(ms));
        context.spawn(async move {
            timer.await;
            ClockMessage::Fired(ms)
        })
    }
}

impl Component for Clock {
    type Message = ClockMessage;

    fn start(&mut self, context: &mut Context<Self>) {
        for ms in self.start.clone() {
            self.tasks.push(Self::after(context, ms));
        }
    }

    fn update(&mut self, message: ClockMessage, context: &mut Context<Self>) {
        match message {
            ClockMessage::Fired(ms) => self.log.push(ms),
            ClockMessage::After(ms) => self.tasks.push(Self::after(context, ms)),
            ClockMessage::Detach(ms) => Self::after(context, ms).detach(),
            ClockMessage::Cancel => self.tasks.clear(),
            ClockMessage::Background(value) => {
                let work = context.background(move || value * 2);
                self.tasks
                    .push(context.spawn(async move { ClockMessage::Fired(work.await) }));
            }
        }
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        label("clock").into()
    }
}

fn clock(start: &[u64]) -> Ui<Clock> {
    new_ui(Clock {
        start: start.to_vec(),
        tasks: Vec::new(),
        log: Vec::new(),
    })
}

fn at(ms: u64) -> Instant {
    base() + Duration::from_millis(ms)
}

#[test]
fn timers_follow_the_window_clock_in_deadline_order() {
    let mut ui = clock(&[30, 10]);
    ui.tick(base());
    assert_eq!(ui.deadline(), Some(at(10)));
    ui.tick(at(9));
    assert!(ui.component().log.is_empty());
    ui.tick(at(10));
    assert_eq!(ui.component().log, [10]);
    assert_eq!(ui.deadline(), Some(at(30)));
    // Both deadlines have passed by the time a later tick runs, and they fire in order.
    ui.queue(ClockMessage::After(5));
    ui.update();
    assert_eq!(ui.deadline(), Some(at(15)));
    ui.tick(at(40));
    assert_eq!(ui.component().log, [10, 5, 30]);
    assert_eq!(ui.deadline(), None);
    // The clock never moves backward, so a timer started now is relative to 40 ms.
    ui.tick(at(20));
    ui.queue(ClockMessage::After(1));
    ui.update();
    assert_eq!(ui.deadline(), Some(at(41)));
}

#[test]
fn dropping_a_task_cancels_it_and_detaching_lets_it_finish() {
    let mut ui = clock(&[10]);
    ui.queue(ClockMessage::Detach(20));
    ui.update();
    ui.queue(ClockMessage::Cancel);
    ui.update();
    assert_eq!(ui.deadline(), Some(at(20)));
    ui.tick(at(50));
    assert_eq!(ui.component().log, [20]);
    assert_eq!(ui.deadline(), None);
}

#[test]
fn background_results_wake_the_host_and_arrive_as_messages() {
    struct Channel(std::sync::Mutex<std::sync::mpsc::Sender<()>>);
    impl std::task::Wake for Channel {
        fn wake(self: std::sync::Arc<Self>) {
            _ = self.0.lock().unwrap().send(());
        }
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    let waker = std::sync::Arc::new(Channel(std::sync::Mutex::new(sender))).into();
    let component = Clock {
        start: Vec::new(),
        tasks: Vec::new(),
        log: Vec::new(),
    };
    let mut ui = Ui::new(TextSystem, component, base(), waker);
    ui.queue(ClockMessage::Background(21));
    ui.update();
    // Bounds a failure; the result normally arrives at once.
    receiver.recv_timeout(Duration::from_secs(10)).unwrap();
    ui.tick(base());
    assert_eq!(ui.component().log, [42]);
}
#[test]
fn a_task_dropped_during_its_own_poll_is_not_polled_again() {
    let executor = Executor::new(base(), Waker::noop().clone());
    let handle: Rc<RefCell<Option<Task>>> = Rc::default();
    let polls = Rc::new(Cell::new(0));
    let timer = executor.timer(Duration::from_millis(10));
    let (inner, counted) = (Rc::clone(&handle), Rc::clone(&polls));
    let task = executor.spawn(async move {
        counted.set(counted.get() + 1);
        let own = inner.borrow_mut().take();
        drop(own);
        timer.await;
        counted.set(counted.get() + 1);
    });
    *handle.borrow_mut() = Some(task);
    executor.run(base());
    assert_eq!(polls.get(), 1);
    // The cancelled future, and with it the timer, is gone.
    assert_eq!(executor.deadline(), None);
    executor.run(at(20));
    assert_eq!(polls.get(), 1);
}

#[test]
fn dropping_a_task_drops_the_tasks_its_future_owns() {
    let executor = Executor::new(base(), Waker::noop().clone());
    let timer = executor.timer(Duration::from_millis(10));
    let inner = executor.spawn(timer);
    let outer = executor.spawn(async move {
        let _inner = inner;
        std::future::pending::<()>().await;
    });
    executor.run(base());
    assert_eq!(executor.deadline(), Some(at(10)));
    drop(outer);
    assert_eq!(executor.deadline(), None);
}

/// A focused, empty form field in a focused window whose caret blinks every 500 ms.
fn blinking() -> Ui<Form> {
    let mut ui = form(Policy::Accept);
    send(&mut ui, Event::FocusIn);
    ui.set_caret_blink(Some(Duration::from_millis(500)));
    ui.tick(base());
    ui
}

/// Whether a frame draws the caret at the start of the empty field.
fn caret_drawn(ui: &mut Ui<Form>) -> bool {
    let bounds = ui.root().children[0].bounds;
    let x = (bounds.left + theme::FIELD_PADDING_X) as u32;
    let y = ((bounds.top + bounds.bottom) / 2.0) as u32;
    let [a, b, c, d, fill] = colors(
        ui,
        [(x - 1, y), (x, y), (x + 1, y), (x + 2, y), (x + 30, y)],
    );
    [a, b, c, d].iter().any(|pixel| pixel != &fill)
}

#[test]
fn caret_blinks_on_the_window_clock() {
    let mut ui = blinking();
    assert!(caret_drawn(&mut ui));
    assert_eq!(ui.deadline(), Some(at(500)));
    ui.tick(at(499));
    assert!(!ui.needs_frame());
    ui.tick(at(500));
    assert!(ui.needs_frame());
    assert!(!caret_drawn(&mut ui));
    assert_eq!(ui.deadline(), Some(at(1000)));
    // A late tick lands in whichever half the clock is in.
    ui.tick(at(2250));
    assert!(caret_drawn(&mut ui));
    assert_eq!(ui.deadline(), Some(at(2500)));
}

#[test]
fn typing_or_moving_the_caret_restarts_the_blink_shown() {
    let mut ui = blinking();
    ui.tick(at(500));
    assert!(!caret_drawn(&mut ui));
    // Delete at the end of the text neither moves the caret nor changes the text.
    key(&mut ui, VirtualKey::Delete, false);
    assert!(caret_drawn(&mut ui));
    ui.tick(at(600));
    assert_eq!(ui.deadline(), Some(at(1100)));

    type_text(&mut ui, "abc");
    ui.tick(at(700));
    assert_eq!(ui.deadline(), Some(at(1200)));
    ui.tick(at(1200));
    // A shorter value set from outside moves the caret without any input event.
    set_value(&mut ui, "a");
    assert_eq!(field(&mut ui).caret, 1);
    ui.tick(at(1300));
    assert_eq!(ui.deadline(), Some(at(1800)));
}

#[test]
fn the_caret_does_not_blink_without_a_focused_window_or_with_a_selection() {
    let mut ui = blinking();
    send(&mut ui, Event::FocusOut);
    ui.tick(at(100));
    assert_eq!(ui.deadline(), None);
    send(&mut ui, Event::FocusIn);
    ui.tick(at(200));
    assert_eq!(ui.deadline(), Some(at(700)));

    type_text(&mut ui, "ab");
    ctrl(&mut ui, VirtualKey::Letter(b'A'));
    ui.tick(at(300));
    assert_eq!(ui.deadline(), None);
    key(&mut ui, VirtualKey::End, false);
    ui.tick(at(400));
    assert_eq!(ui.deadline(), Some(at(900)));

    ui.set_caret_blink(None);
    ui.tick(at(2000));
    assert_eq!(ui.deadline(), None);
}

#[test]
fn wheel_glides_with_ease_out_and_accumulates() {
    let mut ui = rows(100);
    present(&mut ui);
    ui.set_animate(true);

    wheel(&mut ui, Wheel::Lines(-3.0));
    assert_eq!(list(&ui).offset, 0.0);
    assert!(ui.animating());

    // The glide starts at the next tick, so an idle gap before the wheel is not skipped.
    ui.tick(at(1000));
    assert_eq!(list(&ui).offset, 0.0);
    assert_eq!(ui.deadline(), Some(at(1016)));
    ui.tick(at(1075));
    assert_eq!(list(&ui).offset, 78.75);
    assert!(ui.needs_frame());

    // Another notch extends the target from where the content is.
    wheel(&mut ui, Wheel::Lines(-3.0));
    ui.tick(at(1075));
    ui.tick(at(1149));
    assert!(list(&ui).offset > 160.0 && list(&ui).offset < 180.0);
    ui.tick(at(1225));
    assert_eq!(list(&ui).offset, 180.0);
    assert!(!ui.animating());
    assert_eq!(ui.deadline(), None);

    // Turning animation off finishes a glide at once.
    wheel(&mut ui, Wheel::Lines(-3.0));
    ui.tick(at(1300));
    ui.set_animate(false);
    assert_eq!(list(&ui).offset, 270.0);
    assert!(!ui.animating());
}

#[test]
fn keyboard_scrolling_cancels_a_glide() {
    let mut ui = rows(100);
    present(&mut ui);
    ui.set_animate(true);
    key(&mut ui, VirtualKey::Tab, false);

    wheel(&mut ui, Wheel::Lines(-3.0));
    ui.tick(at(2000));
    ui.tick(at(2075));
    key(&mut ui, VirtualKey::Home, false);
    ui.tick(at(2300));
    assert_eq!(list(&ui).offset, 0.0);
    assert!(!ui.animating());
}

#[test]
fn wheel_chains_from_the_inner_target_during_a_glide() {
    let mut ui = scroller(true);
    wheel_at(&mut ui, Vector2::new(50.0, 150.0), -25.0);
    assert_eq!(offsets(&ui), [400.0, 0.0]);
    ui.set_animate(true);

    // The inner view is still at its start, but heading for its end, so the next notch goes
    // to the outer view.
    wheel_at(&mut ui, Vector2::new(50.0, 50.0), -10.0);
    wheel_at(&mut ui, Vector2::new(50.0, 50.0), -1.0);
    ui.tick(at(3000));
    ui.tick(at(3200));
    assert_eq!(offsets(&ui), [416.0, 100.0]);
}

fn fading_button(_: bool) -> Element {
    column()
        .align(Align::Start)
        .child(
            row()
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(40.0))
                .padding(5.0)
                .align(Align::Start)
                .style(Style::new().fill(Color::rgb(255, 0, 0)))
                .hover(Style::new().fill(Color::rgb(0, 0, 255)))
                .on_click(Callback::new(|()| {}))
                .child(
                    row()
                        .width(Length::Fixed(20.0))
                        .height(Length::Fixed(20.0))
                        .hover(Style::new().fill(Color::rgb(0, 255, 0))),
                ),
        )
        .into()
}

#[test]
fn state_styles_fade_between_states() {
    let mut ui = fixed(fading_button);
    ui.set_animate(true);
    let points = [(90, 30), (15, 15)];
    let (red, blue, green) = ([255, 0, 0], [0, 0, 255], [0, 255, 0]);

    ui.tick(at(5000));
    assert_eq!(colors(&mut ui, points), [red, red]);
    assert!(!ui.animating());

    send(&mut ui, Event::PointerMove(Vector2::new(90.0, 30.0)));
    ui.tick(at(5000));
    assert_eq!(colors(&mut ui, points), [red, red]);
    assert!(ui.animating());
    assert_eq!(ui.deadline(), Some(at(5016)));

    // Halfway, the outer fill is between red and blue, and the inner stack, which has no resting
    // fill, fades in over it with its parent.
    ui.tick(at(5041));
    assert!(ui.needs_frame());
    let [outer, inner] = colors(&mut ui, points);
    assert!((110..150).contains(&outer[0]) && (110..150).contains(&outer[2]));
    assert_eq!(outer[1], 0);
    assert!(inner[1] > 100 && inner[1] < 255 && inner[0] < outer[0]);

    ui.tick(at(5083));
    assert_eq!(colors(&mut ui, points), [blue, green]);
    assert!(!ui.animating());
    assert_eq!(ui.deadline(), None);

    // Without animation, changes are immediate.
    ui.set_animate(false);
    send(&mut ui, Event::PointerMove(Vector2::new(200.0, 200.0)));
    ui.tick(at(5100));
    assert_eq!(colors(&mut ui, points), [red, red]);
    assert!(!ui.animating());
}

#[test]
fn turning_animation_off_finishes_a_fade() {
    let mut ui = fixed(fading_button);
    ui.set_animate(true);
    let points = [(90, 30)];
    ui.tick(at(6000));
    colors(&mut ui, points);
    send(&mut ui, Event::PointerMove(Vector2::new(90.0, 30.0)));
    ui.tick(at(6040));
    colors(&mut ui, points);
    ui.set_animate(false);
    assert!(ui.needs_frame());
    assert_eq!(colors(&mut ui, points), [[0, 0, 255]]);
    assert!(!ui.animating());
}

const PARAGRAPH: &str =
    "The quick brown fox jumps over the lazy dog and keeps running far beyond the edge";

fn text_size(flow: Flow, width: f32) -> Vector2 {
    let mut text = Text::new(String::new(), 0.0);
    text.update(
        PARAGRAPH.to_string(),
        theme::BODY_SIZE,
        None,
        flow,
        Vec::new(),
    );
    text.measure(&TextSystem, width)
}

#[test]
fn labels_wrap_trim_and_clamp_within_their_width() {
    let line = text_size(Flow::Line, 150.0);
    assert!(line.x > 300.0);

    let mut text = Text::new(String::new(), 0.0);
    text.update(
        PARAGRAPH.to_string(),
        theme::BODY_SIZE,
        None,
        Flow::Ellipsis,
        Vec::new(),
    );
    assert_eq!(text.measure(&TextSystem, 150.0).y, line.y);
    let measured = text.line(&TextSystem).size();
    assert!(measured.x <= 150.0);
    // Given more than it measured, the text keeps its layout; given less, it is trimmed again.
    text.fit(&TextSystem, 200.0);
    assert_eq!(text.line(&TextSystem).size(), measured);
    text.fit(&TextSystem, 100.0);
    assert!(text.line(&TextSystem).size().x <= 100.0);

    let wrapped = text_size(Flow::Wrap { max_lines: 0 }, 150.0);
    assert!(wrapped.x <= 150.0);
    assert!(wrapped.y > 3.0 * line.y);
    assert!(text_size(Flow::Wrap { max_lines: 0 }, 300.0).y < wrapped.y);

    let clamped = text_size(Flow::Wrap { max_lines: 2 }, 150.0);
    assert!((clamped.y - 2.0 * line.y).abs() < 0.01);
    assert_eq!(text_size(Flow::Wrap { max_lines: 9 }, 150.0), wrapped);
}

#[test]
fn wrapped_labels_take_the_height_their_width_needs() {
    let mut ui = fixed(|_| {
        column()
            .align(Align::Start)
            .child(
                row()
                    .padding_xy(60.0, 0.0)
                    .child(label("fixed").width(Length::Fixed(80.0)))
                    .child(label(PARAGRAPH).wrap().width(Length::Fill(1.0))),
            )
            .child(label(PARAGRAPH).wrap())
            .child(
                column()
                    .width(Length::Fixed(100.0))
                    .child(label(PARAGRAPH).ellipsis().min_width(200.0)),
            )
            .child(label(PARAGRAPH).wrap().width(Length::Fixed(150.0)))
            .into()
    });
    let wrap = Flow::Wrap { max_lines: 0 };

    ui.prepare();
    let root = ui.root();
    // Arranged narrower than it measured, the label trims again to the width it was given.
    let trimmed = &root.children[2].children[0];
    let NodeKind::Label { text, .. } = &trimmed.kind else {
        panic!()
    };
    assert_eq!(trimmed.bounds.width(), 100.0);
    assert!(text.built().unwrap().size().x <= 100.0);
    let (shared, full) = (root.children[0].children[1].bounds, root.children[1].bounds);
    assert!(shared.width() <= 100.0);
    assert_eq!(shared.height(), text_size(wrap, 100.0).y);
    assert_eq!(root.children[0].bounds.height(), shared.height());
    assert_eq!(full.top, shared.bottom);
    assert_eq!(full.height(), text_size(wrap, 300.0).y);
    assert!(full.width() <= 300.0);
    assert_eq!(root.children[3].bounds.height(), text_size(wrap, 150.0).y);

    ui.resize(Vector2::new(600.0, 300.0));
    ui.prepare();
    let root = ui.root();
    assert_eq!(
        root.children[0].children[1].bounds.height(),
        text_size(wrap, 400.0).y
    );
    assert_eq!(root.children[1].bounds.height(), text_size(wrap, 600.0).y);
}

fn shaped(run: impl FnOnce(&mut Run)) -> (Vector2, Text) {
    let mut styled = Run {
        range: 6..11,
        ..Run::default()
    };
    run(&mut styled);
    let mut text = Text::new(String::new(), 0.0);
    text.update(
        "Hello World".to_string(),
        theme::BODY_SIZE,
        None,
        Flow::Line,
        vec![styled],
    );
    (text.measure(&TextSystem, f32::INFINITY), text)
}

#[test]
fn spans_shape_their_range_and_colors_do_not_reshape() {
    let mut ui = fixed(|_| label("Hello ").span(span("World").bold()).span("!").into());
    ui.prepare();
    let NodeKind::Label { text, .. } = &ui.root().kind else {
        panic!()
    };
    assert_eq!(text.string, "Hello World!");
    // Unstyled spans add text without a run.
    assert_eq!(
        text.runs,
        [Run {
            range: 6..11,
            bold: true,
            ..Run::default()
        }]
    );

    let (plain, _) = shaped(|_| {});
    assert!(shaped(|run| run.bold = true).0.x > plain.x);
    assert_ne!(shaped(|run| run.italic = true).0.x, plain.x);
    assert_ne!(
        shaped(|run| run.font = Some("Consolas".to_string())).0.x,
        plain.x
    );

    let (size, mut text) = shaped(|run| run.bold = true);
    let recolored = vec![Run {
        range: 6..11,
        bold: true,
        color: Some(Color::rgb(255, 0, 0)),
        ..Run::default()
    }];
    text.update(
        "Hello World".to_string(),
        theme::BODY_SIZE,
        None,
        Flow::Line,
        recolored.clone(),
    );
    assert!(text.built().is_some());
    assert_eq!(text.runs, recolored);
    let mut italic = recolored;
    italic[0].italic = true;
    text.update(
        "Hello World".to_string(),
        theme::BODY_SIZE,
        None,
        Flow::Line,
        italic,
    );
    assert!(text.built().is_none());
    assert_ne!(text.measure(&TextSystem, f32::INFINITY), size);
}

const BLUE: [u8; 3] = [0, 0, 255];

/// The columns of pixels close to `color`.
fn columns_of(pixels: &[[u8; 3]], color: [u8; 3]) -> Vec<usize> {
    let close = |pixel: &[u8; 3]| (0..3).all(|i| pixel[i].abs_diff(color[i]) < 90);
    let mut columns: Vec<_> = (0..pixels.len())
        .filter(|i| close(&pixels[*i]))
        .map(|i| i % 300)
        .collect();
    columns.sort_unstable();
    columns.dedup();
    columns
}

#[test]
fn span_colors_apply_to_their_range_for_each_frame() {
    let mut ui = fixed(|colored| {
        let tail = span("MMM").bold();
        let tail = if colored {
            tail.color(Color::rgb(255, 0, 0))
        } else {
            tail
        };
        column()
            .align(Align::Start)
            .child(
                label("MMM")
                    .size(40.0)
                    .color(Color::rgb(0, 0, 255))
                    .span(tail),
            )
            .into()
    });
    let red = [255, 0, 0];

    let pixels = frame(&mut ui);
    let (blue, red) = (columns_of(&pixels, BLUE), columns_of(&pixels, red));
    assert!(!blue.is_empty() && !red.is_empty());
    assert!(blue.last() < red.first());

    // Removing the color draws the range in the label's color again.
    ui.queue(false);
    ui.update();
    let pixels = frame(&mut ui);
    assert!(columns_of(&pixels, [255, 0, 0]).is_empty());
    assert!(columns_of(&pixels, BLUE).last() > red.first());
}

#[test]
fn span_decorations_draw_over_their_range() {
    // The spaces draw nothing but their decorations, which take the span's color.
    let mut ui = fixed(|underline| {
        let spaces = span("      ").color(Color::rgb(0, 0, 255));
        let spaces = if underline {
            spaces.underline()
        } else {
            spaces.strikethrough()
        };
        column()
            .align(Align::Start)
            .child(label("x").size(40.0).span(spaces).span("x"))
            .into()
    });
    let rows = |pixels: &[[u8; 3]]| -> Vec<usize> {
        let rows: Vec<_> = (0..pixels.len())
            .filter(|i| pixels[*i] == BLUE)
            .map(|i| i / 300)
            .collect();
        assert!(!rows.is_empty());
        rows
    };

    let underline = rows(&frame(&mut ui));
    ui.queue(false);
    ui.update();
    let strikethrough = rows(&frame(&mut ui));
    assert!(strikethrough.iter().max() < underline.iter().min());
}

struct Links {
    clicks: Vec<usize>,
    /// The number of links shown, at most two.
    count: usize,
}

#[derive(Clone)]
enum LinkMessage {
    Click(usize),
    Count(usize),
}

impl Component for Links {
    type Message = LinkMessage;

    fn update(&mut self, message: LinkMessage, _: &mut Context<Self>) {
        match message {
            LinkMessage::Click(index) => self.clicks.push(index),
            LinkMessage::Count(count) => self.count = count,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let link = |text: &str, index: usize| {
            let text = span(text.to_string());
            if index < self.count {
                text.on_click(cx.message(LinkMessage::Click(index)))
            } else {
                text
            }
        };
        column()
            .align(Align::Start)
            .child(button("A"))
            .child(
                label("See ")
                    .span(link("docs", 0))
                    .span(" or ")
                    .span(link("read the help", 1))
                    .wrap()
                    .width(Length::Fixed(120.0)),
            )
            .child(button("B"))
            .into()
    }
}

fn links() -> Ui<Links> {
    let mut ui = new_ui(Links {
        clicks: Vec::new(),
        count: 2,
    });
    ui.resize(Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
}

fn links_label(ui: &Ui<Links>) -> &Node {
    &ui.root().children[1]
}

/// The window rectangles of a link's text, one for each line.
fn link_rects(ui: &Ui<Links>, index: usize) -> Vec<Rect> {
    let node = links_label(ui);
    let NodeKind::Label { text, links, .. } = &node.kind else {
        panic!()
    };
    let line = text.built().unwrap();
    let origin = Text::origin(node.bounds, line);
    line.range_bounds(links[index].range.clone())
        .into_iter()
        .map(|rect| rect.offset(origin.x, origin.y))
        .collect()
}

fn center(rect: Rect) -> Vector2 {
    Vector2::new(
        (rect.left + rect.right) / 2.0,
        (rect.top + rect.bottom) / 2.0,
    )
}

#[test]
fn links_are_clicked_where_their_text_is() {
    let mut ui = links();
    let docs = center(link_rects(&ui, 0)[0]);
    let help = link_rects(&ui, 1);
    // The second link wraps, so it is hit on both lines.
    assert_eq!(help.len(), 2);
    let label = links_label(&ui).id;

    send(&mut ui, Event::PointerMove(docs));
    assert_eq!(ui.input.hovered_link, Some((label, 0)));
    assert_eq!(ui.cursor(), Some(Cursor::Hand));
    click_at(&mut ui, docs);
    click_at(&mut ui, center(help[1]));
    assert_eq!(ui.component().clicks, [0, 1]);
    assert_eq!((ui.input.focused, ui.input.focused_link), (Some(label), 1));

    // Text outside the links is not a target.
    let plain = Vector2::new(links_label(&ui).bounds.left + 4.0, docs.y);
    send(&mut ui, Event::PointerMove(plain));
    assert_eq!(ui.input.hovered_link, None);
    assert_eq!(ui.cursor(), Some(Cursor::Arrow));
    click_at(&mut ui, plain);

    // A press invokes a link only when released over the same link.
    send(&mut ui, down(docs));
    send(&mut ui, Event::PointerUp(center(help[0])));
    send(&mut ui, down(docs));
    send(&mut ui, Event::PointerMove(plain));
    send(&mut ui, Event::PointerUp(plain));
    assert_eq!(ui.component().clicks, [0, 1]);
}

#[test]
fn each_link_is_a_tab_stop_and_enter_invokes_it() {
    let mut ui = links();
    let label = links_label(&ui).id;
    let (a, b) = (ui.root().children[0].id, ui.root().children[2].id);
    let mut stops = Vec::new();
    for _ in 0..4 {
        key(&mut ui, VirtualKey::Tab, false);
        stops.push((ui.input.focused.unwrap(), ui.input.focused_link));
    }
    assert_eq!(stops, [(a, 0), (label, 0), (label, 1), (b, 0)]);
    key(&mut ui, VirtualKey::Tab, true);
    key(&mut ui, VirtualKey::Space, false);
    key(&mut ui, VirtualKey::Enter, false);
    key(&mut ui, VirtualKey::Tab, true);
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.component().clicks, [1, 0]);

    // Clicking another control starts its own stop, not the link the label had focused.
    let (help, b) = (
        center(link_rects(&ui, 1)[0]),
        center(ui.root().children[2].bounds),
    );
    click_at(&mut ui, help);
    click_at(&mut ui, b);
    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!((ui.input.focused, ui.input.focused_link), (Some(label), 1));
}

#[test]
fn links_with_their_own_color_keep_it() {
    let mut ui = fixed(|_| {
        column()
            .align(Align::Start)
            .child(
                label("").size(40.0).span(
                    span("MMM")
                        .color(Color::rgb(0, 0, 255))
                        .on_click(Callback::new(|()| {})),
                ),
            )
            .into()
    });
    assert!(!columns_of(&frame(&mut ui), BLUE).is_empty());
}

fn link_pair(first: &str, second: &str, message: u32, cx: &mut ViewContext<Popper>) -> Label {
    label("")
        .span(span(first.to_string()).on_click(cx.message(message)))
        .span(" ")
        .span(span(second.to_string()).on_click(cx.message(message + 1)))
}

#[test]
fn links_open_popups_and_focus_returns_to_the_same_link() {
    let mut ui = popper(|cx| {
        column()
            .align(Align::Start)
            .child(popup(
                link_pair("one", "two", 0, cx),
                link_pair("three", "four", 2, cx),
            ))
            .into()
    });
    let focus = |ui: &mut Ui<Popper>| {
        ui.prepare();
        (focused_label(ui), ui.input.focused_link, open_popups(ui))
    };
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    // Focus moves to the first link in the content, not the anchor's link index.
    assert_eq!(focus(&mut ui), ("three four".to_string(), 0, 1));
    key(&mut ui, VirtualKey::Escape, false);
    assert_eq!(focus(&mut ui), ("one two".to_string(), 1, 0));

    // Invoking a link in the content closes the popup.
    key(&mut ui, VirtualKey::Enter, false);
    ui.prepare();
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(focus(&mut ui), ("one two".to_string(), 1, 0));
    assert_eq!(ui.component().clicks, [1, 1, 3]);
}

#[test]
fn removing_links_drops_their_focus_hover_and_press() {
    let mut ui = links();
    let label = links_label(&ui).id;
    let help = center(link_rects(&ui, 1)[0]);
    send(&mut ui, down(help));
    assert_eq!(ui.input.focused_link, 1);
    ui.queue(LinkMessage::Count(1));
    ui.update();
    ui.prepare();
    assert_eq!(ui.input.focused, Some(label));
    assert_eq!(ui.input.focused_link, 0);
    assert_eq!(ui.input.pressed, None);
    present(&mut ui);
    assert_eq!(ui.input.hovered_link, None);
    send(&mut ui, Event::PointerUp(help));

    // A label without links is not focusable.
    ui.queue(LinkMessage::Count(0));
    ui.update();
    ui.prepare();
    assert_ne!(ui.input.focused, Some(label));
    assert!(ui.component().clicks.is_empty());
}

#[test]
fn links_show_their_state_in_color_and_focus() {
    let mut ui = links();
    let count = |pixels: &[[u8; 3]], color: Rgba| {
        let color = [color.r, color.g, color.b].map(|c| (c * 255.0).round() as u8);
        pixels.iter().filter(|pixel| **pixel == color).count()
    };
    let palette = &theme::LIGHT;
    let rest = frame(&mut ui);
    assert!(count(&rest, palette.accent_text) > 0);
    assert_eq!(count(&rest, palette.accent_text_hover), 0);

    let docs = center(link_rects(&ui, 0)[0]);
    send(&mut ui, Event::PointerMove(docs));
    let hovered = frame(&mut ui);
    assert!(count(&hovered, palette.accent_text_hover) > 0);
    assert!(count(&hovered, palette.accent_text) < count(&rest, palette.accent_text));

    send(&mut ui, down(docs));
    assert!(count(&frame(&mut ui), palette.accent_text_pressed) > 0);
    send(&mut ui, Event::PointerUp(docs));

    // The focus ring is drawn around the focused link only.
    send(&mut ui, Event::FocusIn);
    let rings = |ui: &mut Ui<Links>| {
        let pixels = frame(ui);
        (0..pixels.len())
            .filter(|i| pixels[*i] == [0, 0, 0])
            .map(|i| Vector2::new((i % 300) as f32, (i / 300) as f32))
            .collect::<Vec<_>>()
    };
    assert!(rings(&mut ui).is_empty());
    key(&mut ui, VirtualKey::Tab, false);
    let ring = rings(&mut ui);
    // The click focused the first link, so Tab moves to the second, which has a ring per line.
    let help = link_rects(&ui, 1);
    let near = |rect: &Rect, point: &Vector2| {
        point.x >= rect.left - 3.0
            && point.x <= rect.right + 3.0
            && point.y >= rect.top - 3.0
            && point.y <= rect.bottom + 3.0
    };
    assert!(
        help.iter()
            .all(|rect| ring.iter().any(|point| near(rect, point)))
    );
    assert!(
        ring.iter()
            .all(|point| help.iter().any(|rect| near(rect, point)))
    );
}
#[test]
fn text_fields_show_the_ibeam_even_while_dragging_away() {
    let mut ui = form(Policy::Accept);
    let bounds = field_node(&ui).bounds;
    let inside = center(bounds);
    let outside = Vector2::new(bounds.right + 20.0, bounds.bottom + 20.0);
    // The fixture clicked the field, so the pointer starts inside the window.
    send(&mut ui, Event::PointerLeave);
    assert_eq!(ui.cursor(), None);
    send(&mut ui, Event::PointerMove(inside));
    assert_eq!(ui.cursor(), Some(Cursor::IBeam));
    send(&mut ui, down(inside));
    send(&mut ui, Event::PointerMove(outside));
    assert_eq!(ui.cursor(), Some(Cursor::IBeam));
    send(&mut ui, Event::PointerUp(outside));
    assert_eq!(ui.cursor(), Some(Cursor::Arrow));
    send(&mut ui, Event::PointerLeave);
    assert_eq!(ui.cursor(), None);
}

fn document(old: Option<&Document>, text: &str, width: f32) -> Document {
    Document::new(old, text.to_string(), None, true, width, &TextSystem)
}

fn assert_near(a: f32, b: f32) {
    assert!((a - b).abs() < 0.01, "{a} != {b}");
}

fn assert_rects_near(a: &[Rect], b: &[Rect]) {
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(b) {
        assert_near(a.left, b.left);
        assert_near(a.top, b.top);
        assert_near(a.right, b.right);
        assert_near(a.bottom, b.bottom);
    }
}

#[test]
fn paragraphs_lay_out_like_one_layout() {
    for text in [
        "one two three four five six\r\nb\r\rc\u{2028}d\n\nlast words here and more",
        "ab\n",
        "",
    ] {
        let document = document(None, text, 120.0);
        let mut shape = Shape::line(theme::FONT_FAMILY, theme::BODY_SIZE);
        shape.wrap = true;
        shape.width = 120.0;
        let whole = TextSystem.shape(text, &shape, &[]);

        let (lines, expected) = (document.lines(), whole.lines());
        assert_eq!(lines.len(), expected.len());
        for (line, expected) in lines.iter().zip(&expected) {
            assert_eq!(line.range, expected.range);
            assert_eq!(line.newline, expected.newline);
            assert_near(line.top, expected.top);
            assert_near(line.height, expected.height);
        }
        assert_near(document.size().x, whole.size().x);
        assert_near(document.size().y, whole.size().y);

        for (offset, _) in text.char_indices().chain([(text.len(), ' ')]) {
            for trailing in [false, true] {
                let (a, b) = (
                    document.caret(offset, trailing),
                    whole.caret(offset, trailing),
                );
                assert_rects_near(&[a], &[b]);
            }
            for end in text.char_indices().map(|(end, _)| end).chain([text.len()]) {
                if end > offset {
                    let a = document.range_bounds(offset..end);
                    assert_rects_near(&a, &whole.range_bounds(offset..end));
                }
            }
        }
        for line in &expected {
            for x in [-5.0, 3.0, 40.0, 500.0] {
                for y in [line.top + 1.0, line.top + line.height - 1.0] {
                    let point = Vector2::new(x, y);
                    assert_eq!(document.hit(point), whole.hit(point), "{text:?} {point:?}");
                }
            }
        }
    }
}

#[test]
fn common_runs_match_byte_comparison() {
    let prefix = |a: &[u8], b: &[u8]| a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let suffix = |a: &[u8], b: &[u8]| {
        let (a, b) = (a.iter().rev(), b.iter().rev());
        a.zip(b).take_while(|(a, b)| a == b).count()
    };
    let text: Vec<u8> = (0..1000u32).map(|n| (n % 251) as u8).collect();
    // Around chunk boundaries from both ends.
    for at in [
        0, 1, 255, 256, 257, 511, 512, 487, 488, 742, 743, 744, 998, 999,
    ] {
        for longer in [0, 1, 300] {
            let mut other = text.clone();
            other[at] ^= 1;
            other.splice(at..at, std::iter::repeat_n(7, longer));
            for (a, b) in [(&text, &other), (&other, &text)] {
                assert_eq!(common_prefix(a, b), prefix(a, b), "{at} {longer}");
                assert_eq!(common_suffix(a, b), suffix(a, b), "{at} {longer}");
            }
        }
    }
}
#[test]
fn large_documents_keep_metrics_and_shape_layouts_on_demand() {
    // Large enough to shape on several threads, keeping only line metrics.
    let text: String = (0..2000)
        .map(|n| format!("{n} {}\n", "word ".repeat(n % 40)))
        .collect();
    let document = document(None, &text, 200.0);
    assert_eq!(document.layouts(), 0);
    let mut shape = Shape::line(theme::FONT_FAMILY, theme::BODY_SIZE);
    shape.wrap = true;
    shape.width = 200.0;
    let lines = document.lines();
    let mut expected_lines = Vec::new();
    let paragraphs = document.paragraphs();
    assert_eq!(paragraphs.len(), 2001);
    for (index, paragraph) in paragraphs.iter().enumerate() {
        let (start, end) = (paragraph.start, document.end(index));
        let expected = TextSystem.shape(&text[start..end], &shape, &[]);
        let layout = document.layout(index);
        assert_eq!(layout.text(), &text[start..end]);
        assert_eq!(layout.lines().len(), expected.lines().len());
        assert_near(layout.size().x, expected.size().x);
        let mut paragraph_lines = expected.lines();
        if paragraph_lines.len() > 1 && text[..end].ends_with('\n') {
            paragraph_lines.pop();
        }
        expected_lines.extend(paragraph_lines.into_iter().map(|line| {
            (
                start + line.range.start..start + line.range.end,
                paragraph.top + line.top,
            )
        }));
    }
    assert_eq!(lines.len(), expected_lines.len());
    for (line, (range, top)) in lines.iter().zip(expected_lines) {
        assert_eq!(line.range, range);
        assert_near(line.top, top);
    }
    assert!(document.layouts() <= 256);
    let first = document.layout(0);
    assert_eq!(first.text(), &text[..document.end(0)]);
    assert!(Rc::ptr_eq(&first, &document.layout(0)));
    // The oldest layouts are released first.
    assert!(Rc::ptr_eq(&document.layout(2000), &document.layout(2000)));

    // Metrics kept without layouts still wrap at another width without shaping.
    let resized = Document::new(
        Some(&document),
        text.clone(),
        None,
        true,
        150.0,
        &TextSystem,
    );
    let pairs = document.paragraphs().iter().zip(resized.paragraphs());
    let reused: Vec<_> = pairs
        .map(|(a, b)| Rc::ptr_eq(&a.shaped, &b.shaped))
        .collect();
    let rewrapped = (0..2001).filter(|&index| !reused[index] && resized.rewrapped(index));
    assert_eq!(
        rewrapped.count() + reused.iter().filter(|&&r| r).count(),
        2001
    );
    assert!(reused.iter().filter(|&&r| r).count() < 1000);
    let fresh = Document::new(None, text, None, true, 150.0, &TextSystem);
    let (lines, expected) = (resized.lines(), fresh.lines());
    assert_eq!(lines.len(), expected.len());
    for (line, expected) in lines.iter().zip(&expected) {
        assert_eq!(line.range, expected.range);
        assert_near(line.top, expected.top);
    }
}
#[test]
fn edits_keep_at_most_the_cached_layouts() {
    // Small batches keep their layouts, but together they stay within the cache.
    let lines = |range: Range<usize>| range.map(|n| format!("{n}\n")).collect::<String>();
    let before = document(None, &lines(0..200), 200.0);
    assert_eq!(before.layouts(), 201);
    let after = document(
        Some(&before),
        &(lines(0..100) + &lines(200..400) + &lines(100..200)),
        200.0,
    );
    assert_eq!(after.layouts(), 256);
    // The newly shaped paragraphs are the newest, so they keep their layouts.
    assert!((100..300).all(|index| after.holds_layout(index)));
}

/// Applies an edit to a document, checks the result against shaping the new text from scratch,
/// and returns how many paragraphs were shaped rather than reused.
fn reshaped(old: &str, new: &str) -> usize {
    let before = document(None, old, 200.0);
    let after = document(Some(&before), new, 200.0);
    let fresh = document(None, new, 200.0);
    let starts = |document: &Document| {
        let paragraphs = document.paragraphs();
        paragraphs.iter().map(|p| p.start).collect::<Vec<_>>()
    };
    assert_eq!(starts(&after), starts(&fresh), "{old:?} -> {new:?}");
    let (lines, expected) = (after.lines(), fresh.lines());
    assert_eq!(lines.len(), expected.len());
    for (line, expected) in lines.iter().zip(&expected) {
        assert_eq!(line.range, expected.range);
        assert_near(line.top, expected.top);
    }
    after
        .paragraphs()
        .iter()
        .filter(|p| {
            !before
                .paragraphs()
                .iter()
                .any(|old| Rc::ptr_eq(&old.shaped, &p.shaped))
        })
        .count()
}

#[test]
fn edits_reshape_only_the_paragraphs_they_change() {
    let lines: String = (0..10).map(|line| format!("line {line}\n")).collect();
    let edit = |at: usize, remove: usize, insert: &str| {
        let mut text = lines.clone();
        text.replace_range(at..at + remove, insert);
        text
    };
    let fifth = lines.find("line 5").unwrap();

    assert_eq!(reshaped(&lines, &edit(fifth + 2, 0, "x")), 1);
    assert_eq!(reshaped(&lines, &edit(fifth, 0, "\n")), 1);
    assert_eq!(reshaped(&lines, &edit(fifth - 1, 1, "")), 1);
    assert_eq!(reshaped(&lines, &edit(fifth, 7, "")), 0);
    assert_eq!(reshaped(&lines, &(lines.clone() + "more")), 1);
    assert_eq!(reshaped(&lines, ""), 0);
    assert_eq!(reshaped("", &lines), 10);

    // A line feed after a carriage return joins it, and removing one splits them.
    assert_eq!(reshaped("a\rb", "a\r\nb"), 1);
    assert_eq!(reshaped("a\r\nb", "a\rb"), 1);
    assert_eq!(reshaped("x\rA\n\nB", "x\r\nB"), 1);
    assert_eq!(reshaped("x\r\r\n", "x\r\n"), 1);
}

#[test]
fn underline_and_width_changes_reshape_what_they_affect() {
    let text = "one\ntwo\nthree";
    let system = TextSystem;
    let plain = Document::new(None, text.into(), None, true, 200.0, &system);
    let underlined = Document::new(Some(&plain), text.into(), Some(5..7), true, 200.0, &system);
    let reused = |a: &Document, b: &Document| {
        let pairs = a.paragraphs().iter().zip(b.paragraphs());
        pairs
            .map(|(a, b)| Rc::ptr_eq(&a.shaped, &b.shaped))
            .collect::<Vec<_>>()
    };
    assert_eq!(reused(&plain, &underlined), [true, false, true]);
    let committed = Document::new(Some(&underlined), text.into(), None, true, 200.0, &system);
    assert_eq!(reused(&underlined, &committed), [true, false, true]);

    let narrow = Document::new(Some(&committed), text.into(), None, true, 20.0, &system);
    assert_eq!(reused(&committed, &narrow), [false, false, false]);
    assert!(narrow.lines().len() > 3);

    // A paragraph keeps its layout at a new width only if it is one line that fits.
    let text = "one\nsome words that wrap at a narrow width\nthree";
    let resized = |old: &Document, width: f32, wrap: bool| {
        let document = Document::new(Some(old), text.into(), None, wrap, width, &system);
        let fresh = Document::new(None, text.into(), None, wrap, width, &system);
        let (lines, expected) = (document.lines(), fresh.lines());
        assert_eq!(lines.len(), expected.len());
        for (line, expected) in lines.iter().zip(&expected) {
            assert_eq!(line.range, expected.range);
            assert_near(line.top, expected.top);
        }
        assert_near(document.size().x, fresh.size().x);
        document
    };
    let wide = Document::new(None, text.into(), None, true, 400.0, &system);
    let narrow = resized(&wide, 100.0, true);
    assert_eq!(reused(&wide, &narrow), [true, false, true]);
    assert!(narrow.lines().len() > 3);
    let wide = resized(&narrow, 400.0, true);
    assert_eq!(reused(&narrow, &wide), [true, false, true]);
    assert_eq!(wide.lines().len(), 3);
    let width = |index: usize| narrow.layout(index).size().x;
    assert!(width(0) + 4.0 < width(2));
    let narrower = resized(&narrow, (width(0) + width(2)) / 2.0, true);
    assert_eq!(reused(&narrow, &narrower), [true, false, false]);

    let unwrapped = Document::new(None, text.into(), None, false, 400.0, &system);
    let resized = resized(&unwrapped, 20.0, false);
    assert_eq!(reused(&unwrapped, &resized), [true, true, true]);
}

#[test]
fn width_changes_wrap_without_shaping_like_directwrite() {
    let sentence = "The quick brown fox jumps over the lazy dog while the text wraps. ";
    let mut text = String::new();
    for n in 1..6 {
        text += &(sentence.repeat(n) + "\n");
    }
    for n in 0..10 {
        text += &format!(
            "2025-01-01 12:00:{n:02} INFO request {n} handled in {} ms\n",
            n * 7
        );
    }
    text += "日本語のテキストは単語の間にスペースがありませんので、文字ごとに改行できます。\n";
    text += "مرحبا بالعالم هذا نص عربي يلتف عبر عدة أسطر mixed English words too\n";
    text += "Tabs\tand  double  spaces   and trailing spaces      \r\n";
    text += "alpha beta gamma delta\tepsilon zeta eta\ttheta iota kappa\tlambda mu nu\txi\n";
    text += "extra\u{ad}ordinary in\u{ad}com\u{ad}pre\u{ad}hen\u{ad}si\u{ad}ble words\n";
    text += "zero\u{200b}width\u{200b}spaces\u{200b}between\u{200b}words and more\n";
    text += "Hyphen-ated words-and-more (brackets) [x] \"quotes\" a/b c\\d e.f,g;h:i!j?k\n";
    text += "no\u{a0}break\u{a0}spaces\u{a0}join\u{a0}words and a long tail of more words\n";
    text += "   leading spaces then words\n\n";
    // Fallback fonts make some of these lines taller.
    text += "English words here and more words ထမင်းစားပြီးပြီလား more words\n";
    text += "https://example.com/a/very/long/url/without/any/spaces/that/must/break/somewhere";

    let system = TextSystem;
    let base = Document::new(None, text.clone(), None, true, 2000.0, &system);
    let (mut rewrapped, mut width) = (0, 20.0f32);
    while width < 900.0 {
        let resized = Document::new(Some(&base), text.clone(), None, true, width, &system);
        let fresh = Document::new(None, text.clone(), None, true, width, &system);
        let (lines, expected) = (resized.lines(), fresh.lines());
        assert_eq!(lines.len(), expected.len(), "{width}");
        for (line, expected) in lines.iter().zip(&expected) {
            assert_eq!(line.range, expected.range, "{width}");
            assert_eq!(line.newline, expected.newline);
            assert_near(line.top, expected.top);
            assert_near(line.height, expected.height);
        }
        assert_near(resized.size().x, fresh.size().x);
        assert_near(resized.size().y, fresh.size().y);
        let paragraphs = 0..resized.paragraphs().len();
        rewrapped += paragraphs.filter(|&p| resized.rewrapped(p)).count();
        width += 7.3;
    }
    // Most paragraphs at most widths avoid shaping; a word wider than the box does not.
    assert!(rewrapped > 1000, "{rewrapped}");
    let narrow = Document::new(Some(&base), text.clone(), None, true, 40.0, &system);
    assert!(!narrow.rewrapped(narrow.paragraphs().len() - 1));
    assert!(narrow.rewrapped(0));
}

#[test]
fn word_and_cluster_moves_cross_paragraphs() {
    let mut ui = notes(200.0);
    type_text(&mut ui, "one");
    key(&mut ui, VirtualKey::Enter, false);
    key(&mut ui, VirtualKey::Enter, false);
    type_text(&mut ui, "  two");
    assert_eq!(field(&mut ui).caret, 10);

    let ctrl_key = |ui: &mut Ui<Form>, key: VirtualKey| {
        send(
            ui,
            Event::KeyDown {
                key,
                shift: false,
                ctrl: true,
            },
        );
        field(ui).caret
    };
    assert_eq!(ctrl_key(&mut ui, VirtualKey::Left), 7);
    assert_eq!(ctrl_key(&mut ui, VirtualKey::Left), 0);
    assert_eq!(ctrl_key(&mut ui, VirtualKey::Right), 7);
    assert_eq!(ctrl_key(&mut ui, VirtualKey::Right), 10);

    ctrl(&mut ui, VirtualKey::Home);
    for expected in [1, 2, 3, 4, 5] {
        key(&mut ui, VirtualKey::Right, false);
        assert_eq!(field(&mut ui).caret, expected);
    }
    key(&mut ui, VirtualKey::Left, false);
    key(&mut ui, VirtualKey::Backspace, false);
    assert_eq!(ui.component().value, "one\n  two");
}

/// Scrolls a text area to between lines, so lines are cut at the top and bottom of the view, and
/// checks the window pixels over the start of each line that has text and is at least partly
/// shown.
fn check_visible_lines(ui: &mut Ui<Form>, lines: f32, check: impl Fn(&[[u8; 3]]) -> bool) {
    wheel_at(ui, Vector2::new(100.0, 75.0), lines);
    // Past the end of the glide.
    ui.tick(base() + Duration::from_secs(lines.abs() as u64 + 1));
    let pixels = frame(ui);
    let height = field_lines(ui)[0].height;
    let offset = scroll_offset(ui) as f32;
    assert!(offset > 300.0 && offset % height > 2.0 && offset % height < height - 2.0);

    let view = viewport(ui);
    let bounds = field_node(ui).bounds;
    let left = (bounds.left + theme::FIELD_PADDING_X) as u32;
    let text = bounds.top + theme::FIELD_PADDING_Y;
    let mut shown = 0;
    for line in field_lines(ui) {
        let top = (text + line.top).max(view.top) as u32;
        let bottom = (text + line.top + line.height).min(view.bottom) as u32;
        if line.range.len() == line.newline || bottom < top + 4 {
            continue;
        }
        shown += 1;
        let band: Vec<_> = (top + 1..bottom - 1)
            .flat_map(|y| (left..left + 60).map(move |x| (y * 300 + x) as usize))
            .map(|index| pixels[index])
            .collect();
        assert!(check(&band), "line at {}", text + line.top);
    }
    assert!(shown >= 7);
}

#[test]
fn scrolled_text_areas_draw_the_visible_paragraphs() {
    let mut ui = notes(150.0);
    set_value(&mut ui, &"wide line of text\n".repeat(60));
    send(&mut ui, Event::FocusIn);
    present(&mut ui);
    for _ in 0..3 {
        key(&mut ui, VirtualKey::PageDown, false);
    }

    // Unselected text is gray at the edges of its glyphs.
    check_visible_lines(&mut ui, 0.4, |band| {
        band.iter().any(|&p| p != [255; 3] && p[0] == p[2])
    });

    // A selection is filled in each visible line, and its text drawn over the fill.
    let accent = theme::LIGHT.accent;
    let accent = [accent.r, accent.g, accent.b].map(|c| (c * 255.0).round() as u8);
    ctrl(&mut ui, VirtualKey::Letter(b'A'));
    check_visible_lines(&mut ui, -10.0, |band| {
        band.contains(&accent) && band.iter().any(|&p| p != accent && p != [255; 3])
    });
}
#[test]
fn composition_underlines_survive_layouts_being_shaped_again() {
    let mut ui = notes(150.0);
    let line = "word ".repeat(8);
    set_value(&mut ui, &format!("{line}\n").repeat(300));
    send(&mut ui, Event::FocusIn);
    send(
        &mut ui,
        Event::Compose {
            text: "xx".to_string(),
            cursor: 2,
        },
    );
    // Shapes only the composed paragraph, keeping its layout.
    let kept = frame(&mut ui);
    // Every paragraph wraps differently, so the display keeps only metrics and paint shapes the
    // visible paragraphs again.
    ui.resize(Vector2::new(200.0, 300.0));
    let shaped_again = frame(&mut ui);
    send(&mut ui, Event::Commit("xx".to_string()));
    assert_underline_only(&shaped_again, &frame(&mut ui));
    ui.resize(Vector2::new(300.0, 300.0));
    assert_underline_only(&kept, &frame(&mut ui));
}

/// Checks that two frames differ only in one row of at least a few pixels.
fn assert_underline_only(composing: &[[u8; 3]], committed: &[[u8; 3]]) {
    let rows: Vec<_> = (0..composing.len())
        .filter(|&index| composing[index] != committed[index])
        .map(|index| index / 300)
        .collect();
    assert!(rows.len() >= 8 && rows.iter().all(|&row| row == rows[0]));
}
#[test]
fn line_moves_cross_wrapped_paragraphs() {
    let mut ui = notes(200.0);
    set_value(&mut ui, &format!("first\n{}\nlast", "word ".repeat(30)));
    let lines = field_lines(&mut ui);
    assert!(lines.len() >= 5);
    let wrapped = lines.len() - 2;

    // Up from a paragraph's first line goes to the last line of the paragraph before.
    ctrl(&mut ui, VirtualKey::End);
    key(&mut ui, VirtualKey::Up, false);
    let caret = field(&mut ui).caret;
    assert!(lines[wrapped].range.contains(&caret));

    // Home and End use the line of a later paragraph that holds the caret.
    ctrl(&mut ui, VirtualKey::Home);
    key(&mut ui, VirtualKey::Down, false);
    key(&mut ui, VirtualKey::Down, false);
    key(&mut ui, VirtualKey::End, false);
    assert_eq!(field(&mut ui).caret, lines[2].range.end);
    assert!(field(&mut ui).upstream);
    key(&mut ui, VirtualKey::Home, false);
    assert_eq!(field(&mut ui).caret, lines[2].range.start);
}

#[test]
fn text_areas_rewrap_when_their_width_changes() {
    let mut ui = notes(200.0);
    set_value(&mut ui, &"word ".repeat(30));
    let wide = field_lines(&mut ui).len();
    ui.resize(Vector2::new(150.0, 300.0));
    assert!(field_lines(&mut ui).len() > wide);
}

struct Focuser {
    value: String,
    extra: bool,
    task: Option<Task>,
}

#[derive(Clone)]
enum FocusMessage {
    Changed(String),
    Focus(&'static str),
    Add,
    Later(u64, &'static str),
}

impl Component for Focuser {
    type Message = FocusMessage;

    fn update(&mut self, message: FocusMessage, cx: &mut Context<Self>) {
        match message {
            FocusMessage::Changed(value) => self.value = value,
            FocusMessage::Focus(id) => cx.focus(id),
            FocusMessage::Add => {
                self.extra = true;
                cx.focus("extra");
            }
            FocusMessage::Later(ms, id) => {
                let timer = cx.timer(Duration::from_millis(ms));
                self.task = Some(cx.spawn(async move {
                    timer.await;
                    FocusMessage::Focus(id)
                }));
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut column = column()
            .child(
                text_field(self.value.clone())
                    .on_change(cx.callback(FocusMessage::Changed))
                    .id("name"),
            )
            .child(button("Go").id("go"))
            .child(
                scroll_view(
                    column()
                        .child(label("x").height(Length::Fixed(200.0)))
                        .child(button("Inner")),
                )
                .height(Length::Fixed(60.0))
                .id("panel"),
            )
            .child(popup(
                button("Open").id("open"),
                column().child(button("A")).child(button("B").id("b")),
            ))
            .child(label("plain").id("plain"));
        if self.extra {
            column = column.child(button("Extra").id("extra"));
        }
        column.into()
    }
}

fn focuser() -> Ui<Focuser> {
    let mut ui = new_ui(Focuser {
        value: String::new(),
        extra: false,
        task: None,
    });
    ui.resize(Vector2::new(300.0, 400.0));
    present(&mut ui);
    ui
}

/// Settles focus requests as the host does after input and tasks.
fn settle(ui: &mut Ui<impl Component>) {
    while let Some(effects) = ui.resolve_focus() {
        for call in effects.calls {
            call();
        }
        ui.update();
    }
}

fn request(ui: &mut Ui<Focuser>, message: FocusMessage) {
    ui.queue(message);
    ui.update();
    settle(ui);
}

/// The focused node's id, or its label for nodes without one.
fn focused_id(ui: &Ui<Focuser>) -> Option<String> {
    let node = ui.root().find(ui.input.focused?).unwrap();
    Some(node.tag.map_or_else(|| label_of(node), str::to_string))
}

#[test]
fn focus_requests_find_the_first_focusable_element_with_the_id() {
    let mut ui = focuser();
    request(&mut ui, FocusMessage::Focus("go"));
    assert_eq!(focused_id(&ui).as_deref(), Some("go"));
    assert!(!ui.input.focus_visible);

    // An id on a container focuses the first focusable element inside it.
    request(&mut ui, FocusMessage::Focus("panel"));
    assert_eq!(focused_id(&ui).as_deref(), Some("Inner"));
    let mut offset = 0.0;
    ui.root().visit(&mut |node| {
        if let NodeKind::Scroll(scroll) = &node.kind {
            offset = scroll.offset;
        }
    });
    assert!(offset > 0.0);

    // Requests that find nothing focusable leave focus alone.
    request(&mut ui, FocusMessage::Focus("plain"));
    request(&mut ui, FocusMessage::Focus("missing"));
    assert_eq!(focused_id(&ui).as_deref(), Some("Inner"));
    assert!(ui.resolve_focus().is_none());
}

#[test]
fn focus_requests_find_elements_declared_by_the_same_update() {
    let mut ui = focuser();
    request(&mut ui, FocusMessage::Add);
    assert_eq!(focused_id(&ui).as_deref(), Some("extra"));
}

#[test]
fn focus_requests_stay_inside_an_open_popup() {
    let mut ui = focuser();
    request(&mut ui, FocusMessage::Focus("open"));
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.root().open_popups().len(), 1);
    assert_eq!(focused_id(&ui).as_deref(), Some("A"));

    request(&mut ui, FocusMessage::Focus("go"));
    assert_eq!(focused_id(&ui).as_deref(), Some("A"));
    request(&mut ui, FocusMessage::Focus("b"));
    assert_eq!(focused_id(&ui).as_deref(), Some("b"));
}

#[test]
fn moving_focus_by_request_commits_the_composition() {
    let mut ui = focuser();
    request(&mut ui, FocusMessage::Focus("name"));
    assert_eq!(focused_id(&ui).as_deref(), Some("name"));
    send(
        &mut ui,
        Event::Compose {
            text: "x".to_string(),
            cursor: 1,
        },
    );
    assert_eq!(ui.component().value, "");

    ui.queue(FocusMessage::Focus("go"));
    ui.update();
    let effects = ui.resolve_focus().unwrap();
    assert!(effects.cancel_composition);
    for call in effects.calls {
        call();
    }
    ui.update();
    assert_eq!(ui.component().value, "x");
    assert_eq!(focused_id(&ui).as_deref(), Some("go"));
}

#[test]
fn tasks_request_focus_on_the_window_clock() {
    let mut ui = focuser();
    ui.tick(base());
    request(&mut ui, FocusMessage::Later(100, "go"));
    ui.tick(at(99));
    settle(&mut ui);
    assert_eq!(ui.input.focused, None);
    ui.tick(at(100));
    settle(&mut ui);
    assert_eq!(focused_id(&ui).as_deref(), Some("go"));
}

#[derive(Clone, Debug, PartialEq)]
enum GateMessage {
    Enable(bool),
    Click(&'static str),
    Edit(String),
    Select(usize),
}

/// Controls of every focusable kind inside a container that can be disabled, then a button
/// outside it.
struct Gate {
    enabled: bool,
    value: String,
    log: Vec<GateMessage>,
}

impl Component for Gate {
    type Message = GateMessage;

    fn update(&mut self, message: GateMessage, _: &mut Context<Self>) {
        match &message {
            GateMessage::Enable(enabled) => self.enabled = *enabled,
            GateMessage::Edit(value) => self.value.clone_from(value),
            _ => {}
        }
        self.log.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let rows = cx
            .list(10, 30.0, |_: &Self, index, cx| {
                button(format!("Row {index}"))
                    .on_click(cx.message(GateMessage::Click("row")))
                    .into()
            })
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(60.0))
            .on_select(cx.callback(GateMessage::Select));
        column()
            .align(Align::Start)
            .child(
                column()
                    .align(Align::Start)
                    .enabled(self.enabled)
                    .child(button("Inner").on_click(cx.message(GateMessage::Click("button"))))
                    .child(
                        text_field(self.value.clone())
                            .width(Length::Fixed(100.0))
                            .on_change(cx.callback(GateMessage::Edit)),
                    )
                    .child(
                        label("Go ")
                            .span(span("there").on_click(cx.message(GateMessage::Click("link")))),
                    )
                    .child(rows),
            )
            .child(button("Outside").on_click(cx.message(GateMessage::Click("outside"))))
            .into()
    }
}

#[test]
fn disabled_containers_disable_everything_inside() {
    let mut ui = new_ui(Gate {
        enabled: true,
        value: String::new(),
        log: Vec::new(),
    });
    ui.resize(Vector2::new(300.0, 300.0));
    present(&mut ui);
    let gated: Vec<_> = ui.root().children[0]
        .children
        .iter()
        .map(|node| (node.id, node.bounds))
        .collect();
    let center = |index: usize| {
        // The link is at the end of its label.
        let bounds = gated[index].1;
        let x = if index == 2 {
            bounds.right - 5.0
        } else {
            bounds.left + 5.0
        };
        Vector2::new(x, (bounds.top + bounds.bottom) / 2.0)
    };

    // Focus the field, then disable the container: focus leaves for the outside button.
    click_at(&mut ui, center(1));
    assert_eq!(ui.input.focused, Some(gated[1].0));
    ui.queue(GateMessage::Enable(false));
    ui.update();
    present(&mut ui);
    let outside = ui.root().children[1].id;
    assert_eq!(ui.input.focused, Some(outside));
    ui.component_mut().log.clear();

    // Disabled controls show no pointer feedback.
    for index in 1..4 {
        send(&mut ui, Event::PointerMove(center(index)));
        assert_eq!(ui.cursor(), Some(Cursor::Arrow));
        assert_eq!(ui.input.hovered_row, None);
    }

    for index in 0..4 {
        click_at(&mut ui, center(index));
    }
    send(&mut ui, Event::Char('x'));
    assert_eq!(ui.input.focused, Some(outside));
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.input.focused, Some(outside));
    assert!(ui.component().log.is_empty(), "{:?}", ui.component().log);

    // The disabled list still scrolls.
    send(
        &mut ui,
        Event::Wheel {
            point: center(3),
            amount: Wheel::Lines(-1.0),
        },
    );
    ui.update();
    let list = &ui.root().children[0].children[3];
    assert!(list.scroll_range().unwrap().0 > 0.0);

    ui.queue(GateMessage::Enable(true));
    ui.update();
    present(&mut ui);
    for index in 0..4 {
        click_at(&mut ui, center(index));
        if index == 1 {
            assert_eq!(ui.input.focused, Some(gated[1].0));
        }
    }
    let log = &ui.component().log;
    assert!(log.contains(&GateMessage::Click("button")), "{log:?}");
    assert!(log.contains(&GateMessage::Click("row")), "{log:?}");
    assert!(log.contains(&GateMessage::Click("link")), "{log:?}");
}

#[test]
fn disabled_containers_take_the_disabled_style_of_plain_stacks() {
    let mut ui = fixed(|enabled| {
        column()
            .align(Align::Start)
            .enabled(enabled)
            .child(
                row()
                    .width(Length::Fixed(40.0))
                    .height(Length::Fixed(40.0))
                    .style(Style::new().fill(Color::rgb(255, 0, 0)))
                    .disabled(Style::new().fill(Color::rgb(0, 0, 255))),
            )
            .into()
    });
    assert_eq!(colors(&mut ui, [(20, 20)]), [[255, 0, 0]]);
    ui.queue(false);
    ui.update();
    assert_eq!(colors(&mut ui, [(20, 20)]), [[0, 0, 255]]);
}

#[derive(Clone, Debug, PartialEq)]
enum KeyMessage {
    Log(&'static str),
    Field(String),
    Area(String),
}

/// Key bindings at several depths, around a field and a text area that use keys themselves.
struct Keys {
    field: String,
    area: String,
    log: Vec<&'static str>,
}

impl Component for Keys {
    type Message = KeyMessage;

    fn update(&mut self, message: KeyMessage, _: &mut Context<Self>) {
        match message {
            KeyMessage::Log(entry) => self.log.push(entry),
            KeyMessage::Field(value) => self.field = value,
            KeyMessage::Area(value) => self.area = value,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let log = |entry| cx.message(KeyMessage::Log(entry));
        column()
            .on_key(Shortcut::new(VirtualKey::Letter(b's')).ctrl(), log("save"))
            .on_key(Shortcut::new(VirtualKey::Digit(b'1')).ctrl(), log("one"))
            .on_key(VirtualKey::Other, log("other"))
            .on_key(VirtualKey::Function(5), log("refresh"))
            .child(
                row()
                    .on_key(VirtualKey::Left, log("row left"))
                    .child(
                        button("A")
                            .on_click(log("click a"))
                            .on_key(VirtualKey::Delete, log("a first"))
                            .on_key(VirtualKey::Delete, log("a last")),
                    )
                    .child(button("B").on_key(VirtualKey::Left, log("b left")))
                    .child(
                        text_field(self.field.clone())
                            .on_change(cx.callback(KeyMessage::Field))
                            .on_key(VirtualKey::Enter, log("submit")),
                    ),
            )
            .child(
                text_area(self.area.clone())
                    .on_change(cx.callback(KeyMessage::Area))
                    .on_key(VirtualKey::Enter, log("area enter"))
                    .on_key(Shortcut::new(VirtualKey::Enter).ctrl(), log("area submit"))
                    .height(Length::Fixed(60.0)),
            )
            .into()
    }
}

fn shortcut(ui: &mut Ui<Keys>, pressed: (VirtualKey, bool, bool)) -> Vec<&'static str> {
    let (key, shift, ctrl) = pressed;
    send(ui, Event::KeyDown { key, shift, ctrl });
    send(ui, Event::KeyUp { key });
    std::mem::take(&mut ui.component_mut().log)
}

#[test]
fn key_bindings_route_from_focus_outward() {
    let mut ui = new_ui(Keys {
        field: "ab".into(),
        area: String::new(),
        log: Vec::new(),
    });
    ui.resize(Vector2::new(300.0, 300.0));
    present(&mut ui);
    let (left, enter) = (VirtualKey::Left, VirtualKey::Enter);
    let save = (VirtualKey::Letter(b'S'), false, true);

    // With nothing focused, only the outermost element's bindings apply.
    assert_eq!(shortcut(&mut ui, save), ["save"]);
    assert!(shortcut(&mut ui, (left, false, false)).is_empty());
    // Unrecognized keys can't be told apart, so they never match.
    assert!(shortcut(&mut ui, (VirtualKey::Other, false, false)).is_empty());

    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(shortcut(&mut ui, (left, false, false)), ["row left"]);
    assert!(shortcut(&mut ui, (left, true, false)).is_empty());
    assert!(shortcut(&mut ui, (left, false, true)).is_empty());
    assert_eq!(shortcut(&mut ui, save), ["save"]);
    assert_eq!(
        shortcut(&mut ui, (VirtualKey::Delete, false, false)),
        ["a last"]
    );
    // Unbound keys keep their built-in behavior.
    assert_eq!(shortcut(&mut ui, (enter, false, false)), ["click a"]);

    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(shortcut(&mut ui, (left, false, false)), ["b left"]);

    // The field keeps its editing keys but not Enter or Ctrl shortcuts.
    key(&mut ui, VirtualKey::Tab, false);
    assert!(shortcut(&mut ui, (left, false, false)).is_empty());
    assert!(shortcut(&mut ui, (VirtualKey::Home, false, false)).is_empty());
    assert!(shortcut(&mut ui, (VirtualKey::Delete, false, false)).is_empty());
    assert_eq!(ui.component().field, "b");
    assert_eq!(shortcut(&mut ui, (enter, false, false)), ["submit"]);
    assert_eq!(
        shortcut(&mut ui, (VirtualKey::Function(5), false, false)),
        ["refresh"]
    );
    assert_eq!(shortcut(&mut ui, save), ["save"]);
    assert_eq!(
        shortcut(&mut ui, (VirtualKey::Digit(b'1'), false, true)),
        ["one"]
    );

    // A text area keeps Enter, but not Ctrl+Enter.
    key(&mut ui, VirtualKey::Tab, false);
    assert!(shortcut(&mut ui, (enter, false, false)).is_empty());
    assert_eq!(ui.component().area, "\n");
    assert_eq!(shortcut(&mut ui, (enter, false, true)), ["area submit"]);
    assert_eq!(ui.component().area, "\n");
}

#[test]
fn disabled_elements_ignore_their_key_bindings() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static PRESSES: AtomicUsize = AtomicUsize::new(0);
    let mut ui = fixed(|enabled| {
        column()
            .enabled(enabled)
            .on_key(
                VirtualKey::Escape,
                Callback::new(|()| {
                    PRESSES.fetch_add(1, Ordering::Relaxed);
                }),
            )
            .into()
    });
    present(&mut ui);
    key(&mut ui, VirtualKey::Escape, false);
    assert_eq!(PRESSES.load(Ordering::Relaxed), 1);
    ui.queue(false);
    ui.update();
    key(&mut ui, VirtualKey::Escape, false);
    assert_eq!(PRESSES.load(Ordering::Relaxed), 1);
}

#[derive(Clone, Debug, PartialEq)]
enum DragMessage {
    Drag(Drag),
    Click,
    Indent,
}

/// A draggable stack that a message moves, and a drag-only stack partly scrolled out of view.
struct Dragger {
    indent: bool,
    drags: Vec<Drag>,
    clicks: usize,
}

impl Component for Dragger {
    type Message = DragMessage;

    fn update(&mut self, message: DragMessage, _: &mut Context<Self>) {
        match message {
            DragMessage::Drag(drag) => self.drags.push(drag),
            DragMessage::Click => self.clicks += 1,
            DragMessage::Indent => self.indent = !self.indent,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let moving = row()
            .align(Align::Start)
            .child(row().width(Length::Fixed(if self.indent { 60.0 } else { 10.0 })))
            .child(
                row()
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(20.0))
                    .on_drag(cx.callback(DragMessage::Drag))
                    .on_click(cx.message(DragMessage::Click)),
            );
        let clipped = column()
            .align(Align::Start)
            .child(row().height(Length::Fixed(30.0)))
            .child(
                row()
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0))
                    .on_drag(cx.callback(DragMessage::Drag)),
            );
        column()
            .align(Align::Start)
            .child(moving)
            .child(scroll_view(clipped).height(Length::Fixed(40.0)))
            .into()
    }
}

#[test]
fn drags_report_positions_relative_to_the_presented_stack() {
    let mut ui = new_ui(Dragger {
        indent: false,
        drags: Vec::new(),
        clicks: 0,
    });
    ui.resize(Vector2::new(300.0, 300.0));
    present(&mut ui);
    let id = ui.root().children[0].children[1].id;
    let positions = |ui: &mut Ui<Dragger>| -> Vec<(DragPhase, f32, f32)> {
        std::mem::take(&mut ui.component_mut().drags)
            .into_iter()
            .map(|drag| (drag.phase, drag.x, drag.fraction_x()))
            .collect()
    };

    send(&mut ui, down(Vector2::new(35.0, 10.0)));
    assert_eq!(positions(&mut ui), [(DragPhase::Start, 25.0, 0.25)]);
    // The drag follows the pointer past the stack and keeps it pressed.
    send(&mut ui, Event::PointerMove(Vector2::new(160.0, 50.0)));
    assert_eq!(positions(&mut ui), [(DragPhase::Move, 150.0, 1.0)]);
    assert!(ui.input.is_pressed(id));
    send(&mut ui, Event::PointerMove(Vector2::new(0.0, 10.0)));
    assert_eq!(positions(&mut ui), [(DragPhase::Move, -10.0, 0.0)]);

    // Positions use the stack's place in the last presented frame.
    ui.queue(DragMessage::Indent);
    ui.update();
    present(&mut ui);
    send(&mut ui, Event::PointerUp(Vector2::new(80.0, 10.0)));
    assert_eq!(positions(&mut ui), [(DragPhase::End, 20.0, 0.2)]);
    assert!(!ui.input.is_pressed(id));
    assert_eq!(ui.component().clicks, 0);

    send(&mut ui, down(Vector2::new(90.0, 10.0)));
    ui.queue(DragMessage::Indent);
    ui.update();
    present(&mut ui);
    send(&mut ui, Event::PointerMove(Vector2::new(50.0, 10.0)));
    send(&mut ui, Event::PointerCancel);
    let phases: Vec<_> = positions(&mut ui)
        .into_iter()
        .map(|(phase, x, _)| (phase, x))
        .collect();
    assert_eq!(
        phases,
        [
            (DragPhase::Start, 30.0),
            (DragPhase::Move, 40.0),
            (DragPhase::Cancel, 40.0)
        ]
    );
    send(&mut ui, Event::PointerUp(Vector2::new(100.0, 10.0)));
    assert!(positions(&mut ui).is_empty());

    // Pressing focuses the stack, and the keyboard still clicks.
    assert_eq!(ui.input.focused, Some(id));
    key(&mut ui, VirtualKey::Space, false);
    assert_eq!(ui.component().clicks, 1);

    // A drag-only stack drags, and positions span its whole frame rather than the visible part.
    send(&mut ui, down(Vector2::new(20.0, 55.0)));
    let drags = std::mem::take(&mut ui.component_mut().drags);
    assert_eq!(drags.len(), 1);
    assert_eq!((drags[0].phase, drags[0].y), (DragPhase::Start, 5.0));
    assert_eq!((drags[0].height, drags[0].fraction_y()), (40.0, 0.125));
    send(&mut ui, Event::PointerUp(Vector2::new(20.0, 55.0)));
}

/// Buttons with tooltips: two side by side, one disabled, a group with its own tooltip around a
/// button with a tooltip and one without, and a button whose label has the tooltip.
struct Tips {
    clicks: usize,
}

impl Component for Tips {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {
        self.clicks += 1;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(button("Alpha").tooltip("First"))
            .child(button("Bravo").tooltip("Second"))
            .child(button("Off").tooltip("Never").enabled(false))
            .child(
                row()
                    .padding(10.0)
                    .tooltip("Group")
                    .child(button("Inner").tooltip("Inner"))
                    .child(button("Plain").on_click(cx.message(()))),
            )
            .child(
                row()
                    .padding(6.0)
                    .on_click(cx.message(()))
                    .child(label("Labeled").tooltip("Label")),
            )
            .into()
    }
}

#[test]
fn tooltips_show_after_the_pointer_rests() {
    let mut ui = new_ui(Tips { clicks: 0 });
    ui.resize(Vector2::new(300.0, 300.0));
    ui.tick(base());
    present(&mut ui);
    let center = |ui: &Ui<Tips>, path: &[usize]| {
        let node = path.iter().fold(ui.root(), |node, &i| &node.children[i]);
        let b = node.bounds;
        Vector2::new((b.left + b.right) / 2.0, (b.top + b.bottom) / 2.0)
    };
    let shown = |ui: &Ui<Tips>| ui.shown_tooltip().map(|(text, _)| text);
    let mut now = 0;
    let mut wait = |ui: &mut Ui<Tips>, ms: u64| {
        now += ms;
        ui.tick(at(now));
        present(ui);
    };

    // The delay starts at the first tick after the pointer arrives.
    let alpha = center(&ui, &[0]);
    send(&mut ui, Event::PointerMove(alpha));
    wait(&mut ui, 0);
    assert_eq!(ui.deadline(), Some(at(400)));
    wait(&mut ui, 399);
    assert_eq!(shown(&ui), None);
    wait(&mut ui, 1);
    let (text, bounds) = ui.shown_tooltip().unwrap();
    assert_eq!(text, "First");
    let anchor = ui.root().children[0].bounds;
    assert_eq!(bounds.top, anchor.bottom + theme::POPUP_GAP);
    assert_eq!(bounds.left, anchor.left);
    let inside = ((bounds.left + 4.0) as u32, (bounds.top + 4.0) as u32);
    assert_eq!(colors(&mut ui, [inside]), [[0xF9, 0xF9, 0xF9]]);

    // Moving straight to another element shows its tooltip at once; leaving hides it.
    let bravo = center(&ui, &[1]);
    send(&mut ui, Event::PointerMove(bravo));
    wait(&mut ui, 0);
    assert_eq!(shown(&ui).as_deref(), Some("Second"));
    send(&mut ui, Event::PointerLeave);
    wait(&mut ui, 0);
    assert_eq!(shown(&ui), None);
    assert_ne!(colors(&mut ui, [inside]), [[0xF9, 0xF9, 0xF9]]);

    // Pressing, typing, scrolling, or losing focus hides a tooltip until the pointer leaves.
    let hides = [
        down(alpha),
        Event::KeyDown {
            key: VirtualKey::Other,
            shift: false,
            ctrl: false,
        },
        Event::Wheel {
            point: alpha,
            amount: Wheel::Lines(-1.0),
        },
        Event::FocusOut,
    ];
    for event in hides {
        send(&mut ui, Event::PointerMove(alpha));
        wait(&mut ui, 0);
        wait(&mut ui, 400);
        assert_eq!(shown(&ui).as_deref(), Some("First"));
        send(&mut ui, event);
        send(&mut ui, Event::PointerUp(alpha));
        send(
            &mut ui,
            Event::PointerMove(Vector2::new(alpha.x + 1.0, alpha.y)),
        );
        wait(&mut ui, 0);
        wait(&mut ui, 1000);
        assert_eq!(shown(&ui), None);
        send(&mut ui, Event::PointerLeave);
    }

    // Disabled elements show none; the innermost tooltip wins, and a tooltip doesn't stop the
    // pointer reaching what is inside.
    for (path, expected) in [
        (&[2][..], None),
        (&[3, 0], Some("Inner")),
        (&[3, 1], Some("Group")),
        (&[4, 0], Some("Label")),
    ] {
        send(&mut ui, Event::PointerLeave);
        let point = center(&ui, path);
        send(&mut ui, Event::PointerMove(point));
        wait(&mut ui, 0);
        wait(&mut ui, 400);
        assert_eq!(shown(&ui).as_deref(), expected);
    }
    assert_eq!(ui.input.hovered, Some(ui.root().children[4].id));
    let labeled = center(&ui, &[4, 0]);
    click_at(&mut ui, labeled);
    let plain = center(&ui, &[3, 1]);
    click_at(&mut ui, plain);
    assert_eq!(ui.component().clicks, 2);

    // No tooltip shows while a press is held.
    send(&mut ui, down(plain));
    let inner = center(&ui, &[3, 0]);
    send(&mut ui, Event::PointerMove(inner));
    wait(&mut ui, 0);
    wait(&mut ui, 1000);
    assert_eq!(shown(&ui), None);
    send(&mut ui, Event::PointerUp(inner));
    wait(&mut ui, 0);
    wait(&mut ui, 400);
    assert_eq!(shown(&ui).as_deref(), Some("Inner"));
}
const HIDE: usize = 99;
const FOCUS: usize = 98;

struct Rover {
    clicks: Vec<usize>,
    hide_last: bool,
}

impl Component for Rover {
    type Message = usize;

    fn update(&mut self, message: usize, cx: &mut Context<Self>) {
        if message == FOCUS {
            cx.focus("f2");
            return;
        }
        if message == HIDE {
            self.hide_last = true;
            return;
        }
        self.clicks.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let item = |cx: &mut ViewContext<Self>, n: usize| {
            row()
                .width(Length::Fixed(20.0))
                .height(Length::Fixed(20.0))
                .on_click(cx.message(n))
        };
        let mut select = row().roving(Roving::Select);
        for n in 1..=4 {
            if n == 4 && self.hide_last {
                continue;
            }
            select = select.child(item(cx, n).enabled(n != 2));
        }
        let list = cx
            .list(3, 10.0, |_, _, _| row().into())
            .width(Length::Fixed(20.0))
            .height(Length::Fixed(30.0))
            .on_select(cx.callback(|index| 20 + index));
        let focus = row()
            .roving(Roving::Focus)
            .child(item(cx, 11))
            .child(item(cx, 12).id("f2"))
            .child(list)
            .child(combo_box(["X", "Y"], None));
        column()
            .align(Align::Start)
            .child(item(cx, 0))
            .child(select)
            .child(focus)
            .into()
    }
}

#[test]
fn roving_stacks_are_one_tab_stop_moved_by_arrows() {
    let mut ui = new_ui(Rover {
        clicks: Vec::new(),
        hide_last: false,
    });
    ui.resize(Vector2::new(300.0, 300.0));
    present(&mut ui);
    let ids = |ui: &Ui<Rover>| {
        let root = ui.root();
        let select = &root.children[1].children;
        let focus = &root.children[2].children;
        (
            root.children[0].id,
            [select[0].id, select[2].id, select.last().unwrap().id],
            [
                focus[0].id,
                focus[1].id,
                focus[2].id,
                focus[3].children[0].id,
            ],
        )
    };
    let (before, [a, c, d], [f1, f2, list, combo]) = ids(&ui);
    let clicks = |ui: &mut Ui<Rover>| std::mem::take(&mut ui.component_mut().clicks);

    // Tab enters each group once, at its first item.
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.input.focused, Some(before));
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.input.focused, Some(a));
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.input.focused, Some(f1));
    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!(ui.input.focused, Some(a));
    assert_eq!(clicks(&mut ui), []);

    // Arrows skip the disabled item, wrap, and select what they focus.
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(ui.input.focused, Some(c));
    key(&mut ui, VirtualKey::Down, false);
    assert_eq!(ui.input.focused, Some(d));
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(ui.input.focused, Some(a));
    key(&mut ui, VirtualKey::Left, false);
    assert_eq!(ui.input.focused, Some(d));
    key(&mut ui, VirtualKey::Home, false);
    assert_eq!(ui.input.focused, Some(a));
    key(&mut ui, VirtualKey::Home, false);
    key(&mut ui, VirtualKey::End, false);
    key(&mut ui, VirtualKey::Up, false);
    assert_eq!(ui.input.focused, Some(c));
    assert_eq!(clicks(&mut ui), [3, 4, 1, 4, 1, 4, 3]);

    // Tab returns to the item focused last, by keyboard or pointer.
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!(ui.input.focused, Some(c));
    let bounds = ui.root().find(d).unwrap().bounds;
    click_at(&mut ui, Vector2::new(bounds.left + 5.0, bounds.top + 5.0));
    assert_eq!(clicks(&mut ui), [4]);
    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!(ui.input.focused, Some(before));
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.input.focused, Some(d));

    // Focus-only roving moves without clicking.
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(ui.input.focused, Some(f2));
    key(&mut ui, VirtualKey::Tab, true);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.input.focused, Some(f2));
    assert_eq!(clicks(&mut ui), []);

    // A list keeps the keys it uses for its rows, but not Left and Right.
    key(&mut ui, VirtualKey::Right, false);
    key(&mut ui, VirtualKey::Down, false);
    key(&mut ui, VirtualKey::End, false);
    assert_eq!(ui.input.focused, Some(list));
    assert_eq!(clicks(&mut ui), [20, 22]);
    key(&mut ui, VirtualKey::Left, false);
    assert_eq!(ui.input.focused, Some(f2));

    // An open popup inside a group keeps its own arrow keys.
    key(&mut ui, VirtualKey::End, false);
    assert_eq!(ui.input.focused, Some(combo));
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    let items = ui.root().children[2].children[3].children[1].focusables();
    assert_eq!(ui.input.focused, Some(items[0]));
    key(&mut ui, VirtualKey::Down, false);
    assert_eq!(ui.input.focused, Some(items[1]));
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(ui.input.focused, Some(combo));

    // Focus moved by the component is remembered too.
    ui.queue(FOCUS);
    ui.update();
    while let Some(effects) = ui.resolve_focus() {
        for call in effects.calls {
            call();
        }
        ui.update();
    }
    assert_eq!(ui.input.focused, Some(f2));
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!(ui.input.focused, Some(f2));

    // A removed item is forgotten, so Tab enters at the first.
    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!(ui.input.focused, Some(d));
    key(&mut ui, VirtualKey::Tab, true);
    ui.queue(HIDE);
    ui.update();
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.input.focused, Some(a));
    assert_eq!(clicks(&mut ui), []);
}

#[derive(Clone, Debug, PartialEq)]
enum GaugeMessage {
    Value(f64),
    Select(usize),
    Toggle(bool),
}

#[derive(Default)]
struct Gauges {
    value: f64,
    tab: usize,
    expanded: bool,
    log: Vec<GaugeMessage>,
}

impl Component for Gauges {
    type Message = GaugeMessage;

    fn update(&mut self, message: GaugeMessage, _: &mut Context<Self>) {
        match message {
            GaugeMessage::Value(value) => self.value = value,
            GaugeMessage::Select(tab) => self.tab = tab,
            GaugeMessage::Toggle(expanded) => self.expanded = expanded,
        }
        self.log.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(button("Before"))
            .child(
                slider(self.value, 0.0..=100.0)
                    .step(5.0)
                    .width(Length::Fixed(220.0))
                    .on_change(cx.callback(GaugeMessage::Value)),
            )
            .child(progress_bar(0.25).width(Length::Fixed(200.0)))
            .child(progress_bar(1.5).width(Length::Fixed(200.0)))
            .child(tabs(["A", "B", "C"], self.tab).on_select(cx.callback(GaugeMessage::Select)))
            .child(
                expander("More", self.expanded, label("Content"))
                    .on_toggle(cx.callback(GaugeMessage::Toggle)),
            )
            .into()
    }
}

#[test]
fn sliders_progress_tabs_and_expanders() {
    let mut ui = new_ui(Gauges {
        value: 50.0,
        tab: 1,
        ..Gauges::default()
    });
    ui.resize(Vector2::new(300.0, 300.0));
    present(&mut ui);
    let log = |ui: &mut Ui<Gauges>| std::mem::take(&mut ui.component_mut().log);
    let values = |ui: &mut Ui<Gauges>| -> Vec<f64> {
        log(ui)
            .into_iter()
            .map(|message| match message {
                GaugeMessage::Value(value) => value,
                message => panic!("{message:?}"),
            })
            .collect()
    };

    // Progress bars fill the clamped fraction of their width.
    let width =
        |ui: &Ui<Gauges>, index: usize| ui.root().children[index].children[0].bounds.width();
    assert_eq!(width(&ui, 2), 50.0);
    assert_eq!(width(&ui, 3), 200.0);

    // The thumb center travels the track less the thumb, and drags snap to steps, reporting
    // only changes. A cancelled drag reports nothing.
    let bounds = ui.root().children[1].bounds;
    let y = (bounds.top + bounds.bottom) / 2.0;
    let at = |x: f32| Vector2::new(bounds.left + x, y);
    let thumb = |ui: &Ui<Gauges>| ui.root().children[1].children[1].bounds.left - bounds.left;
    assert_eq!(thumb(&ui), 100.0);
    send(&mut ui, down(at(76.0)));
    send(&mut ui, Event::PointerMove(at(95.0)));
    send(&mut ui, Event::PointerMove(at(97.0)));
    present(&mut ui);
    assert_eq!(thumb(&ui), 90.0);
    send(&mut ui, Event::PointerMove(at(400.0)));
    send(&mut ui, Event::PointerMove(at(-50.0)));
    send(&mut ui, Event::PointerUp(at(-50.0)));
    assert_eq!(values(&mut ui), [35.0, 45.0, 100.0, 0.0]);
    send(&mut ui, down(at(110.0)));
    send(&mut ui, Event::PointerCancel);
    assert_eq!(values(&mut ui), [50.0]);

    // Keys step, page, and jump to the ends, clamped to the range.
    for key_ in [
        VirtualKey::Right,
        VirtualKey::Up,
        VirtualKey::Down,
        VirtualKey::Left,
        VirtualKey::End,
        VirtualKey::Up,
        VirtualKey::PageDown,
        VirtualKey::PageUp,
        VirtualKey::Home,
        VirtualKey::Left,
    ] {
        key(&mut ui, key_, false);
    }
    assert_eq!(
        values(&mut ui),
        [55.0, 60.0, 55.0, 50.0, 100.0, 90.0, 100.0, 0.0]
    );

    // Tab enters the tabs at the selected one; arrows select, and selection set by the
    // component decides where Tab enters next.
    let tab = |ui: &Ui<Gauges>, index: usize| ui.root().children[4].children[index].id;
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.input.focused, Some(tab(&ui, 1)));
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(log(&mut ui), [GaugeMessage::Select(2)]);
    key(&mut ui, VirtualKey::Tab, true);
    ui.queue(GaugeMessage::Select(0));
    ui.update();
    log(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.input.focused, Some(tab(&ui, 0)));

    // The expander header toggles its content.
    assert_eq!(ui.root().children[5].children.len(), 1);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Space, false);
    assert_eq!(log(&mut ui), [GaugeMessage::Toggle(true)]);
    present(&mut ui);
    assert_eq!(ui.root().children[5].children.len(), 2);
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(log(&mut ui), [GaugeMessage::Toggle(false)]);
    present(&mut ui);
    assert_eq!(ui.root().children[5].children.len(), 1);
}
