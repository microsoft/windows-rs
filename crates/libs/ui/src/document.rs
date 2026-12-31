//! Text area layout: one DirectWrite layout per paragraph.
//!
//! A paragraph ends after each newline; CRLF is one break, and the empty line DirectWrite adds
//! after a break is dropped. An edit reshapes only the paragraphs between the unchanged head and
//! tail, and paint, hit testing, and navigation touch only the paragraphs they need.
//!
//! A width change keeps paragraphs whose line breaks hold at the new width. Others wrap
//! without shaping from their recorded break opportunities and font metrics (`Rewrap`). Each
//! line takes the greatest distances above and below the baseline of the runs it covers.
//! Whitespace hangs, so whitespace-only segments join the previous segment's trailing whitespace.
//! Shape again for tabs, vertical tabs, form feeds, missing or inconsistent run metrics, or a
//! segment wider than the box (DirectWrite then breaks inside the word). Debug builds check
//! predicted lines against each layout shaped on demand.
//!
//! A large text is measured from the top: [`FIRST`] when the document is made, then one
//! [`BATCH`] per tick for the first pending field across all windows, so more fields or windows
//! do not add work per frame; the window animates meanwhile. Queries that reach unmeasured text
//! measure up to it, dragging the scrollbar into the estimate measures to the thumb at once (so
//! it can jump), and a UIA client or Ctrl+End measures everything. An edit on a pending document
//! first measures past the change, so the unmeasured text is unchanged. Paragraph breaks are
//! found by a byte scan of the rope's pieces.
//!
//! Batches are shaped in runs of about 16 KB that at most 8 workers take in turn, since
//! DirectWrite contention beyond that adds CPU without saving wall time. A batch of more than
//! [`CACHED`] paragraphs keeps only line metrics, and at most [`CACHED`] layouts (about 22 KB
//! each) are kept, oldest released first.

use super::*;
use std::rc::Weak;

/// The character a password field displays for each character of its text.
const MASK: char = '\u{25CF}';

/// A UTF-8 offset into displayed text, which differs from the model text while a composition
/// replaces the selection or a mask hides each character of a password. A model offset becomes
/// one only through a [`Projection`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Shown(usize);

impl Shown {
    /// An offset already in displayed text, as read from that text or reported by assistive
    /// technology, which reads it.
    pub fn new(offset: usize) -> Self {
        Self(offset)
    }

    pub fn get(self) -> usize {
        self.0
    }
}

/// How a field's displayed text relates to its model text, and the one place offsets cross
/// between them.
///
/// Displayed text is what the field shapes, paints, hit tests, and reports to assistive
/// technology. A composition shows in place of the selection until committed, and a password
/// shows a mask for each character; a password field has no IME, so the two never combine.
/// Every edit that takes a displayed offset commits the composition first, so displayed offsets
/// map to the text after committing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Projection {
    Plain,
    /// The model text of a password, masked when displayed.
    Masked(Rope),
    /// A composition `inserted` bytes long shows in place of `replaced`, with the caret `cursor`
    /// bytes into it.
    Composing {
        replaced: Range<usize>,
        inserted: usize,
        cursor: usize,
    },
}

/// A mask for each character of `text`.
pub(crate) fn mask(text: &Rope) -> Rope {
    let count = text.chars(0..text.len()).count();
    Rope::from(MASK.to_string().repeat(count))
}

impl Projection {
    /// The displayed offset of a model offset. Offsets inside a character round down, and those
    /// inside a selection a composition replaces move to the composition's start.
    pub fn show(&self, offset: usize) -> Shown {
        match self {
            Self::Plain => Shown(offset),
            Self::Masked(text) => {
                let offset = floor_boundary(text, offset);
                Shown(text.chars(0..offset).count() * MASK.len_utf8())
            }
            Self::Composing {
                replaced, inserted, ..
            } => Shown(if offset <= replaced.start {
                offset
            } else if offset >= replaced.end {
                offset - replaced.len() + inserted
            } else {
                replaced.start
            }),
        }
    }

    pub fn show_range(&self, range: Range<usize>) -> Range<Shown> {
        self.show(range.start)..self.show(range.end)
    }

    /// The displayed range of the text being composed.
    pub fn composed(&self) -> Option<Range<usize>> {
        match self {
            Self::Composing {
                replaced, inserted, ..
            } => Some(replaced.start..replaced.start + inserted),
            _ => None,
        }
    }

    /// The smallest model range whose text includes everything displayed in `range`. Text a
    /// composition shows stands for the selection it replaces.
    pub fn covering(&self, range: Range<Shown>) -> Range<usize> {
        match self {
            Self::Composing {
                replaced, inserted, ..
            } => {
                let hide = |offset: usize, inside: usize| {
                    if offset <= replaced.start {
                        offset
                    } else if offset >= replaced.start + inserted {
                        offset - inserted + replaced.len()
                    } else {
                        inside
                    }
                };
                hide(range.start.0, replaced.start)..hide(range.end.0, replaced.end)
            }
            _ => self.committed(range.start)..self.committed(range.end),
        }
    }

    /// The displayed caret for the model's `caret`, which is in the composition while there is
    /// one.
    pub fn caret(&self, caret: usize) -> Shown {
        match self {
            Self::Composing {
                replaced, cursor, ..
            } => Shown(replaced.start + cursor),
            _ => self.show(caret),
        }
    }

    /// The model offset, after committing the composition, of a displayed offset. A mask stands
    /// for one character, and an offset inside a mask rounds down.
    pub fn committed(&self, offset: Shown) -> usize {
        match self {
            Self::Masked(text) => (text.chars(0..text.len()))
                .take(offset.0 / MASK.len_utf8())
                .map(char::len_utf8)
                .sum(),
            _ => offset.0,
        }
    }
}

/// Text shaped one paragraph at a time, so an edit reshapes only the paragraphs it touches and
/// drawing and queries visit only the paragraphs they need. Offsets are UTF-8 byte offsets into
/// [`text`](Self::text), and positions are relative to the document origin, with paragraphs
/// stacked from the top.
///
/// Paragraphs are grouped in chunks whose offsets and positions are relative to the chunk, so a
/// document made from an edit shares the chunks the edit leaves unchanged with the old one, and
/// its cost follows the size of the edit rather than the number of paragraphs.
///
/// A large text is measured from the top: a document shapes the paragraphs costing about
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
    font: Font,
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

/// How much text a new document measures before the rest is estimated, in bytes plus
/// [`PARAGRAPH_COST`] for each paragraph.
pub(crate) const FIRST: usize = 64 * 1024;

/// How much text a document measures at a time past the measured paragraphs, as for [`FIRST`]:
/// about 7 ms of shaping on 8 threads, so a frame that measures a batch is not dropped.
pub(crate) const BATCH: usize = 256 * 1024;

/// A wrapped paragraph at least this long is shaped in pieces of about [`PIECE`] bytes, which
/// shape in parallel and are reused when an edit leaves them unchanged. Its lines are wrapped
/// from their break opportunities and kept as soft paragraphs of about [`PIECE`] bytes, so
/// drawing and queries shape only the soft paragraphs they reach.
const LONG: usize = 16 * 1024;

/// The length of the pieces a long paragraph is shaped in and of its soft paragraphs.
const PIECE: usize = 4 * 1024;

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

/// A measured chunk of paragraphs where a document places it. Documents made from one another
/// share the chunks an edit did not touch.
pub(crate) struct MeasuredChunk {
    chunk: Rc<Chunk>,
    pub start: usize,
    pub top: f32,
}

impl MeasuredChunk {
    /// The identity of the chunk while it is held.
    pub fn key(&self) -> *const () {
        Rc::as_ptr(&self.chunk).cast()
    }

    /// Its lines, relative to its start and top.
    pub fn lines(&self) -> impl Iterator<Item = LineBox> + '_ {
        self.chunk.paragraphs.iter().flat_map(|paragraph| {
            paragraph.lines().iter().map(|line| LineBox {
                range: paragraph.start + line.range.start..paragraph.start + line.range.end,
                newline: line.newline,
                top: paragraph.top + line.top,
                height: line.height,
            })
        })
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
    /// Whether this is a soft paragraph of a long paragraph that the next paragraph continues.
    continues: bool,
}

/// Break opportunities and run metrics for laying out a paragraph at another width.
struct Rewrap {
    segments: Box<[Segment]>,
    /// Cluster advances, grouped by word and trailing whitespace when all sums are exact.
    advances: Box<[f32]>,
    bands: Box<[Band]>,
    /// The length of the paragraph break ending the last line.
    newline: usize,
}

/// A line of a document: the index of its paragraph and of the line within that paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LineIndex {
    paragraph: usize,
    line: usize,
}

/// Whether a hard line break ends between these characters. CRLF is one break.
pub(crate) fn hard_break(before: Option<char>, at: Option<char>) -> bool {
    match before {
        Some('\r') => at != Some('\n'),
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
    /// Shapes `text` in `font`, underlining `underline`, and reusing the paragraphs of `old`
    /// whose text and underline are unchanged and that lay out the same way at `width`. Nothing
    /// is reused from a document in another font.
    pub fn new(
        old: Option<&Self>,
        text: Rope,
        underline: Option<Range<usize>>,
        wrap: bool,
        width: f32,
        font: Font,
        text_system: &TextSystem,
    ) -> Self {
        let old = old.filter(|old| old.font == font);
        let old = old.filter(|old| old.wrap == wrap);
        // A resize alone needs no edit. If both arrive together, apply the edit at the new width.
        let rewrapped = old
            .filter(|old| wrap && old.width != width)
            .map(|old| old.at_width(width));
        let old = match rewrapped {
            Some(resized) if resized.underline == underline && resized.text == text => {
                return resized;
            }
            Some(ref resized) => Some(resized),
            None => old,
        };
        // A change that reaches the text the old document has not measured leaves none of its
        // measured paragraphs after the change, so the new text is measured from the change
        // rather than measuring the old text first.
        let unmeasured = old.is_some_and(|old| old.pending() && old.changes_unmeasured(&text));
        let (head, mut tail, prefix, suffix) = match old {
            Some(old) => old.reusable(&text, underline.as_ref()),
            None => (0, 0, 0, 0),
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
        if unmeasured {
            (tail, removed) = (0, old_count);
            middle_end = cut(&text, start, text.len(), FIRST);
            end = middle_end;
        }
        // A large changed text is measured from its start and the rest is estimated. The
        // paragraphs after it are measured again later unless they hold more text than it.
        if !unmeasured && end - middle_end < middle_end - start {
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

        let rebuilt = measured.map_or(0..0, |old| old.rebuilt(head, removed, middle.len()));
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
        let ranges: Vec<_> = (0..layout.len())
            .filter(|&index| layout[index].1.is_none())
            .map(|index| layout[index].0..paragraph_end(index))
            .collect();
        let reuse = old.map_or_else(Vec::new, |old| {
            old.soft_reuse(&text, head..removed.max(head), prefix, suffix)
        });

        // The newly shaped layouts are the newest.
        let cached = old.map_or_else(Rc::default, |old| old.cached.clone());
        let shaper = Shaper {
            text: &text,
            underline: underline.as_ref(),
            wrap,
            width,
            font,
            text_system,
            cached: &cached,
        };
        let mut shaped = shaper.paragraphs(&ranges, &reuse).into_iter();
        drop(reuse);
        let paragraphs: Vec<_> = layout
            .into_iter()
            .flat_map(|(start, reused)| match reused {
                Some(reused) => vec![(start, reused)],
                None => shaped.next().unwrap(),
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
            font,
            text_system: text_system.clone(),
            cached,
        }
    }

    /// Whether the change from this document's text to `text` reaches the text it has not
    /// measured. Otherwise that text is unchanged in `text`, and so is the break before it, so it
    /// still starts a paragraph; it is shaped later with the new underline.
    fn changes_unmeasured(&self, text: &Rope) -> bool {
        let (old, new) = (&self.text, text);
        // The common prefix and suffix can overlap when the change repeats the text around it.
        // The suffix must not reach into the prefix, or the measured paragraphs reused before
        // the change could end past the unmeasured text in `text`.
        let prefix = old.common_prefix(new);
        // Unchanged text (a new width or underline) keeps the unmeasured text where it is.
        if prefix == old.len() && prefix == new.len() {
            return false;
        }
        let suffix = (old.common_suffix(new))
            .min(old.len() - prefix)
            .min(new.len() - prefix);
        old.len() - suffix >= self.measured.borrow().end
    }

    /// The document wrapped at another width. A chunk whose paragraphs all keep their lines at
    /// `width` is shared; in the others, each paragraph keeps its lines, wraps from its break
    /// opportunities, or is shaped again. The soft paragraphs of a long paragraph wrap together.
    fn at_width(&self, width: f32) -> Self {
        let measured = self.measured.borrow();
        let shaper = Shaper {
            wrap: true,
            width,
            ..self.shaper()
        };
        let placed = &measured.chunks;
        let mut all = Vec::new();
        let mut index = 0;
        while index < placed.len() {
            if placed[index].chunk.keeps.contains(width) {
                all.push(placed[index].chunk.clone());
                index += 1;
                continue;
            }
            // A chunk is rebuilt with its own boundaries, so tops add up as when it was measured,
            // unless a long paragraph's soft paragraphs continue into the next chunk. Soft
            // paragraphs never keep their lines, so neither does any chunk holding them.
            let first = index;
            index += 1;
            while (placed[index - 1].chunk.paragraphs.last()).is_some_and(|p| p.shaped.continues) {
                index += 1;
            }
            let run = &placed[first..index];
            let mut paragraphs = (run.iter())
                .flat_map(|placed| {
                    let held = placed.chunk.paragraphs.iter();
                    held.map(|p| (placed.start + p.start, &p.shaped))
                })
                .peekable();
            let end = run
                .last()
                .map(|placed| placed.start + placed.chunk.len)
                .unwrap();
            let mut wrapped = Vec::with_capacity(run[0].chunk.paragraphs.len());
            // Shape the paragraphs that need it in one batch, then merge them by start.
            let mut ranges = Vec::new();
            while let Some((start, shaped)) = paragraphs.next() {
                if shaped.keeps.contains(width) {
                    wrapped.push((start, shaped.clone()));
                    continue;
                }
                if shaped.continues {
                    let mut group = vec![(start, shaped.clone())];
                    while group.last().unwrap().1.continues {
                        let (at, piece) = paragraphs.next().unwrap();
                        group.push((at, piece.clone()));
                    }
                    let range = start..paragraphs.peek().map_or(end, |p| p.0);
                    let joined = joined(group.iter().map(|(at, p)| (at - start, &**p)));
                    if let Some(soft) = shaper.soft(range.clone(), &joined, &group) {
                        wrapped.extend(soft);
                    } else {
                        ranges.push(range);
                    }
                    continue;
                }
                let range = start..paragraphs.peek().map_or(end, |p| p.0);
                // A long paragraph left whole because it had nowhere to split at its old width
                // may split at this one.
                let split = (shaped.rewrap.as_ref())
                    .filter(|_| range.len() >= LONG && splittable(shaper.text, range.clone()))
                    .and_then(|rewrap| shaper.soft(range.clone(), rewrap, &[]))
                    .filter(|soft| soft.len() > 1);
                if let Some(soft) = split {
                    wrapped.extend(soft);
                } else if let Some(kept) = shaped.rewrap(width) {
                    wrapped.push((start, Rc::new(kept)));
                } else {
                    ranges.push(range);
                }
            }
            if !ranges.is_empty() {
                let mut merged = Vec::with_capacity(wrapped.len() + ranges.len());
                let mut ready = wrapped.into_iter().peekable();
                for paragraph in shaper.paragraphs(&ranges, &[]).into_iter().flatten() {
                    while let Some(p) = ready.next_if(|p| p.0 < paragraph.0) {
                        merged.push(p);
                    }
                    merged.push(paragraph);
                }
                merged.extend(ready);
                wrapped = merged;
            }
            if let [placed] = run {
                let held = wrapped.into_iter().map(|(at, p)| (at - placed.start, p));
                all.push(Chunk::new(held, placed.chunk.len));
            } else {
                all.extend(chunks(wrapped, end));
            }
        }
        let wrapped = Measured::new(all);
        debug_assert_eq!(wrapped.end, measured.end);
        release(&mut self.cached.borrow_mut());

        Self {
            text: self.text.clone(),
            measured: RefCell::new(wrapped),
            underline: self.underline.clone(),
            wrap: true,
            width,
            font: self.font,
            text_system: self.text_system.clone(),
            cached: self.cached.clone(),
        }
    }

    pub fn font(&self) -> Font {
        self.font
    }

    /// Whether the lines wrap at the document's width.
    pub fn wraps(&self) -> bool {
        self.wrap
    }

    pub fn composing(&self) -> bool {
        self.underline.is_some()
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
        let ranges: Vec<_> = (0..starts.len())
            .map(|index| starts[index]..starts.get(index + 1).copied().unwrap_or(end))
            .collect();
        let shaped = self.shaper().paragraphs(&ranges, &[]);
        let paragraphs = shaped.into_iter().flatten().collect();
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

    #[cfg(test)]
    pub fn advance_count(&self, index: usize) -> usize {
        let shaped = self.paragraph(index).shaped;
        shaped.rewrap.as_ref().unwrap().advances.len()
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
            &self.font.shape(self.wrap, self.width),
            &runs(self.underline.as_ref(), start, end),
        ));
        debug_assert!(
            shaped.rewrap.is_none() || {
                let lines = paragraph_lines(&layout);
                lines.len() == shaped.lines.len()
                    && lines
                        .iter()
                        .zip(&shaped.lines)
                        .all(|(a, b)| a.range == b.range && a.height == b.height)
            },
            "predicted lines differ from the shaped layout"
        );
        *shaped.layout.borrow_mut() = Some(layout.clone());
        let mut cached = self.cached.borrow_mut();
        cached.push_back(Rc::downgrade(&shaped));
        release(&mut cached);
        layout
    }

    /// How many paragraphs at the start and end of the document `text` with `underline` leaves
    /// unchanged, and the lengths of the unchanged text before and after the change.
    fn reusable(
        &self,
        text: &Rope,
        underline: Option<&Range<usize>>,
    ) -> (usize, usize, usize, usize) {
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
        // A soft paragraph wraps with the rest of its paragraph, so whole paragraphs are kept.
        while head > 0 && self.paragraph(head - 1).shaped.continues {
            head -= 1;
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
            if start != 0 && !hard_break(text.char_before(start), text.char_after(start)) {
                tail = index + 1;
            }
            index += 1;
        }
        while tail < count && tail > 0 && self.paragraph(tail - 1).shaped.continues {
            tail += 1;
        }
        (head, count - tail, prefix, suffix)
    }

    /// The soft paragraphs among `paragraphs` whose text, and the characters around it that
    /// decide where a paragraph splits, are unchanged in `text`, at their starts in it. The
    /// start and end of the text count as characters, since text added there would continue
    /// the piece's first or last word.
    fn soft_reuse(
        &self,
        text: &Rope,
        paragraphs: Range<usize>,
        prefix: usize,
        suffix: usize,
    ) -> Vec<(usize, Rc<Shaped>)> {
        let len = self.text.len();
        let shift = text.len() as isize - len as isize;
        let mut reuse: Vec<_> = paragraphs
            .filter_map(|index| {
                let p = self.paragraph(index);
                let soft =
                    p.shaped.continues || index > 0 && self.paragraph(index - 1).shaped.continues;
                if !soft {
                    return None;
                }
                let end = p.start + p.shaped.len() + 1;
                let start = p.start.checked_sub(2);
                if end <= prefix {
                    Some((p.start, p.shaped))
                } else if start.is_some_and(|start| start >= len - suffix) {
                    Some((p.start.wrapping_add_signed(shift), p.shaped))
                } else {
                    None
                }
            })
            .collect();
        reuse.sort_by_key(|(start, _)| *start);
        reuse
    }

    /// Shapes this document's text at its width.
    fn shaper(&self) -> Shaper<'_> {
        Shaper {
            text: &self.text,
            underline: self.underline.as_ref(),
            wrap: self.wrap,
            width: self.width,
            font: self.font,
            text_system: &self.text_system,
            cached: &self.cached,
        }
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

    /// Measures through the bottom of the viewport, or to the end if it is nearer.
    pub fn measure_to(&self, bottom: f32) {
        self.measure_until(|measured| measured.size.y >= bottom);
    }

    /// The paragraphs that overlap the band between `top` and `bottom`.
    pub fn visible(&self, top: f32, bottom: f32) -> Range<usize> {
        self.measure_to(bottom);
        let first = self.partition_point(|_, y, height| y + height <= top);
        let last = self.partition_point(|_, y, _| y < bottom);
        first..last.max(first)
    }

    /// The height of the first line.
    pub fn first_line_height(&self) -> f32 {
        let first = self.paragraph(0);
        first.lines().first().map_or(0.0, |line| line.height)
    }

    /// The chunks of paragraphs measured so far, and where the text after them starts.
    pub fn measured_chunks(&self) -> (Vec<MeasuredChunk>, usize) {
        let measured = self.measured.borrow();
        let chunks = measured.chunks.iter().map(|placed| MeasuredChunk {
            chunk: Rc::clone(&placed.chunk),
            start: placed.start,
            top: placed.top,
        });
        (chunks.collect(), measured.end)
    }

    /// Every line in text order.
    #[cfg(test)]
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
    pub fn caret(&self, offset: Shown, trailing: bool) -> Rect {
        let offset = offset.0;
        let index = self.paragraph_at(offset);
        let paragraph = self.paragraph(index);
        let rect = self.layout(index).caret(offset - paragraph.start, trailing);
        rect.offset(0.0, paragraph.top)
    }

    /// The caret offset nearest a point, as for [`Line::hit`].
    pub fn hit(&self, point: Vector2) -> (Shown, bool) {
        self.measure_until(|measured| measured.size.y > point.y);
        let index = self.partition_point(|_, top, _| top <= point.y).max(1) - 1;
        let paragraph = self.paragraph(index);
        let (offset, trailing) = self
            .layout(index)
            .hit(Vector2::new(point.x, point.y - paragraph.top));
        (Shown(paragraph.start + offset), trailing)
    }

    /// The caret rectangle at an offset. A caret at the end of the text, or `upstream` of a soft
    /// line break, follows the character before it.
    pub fn caret_at(&self, offset: Shown, upstream: bool) -> Rect {
        match self.text.char_before(offset.0) {
            Some(previous)
                if (upstream || offset.0 == self.text.len()) && !is_newline(previous) =>
            {
                self.caret(Shown(offset.0 - previous.len_utf8()), true)
            }
            _ => self.caret(offset, false),
        }
    }

    /// `offset`, or the character boundary before it, within the text.
    pub fn floor(&self, offset: Shown) -> Shown {
        Shown(floor_boundary(&self.text, offset.0))
    }

    /// The start of a line, or its end before any newline. The end of a line that wraps without
    /// a newline is upstream of the break.
    pub fn line_edge(&self, index: LineIndex, end: bool) -> (Shown, bool) {
        let line = self.line(index);
        if !end {
            (Shown(line.range.start), false)
        } else if line.newline > 0 {
            (Shown(line.range.end - line.newline), false)
        } else if self.next_line(index).is_none() {
            (Shown(self.text.len()), false)
        } else {
            (Shown(line.range.end), true)
        }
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

    /// The chunks holding the paragraphs from `head` to `removed`, which an edit replaces with
    /// `added` paragraphs, extended by neighbors while they would hold fewer than half a chunk's
    /// paragraphs. A long paragraph counts as one here, however many soft paragraphs it has.
    fn rebuilt(&self, head: usize, removed: usize, added: usize) -> Range<usize> {
        let first = self.chunk_of(head);
        let last = if removed > head {
            self.chunk_of(removed - 1)
        } else {
            first
        };
        let mut rebuilt = first..last + 1;
        let held = |range: &Range<usize>| {
            self.chunks[range.clone()]
                .iter()
                .map(|placed| placed.chunk.paragraphs.len())
                .sum::<usize>()
        };
        while (held(&rebuilt) + added).saturating_sub(removed - head) < PARAGRAPHS / 2 {
            if rebuilt.end < self.chunks.len() {
                rebuilt.end += 1;
            } else if rebuilt.start > 0 {
                rebuilt.start -= 1;
            } else {
                break;
            }
        }
        rebuilt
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

/// Only whole paragraphs need width intervals, and only small batches keep their layouts.
/// A temporary piece contributes break opportunities to the paragraph it belongs to.
fn shape_all<S: std::ops::Deref<Target = str>>(
    text_system: &TextSystem,
    slices: &[(S, Vec<Run>)],
    font: Font,
    wrap: bool,
    width: f32,
    whole: bool,
) -> Vec<Shaped> {
    let texts: Vec<_> = slices
        .iter()
        .map(|(text, runs)| (&**text, runs.clone()))
        .collect();
    let shape = font.shape(wrap, width);
    let keep = whole && texts.len() <= CACHED;
    // Document runs only add underlines, so the font is the same throughout the batch.
    // If printable ASCII and paragraph breaks all have the same metrics, measure them
    // once rather than collecting positioned glyphs for every paragraph.
    let ascii = if wrap && texts.len() > 1 {
        let sample: String = (' '..='~').chain(['\r', '\n']).collect();
        let layout = text_system.shape(&sample, &font.shape(false, f32::INFINITY), &[]);
        match layout.bands().as_deref() {
            Some([band]) => Some(*band),
            _ => None,
        }
    } else {
        None
    };
    let metrics = text_system.shape_all(&texts, &shape, |layout| {
        let lines = paragraph_lines(&layout);
        let extent = layout.size().x;
        let rewrap = if wrap {
            Rewrap::new(&layout, &lines, ascii, whole)
        } else {
            None
        };
        let keeps = if !whole {
            Keeps::NONE
        } else if lines.len() == 1 {
            Keeps {
                min: extent,
                max: f32::INFINITY,
            }
        } else {
            rewrap
                .as_ref()
                .map_or(Keeps::NONE, |r| r.keeps(width, &lines))
        };
        (lines, extent, rewrap, keeps, keep.then_some(layout))
    });
    metrics
        .into_iter()
        .map(|(lines, width, rewrap, keeps, layout)| Shaped {
            height: lines.last().map_or(0.0, |line| line.top + line.height),
            lines,
            width,
            layout: RefCell::new(layout.map(Rc::new)),
            rewrap: rewrap.map(Rc::new),
            keeps,
            continues: false,
        })
        .collect()
}

/// A shaped paragraph, recorded as the newest holding a layout if it has one.
fn cache(cached: &RefCell<VecDeque<Weak<Shaped>>>, shaped: Shaped) -> Rc<Shaped> {
    let shaped = Rc::new(shaped);
    if shaped.layout.borrow().is_some() {
        cached.borrow_mut().push_back(Rc::downgrade(&shaped));
    }
    shaped
}

/// The font of a text field's document.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Font {
    pub family: &'static str,
    pub size: f32,
}

impl Font {
    #[cfg(test)]
    pub const STANDARD: Self = Self::of(&Metrics::STANDARD);

    /// The theme's text font.
    pub const fn of(metrics: &Metrics) -> Self {
        Self {
            family: metrics.font_family,
            size: metrics.body_font_size(),
        }
    }

    pub fn shape(self, wrap: bool, width: f32) -> Shape<'static> {
        let mut shape = Shape::line(self.family, self.size);
        shape.wrap = wrap;
        shape.width = width;
        shape
    }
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

/// DirectWrite ends a paragraph break with an empty line, which the next paragraph replaces.
fn paragraph_lines(layout: &TextLine) -> Vec<LineBox> {
    let mut lines = layout.lines();
    if lines.len() > 1
        && lines.last().unwrap().range.is_empty()
        && layout.text().ends_with(is_newline)
    {
        lines.pop();
    }
    lines
}

impl Shaped {
    /// The length of the text.
    fn len(&self) -> usize {
        self.lines.last().map_or(0, |line| line.range.end)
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
        let mut lines = Vec::new();
        let mut widest = 0.0f32;
        let keeps = rewrap.wrap(width, |line, x| {
            widest = widest.max(x);
            lines.push(line);
        })?;
        Some(Self {
            height: lines.last().map_or(0.0, |line| line.top + line.height),
            lines,
            width: widest,
            layout: RefCell::new(None),
            rewrap: Some(rewrap.clone()),
            keeps,
            continues: false,
        })
    }
}

/// Common fonts use 2048 design units per em. If every advance is a nonnegative
/// integer at this scale and the total fits in the significand of an f32, every
/// partial sum is exact, regardless of the line start or order of addition.
fn compact_advances(segments: &mut [Segment], advances: &mut Vec<f32>) {
    let mut remaining = 1 << f32::MANTISSA_DIGITS;
    for &advance in advances.iter() {
        let scaled = advance * 2048.0;
        let units = scaled as u32;
        if units > remaining || units as f32 != scaled {
            return;
        }
        remaining -= units;
    }

    let (mut read, mut write) = (0, 0);
    for segment in segments {
        for end in [&mut segment.word, &mut segment.trailing] {
            let next = *end as usize;
            if read < next {
                advances[write] = advances[read..next].iter().sum();
                write += 1;
                read = next;
            }
            *end = write as u32;
        }
    }
    advances.truncate(write);
}

impl Rewrap {
    fn new(layout: &TextLine, lines: &[LineBox], ascii: Option<Band>, whole: bool) -> Option<Self> {
        // Tabs depend on position, and vertical tabs and form feeds force breaks.
        let text = layout.text();
        if text.is_empty() || text.contains(['\t', '\u{B}', '\u{C}']) {
            return None;
        }
        let bands = if let Some(band) = ascii
            && text
                .bytes()
                .all(|b| matches!(b, b' '..=b'~' | b'\r' | b'\n'))
        {
            Box::from([Band {
                end: u32::try_from(text.len()).unwrap(),
                ..band
            }])
        } else {
            layout.bands()?.into_boxed_slice()
        };
        let mut remaining = &bands[..];
        if lines
            .iter()
            .any(|line| line_height(&mut remaining, line.range.end) != line.height)
        {
            return None;
        }
        let (mut segments, mut advances) = layout.segments();
        // A long paragraph can split on resize. Its pieces can later join a different
        // paragraph whose total exceeds the exact range.
        if whole && text.len() < LONG {
            compact_advances(&mut segments, &mut advances);
        }
        Some(Self {
            segments: segments.into(),
            advances: advances.into(),
            bands,
            newline: lines.last()?.newline,
        })
    }

    /// Trust the width interval only when the predicted breaks match DirectWrite.
    fn keeps(&self, width: f32, lines: &[LineBox]) -> Keeps {
        let mut actual = lines.iter();
        let mut same = true;
        let keeps = self.wrap(width, |line, _| {
            same &= actual.next().is_some_and(|a| a.range == line.range);
        });
        keeps
            .filter(|_| same && actual.next().is_none())
            .unwrap_or(Keeps::NONE)
    }

    /// A soft paragraph starts and ends between segments but can cut through a font run.
    fn slice(&self, range: Range<usize>, newline: usize) -> Self {
        let start = u32::try_from(range.start).unwrap();
        let end = u32::try_from(range.end).unwrap();
        let from = self
            .segments
            .partition_point(|segment| segment.end <= start);
        let to = self.segments.partition_point(|segment| segment.end <= end);
        let segments = &self.segments[from..to];
        let first = from
            .checked_sub(1)
            .map_or(0, |last| self.segments[last].trailing);
        let last = segments.last().map_or(first, |segment| segment.trailing);
        let advances = self.advances[first as usize..last as usize].into();
        let segments = segments
            .iter()
            .map(|segment| Segment {
                end: segment.end - start,
                word: segment.word - first,
                trailing: segment.trailing - first,
            })
            .collect();
        let from = self.bands.partition_point(|band| band.end <= start);
        let to = self.bands.partition_point(|band| band.end < end);
        let bands = self.bands[from..=to]
            .iter()
            .map(|band| Band {
                end: band.end.min(end) - start,
                ..*band
            })
            .collect();
        Self {
            segments,
            advances,
            bands,
            newline,
        }
    }

    /// Breaks segments greedily within `width`, before a segment that would overflow a line, with
    /// the same `f32` sums as DirectWrite. Gives each line with its width including trailing
    /// whitespace, and the widths that make the same comparisons. Returns `None` if a segment is
    /// wider than `width`, as DirectWrite then breaks within it.
    fn wrap(&self, width: f32, mut emit: impl FnMut(LineBox, f32)) -> Option<Keeps> {
        let mut bands = &self.bands[..];
        let mut keeps = Keeps::ALL;
        let sum = |x: f32, advances: &[f32]| advances.iter().fold(x, |x, advance| x + advance);
        let (mut start, mut end, mut x, mut top) = (0, 0, 0.0f32, 0.0);
        let mut cluster = 0;
        for segment in &self.segments {
            let word = &self.advances[cluster..segment.word as usize];
            cluster = segment.trailing as usize;
            let trailing = &self.advances[segment.word as usize..cluster];
            let mut extent = sum(x, word);
            if extent > width && end > start {
                keeps.max = keeps.max.min(extent);
                let line = LineBox {
                    range: start..end,
                    newline: 0,
                    top,
                    height: line_height(&mut bands, end),
                };
                top += line.height;
                emit(line, x);
                start = end;
                extent = sum(0.0, word);
            }
            if extent > width {
                return None;
            }
            keeps.min = keeps.min.max(extent);
            x = sum(extent, trailing);
            end = segment.end as usize;
        }
        let line = LineBox {
            range: start..end,
            newline: self.newline,
            top,
            height: line_height(&mut bands, end),
        };
        emit(line, x);
        Some(keeps)
    }
}

/// A line takes its ascent and descent independently. Keep a run that spans the break
/// for the next line too.
fn line_height(bands: &mut &[Band], end: usize) -> f32 {
    let mut above = 0.0f32;
    let mut below = 0.0f32;
    while let Some((band, rest)) = bands.split_first() {
        above = above.max(band.above);
        below = below.max(band.below);
        if band.end as usize <= end {
            *bands = rest;
        }
        if band.end as usize >= end {
            break;
        }
    }
    above + below
}

/// Join consecutive pieces, each with its start relative to the first.
fn joined<'a>(paragraphs: impl Iterator<Item = (usize, &'a Shaped)>) -> Rewrap {
    let mut segments = Vec::new();
    let mut advances = Vec::new();
    let mut bands = Vec::new();
    let mut newline = 0;
    for (start, shaped) in paragraphs {
        let base = u32::try_from(start).unwrap();
        let held = shaped.rewrap.as_ref().unwrap();
        newline = held.newline;
        for band in &held.bands {
            Band {
                end: band.end + base,
                ..*band
            }
            .append_to(&mut bands);
        }
        let first = u32::try_from(advances.len()).unwrap();
        segments.extend(held.segments.iter().map(|segment| Segment {
            end: segment.end + base,
            word: segment.word + first,
            trailing: segment.trailing + first,
        }));
        advances.extend_from_slice(&held.advances);
    }
    Rewrap {
        segments: segments.into(),
        advances: advances.into(),
        bands: bands.into(),
        newline,
    }
}

/// Whether a long paragraph can split at `offset`: before an ASCII letter after one space,
/// itself after an ASCII letter, digit, or closing punctuation. The line breaking rules always
/// allow a break there (UAX #14 LB18; an opening bracket or initial quote before the space
/// would prevent it), and with the left-to-right reading direction the letter is strong and
/// resolves bidi levels the same on both sides, so either side shapes and breaks alone as
/// within the whole paragraph.
fn splits_at(text: &Rope, offset: usize) -> bool {
    let before = |ch: Option<char>| {
        ch.is_some_and(|ch| {
            ch.is_ascii_alphanumeric()
                || matches!(
                    ch,
                    '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '%' | '\'' | '"'
                )
        })
    };
    offset >= 2
        && text.char_before(offset) == Some(' ')
        && before(text.char_before(offset - 1))
        && text
            .char_after(offset)
            .is_some_and(|ch| ch.is_ascii_alphabetic())
}

/// The first offset in `from..limit` where a long paragraph can split.
fn split_after(text: &Rope, from: usize, limit: usize) -> Option<usize> {
    let mut from = from;
    if from >= limit {
        return None;
    }
    while from < limit && !text.is_char_boundary(from) {
        from += 1;
    }
    let mut base = from;
    for chunk in text.chunks_in(from..limit) {
        for (index, byte) in chunk.bytes().enumerate() {
            let offset = base + index + 1;
            if byte == b' ' && offset < limit && splits_at(text, offset) {
                return Some(offset);
            }
        }
        base += chunk.len();
    }
    None
}

/// Whether a long paragraph can be shaped in pieces: tabs, vertical tabs, and form feeds do not
/// wrap without shaping, and with right-to-left or Arabic number characters or explicit bidi
/// controls, bidi levels (bracket pairs, embeddings, isolates) resolve across pieces. Without
/// them, every character resolves left to right.
fn splittable(text: &Rope, range: Range<usize>) -> bool {
    let plain = |ch: char| {
        !matches!(ch,
            '\t' | '\u{B}' | '\u{C}'
            | '\u{590}'..='\u{8FF}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FB1D}'..='\u{FDFF}'
            | '\u{FE70}'..='\u{FEFF}'
            | '\u{10800}'..='\u{10FFF}'
            | '\u{1E800}'..='\u{1EFFF}')
    };
    text.chunks_in(range).all(|chunk| {
        if chunk.is_ascii() {
            !chunk.contains(['\t', '\u{B}', '\u{C}'])
        } else {
            chunk.chars().all(plain)
        }
    })
}

/// What shaping a document's paragraphs needs.
struct Shaper<'a> {
    text: &'a Rope,
    underline: Option<&'a Range<usize>>,
    wrap: bool,
    width: f32,
    font: Font,
    text_system: &'a TextSystem,
    cached: &'a RefCell<VecDeque<Weak<Shaped>>>,
}

impl Shaper<'_> {
    /// Shapes the paragraph in each range, giving its soft paragraphs, or itself, with their
    /// starts. A long wrapped paragraph is shaped in pieces, reusing those in `reuse`: soft
    /// paragraphs of an old document whose text is unchanged, at their starts, in order.
    fn paragraphs(
        &self,
        ranges: &[Range<usize>],
        reuse: &[(usize, Rc<Shaped>)],
    ) -> Vec<Vec<(usize, Rc<Shaped>)>> {
        let plans: Vec<_> = (ranges.iter())
            .map(|range| self.plan(range.clone(), reuse))
            .collect();
        let pieces: Vec<_> = (plans.iter().flatten().flatten())
            .filter(|(_, reused)| reused.is_none())
            .map(|(range, _)| range.clone())
            .collect();
        let mut shaped = self.shape(&pieces, false).into_iter();
        let split: Vec<_> = (ranges.iter().zip(plans))
            .map(|(range, plan)| {
                let plan = plan?;
                let mut held = Vec::new();
                let mut old = Vec::new();
                for (piece, reused) in plan {
                    let shaped = match reused {
                        Some(reused) => {
                            old.push((piece.start, reused.clone()));
                            reused
                        }
                        None => Rc::new(shaped.next().unwrap()),
                    };
                    held.push((piece.start - range.start, shaped));
                }
                if held.iter().any(|(_, shaped)| shaped.rewrap.is_none()) {
                    return None;
                }
                let joined = joined(held.iter().map(|(start, shaped)| (*start, &**shaped)));
                drop(held);
                self.soft(range.clone(), &joined, &old)
            })
            .collect();
        let whole: Vec<_> = (ranges.iter().zip(&split))
            .filter(|(_, split)| split.is_none())
            .map(|(range, _)| range.clone())
            .collect();
        let mut whole = self.shape(&whole, true).into_iter();
        (ranges.iter().zip(split))
            .map(|(range, split)| {
                split.unwrap_or_else(|| {
                    vec![(range.start, cache(self.cached, whole.next().unwrap()))]
                })
            })
            .collect()
    }

    /// The pieces a long wrapped paragraph is shaped in, each reused from `reuse` or to be
    /// shaped, or `None` if it is shaped whole.
    #[expect(clippy::type_complexity)]
    fn plan(
        &self,
        range: Range<usize>,
        reuse: &[(usize, Rc<Shaped>)],
    ) -> Option<Vec<(Range<usize>, Option<Rc<Shaped>>)>> {
        if !self.wrap || range.len() < LONG || !splittable(self.text, range.clone()) {
            return None;
        }
        let first = reuse.partition_point(|(start, _)| *start < range.start);
        let mut reuse = reuse[first..]
            .iter()
            .filter(|(start, shaped)| start + shaped.len() <= range.end)
            .peekable();
        let mut pieces = Vec::new();
        let mut at = range.start;
        while at < range.end {
            while reuse.next_if(|(start, _)| *start < at).is_some() {}
            if let Some((start, shaped)) = reuse.next_if(|(start, _)| *start == at) {
                let end = start + shaped.len();
                pieces.push((at..end, Some(shaped.clone())));
                at = end;
                continue;
            }
            let limit = reuse.peek().map_or(range.end, |(start, _)| *start);
            let end = split_after(self.text, at + PIECE, limit).unwrap_or(limit);
            pieces.push((at..end, None));
            at = end;
        }
        (pieces.len() > 1).then_some(pieces)
    }

    /// Shapes the whole paragraphs or temporary pieces in `ranges`.
    fn shape(&self, ranges: &[Range<usize>], whole: bool) -> Vec<Shaped> {
        if ranges.is_empty() {
            return Vec::new();
        }
        let slices: Vec<_> = (ranges.iter())
            .map(|range| {
                let runs = runs(self.underline, range.start, range.end);
                (self.text.slice(range.clone()), runs)
            })
            .collect();
        shape_all(
            self.text_system,
            &slices,
            self.font,
            self.wrap,
            self.width,
            whole,
        )
    }

    /// The soft paragraphs of the long paragraph at `range`, with `rewrap` relative to its
    /// start. Each holds whole lines, about [`PIECE`] bytes, and starts
    /// where the paragraph splits, so it wraps alone into the same lines. One of `old`, at its
    /// start, is kept where its text and lines are unchanged, with its layout. Returns `None` if
    /// a segment is wider than the box.
    fn soft(
        &self,
        range: Range<usize>,
        rewrap: &Rewrap,
        old: &[(usize, Rc<Shaped>)],
    ) -> Option<Vec<(usize, Rc<Shaped>)>> {
        let mut lines = Vec::new();
        rewrap.wrap(self.width, |line, x| lines.push((line, x)))?;
        let old_at = |offset: usize| old.binary_search_by_key(&offset, |(start, _)| *start).ok();
        let mut soft = Vec::new();
        let mut first = 0;
        for index in 1..=lines.len() {
            if let Some((line, _)) = lines.get(index) {
                let at = range.start + line.range.start;
                let long = line.range.start - lines[first].0.range.start >= PIECE;
                if !splits_at(self.text, at) || !long {
                    continue;
                }
            }
            let held = &lines[first..index];
            let (start, end) = (held[0].0.range.start, held[held.len() - 1].0.range.end);
            // Tops accumulate from the piece's first line, as in its own layout, rather than
            // from the paragraph's, so carets and hits from that layout land on these lines.
            let mut top = 0.0f32;
            let rebased: Vec<_> = (held.iter())
                .map(|(line, _)| {
                    let line = LineBox {
                        range: line.range.start - start..line.range.end - start,
                        newline: line.newline,
                        top,
                        height: line.height,
                    };
                    top += line.height;
                    line
                })
                .collect();
            let at = range.start + start;
            let continues = index < lines.len();
            let same = |shaped: &Shaped| {
                shaped.continues == continues
                    && shaped.lines.len() == rebased.len()
                    && (shaped.lines.iter().zip(&rebased))
                        .all(|(a, b)| a.range == b.range && a.newline == b.newline)
            };
            if let Some(reused) = old_at(at).map(|index| &old[index].1).filter(|s| same(s)) {
                soft.push((at, reused.clone()));
            } else {
                let width = held.iter().fold(0.0f32, |widest, (_, x)| widest.max(*x));
                let newline = rebased[rebased.len() - 1].newline;
                let shaped = Shaped {
                    height: top,
                    width,
                    layout: RefCell::new(None),
                    rewrap: Some(Rc::new(rewrap.slice(start..end, newline))),
                    lines: rebased,
                    keeps: Keeps::NONE,
                    continues,
                };
                soft.push((at, Rc::new(shaped)));
            }
            first = index;
        }
        Some(soft)
    }
}
