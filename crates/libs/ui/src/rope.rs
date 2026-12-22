use crate::backend::reading_order;
use std::borrow::Cow;
use std::fmt;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

/// The size a rope splits its text into.
const PIECE: usize = 4096;

/// How many bytes of text around an offset grapheme segmentation reads, at least, before it
/// stops at a break that does not depend on the text beyond it.
const CLUSTER_CONTEXT: usize = 64;

/// An immutable text that an edit copies only near the edit, the value of a text field.
///
/// Its text is held in pieces of a few kilobytes that edited ropes share, so an edit to a large
/// document costs about the size of a piece, and comparing two ropes made from one another skips
/// the pieces they share. Clones share the text, and it can be sent to another thread, such as
/// to save it in the background. Offsets are UTF-8 byte offsets.
///
/// Fields keep this one storage type for every text: a text under 8 KB is one piece, so a field
/// whose model is a `String` pays only at its boundary.
#[derive(Clone, Default)]
pub struct Rope(Arc<Vec<Piece>>);

#[derive(Clone)]
struct Piece {
    start: usize,
    text: Arc<str>,
    direction: OnceLock<Option<bool>>,
}

impl Piece {
    fn end(&self) -> usize {
        self.start + self.text.len()
    }

    fn direction(&self) -> Option<bool> {
        *self
            .direction
            .get_or_init(|| self.text.chars().find_map(reading_order))
    }
}

/// Appends `text` placed at `start` to `pieces`, in pieces of about [`PIECE`] bytes.
fn split(mut text: &str, mut start: usize, pieces: &mut Vec<Piece>) {
    while !text.is_empty() {
        let mut end = if text.len() < PIECE * 2 {
            text.len()
        } else {
            PIECE
        };
        while !text.is_char_boundary(end) {
            end += 1;
        }
        pieces.push(Piece {
            start,
            text: text[..end].into(),
            direction: OnceLock::new(),
        });
        start += end;
        text = &text[end..];
    }
}

/// Builds the pieces of an edited rope, sharing whole pieces of the original and gathering
/// edited text until it can be split into pieces of about [`PIECE`] bytes.
#[derive(Default)]
struct Builder {
    pieces: Vec<Piece>,
    text: String,
}

impl Builder {
    fn push(&mut self, text: &str) {
        self.text.push_str(text);
        if self.text.len() >= PIECE * 2 {
            self.flush();
        }
    }

    fn flush(&mut self) {
        let start = self.pieces.last().map_or(0, Piece::end);
        split(&self.text, start, &mut self.pieces);
        self.text.clear();
    }

    /// Appends the text of `range` in `rope`, sharing the pieces it holds whole unless they or
    /// the edited text before them are small enough to join.
    fn copy(&mut self, rope: &Rope, range: Range<usize>) {
        for piece in rope.pieces_in(range.clone()) {
            let whole = range.start <= piece.start && piece.end() <= range.end;
            let joins = |len: usize| len > 0 && len < PIECE / 2;
            if whole && !joins(piece.text.len()) && !joins(self.text.len()) {
                self.flush();
                let start = self.pieces.last().map_or(0, Piece::end);
                self.pieces.push(Piece {
                    start,
                    ..piece.clone()
                });
            } else {
                let start = range.start.max(piece.start) - piece.start;
                let end = range.end.min(piece.end()) - piece.start;
                self.push(&piece.text[start..end]);
            }
        }
    }
}

impl Rope {
    /// Cache the direction per piece so edits after a long prefix of numbers or whitespace
    /// need not scan the prefix again.
    pub(crate) fn reading_order(&self) -> Option<bool> {
        self.0.iter().find_map(Piece::direction)
    }

    /// An empty rope.
    pub fn new() -> Self {
        Self::default()
    }

    /// The length in bytes.
    pub fn len(&self) -> usize {
        self.0.last().map_or(0, Piece::end)
    }

    /// Whether the rope holds no text.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether two ropes hold the same text without comparing it.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// The index of the piece holding `offset`, or the last piece at the end.
    fn at(&self, offset: usize) -> usize {
        self.0
            .partition_point(|piece| piece.start <= offset)
            .saturating_sub(1)
    }

    /// The text in pieces, in order.
    pub fn chunks(&self) -> impl DoubleEndedIterator<Item = &str> + Clone {
        self.chunks_in(0..self.len())
    }

    /// The text of a range in pieces, in order.
    pub fn chunks_in(&self, range: Range<usize>) -> impl DoubleEndedIterator<Item = &str> + Clone {
        assert!(range.start <= range.end && range.end <= self.len());
        self.pieces_in(range.clone()).iter().map(move |piece| {
            let start = range.start.max(piece.start) - piece.start;
            let end = range.end.min(piece.end()) - piece.start;
            &piece.text[start..end]
        })
    }

    /// The pieces holding a nonempty range, or none.
    fn pieces_in(&self, range: Range<usize>) -> &[Piece] {
        if range.is_empty() {
            &self.0[..0]
        } else {
            &self.0[self.at(range.start)..=self.at(range.end - 1)]
        }
    }

    /// The text of a range, borrowed when one piece holds it.
    pub fn slice(&self, range: Range<usize>) -> Cow<'_, str> {
        let mut chunks = self.chunks_in(range);
        match (chunks.next(), chunks.clone().next()) {
            (None, _) => Cow::Borrowed(""),
            (Some(only), None) => Cow::Borrowed(only),
            (Some(first), Some(_)) => {
                let mut text = first.to_string();
                text.extend(chunks);
                Cow::Owned(text)
            }
        }
    }

    /// The characters of a range.
    pub fn chars(&self, range: Range<usize>) -> impl DoubleEndedIterator<Item = char> + '_ {
        self.chunks_in(range).flat_map(str::chars)
    }

    /// The characters of a range with their offsets.
    pub(crate) fn char_indices(
        &self,
        range: Range<usize>,
    ) -> impl DoubleEndedIterator<Item = (usize, char)> + '_ {
        let start = range.start;
        let pieces = self.pieces_in(range.clone());
        pieces.iter().flat_map(move |piece| {
            let from = start.max(piece.start) - piece.start;
            let to = range.end.min(piece.end()) - piece.start;
            let base = piece.start + from;
            piece.text[from..to]
                .char_indices()
                .map(move |(index, ch)| (base + index, ch))
        })
    }

    /// The character ending at `offset`.
    pub(crate) fn char_before(&self, offset: usize) -> Option<char> {
        self.chars(0..offset).next_back()
    }

    /// The character starting at `offset`.
    pub(crate) fn char_after(&self, offset: usize) -> Option<char> {
        self.chars(offset..self.len()).next()
    }

    /// The grapheme cluster boundaries around the character at `offset`, the units the caret
    /// moves over and assistive technology reads as characters. Clusters always break after a
    /// line feed and between two ASCII characters other than CR LF, so the boundaries between
    /// two such breaks do not depend on text outside them. The breaks used are the first beyond
    /// [`CLUSTER_CONTEXT`] bytes on each side, or the paragraph's ends, so a query costs
    /// O(context) in text with ASCII and O(paragraph) only in long runs without it.
    pub(crate) fn graphemes(&self, offset: usize) -> Vec<usize> {
        let ascii = |before: char, at: char| {
            before.is_ascii() && at.is_ascii() && (before, at) != ('\r', '\n')
        };
        let mut start = 0;
        let mut at = self.char_after(offset);
        for (index, before) in self.char_indices(0..offset).rev() {
            let boundary = index + before.len_utf8();
            if before == '\n'
                || offset - boundary > CLUSTER_CONTEXT && at.is_some_and(|at| ascii(before, at))
            {
                start = boundary;
                break;
            }
            at = Some(before);
        }
        let mut end = self.len();
        let mut chars = self.char_indices(offset..self.len());
        let mut before = chars.next().map(|(_, ch)| ch);
        for (index, at) in chars {
            if before.is_some_and(|before| {
                before == '\n' || index - offset > CLUSTER_CONTEXT && ascii(before, at)
            }) {
                end = index;
                break;
            }
            before = Some(at);
        }
        let boundaries = crate::backend::graphemes(&self.slice(start..end));
        boundaries
            .into_iter()
            .map(|offset| start + offset)
            .collect()
    }

    /// Whether `offset` is the start or end of a character, as for [`str::is_char_boundary`].
    pub fn is_char_boundary(&self, offset: usize) -> bool {
        if offset == 0 || offset >= self.len() {
            return offset <= self.len();
        }
        let piece = &self.0[self.at(offset)];
        piece.text.is_char_boundary(offset - piece.start)
    }

    /// The offset of the first character at or after `start` that matches.
    pub(crate) fn find(&self, start: usize, matches: impl Fn(char) -> bool) -> Option<usize> {
        let mut offset = start;
        for chunk in self.chunks_in(start..self.len()) {
            if let Some(index) = chunk.find(&matches) {
                return Some(offset + index);
            }
            offset += chunk.len();
        }
        None
    }

    /// The offset of the last character before `end` that matches.
    pub(crate) fn rfind(&self, end: usize, matches: impl Fn(char) -> bool) -> Option<usize> {
        let mut offset = end;
        for chunk in self.chunks_in(0..end).rev() {
            offset -= chunk.len();
            if let Some(index) = chunk.rfind(&matches) {
                return Some(offset + index);
            }
        }
        None
    }

    /// The rope with `range` replaced by `text`. Only the pieces holding the range are copied.
    pub fn replace(&self, range: Range<usize>, text: &str) -> Self {
        let pieces = &self.0;
        assert!(range.start <= range.end && range.end <= self.len());
        assert!(self.is_char_boundary(range.start) && self.is_char_boundary(range.end));
        // An insertion at the end of a piece extends it.
        let first = pieces.partition_point(|piece| piece.end() < range.start);
        let mut last = pieces
            .partition_point(|piece| piece.start < range.end)
            .max(first + 1)
            .min(pieces.len());
        let mut middle = String::new();
        let start = pieces.get(first).map_or(0, |piece| piece.start);
        if let Some(piece) = pieces.get(first) {
            middle.push_str(&piece.text[..range.start - piece.start]);
        }
        middle.push_str(text);
        if last > first {
            let piece = &pieces[last - 1];
            middle.push_str(&piece.text[range.end.max(piece.start) - piece.start..]);
        }
        // A small piece joins the next one.
        if middle.len() < PIECE / 2
            && let Some(next) = pieces.get(last)
        {
            middle.push_str(&next.text);
            last += 1;
        }
        let shift = text.len() as isize - range.len() as isize;
        let mut edited = Vec::with_capacity(pieces.len() + 2);
        edited.extend(pieces[..first].iter().cloned());
        split(&middle, start, &mut edited);
        edited.extend(pieces[last..].iter().map(|piece| Piece {
            start: piece.start.wrapping_add_signed(shift),
            ..piece.clone()
        }));
        Self(Arc::new(edited))
    }

    /// The rope with each range replaced by its text, in one pass: the ranges are in order, do
    /// not overlap, and are offsets in this rope. Pieces between the ranges are shared, so many
    /// edits cost about the length of the rope rather than a copy of its pieces per edit.
    pub(crate) fn edit<'a>(
        &self,
        edits: impl IntoIterator<Item = (Range<usize>, &'a str)>,
    ) -> Self {
        let mut builder = Builder::default();
        let mut at = 0;
        for (range, text) in edits {
            assert!(at <= range.start && range.start <= range.end && range.end <= self.len());
            assert!(self.is_char_boundary(range.start) && self.is_char_boundary(range.end));
            builder.copy(self, at..range.start);
            builder.push(text);
            at = range.end;
        }
        builder.copy(self, at..self.len());
        builder.flush();
        Self(Arc::new(builder.pieces))
    }

    /// The length in bytes of the longest common prefix of two ropes, such as where an edit
    /// starts. Pieces the ropes share, as a rope and its edited copy share their unchanged text,
    /// compare without reading them. The length can fall inside a character whose first bytes
    /// match.
    pub fn common_prefix(&self, other: &Self) -> usize {
        let len = self.len().min(other.len());
        let (mut i, mut j, mut offset) = (0, 0, 0);
        while offset < len {
            let (a, b) = (&self.0[i], &other.0[j]);
            if a.start == offset && b.start == offset && Arc::ptr_eq(&a.text, &b.text) {
                offset += a.text.len();
                (i, j) = (i + 1, j + 1);
                continue;
            }
            let common = common_prefix(
                &a.text.as_bytes()[offset - a.start..],
                &b.text.as_bytes()[offset - b.start..],
            );
            offset += common;
            if offset < a.end().min(b.end()) {
                break;
            }
            i += usize::from(offset == a.end());
            j += usize::from(offset == b.end());
        }
        offset.min(len)
    }

    /// The length of the longest common suffix of two ropes, skipping the pieces they share.
    pub(crate) fn common_suffix(&self, other: &Self) -> usize {
        let len = self.len().min(other.len());
        let (mut i, mut j, mut suffix) = (self.0.len(), other.0.len(), 0);
        while suffix < len {
            let (a_end, b_end) = (self.len() - suffix, other.len() - suffix);
            let (a, b) = (&self.0[i - 1], &other.0[j - 1]);
            if a.end() == a_end && b.end() == b_end && Arc::ptr_eq(&a.text, &b.text) {
                suffix += a.text.len();
                (i, j) = (i - 1, j - 1);
                continue;
            }
            let common = common_suffix(
                &a.text.as_bytes()[..a_end - a.start],
                &b.text.as_bytes()[..b_end - b.start],
            );
            suffix += common;
            let (a_end, b_end) = (a_end - common, b_end - common);
            if a_end > a.start && b_end > b.start {
                break;
            }
            i -= usize::from(a_end == a.start);
            j -= usize::from(b_end == b.start);
        }
        suffix.min(len)
    }

    /// The length of each piece.
    #[cfg(test)]
    pub fn piece_lens(&self) -> Vec<usize> {
        self.0.iter().map(|piece| piece.text.len()).collect()
    }

    /// How many of this rope's pieces `other` holds without copying.
    #[cfg(test)]
    pub fn shared_pieces(&self, other: &Self) -> usize {
        let shared = |piece: &Piece| other.0.iter().any(|o| Arc::ptr_eq(&o.text, &piece.text));
        self.0.iter().filter(|piece| shared(piece)).count()
    }
}

impl From<&str> for Rope {
    fn from(text: &str) -> Self {
        let mut pieces = Vec::with_capacity(text.len() / PIECE + 1);
        split(text, 0, &mut pieces);
        Self(Arc::new(pieces))
    }
}

impl From<String> for Rope {
    fn from(text: String) -> Self {
        text.as_str().into()
    }
}

impl From<&String> for Rope {
    fn from(text: &String) -> Self {
        text.as_str().into()
    }
}

impl From<&Rope> for String {
    fn from(text: &Rope) -> Self {
        let mut string = Self::with_capacity(text.len());
        string.extend(text.chunks());
        string
    }
}

impl From<Rope> for String {
    fn from(text: Rope) -> Self {
        Self::from(&text)
    }
}

impl PartialEq for Rope {
    fn eq(&self, other: &Self) -> bool {
        self.ptr_eq(other) || self.len() == other.len() && self.common_prefix(other) == self.len()
    }
}

impl Eq for Rope {}

impl PartialEq<str> for Rope {
    fn eq(&self, other: &str) -> bool {
        self.len() == other.len() && {
            let mut rest = other.as_bytes();
            self.chunks().all(|chunk| {
                let (head, tail) = rest.split_at(chunk.len());
                rest = tail;
                head == chunk.as_bytes()
            })
        }
    }
}

impl PartialEq<&str> for Rope {
    fn eq(&self, other: &&str) -> bool {
        *self == **other
    }
}

impl PartialEq<String> for Rope {
    fn eq(&self, other: &String) -> bool {
        *self == **other
    }
}

impl fmt::Debug for Rope {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(&String::from(self), f)
    }
}

impl fmt::Display for Rope {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.chunks().try_for_each(|chunk| f.write_str(chunk))
    }
}

/// Bytes compared at a time, so long common runs compare with `memcmp`.
const CHUNK: usize = 256;

/// The length of the longest common prefix of `a` and `b`.
pub(crate) fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    let len = a.len().min(b.len());
    let mut n = 0;
    while n + CHUNK <= len && a[n..n + CHUNK] == b[n..n + CHUNK] {
        n += CHUNK;
    }
    n + a[n..]
        .iter()
        .zip(&b[n..])
        .take_while(|(a, b)| a == b)
        .count()
}

/// The length of the longest common suffix of `a` and `b`.
pub(crate) fn common_suffix(a: &[u8], b: &[u8]) -> usize {
    let len = a.len().min(b.len());
    let (a_end, b_end) = (a.len(), b.len());
    let mut n = 0;
    while n + CHUNK <= len && a[a_end - n - CHUNK..a_end - n] == b[b_end - n - CHUNK..b_end - n] {
        n += CHUNK;
    }
    let (a, b) = (&a[..a_end - n], &b[..b_end - n]);
    n + a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(a, b)| a == b)
        .count()
}
