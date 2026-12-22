//! The internal `AccessText` text pattern: units, moves, finds, line bounds and hit tests, and the
//! text actions and events, which the public testing harness does not expose.

use super::*;

/// Text as a field shows it before its first paint, without line geometry.
fn plain(text: &str) -> AccessText {
    AccessText {
        text: text.into(),
        selection: 0..0,
        upstream: false,
        read_only: false,
        password: false,
        multiline: false,
        lines: AccessLines::default(),
        stops: Vec::new(),
        origin: Vector2::new(0.0, 0.0),
        clip: Rect::new(0.0, 0.0, 0.0, 0.0),
    }
}

#[test]
fn units_expand_to_words_paragraphs_and_characters() {
    //          0   4   8     15    21
    let text = plain("one two\nthree  four\r\nfive");
    assert_eq!(text.expand(5..5, TextUnit::Word), 4..8);
    assert_eq!(text.expand(13..13, TextUnit::Word), 8..15);
    // At the end of the text, the last unit, unless one starts there: a character there is
    // empty, as is the line after a final line break.
    assert_eq!(text.expand(25..25, TextUnit::Word), 21..25);
    assert_eq!(text.expand(25..25, TextUnit::Character), 25..25);
    assert_eq!(text.expand(25..25, TextUnit::Line), 21..25);
    let ended = plain("ab\n");
    assert_eq!(ended.expand(3..3, TextUnit::Paragraph), 3..3);
    assert_eq!(ended.expand(3..3, TextUnit::Line), 3..3);
    assert_eq!(ended.expand(3..3, TextUnit::Word), 0..3);
    assert_eq!(text.expand(10..10, TextUnit::Paragraph), 8..21);
    assert_eq!(text.expand(21..21, TextUnit::Paragraph), 21..25);
    // Before the first paint, lines are paragraphs.
    assert_eq!(text.expand(10..10, TextUnit::Line), 8..21);
    assert_eq!(text.expand(10..12, TextUnit::Document), 0..25);

    // A lone carriage return ends a paragraph; one before a line feed does not.
    let text = plain("a\rb\r\nc");
    assert_eq!(text.expand(0..0, TextUnit::Paragraph), 0..2);
    assert_eq!(text.expand(2..2, TextUnit::Paragraph), 2..5);

    // Offsets inside a code point clamp to its start.
    let text = plain("a\u{e9}\u{1F600}b");
    assert_eq!(text.clamp(2), 1);
    assert_eq!(text.slice(0..8, 2), "a\u{e9}");
    // UIA counts UTF-16 units, and the cut keeps a surrogate pair whole.
    assert_eq!(text.slice(0..8, 3), "a\u{e9}");
    assert_eq!(text.slice(0..8, 4), "a\u{e9}\u{1F600}");
    assert_eq!(text.slice(0..8, -1), "a\u{e9}\u{1F600}b");
}

#[test]
fn characters_are_grapheme_clusters() {
    // A combining accent, an emoji with a skin tone, a family joined by zero-width joiners, and
    // a line break of two code points are each one character, as the caret moves over them.
    // a at 0, e and its accent at 1, the thumb at 4, b at 12, the family at 13, CRLF at 31, c
    // at 33.
    let text =
        plain("ae\u{301}\u{1F44D}\u{1F3FD}b\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\r\nc");
    let units = |offset| text.expand(offset..offset, TextUnit::Character);
    assert_eq!(units(1), 1..4);
    assert_eq!(units(2), 1..4, "within a cluster, the cluster holding it");
    assert_eq!(units(4), 4..12);
    assert_eq!(units(8), 4..12);
    assert_eq!(units(13), 13..31);
    assert_eq!(units(31), 31..33);
    assert_eq!(units(33), 33..34);
    assert_eq!(text.next(1, TextUnit::Character), Some(4));
    assert_eq!(text.next(2, TextUnit::Character), Some(4));
    assert_eq!(text.previous(12, TextUnit::Character), Some(4));
    assert_eq!(text.previous(31, TextUnit::Character), Some(13));
    assert_eq!(text.previous(33, TextUnit::Character), Some(31));
    assert_eq!(text.move_by(0..0, TextUnit::Character, 4), (13..13, 4));
    assert_eq!(text.move_by(34..34, TextUnit::Character, -2), (31..31, -2));
}

#[test]
fn characters_far_into_a_paragraph_are_its_clusters() {
    // Regional indicators pair from the start of their run, so a flag deep in a long run is the
    // same pair however far the paragraph's start is: flags start at 1 + 8n.
    let flags = "\u{1F1E8}\u{1F1E6}".repeat(300);
    let text = plain(&format!(
        "{}x{flags}y{}\ne\u{301}",
        "a".repeat(1000),
        "b".repeat(1000)
    ));
    let flag = |index: usize| 1001 + 8 * index;
    let units = |offset| text.expand(offset..offset, TextUnit::Character);
    assert_eq!(units(flag(150) + 4), flag(150)..flag(151));
    assert_eq!(units(flag(299) + 4), flag(299)..flag(300));
    assert_eq!(text.next(flag(200), TextUnit::Character), Some(flag(201)));
    assert_eq!(
        text.previous(flag(200), TextUnit::Character),
        Some(flag(199))
    );
    assert_eq!(
        text.move_by(flag(10)..flag(10), TextUnit::Character, 280),
        (flag(290)..flag(290), 280)
    );
    let end = flag(300) + 1001;
    assert_eq!(units(500), 500..501);
    assert_eq!(units(end + 1), end + 1..end + 4);

    // A cluster longer than the context around an offset is still one character.
    let marks = "\u{301}".repeat(100);
    let text = plain(&format!("x{}a{marks}y", "b".repeat(200)));
    let cluster = 201..402;
    assert_eq!(text.expand(201..201, TextUnit::Character), cluster);
    assert_eq!(text.expand(300..300, TextUnit::Character), cluster);
    assert_eq!(text.next(201, TextUnit::Character), Some(402));
    assert_eq!(text.previous(402, TextUnit::Character), Some(201));
}

#[test]
fn ranges_move_by_units() {
    let text = plain("one two\nthree  four\r\nfive");

    // A caret crosses unit boundaries, counting only those it crosses.
    assert_eq!(text.move_by(5..5, TextUnit::Word, 2), (15..15, 2));
    assert_eq!(text.move_by(5..5, TextUnit::Word, -5), (0..0, -2));
    assert_eq!(text.move_by(23..23, TextUnit::Word, 1), (25..25, 1));
    assert_eq!(text.move_by(25..25, TextUnit::Word, 1), (25..25, 0));

    // A range becomes a whole unit, counted from the one holding its start, and never the
    // empty unit at the end of the text.
    assert_eq!(text.move_by(5..6, TextUnit::Word, 1), (8..15, 1));
    assert_eq!(text.move_by(9..10, TextUnit::Word, -1), (4..8, -1));
    assert_eq!(text.move_by(21..25, TextUnit::Word, 1), (21..25, 0));
    assert_eq!(text.move_by(0..25, TextUnit::Document, 1), (0..25, 0));

    // Moving one end past the other collapses the range there.
    assert_eq!(text.move_end(4..8, true, TextUnit::Word, 1), (4..15, 1));
    assert_eq!(text.move_end(4..8, false, TextUnit::Word, 3), (21..21, 3));
    assert_eq!(text.move_end(8..15, true, TextUnit::Word, -2), (4..4, -2));
    assert_eq!(
        text.move_end(0..25, true, TextUnit::Character, 1),
        (0..25, 0)
    );
}

#[test]
fn find_searches_within_a_range() {
    let text = plain("ab AB ab");
    assert_eq!(text.find(0..8, "ab", false, false), Some(0..2));
    assert_eq!(text.find(0..8, "ab", true, false), Some(6..8));
    assert_eq!(text.find(1..8, "ab", false, true), Some(3..5));
    assert_eq!(text.find(1..7, "ab", true, false), None);
    assert_eq!(text.find(0..8, "", false, false), None);
    // Case folding keeps the offsets of the text, not of the needle.
    let text = plain("x\u{130}y");
    assert_eq!(text.find(0..4, "\u{130}Y", false, true), Some(1..4));
    let text = plain("x\u{212A}y");
    assert_eq!(text.find(0..5, "ky", false, true), Some(1..5));
}

/// The snapshot of the first text field.
fn snapshot(ui: &mut Ui<impl Component>) -> (NodeId, AccessText) {
    present(ui);
    let tree = ui.access(MAIN).unwrap();
    let node = tree
        .nodes
        .iter()
        .find(|node| node.role == Some(Role::Edit))
        .unwrap();
    (node.id, (**node.text.as_ref().unwrap()).clone())
}

fn middle(rect: Rect) -> Vector2 {
    Vector2::new(
        (rect.left + rect.right) / 2.0,
        (rect.top + rect.bottom) / 2.0,
    )
}

#[test]
fn a_caret_at_a_direction_change_reports_the_edge_that_was_clicked() {
    let mut ui = notes(100.0);
    set_value(&mut ui, "ab אבג cd");
    let point = char_point(&mut ui, 2);
    press(&mut ui, Vector2::new(point.x + 1.0, point.y), 1, false);
    let (id, text) = snapshot(&mut ui);
    assert_eq!(text.selection, 3..3);
    assert_eq!(
        text.bounds(3..3, text.upstream)[0].left,
        ui.text_input(MAIN).unwrap().1.left
    );
    let point = char_point(&mut ui, 3);
    press(&mut ui, Vector2::new(point.x + 2.0, point.y), 1, false);
    let (_, events) = present(&mut ui).unwrap();
    assert_eq!(events, [AccessEvent::TextSelection(id)]);
    let (_, other) = snapshot(&mut ui);
    assert_eq!(other.selection, 3..3);
    assert_eq!(
        other.bounds(3..3, other.upstream)[0].left,
        ui.text_input(MAIN).unwrap().1.left
    );
    assert_ne!(
        text.bounds(3..3, text.upstream),
        other.bounds(3..3, other.upstream)
    );
}

#[test]
fn mixed_direction_ranges_cover_only_the_selected_letters() {
    let mut ui = notes(100.0);
    for value in ["ab אבג cd", "אב ab גה"] {
        set_value(&mut ui, value);
        let (_, text) = snapshot(&mut ui);
        let first_in_run = value.find(' ').unwrap() + 1;
        let end = first_in_run + value[first_in_run..].chars().next().unwrap().len_utf8();
        assert_eq!(text.bounds(0..end, false).len(), 2);
        for (at, ch) in value.char_indices() {
            let point = char_point(&mut ui, at);
            let end = at + ch.len_utf8();
            let rects = text.bounds(at..end, false);
            assert_eq!(rects.len(), 1, "{value} {at}");
            let rect = rects[0];
            assert!(
                ((rect.left + rect.right) / 2.0 - point.x).abs() < 0.01,
                "{value} {at}"
            );
            if ch == ' ' {
                continue;
            }
            let (left, right) = if ch.is_ascii() { (at, end) } else { (end, at) };
            for (x, expected) in [(rect.left, left), (rect.right, right)] {
                assert_eq!(
                    text.hit(Vector2::new((x + point.x) / 2.0, point.y)),
                    Some((expected, expected == end))
                );
            }
        }
    }
}

#[test]
fn painted_text_has_lines_bounds_and_hits() {
    let mut ui = notes(60.0);
    set_value(&mut ui, &"word ".repeat(60));
    let (_, text) = snapshot(&mut ui);

    // Lines follow soft wraps rather than paragraphs.
    let lines = field_lines(&mut ui);
    assert!(lines.len() > 3, "{}", lines.len());
    let starts: Vec<_> = text.lines.iter().map(|line| line.start).collect();
    let expected: Vec<_> = lines.iter().map(|line| line.range.start).collect();
    assert_eq!(starts, expected);
    assert_eq!(text.expand(1..1, TextUnit::Line), 0..starts[1]);
    assert_eq!(
        text.expand(starts[1]..starts[1], TextUnit::Line),
        starts[1]..starts[2]
    );
    assert_eq!(
        text.move_by(1..1, TextUnit::Line, 1),
        (starts[1]..starts[1], 1)
    );

    // Only lines in the scroll view's viewport are visible.
    let visible = text.visible();
    assert_eq!(visible.start, 0);
    assert!(starts.contains(&visible.end) && visible.end < text.len());
    let rects = text.bounds(0..text.len(), false);
    assert!(rects.len() > 1 && rects.len() < lines.len(), "{rects:?}");
    let viewport = viewport(&ui);
    assert!(
        rects
            .iter()
            .all(|rect| rect.top >= viewport.top && rect.bottom <= viewport.bottom)
    );

    // A character's rectangle is where the field draws it, and hitting it finds it.
    let rect = text.bounds(6..7, false)[0];
    let drawn = char_point(&mut ui, 6);
    assert!((middle(rect).x - drawn.x).abs() < 0.5, "{rect:?} {drawn:?}");
    assert_eq!(
        text.hit(Vector2::new(rect.left + 1.0, middle(rect).y)),
        Some((6, false))
    );
    let second = text.bounds(starts[1]..starts[1] + 1, false)[0];
    assert!(second.top >= rect.bottom - 0.5);
    assert_eq!(
        text.hit(middle(second)).map(|hit| hit.0 >= starts[1]),
        Some(true)
    );
    // Points below the visible lines find the last of them.
    let below = Vector2::new(rect.left + 1.0, viewport.bottom + 20.0);
    assert_eq!(text.hit(below).map(|hit| hit.0 < visible.end), Some(true));

    // A caret is an empty rectangle on its line, and lines out of view have none.
    let caret = text.bounds(6..6, false);
    assert_eq!(caret.len(), 1);
    assert_eq!(caret[0].width(), 0.0);
    assert!(text.bounds(text.len()..text.len(), false).is_empty());
}

#[test]
fn set_text_and_select_text_edit_through_the_field() {
    let mut ui = form(Policy::Upper);
    ui.access(MAIN).unwrap();
    let (id, _) = snapshot(&mut ui);

    // The declaration decides the text, as for typing.
    let action = Action::SetText("abc def".into());
    send(&mut ui, Event::Action { id, action });
    assert_eq!(ui.component().value, "ABC DEF");
    let (tree, events) = present(&mut ui).unwrap();
    let text = tree.get(id).unwrap().text.as_ref().unwrap();
    assert_eq!(text.text, "ABC DEF");
    assert_eq!(text.selection, 7..7);
    assert!(events.contains(&AccessEvent::Text(id)), "{events:?}");

    let action = Action::SelectText(4..7, false);
    send(&mut ui, Event::Action { id, action });
    assert_eq!(field(&mut ui).selection(), 4..7);
    let (tree, events) = present(&mut ui).unwrap();
    assert_eq!(tree.get(id).unwrap().text.as_ref().unwrap().selection, 4..7);
    assert_eq!(events, [AccessEvent::TextSelection(id)]);

    // Typing replaces the selection made by assistive technology.
    send(&mut ui, Event::Char('x'));
    assert_eq!(ui.component().value, "ABC X");

    // Changes from the application are reported too.
    ui.queue(FormMessage::Set("new".into()));
    ui.update();
    let (_, events) = present(&mut ui).unwrap();
    assert!(events.contains(&AccessEvent::Text(id)), "{events:?}");
}

#[test]
fn a_window_without_area_snapshots_the_current_text() {
    // A minimized window is not laid out, so the field's text has no current layout.
    let mut ui = form(Policy::Upper);
    present(&mut ui);
    ui.resize(MAIN, Vector2::zero());
    ui.queue(FormMessage::Set("new".into()));
    ui.update();
    let tree = ui.access(MAIN).unwrap();
    let node = tree.nodes.iter().find(|node| node.role == Some(Role::Edit));
    let text = node.unwrap().text.as_ref().unwrap();
    assert!(text.lines.is_empty());
    let unlaid = (text.text.clone(), text.selection.clone());

    // The same text and selection once it is laid out again.
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    let (_, text) = snapshot(&mut ui);
    assert!(!text.lines.is_empty());
    assert_eq!(&*unlaid.0.to_string(), "new");
    assert_eq!(unlaid, (text.text, text.selection));
}

#[test]
fn set_text_takes_input_as_paste_does() {
    let mut ui = notes(100.0);
    let (id, _) = snapshot(&mut ui);
    let action = Action::SetText("a\r\nb\rc\n".into());
    send(&mut ui, Event::Action { id, action });
    assert_eq!(ui.component().value, "a\nb\nc\n");

    let mut ui = form(Policy::Accept);
    let (id, _) = snapshot(&mut ui);
    let action = Action::SetText("one\r\ntwo".into());
    send(&mut ui, Event::Action { id, action });
    assert_eq!(ui.component().value, "one");
    let action = Action::SetText("three\rfour".into());
    send(&mut ui, Event::Action { id, action });
    assert_eq!(ui.component().value, "three");
}

struct Display;

impl Component for Display {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        text_field("fixed").into()
    }
}

#[test]
fn fields_without_a_change_handler_are_read_only() {
    let mut ui = new_ui(Display);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    let (id, text) = snapshot(&mut ui);
    assert!(text.read_only);
    let action = Action::SetText("other".into());
    send(&mut ui, Event::Action { id, action });
    let (_, text) = snapshot(&mut ui);
    assert_eq!(text.text, "fixed");

    // Their text can still be selected for reading.
    let action = Action::SelectText(1..3, false);
    send(&mut ui, Event::Action { id, action });
    assert_eq!(snapshot(&mut ui).1.selection, 1..3);
}

#[test]
fn carets_scrolled_out_of_a_field_have_no_bounds() {
    let mut ui = form(Policy::Accept);
    set_value(&mut ui, &"wide ".repeat(40));
    key(&mut ui, VirtualKey::End, false);
    let (_, text) = snapshot(&mut ui);
    assert_eq!(text.bounds(text.len()..text.len(), false).len(), 1);
    assert!(text.bounds(0..0, false).is_empty());
    assert!(text.bounds(0..1, false).is_empty());
}

#[test]
fn compositions_show_as_text_with_a_caret() {
    let mut ui = form(Policy::Accept);
    type_text(&mut ui, "ab");
    key(&mut ui, VirtualKey::Left, false);
    let text = "xy".to_string();
    send(&mut ui, Event::Compose { text, cursor: 1 });
    let (_, text) = snapshot(&mut ui);
    assert_eq!(text.text, "axyb");
    assert_eq!(text.selection, 2..2);
}

/// A text too large to measure in one frame.
fn large_text() -> String {
    (0..20000)
        .map(|n| format!("{n} {}\n", "word ".repeat(n % 30 + 5)))
        .collect()
}

#[test]
fn snapshots_leave_large_texts_to_be_measured_over_ticks() {
    let text = large_text();
    let mut ui = notes(150.0);
    ui.access(MAIN);
    present(&mut ui);
    set_value(&mut ui, &text);
    let (_, snapshot_text) = snapshot(&mut ui);
    assert!(field(&mut ui).measuring());
    let document = field(&mut ui).document().unwrap().clone();
    assert!(snapshot_text.text.ptr_eq(document.text()));

    // Lines after the measured text are paragraphs, and line moves cross into them.
    let lines = &snapshot_text.lines;
    let end = lines.end;
    assert!(0 < end && end < text.len(), "{end}");
    let next = end + text[end..].find('\n').unwrap() + 1;
    assert_eq!(
        snapshot_text.expand(end + 1..end + 1, TextUnit::Line),
        end..next
    );
    let last = lines.get(lines.len() - 1).unwrap().start;
    assert_eq!(
        snapshot_text.move_by(last..last, TextUnit::Line, 2),
        (next..next, 2)
    );
    assert_eq!(snapshot_text.previous(next, TextUnit::Line), Some(end));
    assert_eq!(snapshot_text.previous(end, TextUnit::Line), Some(last));

    let mut ticks = 0;
    while ui.animating() {
        ticks += 1;
        ui.tick(base() + Duration::from_millis(16 * ticks));
        present(&mut ui);
    }
    let (_, measured) = snapshot(&mut ui);
    assert_eq!(measured.lines.end, text.len());
    let starts: Vec<_> = measured.lines.iter().map(|line| line.start).collect();
    let expected: Vec<_> = field_lines(&mut ui).iter().map(|l| l.range.start).collect();
    assert_eq!(starts, expected);

    // An edit makes the lines of the chunks it touches; the others are shared.
    type_text(&mut ui, "x");
    let (_, edited) = snapshot(&mut ui);
    assert_eq!(edited.len(), text.len() + 1);
    let chunks = measured.lines.chunk_count();
    assert!(chunks > 4, "{chunks}");
    assert!(edited.lines.shared(&measured.lines) >= chunks - 2);
}

#[test]
fn painted_lines_end_with_an_empty_line_after_a_final_break() {
    let mut ui = notes(60.0);
    set_value(&mut ui, "a\nb\n");
    let (_, text) = snapshot(&mut ui);
    assert_eq!(text.expand(4..4, TextUnit::Line), 4..4);
    assert_eq!(text.expand(3..3, TextUnit::Line), 2..4);
}

#[test]
fn reveal_text_scrolls_the_lines_of_a_range_into_view() {
    let mut ui = notes(60.0);
    set_value(&mut ui, &"word ".repeat(60));
    let (id, text) = snapshot(&mut ui);
    let starts: Vec<_> = text.lines.iter().map(|line| line.start).collect();
    let hidden = starts
        .iter()
        .position(|&start| start == text.visible().end)
        .unwrap();
    assert!(hidden + 1 < starts.len());
    let reveal = |ui: &mut Ui<Form>, range: Range<usize>| {
        send(
            ui,
            Event::Action {
                id,
                action: Action::RevealText(range, false),
            },
        );
        present(ui);
        scroll_offset(ui)
    };

    // A line already in view does not move the view.
    assert_eq!(reveal(&mut ui, 0..1), 0.0);
    // A range ending where the next line starts shows its own line, not the next one.
    let whole = reveal(&mut ui, starts[hidden]..starts[hidden + 1]);
    assert!(whole > 0.0);
    let (_, text) = snapshot(&mut ui);
    assert!(text.visible().contains(&starts[hidden]));
    reveal(&mut ui, 0..0);
    assert_eq!(scroll_offset(&ui), 0.0);
    assert_eq!(reveal(&mut ui, starts[hidden]..starts[hidden] + 1), whole);
    // A range over several lines shows its last line too, scrolling no further than needed.
    reveal(&mut ui, 0..0);
    let two = reveal(&mut ui, starts[hidden]..starts[hidden + 2] - 1);
    assert!(two > whole, "{two} {whole}");
    assert_eq!(reveal(&mut ui, starts[hidden + 1]..starts[hidden + 2]), two);
    // The caret and selection stay where they were.
    assert_eq!(field(&mut ui).selection(), snapshot(&mut ui).1.selection);
    assert_eq!(snapshot(&mut ui).1.selection, text.selection);
    // Revealing is reading, not interacting, so a disabled field scrolls too.
    reveal(&mut ui, 0..0);
    ui.queue(FormMessage::Disable);
    ui.update();
    ui.prepare();
    assert!(!ui.root(MAIN).children[0].enabled);
    assert_eq!(reveal(&mut ui, starts[hidden]..starts[hidden + 1]), whole);
}
