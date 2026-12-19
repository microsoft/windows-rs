//! Runs for the painted range, lexed from the nearest saved line state.

use crate::lex::{State, Token, lex};
use std::cell::RefCell;
use std::ops::Range;
use windows_ui::{Color, Rope, TextRun};

/// How far apart, in bytes, the saved line states are.
const SPACING: usize = 16 * 1024;

/// Line states saved as painting asks for later ranges, so a range is lexed from a nearby line
/// rather than from the start of the text. The first state is the start of the text.
#[derive(Default)]
pub struct Highlighter {
    saved: RefCell<Vec<(usize, State)>>,
}

impl Highlighter {
    /// Drops the states after the first byte where `old` and `new` differ: a line's state depends
    /// only on the text before it.
    pub fn edit(&self, old: &Rope, new: &Rope) {
        let same = common_prefix(old, new);
        self.saved
            .borrow_mut()
            .retain(|&(offset, _)| offset <= same);
    }

    /// The runs for `range` of `text`: syntax colors, then a background on each match of `find`.
    pub fn runs(&self, text: &Rope, range: Range<usize>, find: &str) -> Vec<TextRun> {
        let (from, state) = self.state_before(text, range.start);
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
            for (start, found) in slice.match_indices(find) {
                let start = start + from;
                if start + found.len() > range.start && start < range.end {
                    runs.push(
                        TextRun::new(start..start + found.len())
                            .background(Color::CautionBackground),
                    );
                }
            }
        }
        runs
    }

    /// The last saved line state at or before `offset`, saving states every [`SPACING`] bytes up
    /// to it first.
    fn state_before(&self, text: &Rope, offset: usize) -> (usize, State) {
        let mut saved = self.saved.borrow_mut();
        if saved.is_empty() {
            saved.push((0, State::Code));
        }
        loop {
            let &(last, state) = saved.last().unwrap();
            if last + SPACING > offset || last >= text.len() {
                break;
            }
            let mut window = SPACING;
            let next = loop {
                let end = char_floor(text, (last + window).min(text.len()));
                let mut line = None;
                let slice = text.slice(last..end);
                lex(
                    &slice,
                    state,
                    |_, _| {},
                    |start, state| line = Some((start, state)),
                );
                match line {
                    Some((start, state)) if start > 0 => break Some((last + start, state)),
                    _ if end == text.len() => break None,
                    _ => window *= 2,
                }
            };
            match next {
                Some(next) => saved.push(next),
                None => break,
            }
        }
        let index = saved.partition_point(|&(start, _)| start <= offset);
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

fn char_floor(text: &Rope, mut offset: usize) -> usize {
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

/// The length of the longest common prefix of two texts, in bytes. Chunks that are the same
/// memory, as unchanged pieces of an edited rope are, compare without reading them.
fn common_prefix(a: &Rope, b: &Rope) -> usize {
    let mut a = a.chunks();
    let mut b = b.chunks();
    let (mut x, mut y) = (a.next().unwrap_or(""), b.next().unwrap_or(""));
    let mut same = 0;
    loop {
        if x.is_empty() {
            match a.next() {
                Some(next) => x = next,
                None => return same,
            }
            continue;
        }
        if y.is_empty() {
            match b.next() {
                Some(next) => y = next,
                None => return same,
            }
            continue;
        }
        let n = x.len().min(y.len());
        let equal = if x.as_ptr() == y.as_ptr() {
            n
        } else {
            x.as_bytes()[..n]
                .iter()
                .zip(&y.as_bytes()[..n])
                .take_while(|(a, b)| a == b)
                .count()
        };
        same += equal;
        if equal < n {
            return same;
        }
        (x, y) = (&x[n..], &y[n..]);
    }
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
        assert!(kept.iter().all(|&(offset, _)| offset <= 300_000));

        let end = new.len();
        let runs = highlighter.runs(&new, end - 100..end, "");
        assert_eq!(runs, fresh(&new, end - 100..end));
        assert!(
            runs.iter()
                .all(|run| run.color == Some(Color::TextSecondary))
        );
    }

    #[test]
    fn common_prefixes_cross_chunks() {
        let a = text(&source(5_000));
        let b = a.replace(70_000..70_001, "\u{1}");
        assert_eq!(common_prefix(&a, &b), 70_000);
        assert_eq!(common_prefix(&a, &a.clone()), a.len());
        let c = a.replace(a.len()..a.len(), "x");
        assert_eq!(common_prefix(&a, &c), a.len());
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
}
