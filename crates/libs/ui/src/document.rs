use super::*;
use std::rc::Weak;

/// Text shaped one paragraph at a time, so an edit reshapes only the paragraphs it touches and
/// drawing and queries visit only the paragraphs they need. Offsets are UTF-8 byte offsets into
/// [`text`](Self::text), and positions are relative to the document origin, with paragraphs
/// stacked from the top.
///
/// Paragraphs are grouped in chunks whose offsets and positions are relative to the chunk, so a
/// document made from an edit shares the chunks the edit leaves unchanged with the old one, and
/// its cost follows the size of the edit rather than the number of paragraphs.
///
/// A large wrapped text is measured from the top: a document shapes the paragraphs costing about
/// [`FIRST`] when it is made and estimates the height of the rest from them. Queries that reach
/// past the measured paragraphs measure up to what they need, and [`measure`](Self::measure)
/// measures the next [`BATCH`], so the first frame does not wait for the whole text. Measured
/// paragraphs keep their positions; only the estimated height of the rest changes.
pub(crate) struct Document {
    text: Rope,
    measured: RefCell<Measured>,
    /// The underlined range, which an edit that keeps the text may still move.
    underline: Option<Range<usize>>,
    wrap: bool,
    width: f32,
    /// The height of a line in the font, without fallback fonts.
    line_height: f32,
    text_system: TextSystem,
    /// The paragraphs holding layouts, oldest first, shared by the documents made from one
    /// another. Layouts take far more memory than the text, so only the last [`CACHED`] are
    /// kept; the rest keep only their line metrics.
    cached: Rc<RefCell<VecDeque<Weak<Shaped>>>>,
}

/// How many paragraph layouts a document keeps: more than fit in a window.
const CACHED: usize = 256;

/// The cost of shaping a paragraph apart from its text, in bytes of text: about 2 us, as much as
/// 80 bytes of text.
pub(crate) const PARAGRAPH_COST: usize = 80;

/// How much text a new wrapped document measures before the rest is estimated, in bytes plus
/// [`PARAGRAPH_COST`] for each paragraph.
pub(crate) const FIRST: usize = 64 * 1024;

/// How much text a document measures at a time past the measured paragraphs, as for [`FIRST`]:
/// about 7 ms of shaping on 8 threads, so a frame that measures a batch is not dropped.
pub(crate) const BATCH: usize = 256 * 1024;

/// The paragraphs measured so far, placed in chunks.
struct Measured {
    chunks: Vec<Placed>,
    /// The number of paragraphs.
    count: usize,
    /// The width of the widest paragraph and the height of all of them.
    size: Vector2,
    /// Where the text not yet measured starts: the end of the text once it is all measured.
    end: usize,
}

/// How many paragraphs a chunk holds: an edit rebuilds the chunks it touches, and a document is
/// placed one chunk at a time.
const PARAGRAPHS: usize = 256;

/// A paragraph: its text runs to and includes a newline, except for the last paragraph, which
/// has none and may be empty.
#[derive(Clone)]
pub(crate) struct Paragraph {
    pub start: usize,
    pub top: f32,
    pub shaped: Rc<Shaped>,
}

/// Consecutive paragraphs, with starts and tops relative to the first.
struct Chunk {
    paragraphs: Vec<Paragraph>,
    /// The length of the text of its paragraphs.
    len: usize,
    height: f32,
    /// The width of its widest paragraph.
    width: f32,
    /// The widths at which every paragraph keeps its lines.
    keeps: Keeps,
}

/// The widths at which a paragraph wraps into the same lines: at least `min` and less than
/// `max`. An empty range keeps the lines only at the width they were made at.
#[derive(Clone, Copy)]
struct Keeps {
    min: f32,
    max: f32,
}

impl Keeps {
    const ALL: Self = Self {
        min: f32::NEG_INFINITY,
        max: f32::INFINITY,
    };

    const NONE: Self = Self {
        min: f32::INFINITY,
        max: f32::NEG_INFINITY,
    };

    fn contains(self, width: f32) -> bool {
        self.min <= width && width < self.max
    }

    fn and(self, other: Self) -> Self {
        Self {
            min: self.min.max(other.min),
            max: self.max.min(other.max),
        }
    }
}

/// A chunk where a document places it.
struct Placed {
    chunk: Rc<Chunk>,
    /// The index of its first paragraph.
    first: usize,
    start: usize,
    top: f32,
}

pub(crate) struct Shaped {
    /// The lines of the paragraph, relative to it.
    lines: Vec<LineBox>,
    height: f32,
    /// The width of the widest line including trailing whitespace.
    width: f32,
    layout: RefCell<Option<Rc<TextLine>>>,
    /// How to wrap the paragraph at another width without shaping it again.
    rewrap: Option<Rc<Rewrap>>,
    keeps: Keeps,
}

/// The break opportunities of a wrapped paragraph whose lines all have the same height, so its
/// lines at any width follow from the advances shaped once.
struct Rewrap {
    segments: Box<[Segment]>,
    line_height: f32,
    /// The length of the paragraph break ending the last line.
    newline: usize,
}

/// A line of a document: the index of its paragraph and of the line within that paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LineIndex {
    paragraph: usize,
    line: usize,
}

/// Whether a paragraph break ends at `end`. A carriage return followed by a line feed is one
/// break.
fn break_before(text: &Rope, end: usize) -> bool {
    match text.char_before(end) {
        Some('\r') => text.char_after(end) != Some('\n'),
        Some(ch) => is_newline(ch),
        None => false,
    }
}

/// The offsets in `range` after each paragraph break: a newline, or a carriage return not
/// followed by a line feed.
fn breaks(text: &Rope, range: Range<usize>) -> impl Iterator<Item = usize> + '_ {
    let mut base = range.start;
    text.chunks_in(range).flat_map(move |chunk| {
        let start = base;
        base += chunk.len();
        let bytes = chunk.as_bytes();
        // A rope piece holds whole characters, so a character's bytes are in one chunk.
        bytes.iter().enumerate().filter_map(move |(index, byte)| {
            let breaks = match byte {
                b'\n' => true,
                b'\r' => match bytes.get(index + 1) {
                    Some(next) => *next != b'\n',
                    None => text.char_after(start + index + 1) != Some('\n'),
                },
                0x85 => index >= 1 && bytes[index - 1] == 0xC2,
                0xA8 | 0xA9 => index >= 2 && bytes[index - 2] == 0xE2 && bytes[index - 1] == 0x80,
                _ => false,
            };
            breaks.then_some(start + index + 1)
        })
    })
}

pub(crate) fn is_newline(ch: char) -> bool {
    matches!(ch, '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

impl Paragraph {
    fn height(&self) -> f32 {
        self.shaped.height
    }

    fn lines(&self) -> &[LineBox] {
        &self.shaped.lines
    }
}

/// Groups paragraphs with absolute starts into chunks of about [`PARAGRAPHS`]; `end` is where
/// the last one ends.
fn chunks(paragraphs: Vec<(usize, Rc<Shaped>)>, end: usize) -> Vec<Rc<Chunk>> {
    let count = paragraphs.len().div_ceil(PARAGRAPHS);
    let mut paragraphs = paragraphs.into_iter().peekable();
    let mut chunks = Vec::with_capacity(count);
    for index in 0..count {
        let take = paragraphs.len() / (count - index);
        let first = paragraphs.peek().unwrap().0;
        let held: Vec<_> = paragraphs
            .by_ref()
            .take(take)
            .map(|(start, shaped)| (start - first, shaped))
            .collect();
        let len = paragraphs.peek().map_or(end, |next| next.0) - first;
        chunks.push(Chunk::new(held, len));
    }
    chunks
}

impl Chunk {
    /// A chunk of paragraphs with starts relative to the first, holding `len` bytes of text.
    fn new(paragraphs: impl IntoIterator<Item = (usize, Rc<Shaped>)>, len: usize) -> Rc<Self> {
        let (mut top, mut width, mut keeps) = (0.0, 0.0f32, Keeps::ALL);
        let paragraphs = paragraphs
            .into_iter()
            .map(|(start, shaped)| {
                let paragraph = Paragraph { start, top, shaped };
                top += paragraph.shaped.height;
                width = width.max(paragraph.shaped.width);
                keeps = keeps.and(paragraph.shaped.keeps);
                paragraph
            })
            .collect();
        Rc::new(Self {
            paragraphs,
            len,
            height: top,
            width,
            keeps,
        })
    }
}

impl Document {
    /// Shapes `text`, underlining `underline`, and reusing the paragraphs of `old` whose text and
    /// underline are unchanged and that lay out the same way at `width`.
    pub fn new(
        old: Option<&Self>,
        text: Rope,
        underline: Option<Range<usize>>,
        wrap: bool,
        width: f32,
        text_system: &TextSystem,
    ) -> Self {
        let line_height = old.map_or_else(
            || text_system.shape("", &shape(false, 0.0), &[]).lines()[0].height,
            |old| old.line_height,
        );
        let rewrap = wrap.then_some(line_height);
        let old = old.filter(|old| old.wrap == wrap);
        if let Some(old) = old.filter(|old| old.pending()) {
            old.measure_past_change(&text);
        }
        // At another width the old paragraphs are wrapped at it first, so the edit below reuses
        // them as at the same width. Without wrapping, the width does not change the lines.
        let rewrapped = old
            .filter(|old| wrap && old.width != width)
            .map(|old| old.at_width(width));
        let old = rewrapped.as_ref().or(old);
        let (head, mut tail) = match old {
            Some(old) => old.reusable(&text, underline.as_ref()),
            None => (0, 0),
        };
        let reuse = |p: Paragraph| (p.start, Some(p.shaped));
        let measured = old.map(|old| old.measured.borrow());
        let measured = measured.as_deref();

        let old_count = measured.map_or(0, |measured| measured.count);
        let mut removed = old_count - tail;
        let shift = text.len() as isize - old.map_or(0, |old| old.text.len() as isize);
        let moved = |old: &Self, index: usize| old.start(index).wrapping_add_signed(shift);
        // The text the old document has not measured is unchanged and stays unmeasured.
        let mut end = measured.map_or(text.len(), |measured| {
            measured.end.wrapping_add_signed(shift)
        });
        let start = old.map_or(0, |old| old.end_of(head));
        let mut middle_end = old
            .filter(|_| tail > 0)
            .map_or(end, |old| moved(old, removed));
        // A large changed text is measured from its start and the rest is estimated. The
        // paragraphs after it are measured again later unless they hold more text than it.
        if wrap && end - middle_end < middle_end - start {
            let cut = cut(&text, start, middle_end, FIRST);
            if cut < middle_end {
                (tail, removed) = (0, old_count);
                (middle_end, end) = (cut, cut);
            }
        }
        let mut middle = vec![(start, None)];
        middle.extend(breaks(&text, start..middle_end).map(|start| (start, None)));
        // The paragraph after the middle starts at its end.
        if tail > 0 || middle_end < text.len() {
            middle.pop();
        }

        // The old chunks holding changed paragraphs are rebuilt, with a neighbor if they would
        // be small.
        let rebuilt = match measured {
            None => 0..0,
            Some(old) => {
                let first = old.chunk_of(head);
                let last = if removed > head {
                    old.chunk_of(removed - 1)
                } else {
                    first
                };
                let mut rebuilt = first..last + 1;
                let held = |range: &Range<usize>| {
                    let held = old.chunks[range.clone()].iter();
                    held.map(|placed| placed.chunk.paragraphs.len())
                        .sum::<usize>()
                };
                while held(&rebuilt) + middle.len() - (removed - head) < PARAGRAPHS / 2 {
                    if rebuilt.end < old.chunks.len() {
                        rebuilt.end += 1;
                    } else if rebuilt.start > 0 {
                        rebuilt.start -= 1;
                    } else {
                        break;
                    }
                }
                rebuilt
            }
        };
        let (from, to) = match measured {
            Some(old) => (
                old.chunks
                    .get(rebuilt.start)
                    .map_or(0, |placed| placed.first),
                old.chunks
                    .get(rebuilt.end)
                    .map_or(old.count, |placed| placed.first),
            ),
            None => (0, 0),
        };
        let mut layout = Vec::new();
        if let Some(old) = old {
            layout.extend((from..head).map(|index| reuse(old.paragraph(index))));
        }
        layout.extend(middle);
        if let Some(old) = old {
            layout.extend(
                (removed.max(from)..to)
                    .map(|index| (moved(old, index), reuse(old.paragraph(index)).1)),
            );
        }
        let layout_end = old
            .filter(|_| to < old_count)
            .map_or(end, |old| moved(old, to));

        let paragraph_end = |index: usize| layout.get(index + 1).map_or(layout_end, |next| next.0);
        let slices: Vec<_> = (0..layout.len())
            .filter(|&index| layout[index].1.is_none())
            .map(|index| {
                let (start, end) = (layout[index].0, paragraph_end(index));
                (text.slice(start..end), runs(underline.as_ref(), start, end))
            })
            .collect();
        let shaped = shape_all(text_system, &slices, wrap, width, rewrap);
        drop(slices);

        // The newly shaped layouts are the newest.
        let cached = old.map_or_else(Rc::default, |old| old.cached.clone());
        let mut shaped = shaped.into_iter();
        let paragraphs: Vec<_> = layout
            .into_iter()
            .map(|(start, reused)| {
                let shaped = reused.unwrap_or_else(|| cache(&cached, shaped.next().unwrap()));
                (start, shaped)
            })
            .collect();
        release(&mut cached.borrow_mut());

        let fresh = chunks(paragraphs, layout_end);
        let kept = |range: Range<usize>| -> Vec<Rc<Chunk>> {
            let chunks = measured.map_or(&[][..], |measured| &measured.chunks[range]);
            chunks.iter().map(|placed| placed.chunk.clone()).collect()
        };
        let old_chunks = measured.map_or(0, |measured| measured.chunks.len());
        let all = kept(0..rebuilt.start)
            .into_iter()
            .chain(fresh)
            .chain(kept(rebuilt.end..old_chunks));
        let measured = Measured::new(all);
        debug_assert_eq!(measured.end, end);

        Self {
            text,
            measured: RefCell::new(measured),
            underline,
            wrap,
            width,
            line_height,
            text_system: text_system.clone(),
            cached,
        }
    }

    /// Measures the paragraphs past the change from this document's text to `text`, so that the
    /// text this document has not measured is unchanged in `text`. The break before it is then
    /// unchanged too, so it still starts a paragraph. It is shaped later with the new underline.
    fn measure_past_change(&self, text: &Rope) {
        let (old, new) = (&self.text, text);
        // The common prefix and suffix can overlap when the change repeats the text around it.
        // The suffix must not reach into the prefix, or the measured paragraphs reused before
        // the change could end past the unmeasured text in `text`.
        let prefix = old.common_prefix(new);
        // Unchanged text (a new width or underline) keeps the unmeasured text where it is.
        if prefix == old.len() && prefix == new.len() {
            return;
        }
        let suffix = (old.common_suffix(new))
            .min(old.len() - prefix)
            .min(new.len() - prefix);
        let changed = old.len() - suffix;
        self.measure_until(|measured| measured.end > changed);
    }

    /// The document wrapped at another width. A chunk whose paragraphs all keep their lines at
    /// `width` is shared; in the others, each paragraph keeps its lines, wraps from its break
    /// opportunities, or is shaped again.
    fn at_width(&self, width: f32) -> Self {
        let measured = self.measured.borrow();
        let mut shape = Vec::new();
        let wrapped: Vec<_> = measured
            .chunks
            .iter()
            .map(|placed| {
                let chunk = &placed.chunk;
                if chunk.keeps.contains(width) {
                    return None;
                }
                let paragraphs = chunk.paragraphs.iter().enumerate().map(|(index, p)| {
                    if p.shaped.keeps.contains(width) {
                        return Some(p.shaped.clone());
                    }
                    let wrapped = p.shaped.rewrap(width).map(Rc::new);
                    if wrapped.is_none() {
                        let end = chunk
                            .paragraphs
                            .get(index + 1)
                            .map_or(chunk.len, |p| p.start);
                        shape.push(placed.start + p.start..placed.start + end);
                    }
                    wrapped
                });
                Some(paragraphs.collect::<Vec<_>>())
            })
            .collect();

        let slices: Vec<_> = shape
            .into_iter()
            .map(|range| {
                let runs = runs(self.underline.as_ref(), range.start, range.end);
                (self.text.slice(range), runs)
            })
            .collect();
        let rewrap = Some(self.line_height);
        let shaped = shape_all(&self.text_system, &slices, true, width, rewrap);
        drop(slices);

        let mut shaped = shaped.into_iter();
        let all = measured
            .chunks
            .iter()
            .zip(wrapped)
            .map(|(placed, wrapped)| {
                let Some(wrapped) = wrapped else {
                    return placed.chunk.clone();
                };
                let paragraphs = placed
                    .chunk
                    .paragraphs
                    .iter()
                    .zip(wrapped)
                    .map(|(p, wrapped)| {
                        let shaped =
                            wrapped.unwrap_or_else(|| cache(&self.cached, shaped.next().unwrap()));
                        (p.start, shaped)
                    });
                Chunk::new(paragraphs, placed.chunk.len)
            });
        let wrapped = Measured::new(all);
        debug_assert_eq!(wrapped.end, measured.end);
        release(&mut self.cached.borrow_mut());

        Self {
            text: self.text.clone(),
            measured: RefCell::new(wrapped),
            underline: self.underline.clone(),
            wrap: true,
            width,
            line_height: self.line_height,
            text_system: self.text_system.clone(),
            cached: self.cached.clone(),
        }
    }

    /// Whether part of the text is not measured yet, so its height is estimated.
    pub fn pending(&self) -> bool {
        self.measured.borrow().end < self.text.len()
    }

    /// Measures the next [`BATCH`] of the text not measured yet.
    pub fn measure(&self) {
        if !self.pending() {
            return;
        }
        let mut measured = self.measured.borrow_mut();
        let start = measured.end;
        let end = cut(&self.text, start, self.text.len(), BATCH);
        let mut starts = vec![start];
        starts.extend(breaks(&self.text, start..end));
        // The last break starts the next paragraph, unless it ends the text.
        if end < self.text.len() {
            starts.pop();
        }
        let slices: Vec<_> = (0..starts.len())
            .map(|index| {
                let (start, end) = (starts[index], starts.get(index + 1).copied().unwrap_or(end));
                let runs = runs(self.underline.as_ref(), start, end);
                (self.text.slice(start..end), runs)
            })
            .collect();
        let rewrap = self.wrap.then_some(self.line_height);
        let shaped = shape_all(&self.text_system, &slices, self.wrap, self.width, rewrap);
        drop(slices);
        let paragraphs = starts
            .into_iter()
            .zip(shaped)
            .map(|(start, shaped)| (start, cache(&self.cached, shaped)))
            .collect();
        for chunk in chunks(paragraphs, end) {
            measured.push(chunk);
        }
        drop(measured);
        release(&mut self.cached.borrow_mut());
    }

    /// Measures until `done` is true of the measured paragraphs or the text is all measured.
    fn measure_until(&self, done: impl Fn(&Measured) -> bool) {
        while self.pending() && !done(&self.measured.borrow()) {
            self.measure();
        }
    }

    /// The paragraphs, placed in the document.
    #[cfg(test)]
    pub fn paragraphs(&self) -> Vec<Paragraph> {
        self.measure_until(|_| false);
        let count = self.measured.borrow().count;
        (0..count).map(|index| self.paragraph(index)).collect()
    }

    /// How many paragraphs and bytes of text are measured.
    #[cfg(test)]
    pub fn measured(&self) -> (usize, usize) {
        let measured = self.measured.borrow();
        (measured.count, measured.end)
    }

    /// How many paragraphs hold layouts.
    #[cfg(test)]
    pub fn layouts(&self) -> usize {
        let held = self.paragraphs().into_iter();
        held.filter(|p| p.shaped.layout.borrow().is_some()).count()
    }

    /// Whether a paragraph holds its layout.
    #[cfg(test)]
    pub fn holds_layout(&self, index: usize) -> bool {
        self.paragraph(index).shaped.layout.borrow().is_some()
    }

    /// Whether a paragraph's lines were wrapped from its break opportunities rather than shaped.
    #[cfg(test)]
    pub fn rewrapped(&self, index: usize) -> bool {
        let shaped = self.paragraph(index).shaped;
        shaped.rewrap.is_some() && shaped.layout.borrow().is_none()
    }

    /// How many chunks the paragraphs are grouped in.
    #[cfg(test)]
    pub fn chunk_count(&self) -> usize {
        self.measured.borrow().chunks.len()
    }

    /// The paragraph count of the smallest chunk.
    #[cfg(test)]
    pub fn smallest_chunk(&self) -> usize {
        let measured = self.measured.borrow();
        let sizes = (measured.chunks.iter()).map(|placed| placed.chunk.paragraphs.len());
        sizes.min().unwrap_or(0)
    }

    /// Whether two documents share the chunk holding a paragraph.
    #[cfg(test)]
    pub fn shares_chunk(&self, other: &Self, index: usize) -> bool {
        let measured = self.measured.borrow();
        let chunk = &measured.chunks[measured.chunk_of(index)].chunk;
        (other.measured.borrow().chunks.iter()).any(|placed| Rc::ptr_eq(&placed.chunk, chunk))
    }

    /// The layout of a paragraph, shaping it again if it was released.
    pub fn layout(&self, index: usize) -> Rc<TextLine> {
        let shaped = self.paragraph(index).shaped;
        if let Some(layout) = &*shaped.layout.borrow() {
            return layout.clone();
        }
        let (start, end) = (self.start(index), self.end(index));
        let layout = Rc::new(self.text_system.shape(
            &self.text.slice(start..end),
            &shape(self.wrap, self.width),
            &runs(self.underline.as_ref(), start, end),
        ));
        debug_assert!(
            shaped.rewrap.is_none() || {
                let newline = layout.text().ends_with(is_newline);
                let lines = Shaped::measured(layout.lines(), 0.0, newline, None, None).lines;
                let ranges = |lines: &[LineBox]| -> Vec<Range<usize>> {
                    lines.iter().map(|line| line.range.clone()).collect()
                };
                ranges(&lines) == ranges(&shaped.lines)
            },
            "predicted line breaks differ from the shaped layout"
        );
        *shaped.layout.borrow_mut() = Some(layout.clone());
        let mut cached = self.cached.borrow_mut();
        cached.push_back(Rc::downgrade(&shaped));
        release(&mut cached);
        layout
    }

    /// How many paragraphs at the start and end of the document `text` with `underline` leaves
    /// unchanged.
    fn reusable(&self, text: &Rope, underline: Option<&Range<usize>>) -> (usize, usize) {
        let (old, new) = (&self.text, text);
        let mut prefix = old.common_prefix(new);
        let underlines = [self.underline.as_ref(), underline];
        for range in underlines.iter().flatten() {
            prefix = prefix.min(range.start);
        }

        // A paragraph before the change keeps its offsets. It must end with its break, and a
        // carriage return at the change could join a line feed inserted after it.
        let count = self.measured.borrow().count;
        let last = count - 1;
        let before = self.partition_point(|start, _, _| start < prefix);
        let mut head = before.saturating_sub(1).min(last);
        if head < last && self.end(head) == prefix && self.text.char_before(prefix) != Some('\r') {
            head += 1;
        }

        // The suffix is measured after the reused paragraphs rather than the common prefix,
        // which can extend into the next paragraph when a whole paragraph is removed.
        let kept = self.end_of(head);
        let mut suffix = old
            .common_suffix(new)
            .min(old.len() - kept)
            .min(new.len() - kept);
        if let Some(range) = &self.underline {
            suffix = suffix.min(old.len() - range.end);
        }
        if let Some(range) = underline {
            suffix = suffix.min(new.len() - range.end);
        }

        // A paragraph after the change moves with the end of the text, and must still start a
        // paragraph there. Only a paragraph starting within a character of the change can stop
        // doing so, since the text before any later one is unchanged.
        let shift = new.len() as isize - old.len() as isize;
        let changed = old.len() - suffix;
        let mut tail = self
            .partition_point(|start, _, _| start < changed)
            .max(head);
        let mut index = tail;
        while index < count && self.start(index) < changed + 4 {
            let start = self.start(index).wrapping_add_signed(shift);
            if start != 0 && !break_before(text, start) {
                tail = index + 1;
            }
            index += 1;
        }
        (head, count - tail)
    }

    /// A measured paragraph, placed in the document.
    pub fn paragraph(&self, index: usize) -> Paragraph {
        self.measured.borrow().paragraph(index)
    }

    /// The number of measured paragraphs before the first for which `pred` is false, given each
    /// paragraph's start, top, and height. `pred` must be true for a prefix of the paragraphs.
    fn partition_point(&self, pred: impl Fn(usize, f32, f32) -> bool) -> usize {
        self.measured.borrow().partition_point(pred)
    }

    /// The offset of the first character of a measured paragraph.
    fn start(&self, index: usize) -> usize {
        self.measured.borrow().paragraph(index).start
    }

    /// Whether a paragraph exists, measuring up to it if needed.
    fn has(&self, index: usize) -> bool {
        self.measure_until(|measured| measured.count > index);
        index < self.measured.borrow().count
    }

    /// The offset where the paragraphs after the first `count` start.
    fn end_of(&self, count: usize) -> usize {
        count.checked_sub(1).map_or(0, |index| self.end(index))
    }

    pub fn text(&self) -> &Rope {
        &self.text
    }

    /// The width of the widest line including trailing whitespace, and the height of all lines.
    /// The height of text not measured yet is estimated from the measured text, and the width
    /// covers only the measured lines.
    pub fn size(&self) -> Vector2 {
        let measured = self.measured.borrow();
        let rest = (self.text.len() - measured.end) as f32;
        let estimate = if rest > 0.0 {
            rest * measured.size.y / measured.end as f32
        } else {
            0.0
        };
        Vector2::new(measured.size.x, measured.size.y + estimate)
    }

    /// The offset after the last character of a measured paragraph.
    pub fn end(&self, index: usize) -> usize {
        let measured = self.measured.borrow();
        if index + 1 < measured.count {
            measured.paragraph(index + 1).start
        } else {
            measured.end
        }
    }

    /// The paragraph holding the character at `offset`, or the last paragraph at the end.
    pub fn paragraph_at(&self, offset: usize) -> usize {
        self.measure_until(|measured| measured.end > offset);
        self.partition_point(|start, _, _| start <= offset) - 1
    }

    /// The paragraphs that overlap the band between `top` and `bottom`.
    pub fn visible(&self, top: f32, bottom: f32) -> Range<usize> {
        self.measure_until(|measured| measured.size.y >= bottom);
        let first = self.partition_point(|_, y, height| y + height <= top);
        let last = self.partition_point(|_, y, _| y < bottom);
        first..last.max(first)
    }

    /// The height of the first line.
    pub fn first_line_height(&self) -> f32 {
        let first = self.paragraph(0);
        first.lines().first().map_or(0.0, |line| line.height)
    }

    /// Every line in text order.
    pub fn lines(&self) -> Vec<LineBox> {
        self.measure_until(|_| false);
        (0..self.measured.borrow().count)
            .flat_map(|paragraph| {
                (0..self.paragraph(paragraph).lines().len())
                    .map(move |line| self.line(LineIndex { paragraph, line }))
            })
            .collect()
    }

    pub fn line(&self, index: LineIndex) -> LineBox {
        let paragraph = self.paragraph(index.paragraph);
        let line = &paragraph.lines()[index.line];
        LineBox {
            range: paragraph.start + line.range.start..paragraph.start + line.range.end,
            newline: line.newline,
            top: paragraph.top + line.top,
            height: line.height,
        }
    }

    /// The first line whose bottom is below `y`, or the last line.
    pub fn line_at(&self, y: f32) -> LineIndex {
        self.measure_until(|measured| measured.size.y > y);
        let count = self.measured.borrow().count;
        let paragraph = self
            .partition_point(|_, top, height| top + height <= y)
            .min(count - 1);
        let p = self.paragraph(paragraph);
        let line = p
            .lines()
            .partition_point(|line| p.top + line.top + line.height <= y)
            .min(p.lines().len() - 1);
        LineIndex { paragraph, line }
    }

    pub fn previous_line(&self, index: LineIndex) -> Option<LineIndex> {
        if index.line > 0 {
            return Some(LineIndex {
                line: index.line - 1,
                ..index
            });
        }
        let paragraph = index.paragraph.checked_sub(1)?;
        let line = self.paragraph(paragraph).lines().len() - 1;
        Some(LineIndex { paragraph, line })
    }

    pub fn next_line(&self, index: LineIndex) -> Option<LineIndex> {
        if index.line + 1 < self.paragraph(index.paragraph).lines().len() {
            return Some(LineIndex {
                line: index.line + 1,
                ..index
            });
        }
        let paragraph = index.paragraph + 1;
        self.has(paragraph)
            .then_some(LineIndex { paragraph, line: 0 })
    }

    /// The caret at the leading or trailing edge of the character starting at `offset`. The
    /// leading edge of the end of the text is after the last character, on the last line.
    pub fn caret(&self, offset: usize, trailing: bool) -> Rect {
        let index = self.paragraph_at(offset);
        let paragraph = self.paragraph(index);
        let rect = self.layout(index).caret(offset - paragraph.start, trailing);
        rect.offset(0.0, paragraph.top)
    }

    /// The caret offset nearest a point, as for [`Line::hit`].
    pub fn hit(&self, point: Vector2) -> (usize, bool) {
        self.measure_until(|measured| measured.size.y > point.y);
        let index = self.partition_point(|_, top, _| top <= point.y).max(1) - 1;
        let paragraph = self.paragraph(index);
        let (offset, trailing) = self
            .layout(index)
            .hit(Vector2::new(point.x, point.y - paragraph.top));
        (paragraph.start + offset, trailing)
    }

    /// The rectangles covering a range of text.
    #[cfg(test)]
    pub fn range_bounds(&self, range: Range<usize>) -> Vec<Rect> {
        if range.is_empty() {
            return Vec::new();
        }
        let mut rects = Vec::new();
        let first = self.paragraph_at(range.start);
        for index in (first..).take_while(|&index| self.has(index)) {
            let paragraph = self.paragraph(index);
            if paragraph.start >= range.end {
                break;
            }
            let start = range.start.max(paragraph.start) - paragraph.start;
            let end = range.end.min(self.end(index)) - paragraph.start;
            rects.extend(
                self.layout(index)
                    .range_bounds(start..end)
                    .into_iter()
                    .map(|rect| rect.offset(0.0, paragraph.top)),
            );
        }
        rects
    }

    /// The grapheme clusters of the paragraph holding `offset`.
    pub fn paragraph_clusters(&self, offset: usize) -> Vec<Cluster> {
        self.clusters_of(self.paragraph_at(offset))
    }

    fn clusters_of(&self, index: usize) -> Vec<Cluster> {
        let start = self.start(index);
        let mut clusters = self.layout(index).clusters();
        for cluster in &mut clusters {
            cluster.range = start + cluster.range.start..start + cluster.range.end;
        }
        clusters
    }

    /// The clusters starting before `offset`, nearest first.
    pub fn clusters_before(&self, offset: usize) -> impl Iterator<Item = Cluster> + '_ {
        (0..=self.paragraph_at(offset))
            .rev()
            .flat_map(|index| self.clusters_of(index).into_iter().rev())
            .filter(move |cluster| cluster.range.start < offset)
    }

    /// The clusters ending after `offset`, nearest first.
    pub fn clusters_after(&self, offset: usize) -> impl Iterator<Item = Cluster> + '_ {
        (self.paragraph_at(offset)..)
            .take_while(|&index| self.has(index))
            .flat_map(|index| self.clusters_of(index))
            .filter(move |cluster| cluster.range.end > offset)
    }
}

/// Releases the oldest layouts beyond [`CACHED`], first forgetting paragraphs no document holds.
fn release(cached: &mut VecDeque<Weak<Shaped>>) {
    if cached.len() > CACHED {
        cached.retain(|shaped| shaped.strong_count() > 0);
    }
    while cached.len() > CACHED {
        if let Some(shaped) = cached.pop_front().unwrap().upgrade() {
            shaped.layout.take();
        }
    }
}

impl Measured {
    /// Chunks placed one after another from the start of the text.
    fn new(chunks: impl IntoIterator<Item = Rc<Chunk>>) -> Self {
        let mut measured = Self {
            chunks: Vec::new(),
            count: 0,
            size: Vector2::zero(),
            end: 0,
        };
        for chunk in chunks {
            measured.push(chunk);
        }
        measured
    }

    /// Places a chunk after the others.
    fn push(&mut self, chunk: Rc<Chunk>) {
        let placed = Placed {
            first: self.count,
            start: self.end,
            top: self.size.y,
            chunk,
        };
        self.count += placed.chunk.paragraphs.len();
        self.end += placed.chunk.len;
        self.size = Vector2::new(
            self.size.x.max(placed.chunk.width),
            self.size.y + placed.chunk.height,
        );
        self.chunks.push(placed);
    }

    /// The index of the chunk holding a paragraph.
    fn chunk_of(&self, index: usize) -> usize {
        self.chunks.partition_point(|placed| placed.first <= index) - 1
    }

    fn paragraph(&self, index: usize) -> Paragraph {
        let placed = &self.chunks[self.chunk_of(index)];
        let p = &placed.chunk.paragraphs[index - placed.first];
        Paragraph {
            start: placed.start + p.start,
            top: placed.top + p.top,
            shaped: p.shaped.clone(),
        }
    }

    fn partition_point(&self, pred: impl Fn(usize, f32, f32) -> bool) -> usize {
        let chunk = self.chunks.partition_point(|placed| {
            let p = placed.chunk.paragraphs.last().unwrap();
            pred(placed.start + p.start, placed.top + p.top, p.height())
        });
        let Some(placed) = self.chunks.get(chunk) else {
            return self.count;
        };
        let paragraphs = &placed.chunk.paragraphs;
        placed.first
            + paragraphs
                .partition_point(|p| pred(placed.start + p.start, placed.top + p.top, p.height()))
    }
}

/// The start of the first paragraph after the paragraph starting at `from` at which the text
/// since `from` costs at least `budget` (see [`PARAGRAPH_COST`]), or `limit` if none does.
fn cut(text: &Rope, from: usize, limit: usize, budget: usize) -> usize {
    let mut cost = 0;
    let mut paragraph = from;
    for start in breaks(text, from..limit) {
        cost += start - paragraph + PARAGRAPH_COST;
        paragraph = start;
        if cost >= budget {
            return start;
        }
    }
    limit
}

/// Shapes paragraphs in one batch. A large batch keeps only line metrics, so its layouts are
/// released as it is shaped.
fn shape_all<S: std::ops::Deref<Target = str>>(
    text_system: &TextSystem,
    slices: &[(S, Vec<Run>)],
    wrap: bool,
    width: f32,
    rewrap: Option<f32>,
) -> Vec<Shaped> {
    let texts: Vec<_> = slices
        .iter()
        .map(|(text, runs)| (&**text, runs.clone()))
        .collect();
    let shape = shape(wrap, width);
    if texts.len() <= CACHED {
        let lines = text_system.shape_all(&texts, &shape, |line| line);
        let shaped = lines.into_iter().map(|line| Shaped::new(line, rewrap));
        shaped.collect()
    } else {
        let metrics = text_system.shape_all(&texts, &shape, |line| {
            let newline = line.text().ends_with(is_newline);
            let segments = segments(&line, rewrap);
            (line.lines(), line.size().x, newline, segments)
        });
        let measured = metrics.into_iter();
        measured
            .map(|(lines, width, newline, segments)| {
                Shaped::measured(lines, width, newline, segments, None)
            })
            .collect()
    }
}

/// A shaped paragraph, recorded as the newest holding a layout if it has one.
fn cache(cached: &RefCell<VecDeque<Weak<Shaped>>>, shaped: Shaped) -> Rc<Shaped> {
    let shaped = Rc::new(shaped);
    if shaped.layout.borrow().is_some() {
        cached.borrow_mut().push_back(Rc::downgrade(&shaped));
    }
    shaped
}

fn shape(wrap: bool, width: f32) -> Shape<'static> {
    let mut shape = Shape::line(theme::FONT_FAMILY, theme::BODY_SIZE);
    shape.wrap = wrap;
    shape.width = width;
    shape
}

/// The underline of the paragraph between `start` and `end`, relative to it.
fn runs(underline: Option<&Range<usize>>, start: usize, end: usize) -> Vec<Run> {
    underline
        .filter(|range| range.start < end && range.end > start)
        .map(|range| Run {
            range: range.start.max(start) - start..range.end.min(end) - start,
            underline: true,
            ..Run::default()
        })
        .into_iter()
        .collect()
}

/// The break opportunities of a paragraph that can wrap without shaping, with the font's line
/// height. A tab advances to the next tab stop, so its advance changes when wrapping moves it.
fn segments(line: &TextLine, line_height: Option<f32>) -> Option<(Vec<Segment>, f32)> {
    line_height
        .filter(|_| !line.text().contains('\t'))
        .map(|height| (line.segments(), height))
}

impl Shaped {
    fn new(layout: TextLine, line_height: Option<f32>) -> Self {
        let newline = layout.text().ends_with(is_newline);
        let segments = segments(&layout, line_height);
        Self::measured(
            layout.lines(),
            layout.size().x,
            newline,
            segments,
            Some(layout),
        )
    }

    fn measured(
        mut lines: Vec<LineBox>,
        width: f32,
        newline: bool,
        segments: Option<(Vec<Segment>, f32)>,
        layout: Option<TextLine>,
    ) -> Self {
        // DirectWrite ends a paragraph break with an empty line, which the next paragraph's
        // first line replaces.
        if lines.len() > 1
            && let Some(last) = lines.last()
            && last.range.is_empty()
            && newline
        {
            lines.pop();
        }
        let height = lines.last().map_or(0.0, |line| line.top + line.height);
        // A fallback font can make a line taller than the font's line height, so a paragraph
        // whose lines all have that height has no such font and wraps the same at any width.
        let rewrap = segments.and_then(|(segments, line_height)| {
            lines
                .iter()
                .all(|line| line.height == line_height)
                .then(|| {
                    Rc::new(Rewrap {
                        segments: segments.into(),
                        line_height,
                        newline: lines.last().unwrap().newline,
                    })
                })
        });
        // A paragraph laid out as one line no wider than the box lays out the same way in it.
        let keeps = if lines.len() == 1 {
            Keeps {
                min: width,
                max: f32::INFINITY,
            }
        } else {
            Keeps::NONE
        };
        Self {
            lines,
            height,
            width,
            layout: RefCell::new(layout.map(Rc::new)),
            rewrap,
            keeps,
        }
    }

    /// The paragraph wrapped at `width` from its break opportunities, breaking greedily before
    /// a segment that would overflow a line, as DirectWrite does. Returns `None` if a segment is
    /// wider than `width`, as DirectWrite then breaks within it.
    ///
    /// The lines are the same at any width that makes the same comparisons: no narrower than
    /// any segment or than each line's extent up to its last word, and narrower than each line
    /// extended by the next word.
    fn rewrap(&self, width: f32) -> Option<Self> {
        let rewrap = self.rewrap.as_ref()?;
        if rewrap.segments.iter().any(|segment| segment.word > width) {
            return None;
        }
        let mut keeps = Keeps::ALL;
        let mut lines = Vec::new();
        let (mut start, mut end, mut x, mut widest, mut top) = (0, 0, 0.0f32, 0.0f32, 0.0);
        let mut line = |range: Range<usize>, newline: usize, x: f32| {
            lines.push(LineBox {
                range,
                newline,
                top,
                height: rewrap.line_height,
            });
            top += rewrap.line_height;
            widest = widest.max(x);
        };
        for segment in &rewrap.segments {
            keeps.min = keeps.min.max(segment.word);
            if end > start {
                let extent = x + segment.word;
                if extent > width {
                    keeps.max = keeps.max.min(extent);
                    line(start..end, 0, x);
                    (start, x) = (end, 0.0);
                } else {
                    keeps.min = keeps.min.max(extent);
                }
            }
            x += segment.word + segment.trailing;
            end = segment.end as usize;
        }
        line(start..end, rewrap.newline, x);
        Some(Self {
            lines,
            height: top,
            width: widest,
            layout: RefCell::new(None),
            rewrap: Some(rewrap.clone()),
            keeps,
        })
    }
}
