use super::shape::GAP;
use super::{Content, Declaration, Element, Id, Key, Kind, Role, Span, Vector2, Viewport, tree};
use std::any::Any;
use std::borrow::BorrowMut;
use std::collections::HashMap;
use std::ops::Range;

#[derive(Default)]
pub(crate) struct Declarations {
    entries: Vec<Entry>,
    tree: tree::Tree,
    metrics: Metrics,
    pub(crate) focus: Option<Id>,
    anchor: Option<Id>,
    pub(crate) revision: u64,
}

struct Pin {
    list: Id,
    entry: usize,
    key: Key,
    index: usize,
}

struct Pins {
    items: Vec<Pin>,
    relocate: bool,
}

type Measure = std::rc::Rc<dyn Fn(&str, i32) -> i32>;

#[derive(Clone, Default)]
struct Metrics {
    width: i32,
    height: i32,
    label: Option<Measure>,
}

impl Metrics {
    fn height(&self, role: Role, text: &str) -> i32 {
        match role {
            Role::Label => match &self.label {
                Some(measure) if self.width > 0 => {
                    let height = measure(text, self.width);
                    assert!(height > 0, "label height must be positive");
                    height
                }
                _ => 28,
            },
            Role::Heading => 54,
            Role::Button | Role::Field => 44,
        }
    }

    // Columns share a vertical flow. Each pane or list item starts a new one.
    fn measure(
        &self,
        rows: &mut [(usize, impl BorrowMut<Element>)],
        labels: &HashMap<(i32, &str), i32>,
    ) {
        let mut remaining = self.height;
        let mut fill = None;
        let mut index = 0;
        while index < rows.len() {
            let (depth, element) = &mut rows[index];
            let element = element.borrow_mut();
            let height = match &element.content {
                Content::Column(_) => {
                    index += 1;
                    continue;
                }
                Content::Item(_, _) | Content::Pane(..) => unreachable!(),
                Content::Text(Role::Label, _, _)
                    if element.size.0 == self.width && element.size.1 > 0 =>
                {
                    Some(element.size.1)
                }
                Content::Text(Role::Label, text, _) => Some(
                    labels
                        .get(&(self.width, text.as_str()))
                        .copied()
                        .unwrap_or_else(|| self.height(Role::Label, text)),
                ),
                Content::Text(role, text, _) => Some(self.height(*role, text)),
                Content::Field(..) => Some(self.height(Role::Field, "")),
                Content::Panel(fixed, _) | Content::List(fixed, _) => *fixed,
                Content::Split(..) => None,
            };
            let depth = *depth;
            element.size = (self.width, height.unwrap_or_default());
            if let Some(height) = height {
                remaining = remaining.saturating_sub(height).saturating_sub(GAP);
            } else {
                assert!(fill.replace(index).is_none(), "only one fill per column");
            }
            index += 1;
            while index < rows.len() && rows[index].0 > depth {
                index += 1;
            }
        }
        let Some(index) = fill else { return };
        let height = remaining.max(0);
        let element = rows[index].1.borrow_mut();
        element.size.1 = height;
        let Content::Split(left, _) = element.content else {
            return;
        };
        let left = left.min(self.width);
        let right = (self.width - left - GAP).max(0);
        let mut start = index + 1;
        for width in [left, right] {
            rows[start].1.borrow_mut().size = (width, height);
            let depth = rows[start].0;
            let mut end = start + 1;
            while end < rows.len() && rows[end].0 > depth {
                end += 1;
            }
            Self {
                width,
                height,
                ..self.clone()
            }
            .measure(&mut rows[start + 1..end], labels);
            start = end;
        }
    }
}

struct Entry {
    depth: usize,
    start: usize,
    last_hidden: u64,
    key: Option<Key>,
    state: State,
    // Release application values before update without losing the identity of the old view.
    element: Option<Element>,
}

enum State {
    Column,
    Pane(bool, i32, i32),
    Panel(Id, i32),
    List(Id, i32, Viewport),
    Item(usize, Span),
    Row(Role, i32),
}

impl Entry {
    fn span(&self) -> Span {
        match &self.state {
            State::Column => Span::Column,
            State::Pane(right, width, height) => Span::Pane {
                right: *right,
                width: *width,
                height: *height,
            },
            State::Panel(_, height) => Span::Panel(*height),
            State::List(id, height, view) => Span::List {
                id: *id,
                height: *height,
                skip: view.skip(),
            },
            State::Item(_, span) => *span,
            State::Row(_, height) => Span::Row(*height),
        }
    }

    fn end(&self) -> usize {
        self.start + usize::from(matches!(self.state, State::Row(..)))
    }

    fn matches(&self, depth: usize, element: &Element) -> bool {
        if self.depth != depth || self.key != element.key {
            return false;
        }
        match (&self.state, &element.content) {
            (State::Column, Content::Column(_)) => true,
            (State::Row(role, ..), Content::Text(new, ..)) => role == new,
            (State::Row(Role::Field, ..), Content::Field(..)) => true,
            _ => false,
        }
    }

    fn children(&mut self, model: &dyn Any, pins: &Pins, parked: bool) -> Vec<(usize, Element)> {
        let mut children = Vec::new();
        let parent = self.element.as_ref().unwrap();
        let (width, height) = parent.size;
        if width == 0 {
            return children;
        }
        let depth = self.depth + 1;
        match (&mut self.state, &parent.content) {
            (State::Panel(_, _), Content::Panel(_, build)) if height > 0 => {
                let child = build(
                    model,
                    Vector2 {
                        x: width as f32,
                        y: height as f32,
                    },
                );
                flatten(child, depth, parent.enabled, &mut children);
            }
            (State::List(id, _, view), Content::List(_, list)) => {
                let visible = if parked || height == 0 {
                    0..0
                } else {
                    view.visible()
                };
                children.reserve(2 * visible.len());
                let mut extra = Vec::new();
                for pin in pins.items.iter().filter(|p| p.list == *id) {
                    let index = match (pin.key, &list.find) {
                        (Key::Explicit(key), Some(find)) if pins.relocate => {
                            let Some(i) = find(model, key) else { continue };
                            assert!(i < list.count, "list lookup returned an invalid index");
                            i
                        }
                        _ => pin.index,
                    };
                    if index < list.count && !visible.contains(&index) {
                        extra.push((index, pin.key));
                    }
                }
                extra.sort_unstable_by_key(|p| p.0);
                if !parked {
                    view.first = None;
                }
                let split = extra.partition_point(|p| p.0 < visible.start);
                let retained = |&(i, key): &(usize, Key)| (i, Some(key));
                for (index, expected) in extra[..split]
                    .iter()
                    .map(retained)
                    .chain(visible.clone().map(|i| (i, None)))
                    .chain(extra[split..].iter().map(retained))
                {
                    let child = (list.build)(model, index);
                    let key = child.key.unwrap_or(Key::Position(index));
                    if expected.is_some_and(|old| old != key) {
                        assert!(list.find.is_none(), "list lookup returned a different key");
                        continue;
                    }
                    if !parked
                        && index == visible.start
                        && let Key::Explicit(key) = key
                    {
                        view.first = Some(key);
                    }
                    let span = if expected.is_some() {
                        Span::Parked {
                            before: index < visible.start,
                        }
                    } else {
                        Span::Item(list.stride)
                    };
                    let mut item = Element::new(Content::Item(index, span));
                    item.size = (width, list.stride);
                    item.key = Some(key);
                    children.push((depth, item));
                    flatten(child, depth + 1, parent.enabled, &mut children);
                }
            }
            _ => (),
        }
        children
    }
}

pub(crate) enum Change<'a> {
    View(Element),
    Resize,
    Scroll(&'a [(Id, i32)]),
    Show,
}

impl Declarations {
    pub(crate) fn current(&self, id: Id, submitted: u64) -> bool {
        self.index(id)
            .is_some_and(|i| self.entry(i).last_hidden <= submitted)
    }

    pub(crate) fn with_label_height(label: impl Fn(&str, i32) -> i32 + 'static) -> Self {
        Self {
            metrics: Metrics {
                width: 0,
                height: 0,
                label: Some(std::rc::Rc::new(label)),
            },
            ..Default::default()
        }
    }

    pub(crate) fn empty_like(&self) -> Self {
        Self {
            metrics: self.metrics.clone(),
            ..Default::default()
        }
    }

    pub(crate) fn popup(&mut self) -> Option<(usize, Option<Element>, super::Callback<bool>)> {
        self.anchor = None;
        let mut open = self.entries.iter_mut().filter_map(|entry| {
            let element = entry.element.as_mut()?;
            let overlay = element.overlay.as_mut()?;
            element.enabled.then_some((entry.start, overlay))
        });
        let (index, overlay) = open.next()?;
        assert!(open.next().is_none(), "multiple open popups in one layer");
        self.anchor = Some(self.tree.id(index));
        Some((index, overlay.content.take(), overlay.request.clone()))
    }

    pub(crate) fn len(&self) -> usize {
        self.tree.len()
    }

    pub(crate) fn index(&self, id: Id) -> Option<usize> {
        self.tree.index(id)
    }

    pub(crate) fn id(&self, index: usize) -> Id {
        self.tree.id(index)
    }

    pub(crate) fn scroll_target(&self, path: &[Id], delta: i32, submitted: u64) -> Option<Id> {
        path.iter().copied().find(|target| {
            self.entries.iter().any(|entry| {
                entry.last_hidden <= submitted && matches!(&entry.state, State::List(id, _, view) if id == target && view.can_scroll(delta))
            })
        })
    }

    #[cfg(test)]
    pub(crate) fn indexed(&self) -> usize {
        self.tree.indexed
    }

    #[cfg(test)]
    pub(crate) fn take_matches(&mut self) -> usize {
        std::mem::take(&mut self.tree.matched)
    }

    pub(crate) fn release(&mut self) {
        for entry in &mut self.entries {
            // Plain labels hold no application captures. Keep their text for height reuse.
            if self.metrics.label.is_none() || !matches!(entry.state, State::Row(Role::Label, ..)) {
                entry.element = None;
            }
        }
    }

    fn pins(&self, relocate: bool) -> Pins {
        let mut pins = Vec::new();
        for id in [self.focus, self.anchor].into_iter().flatten() {
            let Some(row) = self.index(id) else { continue };
            let end = self.entries.partition_point(|e| e.start <= row);
            let mut depth = self.entries[end - 1].depth;
            let mut item = None;
            for (entry, e) in self.entries[..end - 1].iter().enumerate().rev() {
                if e.depth >= depth {
                    continue;
                }
                depth = e.depth;
                match e.state {
                    State::Item(index, _) => item = Some((index, e.key.unwrap())),
                    State::List(list, ..) => {
                        let (index, key) = item.take().unwrap();
                        if !pins.iter().any(|p: &Pin| p.list == list && p.key == key) {
                            pins.push(Pin {
                                list,
                                entry,
                                index,
                                key,
                            });
                        }
                    }
                    _ => (),
                }
                if depth == 0 {
                    break;
                }
            }
        }
        Pins {
            items: pins,
            relocate,
        }
    }

    pub(crate) fn update(
        &mut self,
        change: Change,
        model: &dyn Any,
        (width, height): (i32, i32),
    ) -> bool {
        let mut arrange = false;
        let mut targets = Vec::new();
        let relocate = matches!(change, Change::View(_) | Change::Resize);
        match change {
            Change::View(root) => {
                self.metrics.width = width;
                self.metrics.height = height;
                let mut rows = Vec::new();
                flatten(root, 0, true, &mut rows);
                if rows.len() == self.entries.len()
                    && self
                        .entries
                        .iter()
                        .zip(&rows)
                        .all(|(entry, (depth, element))| entry.matches(*depth, element))
                {
                    for (entry, (_, mut element)) in self.entries.iter_mut().zip(rows) {
                        if let Content::Text(Role::Label, text, _) = &element.content {
                            let height = match &entry.element {
                                Some(old)
                                    if old.size.0 == width
                                        && old.row(Role::Label).text() == text =>
                                {
                                    old.size.1
                                }
                                _ => self.metrics.height(Role::Label, text),
                            };
                            element.size = (width, height);
                            arrange |= entry.span() != Span::Row(height);
                            entry.state = State::Row(Role::Label, height);
                        }
                        entry.element = Some(element);
                    }
                    return arrange;
                }
                return self.replace(
                    0..self.entries.len(),
                    Id::default(),
                    rows,
                    model,
                    &self.pins(relocate),
                );
            }
            Change::Resize => {
                if width == self.metrics.width && height == self.metrics.height {
                    return false;
                }
                self.metrics.width = width;
                self.metrics.height = height;
                let mut rows = Vec::new();
                let mut roots = Vec::new();
                let mut builder = None;
                for (i, entry) in self.entries.iter_mut().enumerate() {
                    if builder.is_some_and(|depth| entry.depth > depth) {
                        continue;
                    }
                    builder = matches!(entry.state, State::Panel(..) | State::List(..))
                        .then_some(entry.depth);
                    let element = entry.element.as_mut().unwrap();
                    roots.push((i, element.size));
                    rows.push((entry.depth, element));
                }
                self.metrics.measure(&mut rows, &HashMap::new());
                for (i, old) in roots {
                    let entry = &mut self.entries[i];
                    let element = entry.element.as_ref().unwrap();
                    let (w, h) = element.size;
                    if old == (w, h) {
                        continue;
                    }
                    let span = entry.span();
                    match &mut entry.state {
                        State::Pane(_, width, height) => (*width, *height) = (w, h),
                        State::Row(_, height) => *height = h,
                        State::Panel(id, height) => {
                            *height = h;
                            targets.push((i, *id));
                        }
                        State::List(id, height, view) => {
                            let Content::List(_, list) = &element.content else {
                                unreachable!()
                            };
                            *height = h;
                            *view = Viewport::new(list.count, list.stride, h, Some(view));
                            targets.push((i, *id));
                        }
                        State::Column => (),
                        State::Item(..) => unreachable!(),
                    }
                    arrange |= span != entry.span();
                }
            }
            Change::Show => {
                for pin in self.pins(false).items {
                    if let State::List(id, _, view) = &mut self.entries[pin.entry].state
                        && !view.visible().contains(&pin.index)
                    {
                        view.align(pin.index, 0);
                        targets.push((pin.entry, *id));
                    }
                }
                targets.sort_unstable_by_key(|t| t.0);
            }
            Change::Scroll(moves) => {
                for (i, entry) in self.entries.iter_mut().enumerate() {
                    if let State::List(id, _, view) = &mut entry.state
                        && let Some(&(_, by)) = moves.iter().find(|m| m.0 == *id)
                    {
                        let skip = view.skip();
                        let visible = view.visible();
                        view.scroll(by);
                        arrange |= skip != view.skip();
                        if visible != view.visible() {
                            targets.push((i, *id));
                        }
                    }
                }
            }
        }

        // An outer rebuild includes its descendants. Replace disjoint ranges back to front
        // so that a change in row count cannot invalidate another target's index.
        let mut end = 0;
        let mut ranges = Vec::new();
        for (i, id) in targets {
            if i < end {
                continue;
            }
            let depth = self.entries[i].depth;
            end = i + 1;
            while end < self.entries.len() && self.entries[end].depth > depth {
                end += 1;
            }
            ranges.push((i..end, id));
        }
        if ranges.is_empty() {
            return arrange;
        }
        let pins = self.pins(relocate);
        for (range, id) in ranges.into_iter().rev() {
            let children = self.entries[range.start].children(model, &pins, false);
            arrange |= self.replace(range.start + 1..range.end, id, children, model, &pins);
        }
        arrange
    }

    fn replace(
        &mut self,
        range: Range<usize>,
        parent: Id,
        children: Vec<(usize, Element)>,
        model: &dyn Any,
        pins: &Pins,
    ) -> bool {
        let start = self.position(range.start);
        let end = self.position(range.end);
        let old = &self.entries[range.clone()];
        let labels = old
            .iter()
            .filter_map(|entry| {
                let element = entry.element.as_ref()?;
                let Content::Text(Role::Label, text, _) = &element.content else {
                    return None;
                };
                Some(((element.size.0, text.as_str()), element.size.1))
            })
            .collect();
        let previous = old
            .iter()
            .filter_map(|entry| match &entry.state {
                State::List(id, ..) => Some((*id, entry)),
                State::Row(..) if entry.last_hidden != 0 => {
                    Some((self.tree.id(entry.start), entry))
                }
                _ => None,
            })
            .collect();
        self.revision = self.revision.checked_add(1).unwrap();
        let mut build = Build {
            revision: self.revision,
            parked: None,
            model,
            pins,
            metrics: &self.metrics,
            labels,
            previous,
            walk: self.tree.begin(parent, start..end),
            base: if range.start == 0 {
                0
            } else {
                self.entries[range.start - 1].depth + 1
            },
            next: start,
            entries: Vec::new(),
        };
        let size = if range.start == 0 {
            (self.metrics.width, self.metrics.height)
        } else {
            self.entries[range.start - 1].element.as_ref().unwrap().size
        };
        build.visit_all(children, size);
        build.walk.finish();
        let arrange = tracks(old).ne(tracks(&build.entries));
        let next = build.next;
        let suffix = range.start + build.entries.len();
        self.entries.splice(range, build.entries);
        if next != end {
            for entry in &mut self.entries[suffix..] {
                entry.start = entry.start - end + next;
            }
        }
        debug_assert_eq!(self.len(), self.entries.last().map_or(0, Entry::end));
        arrange
    }

    fn position(&self, index: usize) -> usize {
        self.entries
            .get(index)
            .map_or_else(|| self.len(), |entry| entry.start)
    }

    pub(crate) fn tracks(&self) -> impl Iterator<Item = (usize, Span)> {
        tracks(&self.entries)
    }

    fn entry(&self, i: usize) -> &Entry {
        let index = self.entries.partition_point(|entry| entry.start <= i) - 1;
        &self.entries[index]
    }

    pub(crate) fn row(&self, i: usize) -> Declaration<'_> {
        let entry = self.entry(i);
        let State::Row(role, ..) = entry.state else {
            unreachable!()
        };
        entry.element.as_ref().unwrap().row(role)
    }
}

fn tracks(entries: &[Entry]) -> impl Iterator<Item = (usize, Span)> {
    entries.iter().map(|entry| (entry.depth, entry.span()))
}

fn flatten(mut element: Element, depth: usize, enabled: bool, rows: &mut Vec<(usize, Element)>) {
    element.enabled &= enabled;
    let children = match &mut element.content {
        Content::Column(items) => std::mem::take(items),
        Content::Split(_, panes) => {
            let panes = *panes.take().unwrap();
            let enabled = element.enabled;
            rows.push((depth, element));
            for (i, pane) in panes.into_iter().enumerate() {
                rows.push((depth + 1, Element::new(Content::Pane(i == 1))));
                flatten(pane, depth + 2, enabled, rows);
            }
            return;
        }
        _ => Vec::new(),
    };
    let enabled = element.enabled;
    rows.push((depth, element));
    for child in children {
        flatten(child, depth + 1, enabled, rows);
    }
}

struct Build<'a> {
    model: &'a dyn Any,
    pins: &'a Pins,
    metrics: &'a Metrics,
    labels: HashMap<(i32, &'a str), i32>,
    previous: HashMap<Id, &'a Entry>,
    revision: u64,
    parked: Option<usize>,
    walk: tree::Walk<'a>,
    base: usize,
    next: usize,
    entries: Vec<Entry>,
}

impl Build<'_> {
    fn visit_all(&mut self, mut children: Vec<(usize, Element)>, (width, height): (i32, i32)) {
        let mut metrics = Metrics {
            width,
            height,
            ..self.metrics.clone()
        };
        if let Some((depth, first)) = children.first()
            && matches!(first.content, Content::Item(..))
        {
            let depth = *depth;
            for item in children.chunk_by_mut(|_, b| b.0 > depth) {
                metrics.height = item[0].1.size.1;
                metrics.measure(&mut item[1..], &self.labels);
            }
        } else {
            metrics.measure(&mut children, &self.labels);
        }
        self.entries.reserve(children.len());
        for (depth, child) in children {
            self.visit(depth, child);
        }
    }

    fn visit(&mut self, depth: usize, element: Element) {
        let key = element.key;
        // A retained subtree keeps its logical identity, not its submitted input targets.
        if self.parked.is_some_and(|parent| depth <= parent) {
            self.parked = None;
        }
        let mut previous = None;
        let mut identify = |kind| {
            let id = self.walk.push((depth - self.base, key, kind));
            previous = self.previous.get(&id).copied();
            id
        };
        let state = match &element.content {
            Content::Column(_) => {
                identify(Kind::Column);
                State::Column
            }
            Content::Split(..) => {
                identify(Kind::Split);
                State::Column
            }
            Content::Pane(right) => {
                identify(Kind::Pane);
                State::Pane(*right, element.size.0, element.size.1)
            }
            Content::Panel(..) => State::Panel(identify(Kind::Panel), element.size.1),
            Content::List(_, list) => {
                let id = identify(Kind::List);
                let old = previous.map(|entry| {
                    let State::List(_, _, view) = &entry.state else {
                        unreachable!()
                    };
                    view
                });
                let height = element.size.1;
                let mut view = Viewport::new(list.count, list.stride, height, old);
                view.first = old.and_then(|view| view.first);
                if self.pins.relocate
                    && let Some(old) = old
                    && old.scrolled()
                    && let Some(key) = old.first
                    && let Some(find) = &list.find
                    && let Some(index) = find(self.model, key)
                {
                    assert!(index < list.count, "list lookup returned an invalid index");
                    view.align(index, old.skip());
                }
                State::List(id, height, view)
            }
            Content::Item(index, span) => {
                identify(Kind::Item);
                if matches!(span, Span::Parked { .. }) && self.parked.is_none() {
                    self.parked = Some(depth);
                }
                State::Item(*index, *span)
            }
            Content::Text(role, ..) => {
                identify(Kind::Row(*role));
                State::Row(*role, element.size.1)
            }
            Content::Field(..) => {
                identify(Kind::Row(Role::Field));
                State::Row(Role::Field, element.size.1)
            }
        };
        let size = element.size;
        let mut entry = Entry {
            last_hidden: if self.parked.is_some() {
                self.revision
            } else {
                previous.map_or(0, |e| e.last_hidden)
            },
            depth,
            start: self.next,
            key,
            state,
            element: Some(element),
        };
        self.next = entry.end();
        let children = entry.children(self.model, self.pins, self.parked.is_some());
        self.entries.push(entry);
        if !children.is_empty() {
            self.visit_all(children, size);
        }
    }
}
