//! Find and replace: the find bar's state and the searches, without the user interface. Each
//! message returns the editor effects that select or replace text in the document.

use super::editor::{EDITOR, Effect};
use std::collections::VecDeque;
use std::ops::Range;
use windows_ui::Rope;

pub const FIND: &str = "find";
pub const REPLACE: &str = "replace";

#[derive(Clone, Debug)]
pub enum FindMessage {
    /// Ctrl+F, or Ctrl+H with `replace`.
    Open {
        replace: bool,
    },
    Close,
    Query(String),
    Replacement(String),
    MatchCase(bool),
    Next,
    Previous,
    Replace,
    ReplaceAll,
}

#[derive(Default)]
pub struct Find {
    pub open: bool,
    /// The replace row is shown.
    pub replacing: bool,
    pub query: String,
    pub replacement: String,
    pub match_case: bool,
    /// The outcome of the last search or replacement, for the find bar.
    pub status: String,
}

impl Find {
    /// Handles a message against the document's text and the editor's selection, which the
    /// message may move.
    pub fn step(
        &mut self,
        message: FindMessage,
        text: &Rope,
        selection: &mut Range<usize>,
    ) -> Vec<Effect> {
        match message {
            FindMessage::Open { replace } => {
                self.open = true;
                self.replacing |= replace;
                self.status.clear();
                // A selection within one line is what to look for, as in Notepad.
                let selected = text.slice(clamp(text, selection.clone()));
                if !selected.is_empty() && selected.len() <= 256 && !selected.contains(['\r', '\n'])
                {
                    self.query = selected.into_owned();
                }
                vec![
                    Effect::Focus(FIND),
                    Effect::Select(FIND, 0..self.query.len()),
                ]
            }
            FindMessage::Close => {
                self.open = false;
                self.status.clear();
                vec![Effect::Focus(EDITOR)]
            }
            FindMessage::Query(query) => {
                self.query = query;
                self.status.clear();
                Vec::new()
            }
            FindMessage::Replacement(replacement) => {
                self.replacement = replacement;
                Vec::new()
            }
            FindMessage::MatchCase(match_case) => {
                self.match_case = match_case;
                self.status.clear();
                Vec::new()
            }
            FindMessage::Next => self.next(text, selection.end, selection),
            FindMessage::Previous => {
                let found = self.searcher().and_then(|searcher| {
                    searcher
                        .before(text, selection.start)
                        .or_else(|| searcher.before(text, text.len()))
                });
                self.select(found, selection)
            }
            FindMessage::Replace => {
                let Some(searcher) = self.searcher() else {
                    return Vec::new();
                };
                // The selection is replaced only if it is a match; either way the next match is
                // selected, so pressing Replace again replaces it.
                let current = clamp(text, selection.clone());
                if searcher.after(text, current.start) != Some(current.clone()) {
                    return self.next(text, selection.end, selection);
                }
                let replaced = text.replace(current.clone(), &self.replacement);
                let after = current.start + self.replacement.len();
                let mut effects = vec![Effect::Replace(vec![current], self.replacement.clone())];
                effects.extend(self.next(&replaced, after, selection));
                effects
            }
            FindMessage::ReplaceAll => {
                let Some(searcher) = self.searcher() else {
                    return Vec::new();
                };
                let ranges = searcher.all(text);
                self.status = match ranges.len() {
                    0 => format!("Cannot find \"{}\"", self.query),
                    1 => "Replaced 1 match".to_string(),
                    count => format!("Replaced {count} matches"),
                };
                if ranges.is_empty() {
                    return Vec::new();
                }
                vec![Effect::Replace(ranges, self.replacement.clone())]
            }
        }
    }

    fn searcher(&self) -> Option<Searcher> {
        Searcher::new(&self.query, self.match_case)
    }

    /// Selects the first match at or after `from`, wrapping to the start of the text.
    fn next(&mut self, text: &Rope, from: usize, selection: &mut Range<usize>) -> Vec<Effect> {
        let found = self.searcher().and_then(|searcher| {
            searcher
                .after(text, from)
                .or_else(|| searcher.after(text, 0))
        });
        self.select(found, selection)
    }

    fn select(&mut self, found: Option<Range<usize>>, selection: &mut Range<usize>) -> Vec<Effect> {
        if self.query.is_empty() {
            return Vec::new();
        }
        let Some(range) = found else {
            self.status = format!("Cannot find \"{}\"", self.query);
            return Vec::new();
        };
        self.status.clear();
        // Later messages in the same batch search from the match before the field reports it.
        *selection = range.clone();
        vec![Effect::Select(EDITOR, range)]
    }
}

/// Rounds a range down to character boundaries within the text.
fn clamp(text: &Rope, range: Range<usize>) -> Range<usize> {
    let floor = |mut offset: usize| {
        offset = offset.min(text.len());
        while !text.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    };
    let start = floor(range.start);
    start..floor(range.end).max(start)
}

/// A query compiled for Knuth-Morris-Pratt matching over characters, so the search streams
/// through the document's pieces without copying it. Without matching case, characters are
/// compared by their lowercase form where that is one character.
struct Searcher {
    query: Vec<char>,
    match_case: bool,
    /// The length of the longest proper prefix of `query[..=i]` that is also its suffix.
    failure: Vec<usize>,
}

impl Searcher {
    fn new(query: &str, match_case: bool) -> Option<Self> {
        let query: Vec<char> = query.chars().map(|ch| fold(ch, match_case)).collect();
        if query.is_empty() {
            return None;
        }
        let mut failure = vec![0; query.len()];
        let mut length = 0;
        for i in 1..query.len() {
            while length > 0 && query[i] != query[length] {
                length = failure[length - 1];
            }
            if query[i] == query[length] {
                length += 1;
            }
            failure[i] = length;
        }
        Some(Self {
            query,
            match_case,
            failure,
        })
    }

    /// Calls `found` with each match starting at or after `from`, in order and not overlapping,
    /// until it returns false.
    fn scan(&self, text: &Rope, from: usize, mut found: impl FnMut(Range<usize>) -> bool) {
        let from = clamp(text, from..from).start;
        // The offsets of the characters matched so far, to find where a match starts.
        let mut starts = VecDeque::with_capacity(self.query.len());
        let mut length = 0;
        let mut offset = from;
        for ch in text.chars(from..text.len()) {
            let folded = fold(ch, self.match_case);
            while length > 0 && folded != self.query[length] {
                let kept = self.failure[length - 1];
                starts.drain(..length - kept);
                length = kept;
            }
            if folded == self.query[length] {
                starts.push_back(offset);
                length += 1;
            }
            offset += ch.len_utf8();
            if length == self.query.len() {
                if !found(starts[0]..offset) {
                    return;
                }
                starts.clear();
                length = 0;
            }
        }
    }

    fn after(&self, text: &Rope, from: usize) -> Option<Range<usize>> {
        let mut first = None;
        self.scan(text, from, |range| {
            first = Some(range);
            false
        });
        first
    }

    /// The last match starting before `before`.
    fn before(&self, text: &Rope, before: usize) -> Option<Range<usize>> {
        let mut last = None;
        self.scan(text, 0, |range| {
            if range.start >= before {
                return false;
            }
            last = Some(range);
            true
        });
        last
    }

    fn all(&self, text: &Rope) -> Vec<Range<usize>> {
        let mut all = Vec::new();
        self.scan(text, 0, |range| {
            all.push(range);
            true
        });
        all
    }
}

fn fold(ch: char, match_case: bool) -> char {
    if match_case {
        return ch;
    }
    let mut lower = ch.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(lower), None) => lower,
        _ => ch,
    }
}

#[cfg(test)]
// Replacing one range is a common case.
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    fn find(query: &str) -> Find {
        Find {
            query: query.to_string(),
            ..Find::default()
        }
    }

    fn replaced(ranges: &[Range<usize>], text: &str) -> Effect {
        Effect::Replace(ranges.to_vec(), text.to_string())
    }

    /// A rope of several pieces, so matches cross piece boundaries.
    fn pieces(parts: &[&str]) -> Rope {
        let mut text = Rope::new();
        for part in parts {
            text = text.replace(text.len()..text.len(), part);
        }
        text
    }

    #[test]
    fn matches_cross_pieces_and_restart_after_a_partial_match() {
        let text = pieces(&["abaab", "abab", "abaab"]);
        let searcher = Searcher::new("abab", true).unwrap();
        assert_eq!(text.to_string(), "abaababababaab");
        assert_eq!(searcher.all(&text), [3..7, 7..11]);
        let searcher = Searcher::new("aab", true).unwrap();
        assert_eq!(searcher.all(&text), [2..5, 11..14]);
    }

    #[test]
    fn case_folding_is_per_character_and_offsets_are_bytes() {
        let text: Rope = "Straße STRASSE straße ÉCOLE école".into();
        let ignore = Searcher::new("straße", false).unwrap();
        assert_eq!(ignore.all(&text), [0..7, 16..23]);
        let ignore = Searcher::new("école", false).unwrap();
        assert_eq!(ignore.all(&text), [24..30, 31..37]);
        let exact = Searcher::new("École", true).unwrap();
        assert_eq!(exact.all(&text), Vec::<Range<usize>>::new());
    }

    #[test]
    fn next_and_previous_wrap_around_the_document() {
        let text: Rope = "one two one two".into();
        let mut find = find("two");
        let mut selection = 0..0;
        assert_eq!(
            find.step(FindMessage::Next, &text, &mut selection),
            [Effect::Select(EDITOR, 4..7)]
        );
        // The selection moves at once, so a second Next before the field reports moves on.
        assert_eq!(selection, 4..7);
        find.step(FindMessage::Next, &text, &mut selection);
        assert_eq!(selection, 12..15);
        find.step(FindMessage::Next, &text, &mut selection);
        assert_eq!(selection, 4..7);
        find.step(FindMessage::Previous, &text, &mut selection);
        assert_eq!(selection, 12..15);
        find.step(FindMessage::Previous, &text, &mut selection);
        assert_eq!(selection, 4..7);

        let mut find = self::find("three");
        assert!(
            find.step(FindMessage::Next, &text, &mut selection)
                .is_empty()
        );
        assert_eq!(find.status, "Cannot find \"three\"");
        assert_eq!(selection, 4..7);
    }

    #[test]
    fn replace_replaces_a_selected_match_and_selects_the_next() {
        let text: Rope = "cat cat cat".into();
        let mut find = find("cat");
        find.replacement = "dog".to_string();
        // The selection is not a match, so Replace finds one first.
        let mut selection = 1..2;
        assert_eq!(
            find.step(FindMessage::Replace, &text, &mut selection),
            [Effect::Select(EDITOR, 4..7)]
        );
        assert_eq!(
            find.step(FindMessage::Replace, &text, &mut selection),
            [replaced(&[4..7], "dog"), Effect::Select(EDITOR, 8..11),]
        );
        // The next match is found in the replaced text, past the replacement.
        let mut find = self::find("a");
        find.replacement = "aa".to_string();
        let text: Rope = "ab".into();
        let mut selection = 0..1;
        assert_eq!(
            find.step(FindMessage::Replace, &text, &mut selection),
            [replaced(&[0..1], "aa"), Effect::Select(EDITOR, 0..1),]
        );
    }

    #[test]
    fn replace_all_is_one_request_for_every_match() {
        let text: Rope = "Cat cat CAT".into();
        let mut find = find("cat");
        find.replacement = "dog".to_string();
        let mut selection = 0..0;
        assert_eq!(
            find.step(FindMessage::ReplaceAll, &text, &mut selection),
            [replaced(&[0..3, 4..7, 8..11], "dog")]
        );
        assert_eq!(find.status, "Replaced 3 matches");
        find.match_case = true;
        assert_eq!(
            find.step(FindMessage::ReplaceAll, &text, &mut selection),
            [replaced(&[4..7], "dog")]
        );
    }

    #[test]
    fn opening_takes_a_selection_within_one_line_as_the_query() {
        let text: Rope = "first line\nsecond".into();
        let mut find = Find::default();
        let mut selection = 6..10;
        assert_eq!(
            find.step(FindMessage::Open { replace: false }, &text, &mut selection),
            [Effect::Focus(FIND), Effect::Select(FIND, 0..4)]
        );
        assert_eq!(find.query, "line");
        assert!(find.open && !find.replacing);
        let mut selection = 6..13;
        find.step(FindMessage::Open { replace: true }, &text, &mut selection);
        assert_eq!(find.query, "line");
        assert!(find.replacing);
    }
}
