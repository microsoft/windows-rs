use super::*;
use crate::rope::{common_prefix, common_suffix};

fn document(old: Option<&Document>, text: &str, width: f32) -> Document {
    Document::new(
        old,
        Rope::from(text.to_string()),
        None,
        true,
        width,
        &TextSystem,
    )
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
fn paragraphs_break_at_every_newline_across_rope_pieces() {
    let pad = |n: usize| "a".repeat(n);
    // The first rope piece ends after 4096 bytes, so each break below meets a piece boundary.
    for (head, tail) in [
        ("\r", "\n"),
        ("\r", "c"),
        ("\n", "\r"),
        ("\u{85}", "\u{2028}"),
        ("\u{2029}", "\r\n"),
        ("\u{2028}", "x"),
    ] {
        let text = pad(4096 - head.len()) + head + tail + &pad(4100) + "\u{85}e\u{2029}f";
        let mut expected = vec![0];
        let mut chars = text.char_indices().peekable();
        while let Some((offset, ch)) = chars.next() {
            let breaks = match ch {
                '\r' => chars.peek().map(|(_, next)| *next) != Some('\n'),
                ch => is_newline(ch),
            };
            if breaks {
                expected.push(offset + ch.len_utf8());
            }
        }
        let document = document(None, &text, 1.0e6);
        let starts: Vec<_> = document.paragraphs().iter().map(|p| p.start).collect();
        assert_eq!(starts, expected, "{head:?} {tail:?}");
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
        Rope::from(text.clone()),
        None,
        true,
        150.0,
        &TextSystem,
    );
    let pairs = document.paragraphs().into_iter().zip(resized.paragraphs());
    let reused: Vec<_> = pairs
        .map(|(a, b)| Rc::ptr_eq(&a.shaped, &b.shaped))
        .collect();
    let rewrapped = (0..2001).filter(|&index| !reused[index] && resized.rewrapped(index));
    assert_eq!(
        rewrapped.count() + reused.iter().filter(|&&r| r).count(),
        2001
    );
    assert!(reused.iter().filter(|&&r| r).count() < 1000);
    let fresh = Document::new(None, Rope::from(text), None, true, 150.0, &TextSystem);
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
    let plain = Document::new(None, Rope::from(text), None, true, 200.0, &system);
    let underlined = Document::new(
        Some(&plain),
        Rope::from(text),
        Some(5..7),
        true,
        200.0,
        &system,
    );
    let reused = |a: &Document, b: &Document| {
        let pairs = a.paragraphs().into_iter().zip(b.paragraphs());
        pairs
            .map(|(a, b)| Rc::ptr_eq(&a.shaped, &b.shaped))
            .collect::<Vec<_>>()
    };
    assert_eq!(reused(&plain, &underlined), [true, false, true]);
    let committed = Document::new(
        Some(&underlined),
        Rope::from(text),
        None,
        true,
        200.0,
        &system,
    );
    assert_eq!(reused(&underlined, &committed), [true, false, true]);

    let narrow = Document::new(
        Some(&committed),
        Rope::from(text),
        None,
        true,
        20.0,
        &system,
    );
    assert_eq!(reused(&committed, &narrow), [false, false, false]);
    assert!(narrow.lines().len() > 3);

    // A paragraph keeps its layout at a new width only if it is one line that fits.
    let text = "one\nsome words that wrap at a narrow width\nthree";
    let resized = |old: &Document, width: f32, wrap: bool| {
        let document = Document::new(Some(old), Rope::from(text), None, wrap, width, &system);
        let fresh = Document::new(None, Rope::from(text), None, wrap, width, &system);
        let (lines, expected) = (document.lines(), fresh.lines());
        assert_eq!(lines.len(), expected.len());
        for (line, expected) in lines.iter().zip(&expected) {
            assert_eq!(line.range, expected.range);
            assert_near(line.top, expected.top);
        }
        assert_near(document.size().x, fresh.size().x);
        document
    };
    let wide = Document::new(None, Rope::from(text), None, true, 400.0, &system);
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

    let unwrapped = Document::new(None, Rope::from(text), None, false, 400.0, &system);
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
    let base = Document::new(None, Rope::from(text.clone()), None, true, 2000.0, &system);
    let (mut rewrapped, mut width) = (0, 20.0f32);
    while width < 900.0 {
        let resized = Document::new(
            Some(&base),
            Rope::from(text.clone()),
            None,
            true,
            width,
            &system,
        );
        let fresh = Document::new(None, Rope::from(text.clone()), None, true, width, &system);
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
    let narrow = Document::new(
        Some(&base),
        Rope::from(text.clone()),
        None,
        true,
        40.0,
        &system,
    );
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
    ui.resize(MAIN, Vector2::new(200.0, 300.0));
    let shaped_again = frame(&mut ui);
    send(&mut ui, Event::Commit("xx".to_string()));
    assert_underline_only(&shaped_again, &frame(&mut ui));
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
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
fn width_steps_share_the_chunks_whose_lines_stay_the_same() {
    let sentence = "The quick brown fox jumps over the lazy dog. ";
    let mut text: String = (0..600)
        .map(|n| sentence.repeat(1 + n % 5) + "\n")
        .collect();
    // A word alone on its line that becomes wider than the box, which then breaks within it.
    text += &format!("see {} here\n", "abcdefghij".repeat(4));
    text += &(0..600)
        .map(|n| format!("INFO request {n}\n"))
        .collect::<String>();
    let mut before = document(None, &text, 400.0);
    // A short line outside the last chunk, which an edit that changes nothing rebuilds.
    let short = before.paragraphs().len() - 300;
    let widths = (1..30).map(|n| 400.0 - n as f32 * 9.7);
    let widths = widths.chain((0..40).map(|n| 110.0 + n as f32 * 11.3));
    for (step, width) in widths.enumerate() {
        // A resize and an edit can arrive in one layout.
        if step % 5 == 4 {
            text.insert_str(step * 100, "and ");
        }
        let after = document(Some(&before), &text, width);
        let fresh = document(None, &text, width);
        let (lines, expected) = (after.lines(), fresh.lines());
        assert_eq!(lines.len(), expected.len(), "{width}");
        for (line, expected) in lines.iter().zip(&expected) {
            assert_eq!(line.range, expected.range, "{width}");
            assert_near(line.top, expected.top);
        }
        assert_near(after.size().x, fresh.size().x);
        assert_near(after.size().y, fresh.size().y);
        // The short lines at the end fit at these widths, so their chunks are shared.
        if width >= 200.0 {
            assert!(after.shares_chunk(&before, short), "{width}");
        }
        before = after;
    }
}

#[test]
fn text_areas_rewrap_when_their_width_changes() {
    let mut ui = notes(200.0);
    set_value(&mut ui, &"word ".repeat(30));
    let wide = field_lines(&mut ui).len();
    ui.resize(MAIN, Vector2::new(150.0, 300.0));
    assert!(field_lines(&mut ui).len() > wide);
}

#[test]
fn edits_across_chunks_match_shaping_from_scratch() {
    let mut text: String = (0..3000)
        .map(|n| format!("{n} {}\n", "w ".repeat(n % 7)))
        .collect();
    let mut before = document(None, &text, 200.0);
    let chunks = before.chunk_count();
    assert!(chunks > 4);
    let at = |text: &str, line: usize| text.match_indices('\n').nth(line).unwrap().0 + 1;
    let edits: Vec<Box<dyn Fn(&mut String)>> = vec![
        Box::new(|t| t.insert(at(t, 10) + 1, 'x')),
        Box::new(|t| t.insert(at(t, 1500), '\n')),
        // Removes paragraphs across chunk boundaries.
        Box::new(|t| t.replace_range(at(t, 200)..at(t, 900), "")),
        Box::new(|t| t.replace_range(at(t, 100) - 1..at(t, 100), "")),
        Box::new(|t| t.insert_str(at(t, 50), &"new\n".repeat(700))),
        // A carriage return before a chunk's first paragraph joins the line feed after it.
        Box::new(|t| {
            let n = at(t, 255);
            t.replace_range(n - 1..n, "\r");
            t.insert(n - 1, 'a');
        }),
        Box::new(|t| t.replace_range(at(t, 255) - 1..at(t, 255) - 1, "\r")),
        Box::new(|t| t.truncate(at(t, 2000))),
        Box::new(|t| t.push_str("tail")),
        Box::new(|t| t.replace_range(..at(t, 10), "")),
    ];
    for edit in edits {
        edit(&mut text);
        let after = document(Some(&before), &text, 200.0);
        let fresh = document(None, &text, 200.0);
        let starts = |d: &Document| d.paragraphs().iter().map(|p| p.start).collect::<Vec<_>>();
        assert_eq!(starts(&after), starts(&fresh));
        let (lines, expected) = (after.lines(), fresh.lines());
        assert_eq!(lines.len(), expected.len());
        for (line, expected) in lines.iter().zip(&expected) {
            assert_eq!(line.range, expected.range);
            assert_near(line.top, expected.top);
        }
        assert_near(after.size().x, fresh.size().x);
        assert_near(after.size().y, fresh.size().y);
        for y in [0.0, 1000.0, after.size().y - 1.0] {
            assert_eq!(after.line_at(y), fresh.line_at(y));
            assert_eq!(after.visible(y, y + 300.0), fresh.visible(y, y + 300.0));
        }
        before = after;
    }

    // An edit rebuilds only the chunk holding it, and edits do not split the paragraphs into
    // ever smaller chunks.
    let count = before.paragraphs().len();
    let mut edited = before;
    for n in 0..50 {
        let mut next = text.clone();
        next.insert(at(&text, n * 37 % 1000), 'y');
        let after = document(Some(&edited), &next, 200.0);
        let index = after.paragraph_at(at(&text, n * 37 % 1000));
        let shared = (0..count)
            .filter(|&p| after.shares_chunk(&edited, p))
            .count();
        assert!(!after.shares_chunk(&edited, index));
        assert!(shared >= count - 2 * 256, "{shared} of {count}");
        (text, edited) = (next, after);
    }
    assert!(edited.chunk_count() <= count.div_ceil(128));

    // Deleting paragraphs merges a small chunk with a neighbor.
    for _ in 0..400 {
        let mut next = text.clone();
        next.replace_range(at(&text, 300)..at(&text, 301), "");
        let after = document(Some(&edited), &next, 200.0);
        assert!(after.smallest_chunk() >= 128, "{}", after.smallest_chunk());
        (text, edited) = (next, after);
    }
}
