//! Finding text, matching case, over a rope's pieces without copying the document. Matches do
//! not overlap and are found from the start of the searched range, as [`str::match_indices`]
//! finds them, so highlighted matches and the ones Next selects are the same.

use std::ops::Range;
use windows_ui::Rope;

/// Calls `found` with each match of `query` in `range` of `text`, in order, until it returns
/// false. `range` is on character boundaries.
pub fn matches(
    text: &Rope,
    range: Range<usize>,
    query: &str,
    mut found: impl FnMut(Range<usize>) -> bool,
) {
    if query.is_empty() {
        return;
    }
    // The end of the previous chunk, which a match crossing into this chunk starts in.
    let mut carry = String::new();
    let mut at = range.start;
    // Where the next match may start, after the last one.
    let mut next = range.start;
    for chunk in text.chunks_in(range) {
        if !carry.is_empty() {
            let base = at - carry.len();
            let mut take = (query.len() - 1).min(chunk.len());
            while !chunk.is_char_boundary(take) {
                take += 1;
            }
            let tail = carry.len();
            carry.push_str(&chunk[..take]);
            for (start, _) in carry.match_indices(query) {
                if start >= tail {
                    break;
                }
                next = base + start + query.len();
                if !found(base + start..next) {
                    return;
                }
            }
            carry.truncate(tail);
        }
        let mut skip = next.saturating_sub(at).min(chunk.len());
        while !chunk.is_char_boundary(skip) {
            skip += 1;
        }
        for (start, _) in chunk[skip..].match_indices(query) {
            let start = at + skip + start;
            next = start + query.len();
            if !found(start..next) {
                return;
            }
        }
        // Keep the bytes a match could start in and not finish, after the last match.
        let end = at + chunk.len();
        let keep = end
            .saturating_sub(query.len() - 1)
            .max(next)
            .max(at - carry.len());
        if keep >= at {
            let mut keep = (keep - at).min(chunk.len());
            while !chunk.is_char_boundary(keep) {
                keep += 1;
            }
            carry.clear();
            carry.push_str(&chunk[keep..]);
        } else {
            let mut keep = keep - (at - carry.len());
            while !carry.is_char_boundary(keep) {
                keep += 1;
            }
            carry.drain(..keep);
            carry.push_str(chunk);
        }
        at = end;
    }
}

/// The first match at or after `from`, wrapping to the start of the text. With no match, this
/// reads the text twice.
pub fn next(text: &Rope, query: &str, from: usize) -> Option<Range<usize>> {
    first(text, floor(text, from), query).or_else(|| first(text, 0, query))
}

/// The last match starting before `before`, wrapping to the end of the text. This reads the
/// whole text, as matches are found forward from its start.
pub fn previous(text: &Rope, query: &str, before: usize) -> Option<Range<usize>> {
    let mut last = None;
    let mut wrapped = None;
    matches(text, 0..text.len(), query, |found| {
        if found.start < before {
            last = Some(found);
        } else {
            wrapped = Some(found);
        }
        true
    });
    last.or(wrapped)
}

/// Every match, in order.
pub fn all(text: &Rope, query: &str) -> Vec<Range<usize>> {
    let mut all = Vec::new();
    matches(text, 0..text.len(), query, |found| {
        all.push(found);
        true
    });
    all
}

fn first(text: &Rope, from: usize, query: &str) -> Option<Range<usize>> {
    let mut first = None;
    matches(text, from..text.len(), query, |found| {
        first = Some(found);
        false
    });
    first
}

/// Rounds an offset down to a character boundary within the text.
pub fn floor(text: &Rope, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &Rope, range: Range<usize>, query: &str) -> Vec<Range<usize>> {
        let mut all = Vec::new();
        matches(text, range, query, |found| {
            all.push(found);
            true
        });
        all
    }

    fn expected(text: &str, range: Range<usize>, query: &str) -> Vec<Range<usize>> {
        text[range.clone()]
            .match_indices(query)
            .map(|(start, _)| range.start + start..range.start + start + query.len())
            .collect()
    }

    /// About 30 KB over a small alphabet with a two-byte character, so the rope splits it into
    /// pieces and short queries match across every piece boundary.
    fn generated() -> String {
        let mut seed = 7u32;
        (0..24_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                ['a', 'a', 'b', 'é'][(seed >> 16) as usize % 4]
            })
            .collect()
    }

    #[test]
    fn matches_cross_pieces_as_one_string_finds_them() {
        let string = generated();
        let text: Rope = string.as_str().into();
        let boundaries: Vec<usize> = text
            .chunks()
            .scan(0, |end, chunk| {
                *end += chunk.len();
                Some(*end)
            })
            .collect();
        assert!(boundaries.len() > 3);
        // A query longer than a piece spans three of them.
        let long = &string[floor(&text, 3000)..floor(&text, 9000)];
        for query in [
            "a", "aa", "ab", "aab", "abaa", "éé", "aé", "éab", "aaaa", long,
        ] {
            let mut starts = vec![0];
            for &boundary in &boundaries {
                starts.extend(boundary.saturating_sub(6)..boundary + 6);
            }
            for start in starts {
                let range = floor(&text, start)..string.len();
                assert_eq!(
                    found(&text, range.clone(), query),
                    expected(&string, range.clone(), query),
                    "{} from {}",
                    query.len(),
                    range.start
                );
            }
        }
    }
    #[test]
    fn next_and_previous_wrap_around_the_text() {
        let text: Rope = "one two one two".into();
        assert_eq!(next(&text, "two", 0), Some(4..7));
        assert_eq!(next(&text, "two", 7), Some(12..15));
        assert_eq!(next(&text, "two", 13), Some(4..7));
        assert_eq!(previous(&text, "two", 12), Some(4..7));
        assert_eq!(previous(&text, "two", 4), Some(12..15));
        assert_eq!(next(&text, "three", 0), None);
        assert_eq!(previous(&text, "", 4), None);
        assert_eq!(all(&text, "o"), [0..1, 6..7, 8..9, 14..15]);
    }
}
