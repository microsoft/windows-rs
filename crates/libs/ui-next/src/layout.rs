use super::{Id, Role, Span};

const MARGIN: i32 = 20;
const GAP: i32 = 8;

pub(crate) fn usable(width: u32, height: u32) -> bool {
    width > 2 * MARGIN as u32 && height != 0
}

struct Track {
    first: usize,
    count: usize,
    top: i32,
    height: i32,
    bottom: i32,
    viewport: Option<usize>,
}

struct Panel {
    depth: usize,
    bottom: i32,
    resume: i32,
    viewport: Option<usize>,
}

struct Region {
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
    viewports: Vec<(Id, i32, i32)>,
    width: i32,
}

#[derive(Default)]
pub(crate) struct Layout {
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
    pub(crate) fn size(&self) -> (u32, u32) {
        (self.width as u32, self.height as u32)
    }

    pub(crate) fn contains(&self, x: i32, y: i32) -> bool {
        self.usable() && (0..self.width).contains(&x) && (0..self.height).contains(&y)
    }

    pub(crate) fn usable(&self) -> bool {
        usable(self.width as u32, self.height as u32)
    }

    pub(crate) fn content_width(&self) -> i32 {
        self.content_width
    }

    pub(crate) fn arrange(&mut self, rows: impl IntoIterator<Item = (usize, Span)>) {
        self.rows.clear();
        self.viewports.clear();
        let mut top = MARGIN;
        let mut first = 0;
        let mut panels = Vec::<Panel>::new();
        for (depth, span) in rows {
            while panels.last().is_some_and(|panel| panel.depth >= depth) {
                top = panels.pop().unwrap().resume;
            }
            let mut viewport = panels.last().and_then(|panel| panel.viewport);
            let (role, count) = match span {
                Span::Column => continue,
                Span::Panel(height) | Span::List { height, .. } | Span::Item(height) => {
                    let bottom = top.checked_add(height).unwrap();
                    let item = matches!(span, Span::Item(_));
                    let resume = bottom.checked_add(if item { 0 } else { GAP }).unwrap();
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
                        depth,
                        bottom,
                        resume,
                        viewport,
                    });
                    continue;
                }
                Span::Rows(role, count) => (role, count),
            };
            if count == 0 {
                continue;
            }
            let height = match role {
                Role::Label => 28,
                Role::Heading => 54,
                Role::Button | Role::Field => 44,
            };
            self.rows.push(Track {
                first,
                count,
                top,
                height,
                bottom: panels.last().map_or(i32::MAX, |panel| panel.bottom),
                viewport,
            });
            first += count;
            top = top
                .checked_add(
                    i32::try_from(count)
                        .unwrap()
                        .checked_mul(height + GAP)
                        .unwrap(),
                )
                .unwrap();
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
        let row = self.at(self.track(index), index);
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
        let track = self.track(index);
        let bounds = self.at(track, index);
        let mut top = bounds.top + self.offset;
        let delta = |top: i32, start: i32, end: i32| {
            if top < start || bounds.height > end - start {
                top - start
            } else {
                (top + bounds.height - end).max(0)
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

    fn track(&self, index: usize) -> &Track {
        let n = self.rows.partition_point(|r| r.first <= index);
        &self.rows[n - 1]
    }

    pub(crate) fn fits(&self, index: usize) -> bool {
        let track = self.track(index);
        let mut parent = track.viewport;
        while let Some(i) = parent {
            let region = &self.viewports[i];
            if region.top >= region.bottom {
                return false;
            }
            parent = region.parent;
        }
        self.at(track, index).height > 0
    }

    fn at(&self, row: &Track, index: usize) -> Bounds {
        let top = (row.top + (index - row.first) as i32 * (row.height + GAP)).min(row.bottom);
        Bounds {
            left: MARGIN,
            width: self.width - 2 * MARGIN,
            top: top - self.offset,
            height: row.height.min(row.bottom.saturating_sub(top)),
            clip: row.viewport.map_or((0, i32::MAX), |i| {
                let (start, end) = self.viewports[i].clip;
                (start - self.offset, end - self.offset)
            }),
        }
    }

    pub(crate) fn visible(&self) -> impl Iterator<Item = (usize, Bounds)> {
        let n = self
            .rows
            .partition_point(|r| self.at(r, r.first + r.count - 1).end() <= 0);
        self.rows[n..]
            .iter()
            .flat_map(move |row| {
                let skip =
                    (self.offset.saturating_sub(row.top).max(0) / (row.height + GAP)) as usize;
                (row.first + skip..row.first + row.count)
                    .map(move |i| (i, self.at(row, i)))
                    .take_while(|(_, b)| b.height > 0)
            })
            .filter(|(_, b)| b.start() < b.end() && b.end() > 0)
            .take_while(|(_, b)| self.usable() && b.start() < self.height)
    }

    pub(crate) fn publish(&self, hits: &mut Hits, id: impl Fn(usize) -> Id) {
        hits.submitted.clear();
        hits.submitted
            .extend(self.visible().map(|(i, b)| (id(i), b)));
        hits.submitted_height = self.height;
        hits.width = self.width;
        hits.viewports.clear();
        hits.viewports
            .extend(self.viewports.iter().filter_map(|region| {
                let (start, end) = region.clip;
                let start = start - self.offset;
                let end = end - self.offset;
                (start < self.height && end > 0).then_some((region.id, start, end))
            }));
    }
}

impl Hits {
    pub(crate) fn viewports(&self, x: i32, y: i32) -> Vec<Id> {
        if !(MARGIN..self.width - MARGIN).contains(&x) || !(0..self.submitted_height).contains(&y) {
            return Vec::new();
        }
        self.viewports
            .iter()
            .rev()
            .filter_map(|&(id, start, end)| (start..end).contains(&y).then_some(id))
            .collect()
    }

    pub(crate) fn hit(&self, x: i32, y: i32) -> Option<Id> {
        if !(0..self.submitted_height).contains(&y) {
            return None;
        }
        let index = self.submitted.partition_point(|(_, b)| b.end() <= y);
        let &(id, b) = self.submitted.get(index)?;
        (b.start() <= y && (b.left..b.left + b.width).contains(&x)).then_some(id)
    }
}
