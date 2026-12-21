//! Runs for the painted range, lexed from the nearest saved line state.

use crate::find::{floor as char_floor, matches};
use crate::lex::{State, Token, lex};
use std::cell::RefCell;
use std::ops::Range;
use windows_ui::{Color, Rope, TextRun};

/// How far apart, in bytes, the saved line states are.
const SPACING: usize = 16 * 1024;

/// The start of a line: its offset, the state it starts in, and its index from zero.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Saved {
    offset: usize,
    state: State,
    line: usize,
}

/// Line states saved as painting asks for later ranges, so a range is lexed from a nearby line
/// rather than from the start of the text. The first state is the start of the text.
#[derive(Default)]
pub struct Highlighter {
    saved: RefCell<Vec<Saved>>,
}

impl Highlighter {
    /// Drops the states after the first byte where `old` and `new` differ: a line's state and
    /// index depend only on the text before it.
    pub fn edit(&self, old: &Rope, new: &Rope) {
        let same = old.common_prefix(new);
        self.saved.borrow_mut().retain(|saved| saved.offset <= same);
    }

    /// The line and column of `offset`, counting from one, with columns in characters. Counts
    /// from the nearest saved line, as painting the caret's line saves one near it.
    pub fn position(&self, text: &Rope, offset: usize) -> (usize, usize) {
        let offset = char_floor(text, offset.min(text.len()));
        let Saved {
            offset: from, line, ..
        } = self.state_before(text, offset);
        let (mut line, mut column) = (line + 1, 1);
        for chunk in text.chunks_in(from..offset) {
            match chunk.rfind('\n') {
                Some(last) => {
                    line += chunk.bytes().filter(|&byte| byte == b'\n').count();
                    column = chunk[last + 1..].chars().count() + 1;
                }
                None => column += chunk.chars().count(),
            }
        }
        (line, column)
    }

    /// The runs for `range` of `text`: syntax colors, then a background on each match of `find`.
    pub fn runs(&self, text: &Rope, range: Range<usize>, find: &str) -> Vec<TextRun> {
        let Saved {
            offset: from,
            state,
            ..
        } = self.state_before(text, range.start);
        let end = line_end(text, range.end);
        let slice = text.slice(from..end);
        let mut runs = Vec::new();
        lex(
            &slice,
            state,
            |token, kind| {
                let token = token.start + from..token.end + from;
                if token.end > range.start && token.start < range.end {
                    runs.push(TextRun::new(token).color(color(kind)));
                }
            },
            |_, _| {},
        );
        if !find.is_empty() {
            matches(text, from..end, find, |found| {
                let more = found.start < range.end;
                if found.end > range.start && more {
                    runs.push(TextRun::new(found).background(Color::CautionBackground));
                }
                more
            });
        }
        runs
    }

    /// The last saved line at or before `offset`, saving lines every [`SPACING`] bytes up to it
    /// first.
    fn state_before(&self, text: &Rope, offset: usize) -> Saved {
        let mut saved = self.saved.borrow_mut();
        if saved.is_empty() {
            saved.push(Saved {
                offset: 0,
                state: State::Code,
                line: 0,
            });
        }
        loop {
            let last = *saved.last().unwrap();
            if last.offset + SPACING > offset || last.offset >= text.len() {
                break;
            }
            let mut window = SPACING;
            let next = loop {
                let end = char_floor(text, (last.offset + window).min(text.len()));
                let mut line = None;
                let slice = text.slice(last.offset..end);
                lex(
                    &slice,
                    last.state,
                    |_, _| {},
                    |start, state| line = Some((start, state)),
                );
                match line {
                    Some((start, state)) if start > 0 => {
                        let lines = slice.as_bytes()[..start]
                            .iter()
                            .filter(|&&byte| byte == b'\n')
                            .count();
                        break Some(Saved {
                            offset: last.offset + start,
                            state,
                            line: last.line + lines,
                        });
                    }
                    _ if end == text.len() => break None,
                    _ => window *= 2,
                }
            };
            match next {
                Some(next) => saved.push(next),
                None => break,
            }
        }
        let index = saved.partition_point(|saved| saved.offset <= offset);
        saved[index - 1]
    }
}

fn color(token: Token) -> Color {
    match token {
        Token::Keyword => Color::AccentText,
        Token::Type => Color::Success,
        Token::Macro | Token::Lifetime => Color::Caution,
        Token::String => Color::Critical,
        Token::Number => Color::Attention,
        Token::Comment | Token::Attribute => Color::TextSecondary,
    }
}

/// The end of the line holding `offset`, after its newline, so a token is not cut at a range
/// end that falls inside a line.
fn line_end(text: &Rope, offset: usize) -> usize {
    let mut at = offset;
    for chunk in text.chunks_in(offset..text.len()) {
        if let Some(newline) = chunk.find('\n') {
            return at + newline + 1;
        }
        at += chunk.len();
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(source: &str) -> Rope {
        source.into()
    }

    /// A Rust-like text with block comments and raw strings that span lines.
    fn source(lines: usize) -> String {
        let mut text = String::new();
        for line in 0..lines {
            match line % 7 {
                0 => text.push_str("/* a comment\n"),
                1 => text.push_str("   that ends */ fn f() {}\n"),
                2 => text.push_str("let s = r#\"raw\n"),
                3 => text.push_str("\"# ; // done\n"),
                _ => text.push_str(&format!("    let x{line}: Vec<u8> = vec![{line}];\n")),
            }
        }
        text
    }

    fn fresh(text: &Rope, range: Range<usize>) -> Vec<TextRun> {
        Highlighter::default().runs(text, range, "")
    }

    #[test]
    fn runs_from_saved_states_match_a_fresh_lex() {
        let text = text(&source(20_000));
        let highlighter = Highlighter::default();
        let end = text.len();
        for range in [end - 300..end - 100, 1000..1200, 400_000..400_200] {
            let range = char_floor(&text, range.start)..char_floor(&text, range.end);
            let runs = highlighter.runs(&text, range.clone(), "");
            assert!(!runs.is_empty());
            assert!(
                runs.iter()
                    .all(|run| run.range.end > range.start && run.range.start < range.end)
            );
            assert_eq!(runs, fresh(&text, range));
        }
        assert!(highlighter.saved.borrow().len() > 20);
    }

    #[test]
    fn an_edit_drops_only_the_states_after_it() {
        let old = text(&source(20_000));
        let highlighter = Highlighter::default();
        let end = old.len();
        highlighter.runs(&old, end - 100..end, "");
        let saved = highlighter.saved.borrow().len();

        // Opening a block comment early changes the state of every later line.
        let new = old.replace(300_000..300_000, "/*");
        highlighter.edit(&old, &new);
        let kept = highlighter.saved.borrow().clone();
        assert!(kept.len() < saved && kept.len() > 1);
        assert!(kept.iter().all(|saved| saved.offset <= 300_000));

        let end = new.len();
        let runs = highlighter.runs(&new, end - 100..end, "");
        assert_eq!(runs, fresh(&new, end - 100..end));
        assert!(
            runs.iter()
                .all(|run| run.color == Some(Color::TextSecondary))
        );
    }

    #[test]
    fn matches_are_highlighted_across_the_range_start() {
        let text = text("let needle = needle;\n");
        let runs = Highlighter::default().runs(&text, 6..20, "needle");
        let found: Vec<_> = runs
            .iter()
            .filter(|run| run.background.is_some())
            .map(|run| run.range.clone())
            .collect();
        assert_eq!(found, [4..10, 13..19]);
    }

    /// The line and column by counting from the start of the text.
    fn counted(text: &str, offset: usize) -> (usize, usize) {
        let before = &text[..offset];
        let line_start = before.rfind('\n').map_or(0, |at| at + 1);
        (
            before.matches('\n').count() + 1,
            before[line_start..].chars().count() + 1,
        )
    }

    #[test]
    fn positions_count_from_saved_lines_across_edits() {
        let mut source = source(20_000);
        source.insert_str(1000, "é\u{1F600}");
        let old = text(&source);
        let highlighter = Highlighter::default();
        let end = old.len();
        highlighter.runs(&old, end - 100..end, "");
        assert!(highlighter.saved.borrow().len() > 20);
        for offset in [0, 1003, 1004, 1005, 200_000, 400_123, end - 1, end] {
            let offset = char_floor(&old, offset);
            assert_eq!(highlighter.position(&old, offset), counted(&source, offset));
        }

        // Removing a line in the middle keeps the lines saved before it and moves every later
        // line up.
        let start = source[300_000..].find('\n').unwrap() + 300_001;
        let cut = start..source[start..].find('\n').unwrap() + start + 1;
        let new = old.replace(cut.clone(), "");
        highlighter.edit(&old, &new);
        let kept = highlighter.saved.borrow().len();
        assert!(kept > 10 && kept < 30);
        source.replace_range(cut, "");
        let end = new.len();
        for offset in [end - 1, 400_000, 300_000, 5] {
            let offset = char_floor(&new, offset);
            assert_eq!(highlighter.position(&new, offset), counted(&source, offset));
        }
    }
}
