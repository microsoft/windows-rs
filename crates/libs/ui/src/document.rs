use super::*;

/// Text shaped one paragraph at a time, so an edit reshapes only the paragraphs it touches and
/// drawing and queries visit only the paragraphs they need. Offsets are UTF-8 byte offsets into
/// [`text`](Self::text), and positions are relative to the document origin, with paragraphs
/// stacked from the top.
pub(crate) struct Document {
    text: String,
    paragraphs: Vec<Paragraph>,
    /// The underlined range, which an edit that keeps the text may still move.
    underline: Option<Range<usize>>,
    wrap: bool,
    width: f32,
    /// The height of a line in the font, without fallback fonts.
    line_height: f32,
    size: Vector2,
    text_system: TextSystem,
    /// The paragraphs holding layouts, oldest first. Layouts take far more memory than the
    /// text, so only the last [`CACHED`] are kept; the rest keep only their line metrics.
    cached: RefCell<VecDeque<Rc<Shaped>>>,
}

/// How many paragraph layouts a document keeps: more than fit in a window.
const CACHED: usize = 256;

/// A paragraph: its text runs to and includes a newline, except for the last paragraph, which
/// has none and may be empty.
#[derive(Clone)]
pub(crate) struct Paragraph {
    pub start: usize,
    pub top: f32,
    pub shaped: Rc<Shaped>,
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
fn break_before(text: &str, end: usize) -> bool {
    match text[..end].chars().next_back() {
        Some('\r') => !text[end..].starts_with('\n'),
        Some(ch) => is_newline(ch),
        None => false,
    }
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

impl Document {
    /// Shapes `text`, underlining `underline`, and reusing the paragraphs of `old` whose text and
    /// underline are unchanged and that lay out the same way at `width`.
    pub fn new(
        old: Option<&Self>,
        text: String,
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
        let (prefix, suffix) = match old {
            Some(old) => old.reusable(&text, underline.as_ref()),
            None => (&[][..], &[][..]),
        };
        // A paragraph laid out as one line no wider than the box lays out the same way in it.
        let fits = |p: &Paragraph| {
            old.is_some_and(|old| old.width == width)
                || !wrap
                || p.lines().len() == 1 && p.shaped.width <= width
        };
        let reuse = |p: &Paragraph, start: usize| {
            let shaped = if fits(p) {
                Some(p.shaped.clone())
            } else {
                p.shaped.rewrap(width).map(Rc::new)
            };
            (start, shaped)
        };

        let shift = text.len() as isize - old.map_or(0, |old| old.text.len() as isize);
        let middle_end = suffix
            .first()
            .map_or(text.len(), |p| p.start.wrapping_add_signed(shift));
        let mut start = old.map_or(0, |old| old.end_of(prefix.len()));
        let mut layout: Vec<_> = prefix.iter().map(|p| reuse(p, p.start)).collect();
        layout.push((start, None));
        for ch in text[start..middle_end].chars() {
            start += ch.len_utf8();
            if break_before(&text, start) {
                layout.push((start, None));
            }
        }
        if !suffix.is_empty() {
            layout.pop();
        }
        layout.extend(
            suffix
                .iter()
                .map(|p| reuse(p, p.start.wrapping_add_signed(shift))),
        );

        let end = |index: usize| layout.get(index + 1).map_or(text.len(), |next| next.0);
        let texts: Vec<_> = (0..layout.len())
            .filter(|&index| layout[index].1.is_none())
            .map(|index| {
                let (start, end) = (layout[index].0, end(index));
                (&text[start..end], runs(underline.as_ref(), start, end))
            })
            .collect();
        // A large batch keeps only line metrics, so its layouts are released as it is shaped.
        let shape = shape(wrap, width);
        let shaped = if texts.len() <= CACHED {
            let lines = text_system.shape_all(&texts, &shape, |line| line);
            let shaped = lines.into_iter().map(|line| Shaped::new(line, rewrap));
            shaped.collect::<Vec<_>>()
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
        };
        drop(texts);
        let mut shaped = shaped.into_iter();
        let mut fresh = VecDeque::new();
        let mut cached = VecDeque::new();
        let mut paragraphs: Vec<_> = layout
            .into_iter()
            .map(|(start, reused)| {
                let (shaped, queue) = match reused {
                    Some(reused) => (reused, &mut cached),
                    None => (Rc::new(shaped.next().unwrap()), &mut fresh),
                };
                if shaped.layout.borrow().is_some() {
                    queue.push_back(shaped.clone());
                }
                Paragraph {
                    start,
                    top: 0.0,
                    shaped,
                }
            })
            .collect();
        // The newly shaped layouts are the newest.
        cached.append(&mut fresh);
        release(&mut cached);

        let mut top = 0.0;
        let mut widest = 0.0f32;
        for paragraph in &mut paragraphs {
            paragraph.top = top;
            top += paragraph.height();
            widest = widest.max(paragraph.shaped.width);
        }

        Self {
            text,
            paragraphs,
            underline,
            wrap,
            width,
            line_height,
            size: Vector2::new(widest, top),
            text_system: text_system.clone(),
            cached: RefCell::new(cached),
        }
    }

    /// How many paragraphs hold layouts.
    #[cfg(test)]
    pub fn layouts(&self) -> usize {
        let held = self.paragraphs.iter();
        held.filter(|p| p.shaped.layout.borrow().is_some()).count()
    }

    /// Whether a paragraph holds its layout.
    #[cfg(test)]
    pub fn holds_layout(&self, index: usize) -> bool {
        self.paragraphs[index].shaped.layout.borrow().is_some()
    }

    /// Whether a paragraph's lines were wrapped from its break opportunities rather than shaped.
    #[cfg(test)]
    pub fn rewrapped(&self, index: usize) -> bool {
        let shaped = &self.paragraphs[index].shaped;
        shaped.rewrap.is_some() && shaped.layout.borrow().is_none()
    }

    /// The layout of a paragraph, shaping it again if it was released.
    pub fn layout(&self, index: usize) -> Rc<TextLine> {
        let shaped = &self.paragraphs[index].shaped;
        if let Some(layout) = &*shaped.layout.borrow() {
            return layout.clone();
        }
        let (start, end) = (self.paragraphs[index].start, self.end(index));
        let layout = Rc::new(self.text_system.shape(
            &self.text[start..end],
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
        cached.push_back(shaped.clone());
        release(&mut cached);
        layout
    }

    /// The paragraphs at the start and end of the document that `text` with `underline` leaves
    /// unchanged.
    fn reusable(
        &self,
        text: &str,
        underline: Option<&Range<usize>>,
    ) -> (&[Paragraph], &[Paragraph]) {
        let old = self.text.as_bytes();
        let new = text.as_bytes();
        let mut prefix = common_prefix(old, new);
        let underlines = [self.underline.as_ref(), underline];
        for range in underlines.iter().flatten() {
            prefix = prefix.min(range.start);
        }

        // A paragraph before the change keeps its offsets. It must end with its break, and a
        // carriage return at the change could join a line feed inserted after it.
        let last = self.paragraphs.len() - 1;
        let head = self.paragraphs[..last]
            .iter()
            .enumerate()
            .take_while(|&(index, _)| {
                let end = self.end(index);
                end < prefix || end == prefix && !self.text[..end].ends_with('\r')
            })
            .count();

        // The suffix is measured after the reused paragraphs rather than the common prefix,
        // which can extend into the next paragraph when a whole paragraph is removed.
        let kept = self.end_of(head);
        let mut suffix = common_suffix(&old[kept..], &new[kept..]);
        if let Some(range) = &self.underline {
            suffix = suffix.min(old.len() - range.end);
        }
        if let Some(range) = underline {
            suffix = suffix.min(new.len() - range.end);
        }

        // A paragraph after the change moves with the end of the text, and must still start a
        // paragraph there.
        let shift = new.len() as isize - old.len() as isize;
        let tail = self.paragraphs[head..]
            .iter()
            .rev()
            .take_while(|p| {
                let start = p.start.wrapping_add_signed(shift);
                p.start >= old.len() - suffix && (start == 0 || break_before(text, start))
            })
            .count();
        (
            &self.paragraphs[..head],
            &self.paragraphs[self.paragraphs.len() - tail..],
        )
    }

    /// The offset where the paragraphs after the first `count` start.
    fn end_of(&self, count: usize) -> usize {
        count.checked_sub(1).map_or(0, |index| self.end(index))
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The width of the widest line including trailing whitespace, and the height of all lines.
    pub fn size(&self) -> Vector2 {
        self.size
    }

    pub fn paragraphs(&self) -> &[Paragraph] {
        &self.paragraphs
    }

    /// The offset after the last character of a paragraph.
    pub fn end(&self, index: usize) -> usize {
        self.paragraphs
            .get(index + 1)
            .map_or(self.text.len(), |next| next.start)
    }

    /// The paragraph holding the character at `offset`, or the last paragraph at the end.
    fn paragraph_at(&self, offset: usize) -> usize {
        self.paragraphs.partition_point(|p| p.start <= offset) - 1
    }

    /// The paragraphs that overlap the band between `top` and `bottom`.
    pub fn visible(&self, top: f32, bottom: f32) -> Range<usize> {
        let first = self
            .paragraphs
            .partition_point(|p| p.top + p.height() <= top);
        let last = self.paragraphs.partition_point(|p| p.top < bottom);
        first..last.max(first)
    }

    /// The height of the first line.
    pub fn first_line_height(&self) -> f32 {
        self.paragraphs[0]
            .lines()
            .first()
            .map_or(0.0, |line| line.height)
    }

    /// Every line in text order.
    #[cfg(test)]
    pub fn lines(&self) -> Vec<LineBox> {
        (0..self.paragraphs.len())
            .flat_map(|paragraph| {
                (0..self.paragraphs[paragraph].lines().len())
                    .map(move |line| self.line(LineIndex { paragraph, line }))
            })
            .collect()
    }

    pub fn line(&self, index: LineIndex) -> LineBox {
        let paragraph = &self.paragraphs[index.paragraph];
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
        let paragraph = self
            .paragraphs
            .partition_point(|p| p.top + p.height() <= y)
            .min(self.paragraphs.len() - 1);
        let p = &self.paragraphs[paragraph];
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
        let line = self.paragraphs[paragraph].lines().len() - 1;
        Some(LineIndex { paragraph, line })
    }

    pub fn next_line(&self, index: LineIndex) -> Option<LineIndex> {
        if index.line + 1 < self.paragraphs[index.paragraph].lines().len() {
            return Some(LineIndex {
                line: index.line + 1,
                ..index
            });
        }
        let paragraph = index.paragraph + 1;
        (paragraph < self.paragraphs.len()).then_some(LineIndex { paragraph, line: 0 })
    }

    /// The caret at the leading or trailing edge of the character starting at `offset`. The
    /// leading edge of the end of the text is after the last character, on the last line.
    pub fn caret(&self, offset: usize, trailing: bool) -> Rect {
        let index = self.paragraph_at(offset);
        let paragraph = &self.paragraphs[index];
        let rect = self.layout(index).caret(offset - paragraph.start, trailing);
        rect.offset(0.0, paragraph.top)
    }

    /// The caret offset nearest a point, as for [`Line::hit`].
    pub fn hit(&self, point: Vector2) -> (usize, bool) {
        let index = self.paragraphs.partition_point(|p| p.top <= point.y).max(1) - 1;
        let paragraph = &self.paragraphs[index];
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
        let first = self.paragraph_at(range.start);
        let mut rects = Vec::new();
        for (index, paragraph) in self.paragraphs.iter().enumerate().skip(first) {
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
        let paragraph = &self.paragraphs[index];
        let mut clusters = self.layout(index).clusters();
        for cluster in &mut clusters {
            cluster.range =
                paragraph.start + cluster.range.start..paragraph.start + cluster.range.end;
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
        (self.paragraph_at(offset)..self.paragraphs.len())
            .flat_map(|index| self.clusters_of(index))
            .filter(move |cluster| cluster.range.end > offset)
    }
}

/// Releases the oldest layouts beyond [`CACHED`].
fn release(cached: &mut VecDeque<Rc<Shaped>>) {
    while cached.len() > CACHED {
        cached.pop_front().unwrap().layout.take();
    }
}

fn shape(wrap: bool, width: f32) -> Shape<'static> {
    let mut shape = Shape::line(theme::FONT_FAMILY, theme::BODY_SIZE);
    shape.wrap = wrap;
    shape.width = width;
    shape
}

/// Bytes compared at a time, so long common runs compare with `memcmp`.
const CHUNK: usize = 256;

/// The length of the longest common prefix of `a` and `b`.
pub fn common_prefix(a: &[u8], b: &[u8]) -> usize {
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
pub fn common_suffix(a: &[u8], b: &[u8]) -> usize {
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
        Self {
            lines,
            height,
            width,
            layout: RefCell::new(layout.map(Rc::new)),
            rewrap,
        }
    }

    /// The paragraph wrapped at `width` from its break opportunities, breaking greedily before
    /// a segment that would overflow a line, as DirectWrite does. Returns `None` if a segment is
    /// wider than `width`, as DirectWrite then breaks within it.
    fn rewrap(&self, width: f32) -> Option<Self> {
        let rewrap = self.rewrap.as_ref()?;
        if rewrap.segments.iter().any(|segment| segment.word > width) {
            return None;
        }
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
            if end > start && x + segment.word > width {
                line(start..end, 0, x);
                (start, x) = (end, 0.0);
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
        })
    }
}
