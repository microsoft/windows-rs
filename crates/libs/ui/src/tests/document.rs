//! The internal `Document`: paragraph layout, shaping cache, incremental measuring, and long
//! paragraph pieces, compared with one DirectWrite layout. The rest are in
//! `tests/behavior/document.rs`.

use super::*;
use crate::rope::{common_prefix, common_suffix};

fn document(old: Option<&Document>, text: &str, width: f32) -> Document {
    Document::new(
        old,
        Rope::from(text.to_string()),
        None,
        true,
        width,
        Font::STANDARD,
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
        let mut shape = Shape::line(Metrics::STANDARD.font_family, Metrics::STANDARD.font_size);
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
                    document.caret(Shown::new(offset), trailing),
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
                    let (offset, trailing) = document.hit(point);
                    assert_eq!(
                        (offset.get(), trailing),
                        whole.hit(point),
                        "{text:?} {point:?}"
                    );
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
    document.lines();
    assert!(document.layouts() <= 256);
    let mut shape = Shape::line(Metrics::STANDARD.font_family, Metrics::STANDARD.font_size);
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
        Font::STANDARD,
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
    let fresh = Document::new(
        None,
        Rope::from(text),
        None,
        true,
        150.0,
        Font::STANDARD,
        &TextSystem,
    );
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
    let plain = Document::new(
        None,
        Rope::from(text),
        None,
        true,
        200.0,
        Font::STANDARD,
        &system,
    );
    let underlined = Document::new(
        Some(&plain),
        Rope::from(text),
        Some(5..7),
        true,
        200.0,
        Font::STANDARD,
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
        210.0,
        Font::STANDARD,
        &system,
    );
    assert_eq!(reused(&underlined, &committed), [true, false, true]);

    let narrow = Document::new(
        Some(&committed),
        Rope::from(text),
        None,
        true,
        20.0,
        Font::STANDARD,
        &system,
    );
    assert_eq!(reused(&committed, &narrow), [false, false, false]);
    assert!(narrow.lines().len() > 3);

    // The short paragraphs keep their layouts while the middle one wraps and unwraps.
    let text = "one\nsome words that wrap at a narrow width\nthree";
    let resized = |old: &Document, width: f32, wrap: bool| {
        let document = Document::new(
            Some(old),
            Rope::from(text),
            None,
            wrap,
            width,
            Font::STANDARD,
            &system,
        );
        let fresh = Document::new(
            None,
            Rope::from(text),
            None,
            wrap,
            width,
            Font::STANDARD,
            &system,
        );
        let (lines, expected) = (document.lines(), fresh.lines());
        assert_eq!(lines.len(), expected.len());
        for (line, expected) in lines.iter().zip(&expected) {
            assert_eq!(line.range, expected.range);
            assert_near(line.top, expected.top);
        }
        assert_near(document.size().x, fresh.size().x);
        document
    };
    let wide = Document::new(
        None,
        Rope::from(text),
        None,
        true,
        400.0,
        Font::STANDARD,
        &system,
    );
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

    let unwrapped = Document::new(
        None,
        Rope::from(text),
        None,
        false,
        400.0,
        Font::STANDARD,
        &system,
    );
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
    let base = Document::new(
        None,
        Rope::from(text.clone()),
        None,
        true,
        2000.0,
        Font::STANDARD,
        &system,
    );
    let (mut rewrapped, mut width) = (0, 20.0f32);
    while width < 900.0 {
        let resized = Document::new(
            Some(&base),
            Rope::from(text.clone()),
            None,
            true,
            width,
            Font::STANDARD,
            &system,
        );
        let fresh = Document::new(
            None,
            Rope::from(text.clone()),
            None,
            true,
            width,
            Font::STANDARD,
            &system,
        );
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
        Font::STANDARD,
        &system,
    );
    assert!(!narrow.rewrapped(narrow.paragraphs().len() - 1));
    assert!(narrow.rewrapped(0));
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
    let left = (bounds.left + Metrics::STANDARD.field_padding_x) as u32;
    let text = bounds.top + Metrics::STANDARD.field_padding_y;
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
    let accent = Palette::LIGHT.accent;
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
fn first_resize_keeps_multiline_paragraphs_between_breaks() {
    let text = "The quick brown fox jumps over the lazy dog.\r\n".repeat(2000);
    let before = document(None, &text, 150.0);
    assert!(before.pending());
    let after = document(Some(&before), &text, 150.5);
    assert_eq!(after.measured(), before.measured());
    assert!(after.shares_chunk(&before, 0));
    assert_matches_fresh(&after, &text, 150.5);
    assert!(after.lines().len() > 4000);
}

#[test]
fn a_shorter_fallback_run_changes_the_next_paragraphs_position() {
    // The wide line has the standard height. At 35 DIPs the Mongolian run stands alone.
    let text = "ᠮᠣᠩᠭᠣᠯ日本語 abc\nnext";
    let before = document(None, text, 500.0);
    let after = document(Some(&before), text, 35.0);
    assert!(after.rewrapped(0));
    let native = whole(text, 35.0);
    let next = text.find("next").unwrap();
    let caret = native.caret(next, false);
    assert_rects_near(&[after.caret(Shown::new(next), false)], &[caret]);
    let point = Vector2::new(4.0, caret.top + 1.0);
    let (offset, trailing) = after.hit(point);
    assert_eq!((offset.get(), trailing), native.hit(point));
    assert_matches_whole(&after, text, 35.0);
}

#[test]
fn rewrapping_keeps_native_line_heights_with_fallback_fonts() {
    let text = "one two three four 中文标点，检查换行。 five six seven eight nine ten\n\
                The quick brown fox jumps over the lazy dog.";
    // Sitka's 2250 design units per em make scaling its metrics round, unlike 2048 in most fonts.
    for (family, size) in [
        (Font::STANDARD.family, 14.0),
        (Font::STANDARD.family, 17.5),
        ("Sitka Text", 18.0),
    ] {
        let font = Font { family, size };
        let make = |old: Option<&Document>, width| {
            Document::new(old, Rope::from(text), None, true, width, font, &TextSystem)
        };
        let mut before = make(None, 180.0);
        let mut shared = false;
        for width in [180.25, 100.0, 100.25, 240.0, 240.25, 180.0] {
            let after = make(Some(&before), width);
            if width == 100.0 {
                assert!(after.rewrapped(0) && after.rewrapped(1));
            }
            let expected = TextSystem
                .shape(text, &font.shape(true, width), &[])
                .lines();
            let lines = after.lines();
            assert_eq!(lines.len(), expected.len());
            for (line, native) in lines.iter().zip(&expected) {
                assert_eq!(line.range, native.range);
                assert_eq!(line.height, native.height);
                assert_eq!(line.top, native.top);
            }
            shared |= after.shares_chunk(&before, 0);
            before = after;
        }
        assert!(shared);
    }
}

#[test]
fn rewrapping_breaks_lines_that_exactly_fill_the_width_like_directwrite() {
    let family = "MS Gothic";
    let font = Font { family, size: 13.3 };
    let unit = "The quick brown fox jumps over the lazy dog while plain ascii words run on until \
                the line is long enough 日本語のテキスト。 ";
    let (segments, advances) = TextSystem
        .shape(unit, &font.shape(false, 0.0), &[])
        .segments();
    // The widths the first line exactly fills when it ends after each word.
    let mut exact = Vec::new();
    let (mut x, mut words) = (0.0f32, segments.iter().map(|s| s.word as usize).peekable());
    for (count, advance) in (1..).zip(&advances) {
        x += advance;
        if words.next_if_eq(&count).is_some() && x > 100.0 {
            exact.push(x);
        }
    }
    assert!(exact.len() > 10);
    for repeat in [1, 200] {
        let text = format!("{}\nnext", unit.repeat(repeat));
        let make = |old: Option<&Document>, width| {
            let rope = Rope::from(text.as_str());
            Document::new(old, rope, None, true, width, font, &TextSystem)
        };
        let mut before = make(None, 300.0);
        for exact in &exact {
            for width in [
                exact.next_down(),
                *exact,
                exact.next_up(),
                *exact,
                exact.next_down(),
            ] {
                let after = make(Some(&before), width);
                assert!(after.rewrapped(0), "{width}");
                let native = TextSystem.shape(&text, &font.shape(true, width), &[]);
                let (lines, expected) = (after.lines(), native.lines());
                assert_eq!(lines.len(), expected.len(), "{width}");
                for (line, expected) in lines.iter().zip(&expected) {
                    assert_eq!(line.range, expected.range, "{width}");
                }
                before = after;
            }
        }
    }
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
    let last = before.paragraphs().len() - 1;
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
            assert!(after.shares_chunk(&before, last - 300), "{width}");
            assert!(after.shares_chunk(&before, last), "{width}");
        }
        before = after;
    }
}

#[test]
fn edits_across_chunks_match_shaping_from_scratch() {
    let mut text: String = (0..3000)
        .map(|n| format!("{n} {}\n", "w ".repeat(n % 7)))
        .collect();
    let mut before = document(None, &text, 200.0);
    before.lines();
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

/// About 600 KB of prose paragraphs and log lines.
fn document_at(text: &str) -> Document {
    document(None, text, 200.0)
}

fn large_text() -> String {
    (0..6000)
        .map(|n| match n % 4 {
            0 => format!("{n} {}\n", "prose word ".repeat(n % 40 + 5)),
            _ => format!("{n} log line {}\n", "x".repeat(n % 30)),
        })
        .collect()
}

/// The cost of shaping a text, as batches of measuring count it.
fn cost(text: &str) -> usize {
    text.len() + text.matches('\n').count() * PARAGRAPH_COST
}

/// Wrapped prose followed by empty lines, so the estimated height is far too small.
fn skewed_text() -> String {
    "prose word ".repeat(10_000) + "\n" + &"\n".repeat(100_000)
}

/// Tops tens of thousands of DIPs down differ in their last bits with the chunks summed.
fn assert_close(a: f32, b: f32) {
    assert!((a - b).abs() <= 0.01 + b.abs() * 1e-6, "{a} != {b}");
}

fn assert_matches_fresh(edited: &Document, text: &str, width: f32) {
    let fresh = document(None, text, width);
    let starts = |d: &Document| d.paragraphs().iter().map(|p| p.start).collect::<Vec<_>>();
    assert_eq!(starts(edited), starts(&fresh));
    let (lines, expected) = (edited.lines(), fresh.lines());
    assert_eq!(lines.len(), expected.len());
    for (line, expected) in lines.iter().zip(&expected) {
        assert_eq!(line.range, expected.range);
        assert_close(line.top, expected.top);
    }
    assert_near(edited.size().x, fresh.size().x);
    assert_close(edited.size().y, fresh.size().y);
}

#[test]
fn large_documents_measure_from_the_top_and_estimate_the_rest() {
    let text = large_text();
    let document = document(None, &text, 200.0);
    assert!(document.pending());
    let (_, end) = document.measured();
    assert!(end < text.len() / 2, "{end}");
    let estimate = document.size().y;

    // Measuring appends paragraphs and never moves the ones already measured.
    let mut tops = Vec::new();
    let mut calls = 0;
    while document.pending() {
        let (count, end) = document.measured();
        let now: Vec<_> = (0..count).map(|i| document.paragraph(i).top).collect();
        assert_eq!(now[..tops.len()], tops[..]);
        tops = now;
        document.measure();
        calls += 1;
        // A batch costs its text and each of its paragraphs, ending after the paragraph that
        // reaches the budget.
        let (next_count, next_end) = document.measured();
        let batch = next_end - end + (next_count - count) * PARAGRAPH_COST;
        assert!(batch < BATCH + 1000, "{batch}");
        assert!(batch >= BATCH || !document.pending(), "{batch}");
    }
    assert!(calls <= cost(&text).div_ceil(BATCH), "{calls}");
    let height = document.size().y;
    assert!(
        (estimate - height).abs() < height * 0.2,
        "{estimate} != {height}"
    );

    let paragraphs = document.paragraphs();
    let starts: Vec<_> = paragraphs.iter().map(|p| p.start).collect();
    let expected: Vec<_> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    assert_eq!(starts, expected);
    for (index, p) in paragraphs.iter().enumerate().step_by(499) {
        let bottom = paragraphs[index + 1].top;
        let alone = document_at(&text[p.start..document.end(index)]);
        // Alone, the paragraph's newline adds an empty paragraph after it.
        assert_close(p.top + alone.paragraph(1).top, bottom);
    }
    assert_eq!(document.lines().last().unwrap().range.end, text.len());
}

#[test]
fn queries_measure_the_text_they_reach() {
    let text = large_text();
    let len = text.len();
    let fresh = || document(None, &text, 200.0);
    let full = fresh();
    full.lines();

    let document = fresh();
    assert_eq!(document.paragraph_at(len - 1), full.paragraph_at(len - 1));
    assert!(document.measured().1 > len - BATCH);

    let document = fresh();
    let caret = document.caret(Shown::new(len), false);
    assert_near(caret.top, full.caret(Shown::new(len), false).top);

    let document = fresh();
    let y = full.size().y - 1.0;
    assert_eq!(document.line_at(y), full.line_at(y));
    assert_eq!(
        document.hit(Vector2::new(10.0, y)),
        full.hit(Vector2::new(10.0, y))
    );

    let document = fresh();
    let middle = full.size().y / 2.0;
    assert_eq!(
        document.visible(middle, middle + 300.0),
        full.visible(middle, middle + 300.0)
    );
    assert!(document.pending());

    let document = fresh();
    let (count, end) = document.measured();
    let last = document.line_at(document.caret(Shown::new(end - 1), false).top + 1.0);
    assert_eq!(document.measured().0, count);
    assert!(document.next_line(last).is_some());
    assert!(document.measured().0 > count);
}

#[test]
fn edits_while_measuring_match_shaping_from_scratch() {
    let at = |text: &str, line: usize| text.match_indices('\n').nth(line).unwrap().0 + 1;
    let measured = |d: &Document| d.measured().1;
    // Several batches, small enough to shape from scratch after each edit.
    let smaller = large_text()[..at(&large_text(), 2000)].to_string();
    assert!(cost(&smaller) > FIRST + BATCH);
    let edits: Vec<Box<dyn Fn(&mut String, usize)>> = vec![
        Box::new(|t, _| t.insert_str(at(t, 3), "inserted\n")),
        // In the unmeasured text, past the end of the first measured part.
        Box::new(|t, end| t.insert(end + 5000, 'y')),
        Box::new(|t, end| t.replace_range(end - 100..end + 100, "")),
        // The break before the unmeasured text is removed.
        Box::new(|t, end| t.replace_range(end - 1..end, "x")),
        // A carriage return just before the unmeasured text, joining a line feed it starts with.
        Box::new(|t, end| {
            t.insert(end, '\n');
            t.replace_range(end - 1..end, "\r");
        }),
        // A carriage return just before the unmeasured text joins a line feed after it.
        Box::new(|t, end| t.insert(end - 1, '\r')),
        Box::new(|t, end| t.insert_str(end, "\n\n")),
        Box::new(|t, _| t.push_str("appended")),
        Box::new(|t, _| *t = t.replace("log", "LOG")),
        Box::new(|t, _| t.clear()),
    ];
    let last = edits.len() - 1;
    for (index, edit) in edits.iter().enumerate() {
        for width in [200.0, 150.0] {
            let mut text = smaller.clone();
            let before = document(None, &text, 200.0);
            edit(&mut text, measured(&before));
            let after = document(Some(&before), &text, width);
            // A second edit before the first finishes measuring.
            let second = text.match_indices('\n').nth(2).map_or(0, |(at, _)| at + 1);
            text.insert(second, 'z');
            let after = document(Some(&after), &text, width);
            assert_matches_fresh(&after, &text, width);
            assert!(index == last || measured(&after) > 0);
        }
    }

    // An edit near the top keeps the rest unmeasured.
    let mut text = large_text();
    let before = document(None, &text, 200.0);
    text.insert(at(&text, 3), 'x');
    let after = document(Some(&before), &text, 200.0);
    assert!(after.pending());
    assert_eq!(measured(&after), measured(&before) + 1);

    // A change reaching the unmeasured text, as replacing every match, measures the new text
    // from the change instead of first measuring the old text past it.
    let text = large_text();
    let before = document(None, &text, 200.0);
    let replaced = text.replace("log", "LOG");
    let after = document(Some(&before), &replaced, 200.0);
    assert!(before.pending() && after.pending());
    assert_matches_fresh(&after, &replaced, 200.0);

    // A deletion in repeated text, where the changed text could be found anywhere.
    let mut text = "a\n".repeat(40_000);
    let before = document(None, &text, 200.0);
    let end = measured(&before);
    text.replace_range(end + 5000..end + 5010, "");
    let after = document(Some(&before), &text, 200.0);
    assert_matches_fresh(&after, &text, 200.0);

    // A large paste keeps the measured paragraphs after it if they hold more text, and shapes
    // all of it; otherwise it measures from its start and the paragraphs after it again later.
    let measured_text = |text: &str| {
        let document = document(None, text, 200.0);
        document.lines();
        document
    };
    let mut text = large_text();
    let before = measured_text(&text);
    let paste = &large_text()[..100_000];
    text.insert_str(at(&text, 3), paste);
    let after = document(Some(&before), &text, 200.0);
    assert!(!after.pending());
    assert_matches_fresh(&after, &text, 200.0);

    let mut text: String = large_text()[..at(&large_text(), 1000)].to_string();
    let before = measured_text(&text);
    text.insert_str(at(&text, 3), &large_text());
    let after = document(Some(&before), &text, 200.0);
    assert!(after.pending());
    assert_matches_fresh(&after, &text, 200.0);

    // A new width or underline on unchanged text leaves the unmeasured text unmeasured.
    let text = large_text();
    let before = document(None, &text, 200.0);
    let after = document(Some(&before), &text, 150.0);
    assert!(after.pending());
    assert_eq!(measured(&after), measured(&before));
    let underline = Some(10..20);
    let rope = Rope::from(text.as_str());
    let underlined = Document::new(
        Some(&after),
        rope,
        underline,
        true,
        150.0,
        Font::STANDARD,
        &TextSystem,
    );
    assert!(underlined.pending());
    assert_eq!(measured(&underlined), measured(&before));
    assert_matches_fresh(&after, &text, 150.0);
}

fn unwrapped(old: Option<&Document>, text: &str) -> Document {
    Document::new(
        old,
        Rope::from(text.to_string()),
        None,
        false,
        f32::INFINITY,
        Font::STANDARD,
        &TextSystem,
    )
}

/// The cost of the text a document has measured, as [`FIRST`] and [`BATCH`] count it.
fn measured_cost(document: &Document) -> usize {
    let (count, end) = document.measured();
    end + count * PARAGRAPH_COST
}

fn assert_matches_unwrapped(edited: &Document, text: &str) {
    let fresh = unwrapped(None, text);
    let (lines, expected) = (edited.lines(), fresh.lines());
    assert_eq!(lines.len(), expected.len());
    for (line, expected) in lines.iter().zip(&expected) {
        assert_eq!(line.range, expected.range);
        assert_close(line.top, expected.top);
    }
    assert_near(edited.size().x, fresh.size().x);
    assert_close(edited.size().y, fresh.size().y);
}

#[test]
fn unwrapped_documents_measure_from_the_top() {
    let text = large_text();
    let fresh = unwrapped(None, &text);
    assert!(fresh.pending());
    assert!(measured_cost(&fresh) < FIRST + 1000);

    // Turning wrapping off or on shapes the text again, from the top.
    let wrapped = document(None, &text, 200.0);
    wrapped.lines();
    let off = unwrapped(Some(&wrapped), &text);
    assert!(off.pending());
    assert!(measured_cost(&off) < FIRST + 1000);
    let on = document(Some(&off), &text, 200.0);
    assert!(on.pending());
    assert!(measured_cost(&on) < FIRST + 1000);
    assert_matches_fresh(&on, &text, 200.0);

    // The width covers the measured lines and grows as the rest is measured.
    let mut wide = text.clone();
    let end = fresh.measured().1;
    wide.insert_str(end + 1000, &"wide ".repeat(200));
    let document = unwrapped(None, &wide);
    let narrow = document.size().x;
    document.lines();
    assert!(document.size().x > narrow + 100.0);
    assert_matches_unwrapped(&document, &wide);

    // Edits before, at, and past the measured text match shaping from scratch.
    let at = |text: &str, line: usize| text.match_indices('\n').nth(line).unwrap().0 + 1;
    let edits: [&dyn Fn(&mut String, usize); 4] = [
        &|t, _| t.insert_str(at(t, 3), "inserted\n"),
        &|t, end| t.insert(end + 5000, 'y'),
        &|t, end| t.replace_range(end - 100..end + 100, ""),
        &|t, _| *t = t.replace("log", "LOG"),
    ];
    for edit in edits {
        let mut text = text.clone();
        let before = unwrapped(None, &text);
        edit(&mut text, before.measured().1);
        let after = unwrapped(Some(&before), &text);
        assert!(after.pending());
        assert_matches_unwrapped(&after, &text);
    }
}

fn overestimated_text() -> String {
    // Short lines make the estimated height much larger than the wrapped prose needs.
    "x\n".repeat(6000) + &"long words that wrap across many lines in the editor\n".repeat(8000)
}

#[test]
fn dragging_past_the_actual_end_paints_text_on_the_first_frame() {
    let mut ui = notes(150.0);
    set_value(&mut ui, &overestimated_text());
    send(&mut ui, Event::FocusIn);
    present(&mut ui);
    assert!(field(&mut ui).measuring());

    let view = viewport(&ui);
    let start = Vector2::new(view.right - 5.0, view.top + 5.0);
    let end = Vector2::new(start.x, view.top + 70.0);
    send(&mut ui, down(start));
    send(&mut ui, Event::PointerMove(end));
    send(&mut ui, Event::PointerUp(end));
    ui.tick(base() + Duration::from_millis(16));
    let pixels = frame(&mut ui);
    assert!(scroll_offset(&ui) > 0.0);
    assert!(!field(&mut ui).measuring());
    assert!(
        pixels
            .chunks(300)
            .skip(10)
            .take(130)
            .any(|row| row[15..270].iter().any(|&p| p != [255; 3] && p[0] == p[2])),
        "blank viewport at offset {}",
        scroll_offset(&ui)
    );
    let bounds = field_node(&ui).bounds;
    assert_eq!(bounds.bottom, view.bottom);
    let point = Vector2::new(30.0, 30.0);
    let area = field(&mut ui);
    let document = area.document().unwrap();
    let expected = document.hit(point - area.origin(bounds, document)).0.get();
    assert!(expected < area.text.len());
    click_at(&mut ui, point);
    assert_eq!(field(&mut ui).caret, expected);
}

// The first line exhausts the initial budget, but both lines fit vertically without wrapping.
fn two_long_lines() -> String {
    "a".repeat(70_000) + "\n" + &"b".repeat(70_000)
}

#[test]
fn a_clipped_text_area_keeps_measuring_in_batches() {
    let mut ui = fixed(|_| {
        grid()
            .columns([Length::Fixed(0.0), Length::Fill(1.0)])
            .cell(
                0,
                0,
                text_area(two_long_lines()).wrap(false).min_width(300.0),
            )
            .into()
    });
    present(&mut ui);
    let node = &ui.root(MAIN).children[0];
    assert_eq!(node.clip.unwrap().width(), 0.0);
    let NodeKind::TextField(field) = &node.kind else {
        unreachable!()
    };
    assert!(field.measuring());
}

#[test]
fn text_below_a_popup_keeps_measuring_in_batches() {
    let mut ui = fixed(|_| {
        let content = column()
            .height(Length::Fixed(30.0))
            .child(label("Visible").height(Length::Fixed(30.0)))
            .child(text_area(two_long_lines()).wrap(false));
        column()
            .child(popup(button("Open"), content).open(true, Callback::new(|_| {})))
            .into()
    });
    present(&mut ui);
    let popup = ui.root(MAIN).children[0].popup_content().unwrap();
    let area = &popup.children[1];
    assert_eq!(area.bounds.top, popup.bounds.bottom);
    assert!(area.bounds.top < 300.0);
    let NodeKind::TextField(field) = &area.kind else {
        unreachable!()
    };
    assert!(field.measuring());
}

#[test]
fn replacing_a_document_during_layout_does_not_keep_layout_running() {
    struct Replace(usize);

    impl Layout for Replace {
        type Child = ();
        const BUILDS: bool = true;

        fn measure(&mut self, _: f32, _: &mut Measure) -> Vector2 {
            Vector2::new(300.0, 150.0)
        }

        fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
            self.0 += 1;
            assert!(self.0 < 5, "layout keeps replacing the measured document");
            children.rebuild([text_area(two_long_lines()).wrap(false).key(self.0).into()]);
            children.measure(0, 300.0);
            children.place(0, Rect::from_xywh(0.0, 0.0, 300.0, 150.0));
        }
    }

    let mut ui = fixed(|_| panel(Replace(0)).into());
    present(&mut ui);
}

#[test]
fn scrolling_past_two_estimates_resolves_the_first_accessible_viewport() {
    let mut ui = fixed(|_| {
        scroll_view(
            column()
                .child(text_area(overestimated_text()))
                .child(text_area(overestimated_text())),
        )
        .into()
    });
    ui.resize(MAIN, Vector2::new(300.0, 150.0));
    present(&mut ui);
    let end = Vector2::new(295.0, 55.0);
    send(&mut ui, down(Vector2::new(295.0, 5.0)));
    send(&mut ui, Event::PointerMove(end));
    send(&mut ui, Event::PointerUp(end));
    let tree = ui.access(MAIN).unwrap();
    let last = ui.root(MAIN).children[0].children[1].id;
    let text = tree.get(last).unwrap().text.as_ref().unwrap();
    assert!(!text.visible().is_empty());
}

#[test]
fn text_areas_measure_large_texts_over_ticks() {
    let text = large_text();
    let mut ui = notes(150.0);
    set_value(&mut ui, &text);
    present(&mut ui);
    assert!(field(&mut ui).measuring());
    assert!(ui.animating());
    let estimate = field_node(&ui).bounds.height();

    let mut ticks = 0;
    while ui.animating() {
        ticks += 1;
        assert!(ticks <= cost(&text).div_ceil(BATCH) + 1, "{ticks}");
        ui.tick(base() + Duration::from_millis(16 * ticks as u64));
        present(&mut ui);
    }
    assert!(!field(&mut ui).measuring());
    let height = field_node(&ui).bounds.height() - 2.0 * Metrics::STANDARD.field_padding_y;
    let expected = field(&mut ui).document().unwrap().size().y;
    // Layout rounds the height up to a whole pixel.
    assert!((height - expected).abs() <= 1.0, "{height} != {expected}");
    assert!((estimate - height).abs() < height * 0.2);

    // The end is revealed at its measured position.
    ctrl(&mut ui, VirtualKey::End);
    present(&mut ui);
    let caret = ui.text_input(MAIN).unwrap().1;
    let view = viewport(&ui);
    assert!(
        caret.top >= view.top && caret.bottom <= view.bottom,
        "{caret:?} {view:?}"
    );
}

/// Two large text areas, each in its own scroll view.
struct Pair(Rope);

impl Component for Pair {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let area = || scroll_view(text_area(self.0.clone())).height(Length::Fixed(150.0));
        column().child(area()).child(area()).into()
    }
}

#[test]
fn ticks_measure_one_batch_across_text_areas() {
    let text = large_text();
    let mut ui = new_ui(Pair(text.as_str().into()));
    ui.resize(MAIN, Vector2::new(300.0, 400.0));
    present(&mut ui);
    let pending = |ui: &Ui<Pair>| {
        let mut pending = Vec::new();
        ui.root(MAIN).visit(&mut |node| {
            if let NodeKind::TextField(field) = &node.kind {
                pending.push(field.measuring());
            }
        });
        pending
    };
    assert_eq!(pending(&ui), [true, true]);

    // The first area is measured before the second starts, so a tick does one batch of work.
    let batches = cost(&text).div_ceil(BATCH);
    let mut ticks = 0;
    while pending(&ui)[0] {
        ticks += 1;
        ui.tick(base() + Duration::from_millis(16 * ticks as u64));
        present(&mut ui);
        assert!(ticks <= batches + 1, "{ticks}");
    }
    assert_eq!(pending(&ui), [false, true]);
    while ui.animating() {
        ticks += 1;
        ui.tick(base() + Duration::from_millis(16 * ticks as u64));
        present(&mut ui);
        assert!(ticks <= 2 * batches + 2, "{ticks}");
    }
    assert_eq!(pending(&ui), [false, false]);
}

#[test]
fn restoring_a_minimized_window_reveals_the_requested_caret_on_a_wrap_width_change() {
    let long = "words that wrap ".repeat(100);
    let short = "abc\n".repeat(100) + "end";
    for (text, width, request) in [
        (&long, 300.0, true),
        (&long, 120.0, false),
        (&long, 120.0, true),
        // WinUI 2.6.4 TextBox reveals the caret even when every line fits at both widths.
        (&short, 120.0, true),
    ] {
        let mut ui = notes(100.0);
        set_value(&mut ui, text);
        send(&mut ui, Event::FocusIn);
        ctrl(&mut ui, VirtualKey::End);
        present(&mut ui);
        let id = field_node(&ui).id;
        if request {
            key(&mut ui, VirtualKey::Tab, false);
            assert_ne!(ui.window(MAIN).input.focused(), Some(id));
        }
        let read = if width == 300.0 { 400..401 } else { 0..1 };
        send(
            &mut ui,
            Event::Action {
                id,
                action: Action::RevealText(read),
            },
        );
        present(&mut ui);
        let offset = scroll_offset(&ui);
        assert_eq!(offset > 0.0, width == 300.0);
        let height = field_node(&ui).bounds.height();

        send(&mut ui, Event::FocusOut);
        ui.resize(MAIN, Vector2::zero());
        if request {
            ui.queue(FormMessage::Focus);
            ui.update();
            ui.resolve_requests().unwrap();
        }
        assert_eq!(ui.window(MAIN).input.focused(), Some(id));
        ui.resize(MAIN, Vector2::new(width, 300.0));
        present(&mut ui);
        send(&mut ui, Event::FocusIn);
        present(&mut ui);
        assert_eq!(field(&mut ui).caret, text.len());
        if text == &short {
            assert_near(field_node(&ui).bounds.height(), height);
        }
        let view = viewport(&ui);
        let caret = ui.text_input(MAIN).unwrap().1;
        if !request || width == 300.0 {
            assert_eq!(scroll_offset(&ui), offset);
            assert!(caret.top > view.bottom);
        } else {
            assert!(
                caret.top >= view.top && caret.bottom <= view.bottom,
                "{caret:?} {view:?}"
            );
        }
    }
}

#[test]
fn caret_reveal_uses_the_width_inside_the_text_area_padding() {
    struct Page(f32);

    impl Component for Page {
        type Message = bool;

        fn update(&mut self, request_focus: bool, cx: &mut Context<Self>) {
            self.0 = 60.0;
            if request_focus {
                cx.focus("area");
            }
        }

        fn view(&self, _: &mut ViewContext<Self>) -> Element {
            let area = text_area("words that wrap ".repeat(100))
                .padding_xy(self.0, 4.0)
                .id("area");
            column()
                .child(scroll_view(area).height(Length::Fixed(100.0)))
                .child(button("Next"))
                .into()
        }
    }

    for (restore, width) in [(true, 200.0), (false, 200.0), (true, 300.0)] {
        let mut ui = new_ui(Page(10.0));
        ui.resize(MAIN, Vector2::new(200.0, 300.0));
        present(&mut ui);
        send(&mut ui, Event::FocusIn);
        ctrl(&mut ui, VirtualKey::End);
        present(&mut ui);
        let ((id, _), _) = ui.text_input(MAIN).unwrap();
        if restore {
            key(&mut ui, VirtualKey::Tab, false);
        }
        send(
            &mut ui,
            Event::Action {
                id,
                action: Action::RevealText(0..1),
            },
        );
        present(&mut ui);
        let before = ui.root(MAIN).find(id).unwrap().bounds;
        if restore {
            send(&mut ui, Event::FocusOut);
            ui.resize(MAIN, Vector2::zero());
        }
        ui.queue(restore);
        ui.update();
        if restore {
            ui.resolve_requests().unwrap();
            ui.resize(MAIN, Vector2::new(width, 300.0));
        }
        present(&mut ui);
        let after = ui.root(MAIN).find(id).unwrap().bounds;
        let view = ui.root(MAIN).children[0].bounds;
        let caret = ui.text_input(MAIN).unwrap().1;
        if width == 200.0 {
            assert_eq!(before.width(), after.width());
            assert!(after.height() > before.height());
            assert!(
                caret.top >= view.top && caret.bottom <= view.bottom,
                "{restore} {caret:?} {view:?}"
            );
        } else {
            assert_near(before.height(), after.height());
            assert_eq!(before.top, after.top);
            assert!(caret.top > view.bottom);
        }
    }
}

#[test]
fn rewrapping_reveals_the_focused_caret_like_winui_text_box() {
    let mut ui = notes(150.0);
    let prefix =
        "東京 e\u{301} שלום long words that wrap at some widths\r\nمرحبا 👩‍💻\n".repeat(6000);
    let text = format!("{prefix}abc東京e\u{301}👩‍💻W");
    set_value(&mut ui, &text);
    send(&mut ui, Event::FocusIn);
    present(&mut ui);
    let id = field_node(&ui).id;
    for offset in [text.len(), prefix.len() / 2] {
        if offset == text.len() {
            ctrl(&mut ui, VirtualKey::End);
        } else {
            let action = Action::SelectText(offset..offset);
            send(&mut ui, Event::Action { id, action });
        }
        for width in [300.0, 120.0, 300.0] {
            ui.resize(MAIN, Vector2::new(width, 300.0));
            present(&mut ui);
            let view = viewport(&ui);
            let caret = ui.text_input(MAIN).unwrap().1;
            assert_eq!(field(&mut ui).caret, offset);
            assert!(
                caret.top >= view.top && caret.bottom <= view.bottom,
                "{width} {caret:?} {view:?}"
            );
        }
    }

    // Scrolling away and laying out at the same width must not bring the caret back.
    let action = Action::RevealText(0..1);
    send(&mut ui, Event::Action { id, action });
    present(&mut ui);
    ui.resize(MAIN, Vector2::new(300.0, 250.0));
    present(&mut ui);
    assert_eq!(scroll_offset(&ui), 0.0);
}

#[test]
fn caret_reveals_measure_the_text_they_reach() {
    let text = skewed_text();
    let mut ui = notes(150.0);
    set_value(&mut ui, &text);
    present(&mut ui);
    assert!(field(&mut ui).measuring());

    // Moving to the end measures the rest before revealing the caret.
    ctrl(&mut ui, VirtualKey::End);
    present(&mut ui);
    assert!(!field(&mut ui).measuring());
    let caret = ui.text_input(MAIN).unwrap().1;
    let view = viewport(&ui);
    assert!(
        caret.top >= view.top && caret.bottom <= view.bottom,
        "{caret:?} {view:?}"
    );
    let height = field_node(&ui).bounds.height() - 2.0 * Metrics::STANDARD.field_padding_y;
    let expected = field(&mut ui).document().unwrap().size().y;
    assert!((height - expected).abs() <= 1.0, "{height} != {expected}");
}

#[test]
fn pasting_a_large_text_reveals_the_caret_after_it() {
    let text = skewed_text();
    let mut ui = notes(150.0);
    ui.clipboard.set(&text);
    ctrl(&mut ui, VirtualKey::Letter(b'V'));
    present(&mut ui);
    let caret = ui.text_input(MAIN).unwrap().1;
    let view = viewport(&ui);
    assert!(
        caret.top >= view.top && caret.bottom <= view.bottom,
        "{caret:?} {view:?}"
    );
}

#[test]
fn revealing_text_measures_the_text_it_reaches() {
    let text = skewed_text();
    let mut ui = notes(150.0);
    set_value(&mut ui, &text);
    present(&mut ui);
    assert!(field(&mut ui).measuring());
    let id = field_node(&ui).id;
    let len = text.len();
    send(
        &mut ui,
        Event::Action {
            id,
            action: Action::RevealText(len - 10..len - 9),
        },
    );
    present(&mut ui);
    let bounds = field_node(&ui).bounds;
    let top = bounds.top + Metrics::STANDARD.field_padding_y;
    let document = field(&mut ui).document().unwrap().clone();
    let caret = document.caret(Shown::new(len - 10), false).offset(0.0, top);
    let view = viewport(&ui);
    assert!(
        caret.top >= view.top && caret.bottom <= view.bottom,
        "{caret:?} {view:?}"
    );
}

fn whole(text: &str, width: f32) -> TextLine {
    let mut shape = Shape::line(Metrics::STANDARD.font_family, Metrics::STANDARD.font_size);
    shape.wrap = true;
    shape.width = width;
    TextSystem.shape(text, &shape, &[])
}

/// Checks a document against one DirectWrite layout of its text: lines, size, carets and hits
/// around each paragraph start, and selections across them. Tops are summed per piece rather
/// than over the whole paragraph, so they agree within the rounding of summing the lines, and
/// geometry around a paragraph start is compared relative to the line starting there.
fn assert_matches_whole(document: &Document, text: &str, width: f32) {
    let whole = whole(text, width);
    let (lines, expected) = (document.lines(), whole.lines());
    assert_eq!(lines.len(), expected.len(), "{width}");
    let summed = |a: f32, b: f32| {
        let tolerance = 0.01 + b.abs() * f32::EPSILON * lines.len() as f32;
        assert!((a - b).abs() <= tolerance, "{a} != {b}");
    };
    for (line, expected) in lines.iter().zip(&expected) {
        assert_eq!(line.range, expected.range, "{width}");
        assert_eq!(line.newline, expected.newline);
        assert_eq!(line.height, expected.height);
        summed(line.top, expected.top);
    }
    assert_near(document.size().x, whole.size().x);
    summed(document.size().y, whole.size().y);
    for paragraph in document.paragraphs().iter().skip(1) {
        let start = paragraph.start;
        let line = lines
            .iter()
            .position(|line| line.range.start == start)
            .unwrap();
        let shift = expected[line].top - lines[line].top;
        // Adjacent lines' tops differ from the whole layout's by a few units of rounding.
        let near = |a: &Rect, b: &Rect| {
            let tolerance = 0.01 + b.bottom.abs() * f32::EPSILON * 4.0;
            let pairs = [
                (a.left, b.left),
                (a.right, b.right),
                (a.top, b.top - shift),
                (a.bottom, b.bottom - shift),
            ];
            for (a, b) in pairs {
                assert!((a - b).abs() <= tolerance, "{a} != {b}");
            }
        };
        for offset in start - 2..=start + 2 {
            for trailing in [false, true] {
                near(
                    &document.caret(Shown::new(offset), trailing),
                    &whole.caret(offset, trailing),
                );
            }
        }
        let (a, b) = (
            document.range_bounds(start - 3..start + 3),
            whole.range_bounds(start - 3..start + 3),
        );
        assert_eq!(a.len(), b.len());
        a.iter().zip(&b).for_each(|(a, b)| near(a, b));
        let caret = document.caret(Shown::new(start), false);
        for x in [-5.0, 0.5, 30.0] {
            for y in [caret.top - 1.0, caret.top + 1.0] {
                let point = Vector2::new(x, y);
                let moved = Vector2::new(x, y + shift);
                let (offset, trailing) = document.hit(point);
                assert_eq!((offset.get(), trailing), whole.hit(moved), "{point:?}");
            }
        }
    }
}

fn long_prose() -> String {
    "The quick brown fox jumps over the lazy dog. ".repeat(1000)
}

#[test]
fn long_paragraphs_are_shaped_in_pieces_like_one_layout() {
    let text = long_prose();
    let document = document(None, &text, 300.0);
    let paragraphs = document.paragraphs();
    assert!(paragraphs.len() >= 8, "{}", paragraphs.len());
    for paragraph in &paragraphs {
        assert!(text[paragraph.start..].starts_with(|ch: char| ch.is_ascii_alphabetic()));
    }
    assert_matches_whole(&document, &text, 300.0);
    // A paragraph after a long one starts after its break.
    let text = text + "\nlast";
    assert_matches_whole(&self::document(None, &text, 300.0), &text, 300.0);
    // No line breaks after an opening bracket and a space, so no piece ends there.
    let text = "Brackets ( like this one ) hold words, \u{201C} quoted \u{201D} too. ".repeat(800);
    for width in [300.0, 173.0] {
        assert_matches_whole(&self::document(None, &text, width), &text, width);
    }
}

#[test]
fn edits_in_long_paragraphs_keep_the_pieces_they_do_not_reach() {
    let mut text = long_prose();
    let before = document(None, &text, 300.0);
    // A word of the same width leaves the lines where they were, so only its piece changes.
    let middle = text.len() / 2;
    let word = middle + text[middle..].find("quick").unwrap();
    text.replace_range(word..word + 5, "quack");
    let after = document(Some(&before), &text, 300.0);
    assert_matches_whole(&after, &text, 300.0);
    let old = before.paragraphs();
    let kept = (after.paragraphs().iter())
        .filter(|p| old.iter().any(|o| Rc::ptr_eq(&o.shaped, &p.shaped)))
        .count();
    assert_eq!(kept + 1, old.len());

    // Typing moves the lines after it.
    text.insert_str(middle, "and ");
    let after = document(Some(&after), &text, 300.0);
    assert_matches_whole(&after, &text, 300.0);

    // Deleting across pieces, and then most of the paragraph.
    text.replace_range(10_000..20_000, "");
    let deleted = document(Some(&after), &text, 300.0);
    assert_matches_whole(&deleted, &text, 300.0);
    text.truncate(9_000);
    let short = document(Some(&deleted), &text, 300.0);
    assert_eq!(short.paragraphs().len(), 1);
    assert_matches_whole(&short, &text, 300.0);
    // Growing back splits it again.
    text += &long_prose();
    let long = document(Some(&short), &text, 300.0);
    assert!(long.paragraphs().len() > 1);
    assert_matches_whole(&long, &text, 300.0);
}

#[test]
fn long_paragraphs_rewrap_like_one_layout() {
    let mixed = "The quick brown fox jumps over the lazy dog. 中文标点，检查换行。 \
                 five six seven eight nine ten 日本語のテキスト 😀👩‍💻 end. ";
    for text in [long_prose(), mixed.repeat(240)] {
        let mut before = document(None, &text, 300.0);
        for width in [250.0, 410.5, 120.0, 300.0] {
            let after = document(Some(&before), &text, width);
            assert!(after.paragraphs().len() > 1);
            assert_matches_whole(&after, &text, width);
            before = after;
        }
    }
}

#[test]
fn long_paragraphs_split_only_where_they_shape_alike() {
    let split = |text: &str| document(None, text, 300.0).paragraphs().len() > 1;
    // Explicit bidi controls reach across pieces.
    let mut text = long_prose();
    text.insert_str(30_000, "\u{202E}reversed\u{202C}");
    assert!(!split(&text));
    // Lines do not break after an opening bracket and spaces (UAX #14 LB14).
    // 4096 bytes in, the first space after them follows the bracket.
    let text = "( bracketed, ".repeat(2_000);
    assert!(!split(&text));
    // Nor is it shaped in pieces there: a line ending in a bracket would show it.
    let line = Shape::line(Metrics::STANDARD.font_family, Metrics::STANDARD.font_size);
    let unit = TextSystem.shape("( bracketed, ", &line, &[]).size().x;
    assert_matches_whole(&document(None, &text, unit * 1.5), &text, unit * 1.5);
    assert!(!split(&"word,".repeat(5_000)));
    assert!(split(&long_prose()));
}

#[test]
fn joining_and_splitting_long_paragraphs_matches_one_layout() {
    // Removing the break between two long paragraphs joins their pieces into one paragraph,
    // and restoring it splits them again, across resizes.
    let prose = long_prose();
    let split = format!("{prose}\r\n{prose}");
    let mut document = document(None, &split, 300.0);
    let joined = format!("{prose}{prose}");
    for (text, width) in [
        (&joined, 300.0),
        (&split, 300.0),
        (&joined, 220.0),
        (&split, 340.0),
    ] {
        document = self::document(Some(&document), text, width);
        assert_matches_whole(&document, text, width);
        let breaks = document
            .lines()
            .iter()
            .filter(|line| line.newline > 0)
            .count();
        assert_eq!(breaks, text.matches("\r\n").count());
    }
}

#[test]
fn text_added_at_either_end_of_a_long_paragraph_reshapes_the_piece_there() {
    // The end of the text ended the last piece, and its start began the first, so text added
    // there joins their words.
    let mut text = "abc ".repeat(5_000) + "x";
    let mut document = document(None, &text, 36.0);
    text += "yz";
    document = self::document(Some(&document), &text, 36.0);
    assert_matches_whole(&document, &text, 36.0);
    assert_eq!(document.lines().last().unwrap().range.start, text.len() - 3);
    text.insert(0, 'z');
    document = self::document(Some(&document), &text, 36.0);
    assert_matches_whole(&document, &text, 36.0);
    // Narrower than "zabc", which breaks within the word rather than after the "z".
    let line = Shape::line(Metrics::STANDARD.font_family, Metrics::STANDARD.font_size);
    let width = |text: &str| TextSystem.shape(text, &line, &[]).size().x;
    let narrow = (width("abc") + width("zabc")) / 2.0;
    document = self::document(Some(&document), &text, narrow);
    assert_matches_whole(&document, &text, narrow);
}

#[test]
fn paragraphs_of_many_lines_rewrap() {
    // Far from the top, a line's height is the font's even where its bounds round, so a long
    // paragraph shaped whole still wraps at another width without shaping.
    let text = "\u{5D0} ".repeat(6_000);
    let narrow = document(None, &text, 8.0);
    assert_eq!(narrow.paragraphs().len(), 1);
    assert!(narrow.lines().len() > 5_000);
    let wide = document(Some(&narrow), &text, 20.0);
    assert!(wide.rewrapped(0));
    assert_matches_whole(&wide, &text, 20.0);
}

#[test]
fn resize_keeps_paragraph_order_across_splits_and_native_layouts() {
    let prose = "abc  def ".repeat(2000);
    let text = format!("a\tb c d\r\nx\n{prose}\nword word word\nend\t1234\n");
    let mut before = document(None, &text, 31.0);
    for width in [47.0, 31.0, 12.0, 150.0] {
        let after = document(Some(&before), &text, width);
        assert_matches_fresh(&after, &text, width);
        before = after;
    }
}

#[test]
fn long_paragraphs_split_again_at_widths_where_they_can() {
    // At 47 every line after the first starts after two spaces, so the paragraph has nowhere
    // to split; at 31 it does again.
    let text = "abc  def ".repeat(2_000);
    let mut document = document(None, &text, 31.0);
    let pieces = document.paragraphs().len();
    assert!(pieces > 1);
    for (width, split) in [(47.0, false), (31.0, true)] {
        document = self::document(Some(&document), &text, width);
        assert_eq!(document.paragraphs().len() > 1, split, "{width}");
        assert_matches_whole(&document, &text, width);
    }
    assert_eq!(document.paragraphs().len(), pieces);
}

#[test]
fn right_to_left_text_is_not_shaped_in_pieces() {
    // The bracket pairs across the space before "abc", so a piece ending there would resolve
    // the opening bracket from the right-to-left text alone.
    let text = "\u{5D0}(\u{5D0}1 abc) ".repeat(1_600);
    let document = document(None, &text, 40.0);
    assert_eq!(document.paragraphs().len(), 1);
    assert_matches_whole(&document, &text, 40.0);
}

#[test]
fn wrapping_without_shaping_keeps_breaks_and_hanging_whitespace() {
    // A vertical tab or form feed ends a line, and whitespace with a break after it, such as a
    // no-break space and a space, hangs after the line rather than starting the next one.
    let cases = [
        ("abc\u{B}def ghi ", 300.0, 150.0),
        ("abc\u{C}def ghi ", 300.0, 150.0),
        ("a  a  \u{A0} abc ab ", 28.0, 40.0),
    ];
    for (unit, first, second) in cases {
        for repeat in [20, 1_500] {
            let text = unit.repeat(repeat);
            let before = document(None, &text, first);
            assert_matches_whole(&before, &text, first);
            let after = document(Some(&before), &text, second);
            assert_matches_whole(&after, &text, second);
        }
    }
}

#[test]
fn pieces_place_lines_where_their_layouts_do() {
    // Far down a long paragraph, the tops of a piece's lines are its own layout's, so carets
    // and hits agree with the lines drawn.
    let text = long_prose().repeat(20);
    let document = document(None, &text, 300.0);
    let paragraph = document.paragraphs().last().unwrap().clone();
    let lines = document.lines();
    for line in lines
        .iter()
        .filter(|line| line.range.start >= paragraph.start)
        .take(8)
    {
        assert_eq!(
            document.caret(Shown::new(line.range.start), false).top,
            line.top
        );
        let hit = document.hit(Vector2::new(5.0, line.top + 1.0));
        assert!(
            line.range.contains(&hit.0.get()),
            "{hit:?} {:?}",
            line.range
        );
    }
}

#[test]
fn editing_works_across_the_pieces_of_a_long_paragraph() {
    let mut ui = notes(200.0);
    let text = long_prose();
    set_value(&mut ui, &text);
    present(&mut ui);
    let painted = field(&mut ui).document().unwrap().clone();
    let start = painted.paragraphs()[1].start;
    ctrl(&mut ui, VirtualKey::Home);
    while field(&mut ui).caret + 30 < start {
        key(&mut ui, VirtualKey::Down, false);
    }

    // Words and whitespace on each side of the split select alone.
    let word = text[start..].find(' ').unwrap();
    let point = char_point(&mut ui, start + 1);
    press(&mut ui, point, 2, false);
    assert_eq!(field(&mut ui).selection(), start..start + word);
    let point = char_point(&mut ui, start - 1);
    press(&mut ui, point, 2, false);
    assert_eq!(field(&mut ui).selection(), start - 1..start);

    // End on the line before the split stays on that line.
    let before = char_point(&mut ui, start - 3);
    press(&mut ui, before, 1, false);
    key(&mut ui, VirtualKey::End, false);
    assert_eq!(field(&mut ui).caret, start);
    assert!(field(&mut ui).upstream);
    present(&mut ui);
    let (_, caret) = ui.text_input(MAIN).unwrap();
    assert!(
        caret.top < before.y && before.y < caret.bottom,
        "{caret:?} {before:?}"
    );
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(field(&mut ui).caret, start + 1);
    key(&mut ui, VirtualKey::Up, false);
    key(&mut ui, VirtualKey::Down, false);
    assert_eq!(field(&mut ui).caret, start + 1);

    // Deleting the space joins the words across the split.
    key(&mut ui, VirtualKey::Left, false);
    key(&mut ui, VirtualKey::Backspace, false);
    let mut expected = text.clone();
    expected.remove(start - 1);
    assert_eq!(ui.component().value, expected);
    let lines = field_lines(&mut ui);
    assert_eq!(lines.last().unwrap().range.end, expected.len());

    // A line selects the whole paragraph.
    let joined = lines
        .iter()
        .find(|line| line.range.contains(&start))
        .unwrap();
    let point = char_point(&mut ui, joined.range.start + 2);
    for clicks in 1..=3 {
        press(&mut ui, point, clicks, false);
    }
    assert_eq!(field(&mut ui).selection(), 0..expected.len());
}

#[test]
fn projections_map_offsets_across_compositions_and_masks() {
    // "ab|cd" composing "xyz" over "b" displays "axyzcd".
    let composing = Projection::Composing {
        replaced: 1..2,
        inserted: 3,
        cursor: 1,
    };
    assert_eq!(composing.show(0), Shown::new(0));
    assert_eq!(composing.show(1), Shown::new(1));
    assert_eq!(composing.show(2), Shown::new(4));
    assert_eq!(composing.show(4), Shown::new(6));
    assert_eq!(composing.caret(5), Shown::new(2));
    assert_eq!(composing.committed(Shown::new(3)), 3);
    // Displayed text covers the model text it shows, and composed text the selection it replaces.
    let covering = |start, end| composing.covering(Shown::new(start)..Shown::new(end));
    assert_eq!(covering(0, 6), 0..4);
    assert_eq!(covering(0, 1), 0..1);
    assert_eq!(covering(2, 3), 1..2);
    assert_eq!(covering(1, 4), 1..2);
    assert_eq!(covering(4, 5), 2..3);
    let inserting = Projection::Composing {
        replaced: 1..1,
        inserted: 3,
        cursor: 0,
    };
    assert_eq!(inserting.covering(Shown::new(2)..Shown::new(5)), 1..2);

    // A mask is three bytes for each character, whatever its length.
    let masked = Projection::Masked(Rope::from("a\u{e9}\u{1F600}b"));
    assert_eq!(masked.show(0), Shown::new(0));
    assert_eq!(masked.show(3), Shown::new(6));
    assert_eq!(masked.show(5), Shown::new(6));
    assert_eq!(masked.show(7), Shown::new(9));
    assert_eq!(masked.committed(Shown::new(9)), 7);
    assert_eq!(masked.committed(Shown::new(10)), 7);
    assert_eq!(masked.committed(Shown::new(12)), 8);
}
