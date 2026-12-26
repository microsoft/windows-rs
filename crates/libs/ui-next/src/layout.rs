use super::{Id, Span, shape::GAP};

const MARGIN: i32 = 20;

pub(crate) fn usable(width: u32, height: u32) -> bool {
    width > 2 * MARGIN as u32 && height != 0
}

struct Track {
    pane: Option<(i32, i32)>,
    parked: bool,
    top: i32,
    height: i32,
    bottom: i32,
    viewport: Option<usize>,
}

struct Panel {
    pane: Option<(i32, i32)>,
    depth: usize,
    item: bool,
    bottom: i32,
    resume: i32,
    viewport: Option<usize>,
}

struct Region {
    pane: Option<(i32, i32)>,
    id: Id,
    parent: Option<usize>,
    top: i32,
    bottom: i32,
    clip: (i32, i32),
}

#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub clip: (i32, i32),
}

impl Bounds {
    fn contains(self, x: i32, y: i32) -> bool {
        (self.left..self.left + self.width).contains(&x) && (self.start()..self.end()).contains(&y)
    }

    fn start(self) -> i32 {
        self.top.max(self.clip.0)
    }
    fn end(self) -> i32 {
        (self.top + self.height).min(self.clip.1)
    }
}

#[derive(Default)]
pub(crate) struct Hits {
    submitted: Vec<(Id, Bounds)>,
    submitted_height: i32,
    viewports: Vec<(Id, Bounds)>,
    breaks: Vec<usize>,
}

#[derive(Default)]
pub(crate) struct Layout {
    breaks: Vec<usize>,
    rows: Vec<Track>,
    viewports: Vec<Region>,
    width: i32,
    height: i32,
    last_height: i32,
    content_width: i32,
    offset: i32,
    extent: i32,
}

impl Layout {
    pub(crate) fn anchor(&self, index: usize) -> (i32, i32) {
        let bounds = self.at(&self.rows[index]);
        (bounds.start(), bounds.end())
    }

    pub(crate) fn place(&mut self, (start, end): (i32, i32), window: i32) -> i32 {
        self.height = self.extent.min(window);
        self.last_height = self.height;
        self.scroll(0);
        let below = window - end;
        let top = if below < self.height && start > below {
            start - self.height
        } else {
            end
        };
        top.clamp(0, window - self.height)
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        (self.width as u32, self.height as u32)
    }

    pub(crate) fn contains(&self, x: i32, y: i32) -> bool {
        self.usable() && (0..self.width).contains(&x) && (0..self.height).contains(&y)
    }

    pub(crate) fn usable(&self) -> bool {
        usable(self.width as u32, self.height as u32)
    }

    pub(crate) fn content_size(&self) -> (i32, i32) {
        (self.content_width, (self.height - 2 * MARGIN).max(0))
    }

    pub(crate) fn arrange(&mut self, rows: impl IntoIterator<Item = (usize, Span)>) {
        self.rows.clear();
        self.breaks.clear();
        self.viewports.clear();
        let mut top = MARGIN;
        let mut panels = Vec::<Panel>::new();
        let mut parked = None;
        for (depth, span) in rows {
            if let Some((parent, edge)) = parked
                && depth > parent
            {
                if matches!(span, Span::Row(_)) {
                    self.rows.push(Track {
                        pane: None,
                        parked: true,
                        top: edge,
                        height: 0,
                        bottom: edge,
                        viewport: None,
                    });
                }
                continue;
            }
            parked = None;
            while panels.last().is_some_and(|panel| panel.depth >= depth) {
                top = panels.pop().unwrap().resume;
            }
            let mut viewport = panels.last().and_then(|panel| panel.viewport);
            let mut pane = panels.last().and_then(|panel| panel.pane);
            let height = match span {
                Span::Column => continue,
                Span::Parked { before } => {
                    // A retained subtree has identity but takes no space in the viewport.
                    let (start, end) = self.viewports[viewport.unwrap()].clip;
                    parked = Some((depth, if before { start } else { end }));
                    continue;
                }
                Span::Panel(height)
                | Span::List { height, .. }
                | Span::Item(height)
                | Span::Pane { height, .. } => {
                    let bottom = top.checked_add(height).unwrap();
                    let item = matches!(span, Span::Item(_));
                    let mut resume = bottom.checked_add(if item { 0 } else { GAP }).unwrap();
                    if let Span::Pane { right, width, .. } = span {
                        let (left, available) = pane.unwrap_or((MARGIN, self.content_width));
                        if right {
                            self.breaks.push(self.rows.len());
                            pane = Some((left + available - width, width));
                        } else {
                            pane = Some((left, width));
                            resume = top;
                        }
                    }
                    // Items can scroll into view. Fixed children cannot escape their parent.
                    let bottom = match panels.last() {
                        Some(parent) if !item => bottom.min(parent.bottom),
                        _ => bottom,
                    };
                    if let Span::List { id, skip, .. } = span {
                        let clip = viewport.map_or((top, bottom), |i| {
                            let (start, end) = self.viewports[i].clip;
                            (start.max(top), end.min(bottom))
                        });
                        self.viewports.push(Region {
                            pane,
                            id,
                            parent: viewport,
                            top,
                            bottom,
                            clip,
                        });
                        viewport = Some(self.viewports.len() - 1);
                        top -= skip;
                    }
                    panels.push(Panel {
                        pane,
                        depth,
                        item,
                        bottom,
                        resume,
                        viewport,
                    });
                    continue;
                }
                Span::Row(height) => height,
            };
            // A list item assigns its row a fixed slot. A panel only clips its children.
            let (row_top, row_height, bottom) = match panels.last() {
                Some(panel) if panel.item => (
                    top.min(panel.bottom),
                    height.min(panel.bottom.saturating_sub(top).max(0)),
                    i32::MAX,
                ),
                Some(panel) => (top, height, panel.bottom),
                None => (top, height, i32::MAX),
            };
            self.rows.push(Track {
                pane,
                parked: false,
                top: row_top,
                height: row_height,
                bottom,
                viewport,
            });
            top = top.checked_add(height).unwrap().checked_add(GAP).unwrap();
        }
        if let Some(panel) = panels.first() {
            top = panel.resume;
        }
        self.extent = top.checked_add(MARGIN - GAP).unwrap();
        if self.rows.capacity() > self.rows.len().saturating_mul(4) {
            self.rows.shrink_to_fit();
        }
        self.scroll(0);
    }

    pub(crate) fn was_visible(&self, index: usize) -> bool {
        let row = self.at(&self.rows[index]);
        row.end() > 0 && row.start() < self.last_height && row.start() < row.end()
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        self.width = width.try_into().unwrap();
        self.height = height.try_into().unwrap();
        if !self.usable() {
            return;
        }
        self.content_width = self.width - 2 * MARGIN;
        self.last_height = self.height;
        self.scroll(0);
    }

    pub(crate) fn scroll(&mut self, delta: i32) {
        self.offset = self
            .offset
            .saturating_add(delta)
            .clamp(0, (self.extent - self.height).max(0));
    }

    pub(crate) fn reveal(&mut self, index: usize) -> Vec<(Id, i32)> {
        let track = &self.rows[index];
        let mut top = track.top;
        let height = track.height.min(track.bottom.saturating_sub(top));
        let delta = |top: i32, start: i32, end: i32| {
            if top < start || height > end - start {
                top - start
            } else {
                (top + height - end).max(0)
            }
        };
        let mut changes = Vec::new();
        let mut parent = track.viewport;
        while let Some(i) = parent {
            let region = &self.viewports[i];
            let by = delta(top, region.top, region.bottom);
            if by != 0 {
                changes.push((region.id, by));
                top -= by;
            }
            parent = region.parent;
        }
        self.scroll(delta(top - self.offset, 0, self.height));
        changes
    }

    pub(crate) fn parked(&self, index: usize) -> bool {
        self.rows[index].parked
    }

    pub(crate) fn fits(&self, index: usize) -> bool {
        let track = &self.rows[index];
        if track.parked {
            return true;
        }
        let mut parent = track.viewport;
        while let Some(i) = parent {
            let region = &self.viewports[i];
            if region.top >= region.bottom {
                return false;
            }
            parent = region.parent;
        }
        track.height > 0 && track.top < track.bottom && track.pane.is_none_or(|(_, w)| w > 0)
    }

    fn at(&self, row: &Track) -> Bounds {
        let (left, width) = row.pane.unwrap_or((MARGIN, self.content_width));
        Bounds {
            left,
            width,
            top: row.top - self.offset,
            height: row.height,
            clip: match row.viewport {
                Some(i) => {
                    let (start, end) = self.viewports[i].clip;
                    (start - self.offset, end.min(row.bottom) - self.offset)
                }
                None if row.bottom == i32::MAX => (0, i32::MAX),
                None => (0, row.bottom - self.offset),
            },
        }
    }

    fn visible_in(&self, range: std::ops::Range<usize>) -> impl Iterator<Item = (usize, Bounds)> {
        let start = range.start;
        let rows = &self.rows[range];
        let n = rows.partition_point(|r| self.at(r).end() <= 0);
        rows.iter()
            .enumerate()
            .skip(n)
            .map(move |(i, row)| (start + i, self.at(row)))
            .filter(|(_, b)| b.width > 0 && b.start() < b.end() && b.end() > 0)
            .take_while(|(_, b)| self.usable() && b.start() < self.height)
    }

    pub(crate) fn visible(&self) -> impl Iterator<Item = (usize, Bounds)> {
        runs(&self.breaks, self.rows.len()).flat_map(|range| self.visible_in(range))
    }

    pub(crate) fn publish(&self, hits: &mut Hits, id: impl Fn(usize) -> Id) {
        hits.submitted.clear();
        hits.breaks.clear();
        for range in runs(&self.breaks, self.rows.len()) {
            if range.start != 0 {
                hits.breaks.push(hits.submitted.len());
            }
            hits.submitted
                .extend(self.visible_in(range).map(|(i, b)| (id(i), b)));
        }
        hits.submitted_height = self.height;
        hits.viewports.clear();
        hits.viewports
            .extend(self.viewports.iter().filter_map(|region| {
                let (start, end) = region.clip;
                let start = start - self.offset;
                let end = end - self.offset;
                let (left, width) = region.pane.unwrap_or((MARGIN, self.content_width));
                (start < self.height && end > 0).then_some((
                    region.id,
                    Bounds {
                        left,
                        width,
                        top: start,
                        height: end - start,
                        clip: (start, end),
                    },
                ))
            }));
    }
}

// A right pane starts back at the top. Rows within each run remain in vertical order.
fn runs(breaks: &[usize], len: usize) -> impl Iterator<Item = std::ops::Range<usize>> {
    let mut start = 0;
    breaks
        .iter()
        .copied()
        .chain([len])
        .map(move |end| std::mem::replace(&mut start, end)..end)
}

impl Hits {
    pub(crate) fn viewports(&self, x: i32, y: i32) -> Vec<Id> {
        if !(0..self.submitted_height).contains(&y) {
            return Vec::new();
        }
        self.viewports
            .iter()
            .rev()
            .filter_map(|&(id, b)| b.contains(x, y).then_some(id))
            .collect()
    }

    pub(crate) fn hit(&self, x: i32, y: i32) -> Option<Id> {
        if !(0..self.submitted_height).contains(&y) {
            return None;
        }
        runs(&self.breaks, self.submitted.len()).find_map(|range| {
            let rows = &self.submitted[range];
            let index = rows.partition_point(|(_, b)| b.end() <= y);
            let &(id, b) = rows.get(index)?;
            b.contains(x, y).then_some(id)
        })
    }
}
