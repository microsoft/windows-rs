use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Policy {
    Accept,
    Digits,
    Upper,
    /// Keeps the first three characters.
    Short,
}

pub(super) struct Form {
    pub(super) value: Rope,
    policy: Policy,
    changes: usize,
    /// A text area in a scroll view of this height instead of a single-line field.
    area: Option<f32>,
    enabled: bool,
    password: bool,
    /// Declares a pointer move handler on the field.
    moves: bool,
}

#[derive(Clone)]
pub(super) enum FormMessage {
    Changed(Rope),
    Set(String),
    Select(Range<usize>),
    Disable,
}

impl Component for Form {
    type Message = FormMessage;

    fn update(&mut self, message: FormMessage, cx: &mut Context<Self>) {
        match message {
            FormMessage::Changed(value) => {
                self.changes += 1;
                match self.policy {
                    Policy::Accept => self.value = value,
                    Policy::Digits => {
                        if value.chars(0..value.len()).all(|ch| ch.is_ascii_digit()) {
                            self.value = value;
                        }
                    }
                    Policy::Upper => self.value = value.to_string().to_uppercase().into(),
                    Policy::Short => {
                        self.value = value
                            .chars(0..value.len())
                            .take(3)
                            .collect::<String>()
                            .into();
                    }
                }
            }
            FormMessage::Set(value) => self.value = value.into(),
            FormMessage::Select(range) => cx.select_text("field", range),
            FormMessage::Disable => self.enabled = false,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let on_change = cx.callback(FormMessage::Changed);
        let editor: Element = match self.area {
            Some(height) => scroll_view(text_area(self.value.clone()).on_change(on_change))
                .height(Length::Fixed(height))
                .into(),
            None if self.password => text_field(self.value.clone())
                .id("field")
                .password()
                .on_change(on_change)
                .into(),
            None if self.moves => text_field(self.value.clone())
                .on_change(on_change)
                .on_pointer_move(|_| false)
                .into(),
            None => text_field(self.value.clone()).on_change(on_change).into(),
        };
        column()
            .enabled(self.enabled)
            .child(editor)
            .child(button("Next"))
            .into()
    }
}

pub(super) fn form(policy: Policy) -> Ui<Form> {
    form_with(policy, None)
}

/// A focused text area in a scroll view of the given height.
pub(super) fn notes(height: f32) -> Ui<Form> {
    form_with(Policy::Accept, Some(height))
}

pub(super) fn form_with(policy: Policy, area: Option<f32>) -> Ui<Form> {
    start(Form {
        value: Rope::new(),
        policy,
        changes: 0,
        area,
        enabled: true,
        password: false,
        moves: false,
    })
}

/// A focused password field.
fn password_form() -> Ui<Form> {
    start(Form {
        value: Rope::new(),
        policy: Policy::Accept,
        changes: 0,
        area: None,
        enabled: true,
        password: true,
        moves: false,
    })
}

fn start(form: Form) -> Ui<Form> {
    let mut ui = new_ui(form);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let bounds = ui.root(MAIN).children[0].bounds;
    click_at(&mut ui, Vector2::new(bounds.left + 2.0, bounds.top + 2.0));
    ui
}

/// The field after reconciling the latest declaration, as the next frame would.
pub(super) fn field(ui: &mut Ui<Form>) -> &FieldState {
    ui.prepare();
    match &field_node(ui).kind {
        NodeKind::TextField(field) => field,
        _ => panic!(),
    }
}

/// The first text field in tree order.
pub(super) fn field_node(ui: &Ui<Form>) -> &Node {
    fn find(node: &Node) -> Option<&Node> {
        if let NodeKind::TextField(_) = node.kind {
            return Some(node);
        }
        node.children.iter().find_map(find)
    }
    find(ui.root(MAIN)).unwrap()
}

/// The lines of the field's text as painted in a new frame.
pub(super) fn field_lines(ui: &mut Ui<Form>) -> Vec<LineBox> {
    present(ui);
    field(ui).painted.as_ref().unwrap().lines()
}

/// The caret in window coordinates relative to the top left of the field's text.
pub(super) fn caret_in_text(ui: &mut Ui<Form>) -> Rect {
    let (_, caret) = ui.text_input(MAIN).unwrap();
    let bounds = field_node(ui).bounds;
    caret.offset(
        -(bounds.left + Metrics::STANDARD.field_padding_x),
        -(bounds.top + Metrics::STANDARD.field_padding_y),
    )
}

pub(super) fn scroll_offset(ui: &Ui<Form>) -> f64 {
    let mut offset = None;
    ui.root(MAIN).visit(&mut |node| {
        if let NodeKind::Scroll(scroll) = &node.kind {
            offset = Some(scroll.offset);
        }
    });
    offset.unwrap()
}

pub(super) fn viewport(ui: &Ui<Form>) -> Rect {
    ui.root(MAIN).children[0].bounds
}

#[test]
fn text_area_wraps_and_grows_with_its_lines() {
    let mut ui = notes(40.0);
    let empty = field_node(&ui).bounds.height();
    let line = field_lines(&mut ui)[0].height;
    assert!(
        (empty - (line * theme::AREA_LINES as f32 + 2.0 * Metrics::STANDARD.field_padding_y)).abs()
            < 0.5
    );

    type_text(&mut ui, &"word ".repeat(60));
    let lines = field_lines(&mut ui);
    assert!(lines.len() > theme::AREA_LINES);
    let bounds = field_node(&ui).bounds;
    let last = lines.last().unwrap();
    assert!(
        (bounds.height() - (last.top + last.height + 2.0 * Metrics::STANDARD.field_padding_y))
            .abs()
            < 0.5
    );
    let wrap = bounds.width() - 2.0 * Metrics::STANDARD.field_padding_x;
    let layout = field(&mut ui).painted.clone().unwrap();
    // Trailing spaces hang past the wrap width, as in other editors.
    let text = layout.text();
    for line in &lines {
        let visible = text.slice(line.range.clone()).trim_end().len();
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
    let text = bounds.top + Metrics::STANDARD.field_padding_y;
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
pub(super) fn char_point(ui: &mut Ui<Form>, offset: usize) -> Vector2 {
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
pub(super) fn before_char(ui: &mut Ui<Form>, offset: usize) -> Vector2 {
    let middle = char_point(ui, offset);
    let field = field(ui);
    let layout = field.painted.clone().unwrap();
    let width = layout.caret(offset, true).left - layout.caret(offset, false).left;
    Vector2::new(middle.x - width / 2.0 + 1.0, middle.y)
}

pub(super) fn press(ui: &mut Ui<Form>, point: Vector2, clicks: u32, shift: bool) {
    send(
        ui,
        Event::PointerDown {
            point,
            clicks,
            shift,
            drag_distance: Vector2::new(4.0, 4.0),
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
            drag_distance: Vector2::new(4.0, 4.0),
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
    let (_, caret) = ui.text_input(MAIN).unwrap();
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

pub(super) fn type_text(ui: &mut Ui<Form>, text: &str) {
    for ch in text.chars() {
        send(ui, Event::Char(ch));
    }
}

pub(super) fn ctrl(ui: &mut Ui<Form>, key: VirtualKey) {
    send(
        ui,
        Event::KeyDown {
            key,
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
}

/// Changes the value from outside the field, in a later frame than any edit.
pub(super) fn set_value(ui: &mut Ui<Form>, value: &str) {
    ui.prepare();
    ui.queue(FormMessage::Set(value.to_string()));
    ui.update();
    ui.prepare();
}

#[test]
fn typing_reports_each_edit_and_the_declaration_decides_the_text() {
    let mut ui = form(Policy::Accept);
    assert_eq!(
        ui.window(MAIN).input.focused(),
        Some(ui.root(MAIN).children[0].id)
    );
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
fn undo_and_redo_follow_text_the_app_changed() {
    let mut ui = form(Policy::Short);
    type_text(&mut ui, "a\u{e9}\u{20ac}x");
    assert_eq!(field(&mut ui).text, "a\u{e9}\u{20ac}");
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(ui.component().value, "");
    ctrl(&mut ui, VirtualKey::Letter(b'Y'));
    assert_eq!(ui.component().value, "a\u{e9}\u{20ac}");

    // The app also changes the results of undo and redo.
    set_value(&mut ui, "");
    ui.component_mut().policy = Policy::Accept;
    type_text(&mut ui, "ab");
    key(&mut ui, VirtualKey::Backspace, false);
    type_text(&mut ui, "c");
    ui.component_mut().policy = Policy::Upper;
    let mut values = Vec::new();
    for letter in *b"ZZZYYY" {
        ctrl(&mut ui, VirtualKey::Letter(letter));
        values.push(field(&mut ui).text.to_string());
    }
    assert_eq!(values, ["A", "AB", "", "AB", "A", "AC"]);

    set_value(&mut ui, "");
    ui.component_mut().policy = Policy::Accept;
    type_text(&mut ui, "abcde");
    key(&mut ui, VirtualKey::Backspace, false);
    ui.component_mut().policy = Policy::Short;
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(field(&mut ui).text, "abc");
    ctrl(&mut ui, VirtualKey::Letter(b'Y'));
    assert_eq!(field(&mut ui).text, "abc");
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(field(&mut ui).text, "");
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
        (state.text.to_string(), state.anchor, state.caret),
        ("abc".to_string(), 3, 1)
    );
    ctrl(&mut ui, VirtualKey::Letter(b'Y'));
    let state = field(&mut ui);
    assert_eq!(
        (state.text.to_string(), state.anchor, state.caret),
        ("ax".to_string(), 2, 2)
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
fn cut_keeps_the_text_when_the_clipboard_rejects_it() {
    struct Held;
    impl Clipboard for Held {
        fn get(&self) -> Option<String> {
            None
        }
        fn set(&self, _: &str) -> bool {
            false
        }
    }
    let mut ui = form(Policy::Accept);
    type_text(&mut ui, "hello");
    ui.clipboard = Rc::new(Held);
    ctrl(&mut ui, VirtualKey::Letter(b'A'));
    ctrl(&mut ui, VirtualKey::Letter(b'X'));
    assert_eq!(ui.component().value, "hello");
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
    let effects = ui.event(
        MAIN,
        Event::KeyDown {
            key: VirtualKey::Tab,
            shift: false,
            ctrl: false,
            alt: false,
        },
    );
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
    let field_bounds = ui.root(MAIN).children[0].bounds;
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
fn pointer_drag_selects_in_a_field_with_other_pointer_handlers() {
    let mut ui = start(Form {
        value: "abcdef".into(),
        policy: Policy::Accept,
        changes: 0,
        area: None,
        enabled: true,
        password: false,
        moves: true,
    });
    present(&mut ui);
    let field_bounds = ui.root(MAIN).children[0].bounds;
    let y = field_bounds.top + field_bounds.height() / 2.0;
    send(&mut ui, down(Vector2::new(field_bounds.left + 2.0, y)));
    send(
        &mut ui,
        Event::PointerMove(Vector2::new(field_bounds.right - 2.0, y)),
    );
    assert_eq!(field(&mut ui).selection(), 0..6);
}

#[test]
fn long_text_scrolls_to_keep_the_caret_visible() {
    let mut ui = form(Policy::Accept);
    type_text(&mut ui, &"x".repeat(100));
    let (_, caret) = ui.text_input(MAIN).unwrap();
    let bounds = ui.root(MAIN).children[0].bounds;
    assert!(field(&mut ui).scroll > 0.0);
    assert!(caret.left > bounds.left + Metrics::STANDARD.field_padding_x);
    assert!(caret.left <= bounds.right - Metrics::STANDARD.field_padding_x);

    key(&mut ui, VirtualKey::Home, false);
    ui.prepare();
    assert_eq!(field(&mut ui).scroll, 0.0);
}

#[test]
fn password_fields_mask_each_character_and_move_over_the_whole_text_by_word() {
    let mut ui = password_form();
    type_text(&mut ui, "a\u{e9} b");
    assert_eq!(ui.component().value, "a\u{e9} b");
    present(&mut ui);
    let painted = field(&mut ui).painted.as_ref().unwrap().text().to_string();
    assert_eq!(painted, "\u{25cf}".repeat(4));

    key(&mut ui, VirtualKey::Left, false);
    assert_eq!(field(&mut ui).caret, 4);
    ctrl(&mut ui, VirtualKey::Left);
    assert_eq!(field(&mut ui).caret, 0);
    ctrl(&mut ui, VirtualKey::Right);
    assert_eq!(field(&mut ui).caret, 5);
    ctrl(&mut ui, VirtualKey::Backspace);
    assert_eq!(ui.component().value, "");
}

#[test]
fn password_fields_do_not_copy_or_cut_but_paste() {
    let mut ui = password_form();
    type_text(&mut ui, "secret");
    ui.clipboard.set("kept");
    ctrl(&mut ui, VirtualKey::Letter(b'A'));
    ctrl(&mut ui, VirtualKey::Letter(b'C'));
    ctrl(&mut ui, VirtualKey::Letter(b'X'));
    assert_eq!(ui.clipboard.get().as_deref(), Some("kept"));
    assert_eq!(ui.component().value, "secret");
    ctrl(&mut ui, VirtualKey::Letter(b'V'));
    assert_eq!(ui.component().value, "kept");
}

#[test]
fn password_fields_turn_the_ime_off() {
    let mut ui = password_form();
    type_text(&mut ui, "a");
    assert!(ui.text_input(MAIN).is_none());
    send(
        &mut ui,
        Event::Compose {
            text: "\u{304b}".to_string(),
            cursor: 3,
        },
    );
    assert!(field(&mut ui).composition.is_none());
    present(&mut ui);
    let painted = field(&mut ui).painted.as_ref().unwrap().text().to_string();
    assert_eq!(painted, "\u{25cf}");
}

#[test]
fn password_field_pointer_and_access_offsets_map_masks_to_characters() {
    let mut ui = password_form();
    type_text(&mut ui, &"\u{e9}".repeat(4));
    present(&mut ui);
    let bounds = field_node(&ui).bounds;
    let field_state = field(&mut ui);
    let layout = field_state.painted.clone().unwrap();
    let origin = field_state.origin(bounds, &layout);
    // Between the second and third masks.
    click_at(
        &mut ui,
        Vector2::new(origin.x + layout.size().x / 2.0, origin.y + 2.0),
    );
    assert_eq!(field(&mut ui).caret, 4);

    // A double press selects the whole text rather than revealing a word.
    set_value(&mut ui, "ab cd");
    present(&mut ui);
    let point = Vector2::new(origin.x + 2.0, origin.y + 2.0);
    press(&mut ui, point, 1, false);
    press(&mut ui, point, 2, false);
    assert_eq!(field(&mut ui).selection(), 0..5);
    set_value(&mut ui, &"\u{e9}".repeat(4));
    present(&mut ui);
    click_at(
        &mut ui,
        Vector2::new(origin.x + layout.size().x / 2.0, origin.y + 2.0),
    );

    present(&mut ui);
    let tree = ui.access(MAIN).unwrap();
    let node = tree.nodes.iter().find(|node| node.text.is_some()).unwrap();
    let text = node.text.as_ref().unwrap();
    assert!(text.password);
    assert_eq!(text.text.to_string(), "\u{25cf}".repeat(4));
    assert_eq!(text.selection, 6..6);
    let id = node.id;
    let action = Action::SelectText(3..9);
    send(&mut ui, Event::Action { id, action });
    assert_eq!(field(&mut ui).selection(), 2..6);
}

#[test]
fn password_fields_round_select_requests_as_other_fields_do() {
    let mut ui = password_form();
    type_text(&mut ui, "\u{e9}b");
    present(&mut ui);
    ui.queue(FormMessage::Select(1..100));
    ui.update();
    while let Some(effects) = ui.resolve_requests() {
        for call in effects.calls {
            call();
        }
        ui.update();
    }
    assert_eq!(field(&mut ui).selection(), 0..3);
}
