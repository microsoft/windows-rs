//! Text fields as assistive technology reads them: their text, selection, and line geometry as of
//! a submitted frame, and the range operations of a text pattern over them.

use super::*;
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

/// The content of a text field. Offsets are UTF-8 byte offsets into `text`, which is the text
/// as displayed, including any IME composition.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AccessText {
    pub text: Arc<str>,
    /// The selection, or the caret when it is empty.
    pub selection: Range<usize>,
    pub read_only: bool,
    /// Every line in text order. Empty until the field is painted, when lines are paragraphs.
    pub lines: Arc<[TextLine]>,
    /// The x position of each character boundary of the visible lines, by line index.
    pub stops: Vec<(usize, Arc<[f32]>)>,
    /// The window position of the text's origin.
    pub origin: Vector2,
    /// The part of the window where the text can be seen.
    pub clip: Rect,
}

impl AccessText {
    /// Snapshots a text field placed at `bounds`, of which `visible` can be seen.
    pub fn new(field: &FieldState, bounds: Rect, visible: Rect, enabled: bool) -> Self {
        let selection = match field.composition {
            Some(_) => field.display_caret()..field.display_caret(),
            None => field.selection(),
        };
        let read_only = !enabled || field.on_change.is_none();
        let Some(document) = &field.painted else {
            return Self {
                text: String::from(&field.text).into(),
                selection,
                read_only,
                lines: Arc::new([]),
                stops: Vec::new(),
                origin: Vector2::new(bounds.left, bounds.top),
                clip: visible,
            };
        };
        let mut cache = field.access.borrow_mut();
        if !cache
            .document
            .as_ref()
            .is_some_and(|cached| Rc::ptr_eq(cached, document))
        {
            *cache = TextCache::new(document);
        }
        let TextCache {
            text, lines, stops, ..
        } = &mut *cache;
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
            text: Arc::clone(text),
            selection,
            read_only,
            lines: Arc::clone(lines),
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
        floor_str_boundary(&self.text, offset)
    }

    fn before(&self, offset: usize) -> Option<char> {
        self.text[..offset].chars().next_back()
    }

    fn at(&self, offset: usize) -> Option<char> {
        self.text[offset..].chars().next()
    }

    /// Whether a unit starts at `offset`, a character boundary within the text. At the end, only
    /// a unit that could hold text typed there starts: a character, or a line after a line break.
    fn starts(&self, offset: usize, unit: TextUnit) -> bool {
        if offset == 0 {
            return true;
        }
        match unit {
            TextUnit::Character => true,
            TextUnit::Word => {
                self.before(offset).is_some_and(char::is_whitespace)
                    && self.at(offset).is_some_and(|c| !c.is_whitespace())
            }
            TextUnit::Line if !self.lines.is_empty() => self
                .lines
                .binary_search_by(|line| line.start.cmp(&offset))
                .is_ok(),
            TextUnit::Line | TextUnit::Paragraph => match self.before(offset) {
                Some('\n' | '\u{2029}') => true,
                Some('\r') => self.at(offset) != Some('\n'),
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
        if unit == TextUnit::Line && !self.lines.is_empty() {
            let index = self.lines.partition_point(|line| line.start <= offset);
            return Some(self.lines.get(index).map_or(self.len(), |line| line.start));
        }
        let rest = self.text[offset..].char_indices().skip(1);
        let mut starts = rest.map(|(index, _)| offset + index);
        Some(
            starts
                .find(|&start| self.starts(start, unit))
                .unwrap_or(self.len()),
        )
    }

    /// The last unit start before `offset`.
    pub fn previous(&self, offset: usize, unit: TextUnit) -> Option<usize> {
        if offset == 0 {
            return None;
        }
        if unit == TextUnit::Line && !self.lines.is_empty() {
            let index = self.lines.partition_point(|line| line.start < offset);
            return Some(self.lines[index - 1].start);
        }
        self.text[..offset]
            .char_indices()
            .rev()
            .map(|(index, _)| index)
            .find(|&start| self.starts(start, unit))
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

    /// The text of a range, cut to `max` characters unless negative.
    pub fn slice(&self, range: Range<usize>, max: i32) -> &str {
        let text = &self.text[range];
        match usize::try_from(max) {
            Ok(max) => text
                .char_indices()
                .nth(max)
                .map_or(text, |(index, _)| &text[..index]),
            Err(_) => text,
        }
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
        let haystack = &self.text[range.clone()];
        let matches = |start: usize| -> Option<usize> {
            let mut rest = haystack[start..].char_indices();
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
            Some(
                start
                    + rest
                        .next()
                        .map_or(haystack.len() - start, |(index, _)| index),
            )
        };
        let mut starts = haystack.char_indices().map(|(index, _)| index);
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

    fn line_end(&self, index: usize) -> usize {
        self.lines
            .get(index + 1)
            .map_or(self.len(), |line| line.start)
    }

    /// The x position of a character boundary on a visible line.
    fn x(&self, index: usize, stops: &[f32], offset: usize) -> f32 {
        let line = &self.lines[index];
        stops[self.text[line.start..offset].chars().count()]
    }

    /// The window rectangles covering a range on visible lines, one per line. A caret is an
    /// empty rectangle.
    pub fn bounds(&self, range: Range<usize>) -> Vec<Rect> {
        let mut rects = Vec::new();
        for (index, stops) in &self.stops {
            let (index, line) = (*index, &self.lines[*index]);
            let end = self.line_end(index);
            let holds = if range.is_empty() {
                self.line_of(range.start) == index
            } else {
                line.start < range.end && range.start < end
            };
            if !holds {
                continue;
            }
            let (from, to) = (range.start.max(line.start), range.end.min(end));
            let (a, b) = (self.x(index, stops, from), self.x(index, stops, to));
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
        }
        rects
    }

    /// The character boundary nearest a window point on the visible lines.
    pub fn hit(&self, point: Vector2) -> Option<usize> {
        let y = point.y - self.origin.y;
        let (index, stops) = self
            .stops
            .iter()
            .find(|(index, _)| y < self.lines[*index].top + self.lines[*index].height)
            .or(self.stops.last())?;
        let x = point.x - self.origin.x;
        let nearest = (0..stops.len())
            .min_by(|&a, &b| (stops[a] - x).abs().total_cmp(&(stops[b] - x).abs()))
            .unwrap();
        let start = self.lines[*index].start;
        let mut boundaries = self.text[start..].char_indices().map(|(at, _)| start + at);
        let last = self.line_end(*index);
        Some(boundaries.nth(nearest).unwrap_or(last).min(last))
    }

    /// The text on the visible lines.
    pub fn visible(&self) -> Range<usize> {
        match (self.stops.first(), self.stops.last()) {
            (Some((first, _)), Some((last, _))) => self.lines[*first].start..self.line_end(*last),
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

/// What a text field keeps between snapshots of the same displayed document, so that only the
/// first snapshot after an edit copies its text and measures its visible lines.
#[derive(Default)]
pub(crate) struct TextCache {
    document: Option<Rc<Document>>,
    text: Arc<str>,
    lines: Arc<[TextLine]>,
    stops: HashMap<usize, Arc<[f32]>>,
}

impl TextCache {
    fn new(document: &Rc<Document>) -> Self {
        let lines = document.lines().into_iter().map(|line| TextLine {
            start: line.range.start,
            top: line.top,
            height: line.height,
        });
        Self {
            document: Some(Rc::clone(document)),
            text: String::from(document.text()).into(),
            lines: lines.collect(),
            stops: HashMap::new(),
        }
    }
}

/// The caret position of each character boundary on a line, from its start to its end.
fn line_stops(document: &Document, lines: &[TextLine], index: usize) -> Arc<[f32]> {
    let start = lines[index].start;
    let end = lines
        .get(index + 1)
        .map_or(document.text().len(), |line| line.start);
    let text = &*document.text().slice(start..end);
    let mut stops: Vec<f32> = text
        .char_indices()
        .map(|(offset, _)| document.caret(start + offset, false).left)
        .collect();
    stops.push(match text.char_indices().next_back() {
        Some((last, _)) => document.caret(start + last, true).left,
        None => document.caret(start, false).left,
    });
    stops.into()
}
