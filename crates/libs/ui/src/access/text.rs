//! Text fields as assistive technology reads them: their text, selection, and line geometry as of
//! a submitted frame, and the range operations of a text pattern over them.
//!
//! A snapshot holds the field's `Rope` and its measured lines in chunks (`AccessLines`) keyed by
//! the document's `Rc<Chunk>`, so a snapshot after an edit rebuilds only the lines of the chunks
//! it touched. A snapshot never measures: text not yet measured moves by paragraphs until the
//! ticks measure it. Units iterate the rope rather than flattening it. A text area raises only
//! `TextChanged` on edits, not a Value property change, since its value is the whole text and
//! would cost a copy per keystroke; clients read it on request, as for RichEdit. Single-line
//! fields raise both.
//!
//! Character units are the grapheme clusters the caret moves over ([`Rope::graphemes`]), so a
//! screen reader reads an accented letter, a skin-toned emoji, or a ZWJ family as one character.

use super::*;
use std::borrow::Cow;
use std::collections::HashMap;

/// The units a text range moves and expands by, smallest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextUnit {
    Character,
    /// A run of non-whitespace characters and the whitespace after it, as for Ctrl+Right.
    Word,
    Line,
    /// Text up to and including a line break.
    Paragraph,
    Document,
}

/// A displayed line, relative to the origin of the text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TextLine {
    pub start: usize,
    pub top: f32,
    pub height: f32,
}

/// The displayed lines of a text in text order, in chunks that snapshots of an edited text
/// share. They cover the text before `end`; the text after it is not measured yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AccessLines {
    chunks: Arc<[LineChunk]>,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq)]
struct LineChunk {
    /// The index of its first line.
    first: usize,
    start: usize,
    top: f32,
    /// Its lines, relative to its start and top.
    lines: Arc<[TextLine]>,
}

impl LineChunk {
    fn line(&self, line: &TextLine) -> TextLine {
        TextLine {
            start: self.start + line.start,
            top: self.top + line.top,
            height: line.height,
        }
    }
}

impl AccessLines {
    pub fn len(&self) -> usize {
        self.chunks
            .last()
            .map_or(0, |chunk| chunk.first + chunk.lines.len())
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<TextLine> {
        let chunk = self.chunks.partition_point(|chunk| chunk.first <= index);
        let chunk = &self.chunks[chunk.checked_sub(1)?];
        Some(chunk.line(chunk.lines.get(index - chunk.first)?))
    }

    /// The number of lines before the first for which `pred` is false. `pred` must be true for
    /// a prefix of the lines.
    pub fn partition_point(&self, pred: impl Fn(&TextLine) -> bool) -> usize {
        let chunk = self
            .chunks
            .partition_point(|chunk| pred(&chunk.line(chunk.lines.last().unwrap())));
        let Some(chunk) = self.chunks.get(chunk) else {
            return self.len();
        };
        chunk.first + chunk.lines.partition_point(|line| pred(&chunk.line(line)))
    }

    /// How many chunks of lines two snapshots share.
    #[cfg(test)]
    pub fn shared(&self, other: &Self) -> usize {
        let shares = |chunk: &LineChunk| {
            let mut others = other.chunks.iter();
            others.any(|o| Arc::ptr_eq(&o.lines, &chunk.lines))
        };
        self.chunks.iter().filter(|chunk| shares(chunk)).count()
    }

    #[cfg(test)]
    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    #[cfg(test)]
    pub fn iter(&self) -> impl Iterator<Item = TextLine> + '_ {
        let chunks = self.chunks.iter();
        chunks.flat_map(|chunk| chunk.lines.iter().map(|line| chunk.line(line)))
    }
}

/// The content of a text field. Offsets are UTF-8 byte offsets into `text`, which is the text
/// as displayed, including any IME composition.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AccessText {
    pub text: Rope,
    /// The selection, or the caret when it is empty.
    pub selection: Range<usize>,
    pub upstream: bool,
    pub read_only: bool,
    /// Whether the text is a password's mask, which assistive technology reports.
    pub password: bool,
    /// Whether this is a text area rather than a single-line field.
    pub multiline: bool,
    /// The measured lines. Before the field is painted there are none, and lines are paragraphs,
    /// as they are in the text after the measured lines.
    pub lines: AccessLines,
    /// The leading and trailing edges of the characters on each visible line.
    pub stops: Vec<(usize, Arc<[Stop]>)>,
    /// The window position of the text's origin.
    pub origin: Vector2,
    /// The part of the window where the text can be seen.
    pub clip: Rect,
}

impl AccessText {
    /// Snapshots a text field placed at `bounds`, of which `visible` can be seen.
    pub fn new(field: &FieldState, bounds: Rect, visible: Rect, enabled: bool) -> Self {
        let projection = field.projection();
        let selection = if field.composition.is_some() {
            let caret = field.display_caret().get();
            caret..caret
        } else {
            let selection = projection.show_range(field.selection());
            selection.start.get()..selection.end.get()
        };
        let read_only = !enabled || field.on_change.is_none();
        let Some(document) = field.document() else {
            return Self {
                text: field.display_text(),
                password: field.password,
                selection,
                upstream: false,
                read_only,
                multiline: field.multiline,
                lines: AccessLines::default(),
                stops: Vec::new(),
                origin: Vector2::new(bounds.left, bounds.top),
                clip: visible,
            };
        };
        let mut cache = field.access.borrow_mut();
        cache.update(document);
        let TextCache { lines, stops, .. } = &mut *cache;
        let origin = field.origin(bounds, document);
        let first = lines.partition_point(|line| line.top + line.height <= visible.top - origin.y);
        let last = lines.partition_point(|line| line.top < visible.bottom - origin.y);
        let stops = (first..last.max(first))
            .map(|index| {
                let line = stops
                    .entry(index)
                    .or_insert_with(|| line_stops(document, lines, index));
                (index, Arc::clone(line))
            })
            .collect();
        Self {
            text: document.text().clone(),
            password: field.password,
            upstream: field.upstream && selection.is_empty() && field.composition.is_none(),
            selection,
            read_only,
            multiline: field.multiline,
            lines: lines.clone(),
            stops,
            origin,
            clip: visible,
        }
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    /// The nearest character boundary at or before `offset`, within the text.
    pub fn clamp(&self, offset: usize) -> usize {
        let mut offset = offset.min(self.len());
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    /// Whether the measured lines decide where lines start at `offset`.
    fn measured(&self, offset: usize) -> bool {
        !self.lines.is_empty() && (offset < self.lines.end || self.lines.end == self.len())
    }

    /// Whether a unit starts at `offset`, a character boundary within the text. At the end, only
    /// a unit that could hold text typed there starts: a character, or a line after a line break.
    fn starts(&self, offset: usize, unit: TextUnit) -> bool {
        if unit == TextUnit::Character && offset < self.len() {
            return self.text.graphemes(offset).binary_search(&offset).is_ok();
        }
        let (before, at) = (self.text.char_before(offset), self.text.char_after(offset));
        self.starts_between(offset, unit, before, at)
    }

    /// Whether a unit starts at `offset`, between the characters `before` and `at`.
    fn starts_between(
        &self,
        offset: usize,
        unit: TextUnit,
        before: Option<char>,
        at: Option<char>,
    ) -> bool {
        if offset == 0 {
            return true;
        }
        match unit {
            TextUnit::Character => true,
            TextUnit::Word => {
                before.is_some_and(char::is_whitespace) && at.is_some_and(|c| !c.is_whitespace())
            }
            TextUnit::Line if self.measured(offset) => {
                let index = self.lines.partition_point(|line| line.start < offset);
                self.lines
                    .get(index)
                    .is_some_and(|line| line.start == offset)
            }
            TextUnit::Line | TextUnit::Paragraph => match before {
                Some('\n' | '\u{2029}') => true,
                Some('\r') => at != Some('\n'),
                _ => false,
            },
            TextUnit::Document => false,
        }
    }

    /// The first unit boundary after `offset`, where the end of the text is a boundary.
    pub fn next(&self, offset: usize, unit: TextUnit) -> Option<usize> {
        if offset >= self.len() {
            return None;
        }
        if unit == TextUnit::Document {
            return Some(self.len());
        }
        if unit == TextUnit::Character {
            let boundaries = self.text.graphemes(offset);
            return boundaries.into_iter().find(|&boundary| boundary > offset);
        }
        if unit == TextUnit::Line && self.measured(offset) {
            let index = self.lines.partition_point(|line| line.start <= offset);
            return Some(
                self.lines
                    .get(index)
                    .map_or(self.lines.end, |line| line.start),
            );
        }
        let mut chars = self.text.char_indices(offset..self.len());
        let mut before = chars.next().map(|(_, ch)| ch);
        for (start, ch) in chars {
            if self.starts_between(start, unit, before, Some(ch)) {
                return Some(start);
            }
            before = Some(ch);
        }
        Some(self.len())
    }

    /// The last unit start before `offset`.
    pub fn previous(&self, offset: usize, unit: TextUnit) -> Option<usize> {
        if offset == 0 {
            return None;
        }
        if unit == TextUnit::Document {
            return Some(0);
        }
        if unit == TextUnit::Character {
            let boundaries = self.text.graphemes(self.clamp(offset - 1));
            return boundaries.into_iter().rfind(|&boundary| boundary < offset);
        }
        if unit == TextUnit::Line && !self.lines.is_empty() && offset <= self.lines.end {
            let index = self.lines.partition_point(|line| line.start < offset);
            return Some(self.line(index - 1).start);
        }
        let mut chars = self.text.char_indices(0..offset).rev().peekable();
        while let Some((start, ch)) = chars.next() {
            let before = chars.peek().map(|&(_, ch)| ch);
            if self.starts_between(start, unit, before, Some(ch)) {
                return Some(start);
            }
        }
        None
    }

    /// The start of the unit holding `offset`. At the end of the text, that is the end itself
    /// when a unit would start there, as a character or the empty line after a final line
    /// break does, and otherwise the start of the last unit.
    fn floor(&self, offset: usize, unit: TextUnit) -> usize {
        if self.starts(offset, unit) {
            offset
        } else {
            self.previous(offset, unit).unwrap_or(0)
        }
    }

    /// The unit holding the start of a range.
    pub fn expand(&self, range: Range<usize>, unit: TextUnit) -> Range<usize> {
        let start = self.floor(range.start, unit);
        start..self.next(start, unit).unwrap_or(self.len())
    }

    /// Moves an offset across up to `count` unit boundaries, backward if negative, returning
    /// how many it crossed. With `before_end`, it stops short of the end of the text.
    fn step(
        &self,
        mut offset: usize,
        unit: TextUnit,
        count: i32,
        before_end: bool,
    ) -> (usize, i32) {
        let mut moved = 0;
        while moved != count {
            let next = if count > 0 {
                self.next(offset, unit)
                    .filter(|&next| !before_end || next < self.len())
            } else {
                self.previous(offset, unit)
            };
            let Some(next) = next else { break };
            offset = next;
            moved += count.signum();
        }
        (offset, moved)
    }

    /// Moves a range by `count` units. A caret moves across unit boundaries; a selection becomes
    /// the unit that many units from the one holding its start.
    pub fn move_by(&self, range: Range<usize>, unit: TextUnit, count: i32) -> (Range<usize>, i32) {
        if range.is_empty() {
            let (offset, moved) = self.step(range.start, unit, count, false);
            return (offset..offset, moved);
        }
        let start = self.floor(range.start, unit);
        let (start, moved) = self.step(start, unit, count, true);
        (start..self.next(start, unit).unwrap_or(self.len()), moved)
    }

    /// Moves one end of a range by `count` unit boundaries. An end moved past the other end
    /// takes it along.
    pub fn move_end(
        &self,
        range: Range<usize>,
        end: bool,
        unit: TextUnit,
        count: i32,
    ) -> (Range<usize>, i32) {
        let offset = if end { range.end } else { range.start };
        let (offset, moved) = self.step(offset, unit, count, false);
        (set_end(range, end, offset), moved)
    }

    /// The text of a range, cut to `max` UTF-16 units, as UIA counts a string's length, unless
    /// negative. A code point that does not fit is left out whole.
    pub fn slice(&self, range: Range<usize>, max: i32) -> Cow<'_, str> {
        let end = usize::try_from(max).ok().and_then(|max| {
            let mut units = 0;
            self.text.char_indices(range.clone()).find(|(_, c)| {
                units += c.len_utf16();
                units > max
            })
        });
        self.text
            .slice(range.start..end.map_or(range.end, |(index, _)| index))
    }

    /// The first, or with `backward` last, occurrence of `needle` within a range.
    pub fn find(
        &self,
        range: Range<usize>,
        needle: &str,
        backward: bool,
        ignore_case: bool,
    ) -> Option<Range<usize>> {
        if needle.is_empty() {
            return None;
        }
        // One contiguous copy: a rope iterator per start costs about 300 ms per miss on 10 MB.
        let text = self.text.slice(range.clone());
        let matches = |start: usize| -> Option<usize> {
            let mut rest = text[start..].char_indices();
            for wanted in needle.chars() {
                let (_, found) = rest.next()?;
                let same = if ignore_case {
                    found.to_lowercase().eq(wanted.to_lowercase())
                } else {
                    found == wanted
                };
                if !same {
                    return None;
                }
            }
            Some(start + rest.next().map_or(text.len() - start, |(index, _)| index))
        };
        let mut starts = text.char_indices().map(|(index, _)| index);
        let found = if backward {
            starts
                .rev()
                .find_map(|start| Some((start, matches(start)?)))
        } else {
            starts.find_map(|start| Some((start, matches(start)?)))
        };
        found.map(|(start, end)| range.start + start..range.start + end)
    }

    /// The line holding `offset`, or the last line at the end of the text.
    fn line_of(&self, offset: usize) -> usize {
        self.lines
            .partition_point(|line| line.start <= offset)
            .max(1)
            - 1
    }

    fn line(&self, index: usize) -> TextLine {
        self.lines.get(index).unwrap()
    }

    fn line_end(&self, index: usize) -> usize {
        self.lines
            .get(index + 1)
            .map_or(self.lines.end, |line| line.start)
    }

    /// The window rectangles covering a range on visible lines. A logical range can have
    /// gaps on screen when it crosses a change of direction.
    pub fn bounds(&self, range: Range<usize>, upstream: bool) -> Vec<Rect> {
        let mut rects = Vec::new();
        let previous = upstream
            && range.is_empty()
            && range.start > 0
            && !self.text.char_before(range.start).is_some_and(is_newline);
        for (index, stops) in &self.stops {
            let (index, line) = (*index, self.line(*index));
            let end = self.line_end(index);
            let holds = if range.is_empty() {
                self.line_of(range.start - usize::from(previous)) == index
            } else {
                line.start < range.end && range.start < end
            };
            if !holds {
                continue;
            }
            let (from, to) = (range.start.max(line.start), range.end.min(end));
            let first = self.text.chars(line.start..from).count();
            let last = first + self.text.chars(from..to).count();
            let mut push = |a: f32, b: f32| {
                let rect = Rect::new(a.min(b), line.top, a.max(b), line.top + line.height)
                    .offset(self.origin.x, self.origin.y);
                let clipped = intersect(rect, self.clip);
                let shown = if range.is_empty() {
                    (self.clip.left..=self.clip.right).contains(&rect.left)
                } else {
                    clipped.width() > 0.0
                };
                if shown && clipped.height() > 0.0 {
                    rects.push(clipped);
                }
            };
            let mut a = if previous {
                stops[first - 1].trailing
            } else {
                stops[first].leading
            };
            let mut b = a;
            for stop in &stops[first..last] {
                if stop.leading != b {
                    push(a, b);
                    a = stop.leading;
                }
                b = stop.trailing;
            }
            push(a, b);
        }
        rects
    }

    /// The character boundary nearest a window point on the visible lines.
    pub fn hit(&self, point: Vector2) -> Option<(usize, bool)> {
        let y = point.y - self.origin.y;
        let (index, stops) = self
            .stops
            .iter()
            .find(|(index, _)| {
                let line = self.line(*index);
                y < line.top + line.height
            })
            .or(self.stops.last())?;
        let x = point.x - self.origin.x;
        let mut nearest = 0;
        let mut trailing = false;
        let mut distance = f32::INFINITY;
        for (i, stop) in stops.iter().enumerate() {
            let a = (stop.leading - x).abs();
            let b = (stop.trailing - x).abs();
            let inside = (x - stop.leading) * (x - stop.trailing) < 0.0;
            if inside || a.min(b) < distance {
                trailing = b < a;
                nearest = i + usize::from(trailing);
                distance = a.min(b);
                if inside {
                    break;
                }
            }
        }
        let (start, last) = (self.line(*index).start, self.line_end(*index));
        let mut boundaries = self.text.char_indices(start..last).map(|(at, _)| at);
        Some((boundaries.nth(nearest).unwrap_or(last), trailing))
    }

    /// The text on the visible lines.
    pub fn visible(&self) -> Range<usize> {
        match (self.stops.first(), self.stops.last()) {
            (Some((first, _)), Some((last, _))) => self.line(*first).start..self.line_end(*last),
            _ => 0..0,
        }
    }
}

/// Moves one end of a range to `offset`, collapsing the range there if it passes the other end.
pub(crate) fn set_end(range: Range<usize>, end: bool, offset: usize) -> Range<usize> {
    match end {
        true if offset < range.start => offset..offset,
        true => range.start..offset,
        false if offset > range.end => offset..offset,
        false => offset..range.end,
    }
}

/// What a text field keeps between snapshots, so that a snapshot after an edit makes only the
/// lines of the chunks the edit touched and the stops of the visible lines.
#[derive(Default)]
pub(crate) struct TextCache {
    document: Option<Rc<Document>>,
    lines: AccessLines,
    /// The lines of each chunk of the document, by its key. Holding the chunk keeps its key its
    /// own.
    chunks: HashMap<*const (), (MeasuredChunk, Arc<[TextLine]>)>,
    stops: HashMap<usize, Arc<[Stop]>>,
}

impl TextCache {
    /// Follows the displayed document and the part of it measured so far.
    fn update(&mut self, document: &Rc<Document>) {
        let (chunks, end) = document.measured_chunks();
        let same = self
            .document
            .as_ref()
            .is_some_and(|cached| Rc::ptr_eq(cached, document));
        if same && end == self.lines.end {
            return;
        }
        if !same {
            self.document = Some(Rc::clone(document));
            self.stops.clear();
        }
        let mut old = std::mem::take(&mut self.chunks);
        let mut placed = Vec::with_capacity(chunks.len());
        let mut first = 0;
        for chunk in chunks {
            let lines = match old.remove(&chunk.key()) {
                Some((_, lines)) => lines,
                None => chunk
                    .lines()
                    .map(|line| TextLine {
                        start: line.range.start,
                        top: line.top,
                        height: line.height,
                    })
                    .collect(),
            };
            placed.push(LineChunk {
                first,
                start: chunk.start,
                top: chunk.top,
                lines: Arc::clone(&lines),
            });
            first += lines.len();
            self.chunks.insert(chunk.key(), (chunk, lines));
        }
        self.lines = AccessLines {
            chunks: placed.into(),
            end,
        };
    }
}

/// At a bidi boundary the trailing edge need not meet the next leading edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stop {
    leading: f32,
    trailing: f32,
}

fn line_stops(document: &Document, lines: &AccessLines, index: usize) -> Arc<[Stop]> {
    let start = lines.get(index).unwrap().start;
    let end = lines.get(index + 1).map_or(lines.end, |line| line.start);
    let paragraph = document.paragraph_at(start);
    let layout = document.layout(paragraph);
    let paragraph = document.paragraph(paragraph);
    let x = document.origin(&paragraph, &layout).x;
    let from = start - paragraph.start;
    let text = &layout.text()[from..end - paragraph.start];
    let caret = |at, trailing| x + layout.caret(from + at, trailing).left;
    let mut stops = Vec::with_capacity(text.len() + 1);
    for (at, _) in text.char_indices() {
        stops.push(Stop {
            leading: caret(at, false),
            trailing: caret(at, true),
        });
    }
    let end = stops.last().map_or_else(|| caret(0, false), |s| s.trailing);
    stops.push(Stop {
        leading: end,
        trailing: end,
    });
    stops.into()
}
