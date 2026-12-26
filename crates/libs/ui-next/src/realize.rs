use super::{Content, Declaration, Element, Id, Key, Kind, Role, Span, Vector2, Viewport, tree};
use std::any::Any;
use std::collections::HashMap;
use std::ops::Range;

#[derive(Default)]
pub(crate) struct Declarations {
    entries: Vec<Entry>,
    tree: tree::Tree,
    metrics: Metrics,
}

#[derive(Clone, Copy, Default)]
struct Metrics {
    width: i32,
    label: Option<fn(&str, i32) -> i32>,
}

impl Metrics {
    fn height(self, role: Role, text: &str) -> i32 {
        match role {
            Role::Label => match self.label {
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
}

struct Entry {
    depth: usize,
    start: usize,
    key: Option<Key>,
    state: State,
    // Release application values before update without losing the identity of the old view.
    element: Option<Element>,
}

enum State {
    Column,
    Panel(Id, i32),
    List(Id, i32, Viewport),
    Item(i32),
    Row(Role, i32),
}

impl Entry {
    fn span(&self) -> Span {
        match &self.state {
            State::Column => Span::Column,
            State::Panel(_, height) => Span::Panel(*height),
            State::List(id, height, view) => Span::List {
                id: *id,
                height: *height,
                skip: view.skip(),
            },
            State::Item(height) => Span::Item(*height),
            State::Row(_, height) => Span::Row(*height),
        }
    }

    fn end(&self) -> usize {
        self.start + usize::from(matches!(self.state, State::Row(..)))
    }

    fn remeasure(&mut self, metrics: Metrics, previous: Option<&Element>) -> bool {
        let State::Row(Role::Label, height) = &mut self.state else {
            return false;
        };
        let text = self.element.as_ref().unwrap().row(Role::Label).text();
        if previous.is_some_and(|old| old.row(Role::Label).text() == text) {
            return false;
        }
        let next = metrics.height(Role::Label, text);
        std::mem::replace(height, next) != next
    }

    fn matches(&self, depth: usize, element: &Element) -> bool {
        if self.depth != depth || self.key != element.key {
            return false;
        }
        match (&self.state, &element.content) {
            (State::Column, Content::Column(_)) => true,
            (State::Row(role, _), Content::Text(new, ..)) => role == new,
            (State::Row(Role::Field, _), Content::Field(..)) => true,
            _ => false,
        }
    }

    fn children(&self, model: &dyn Any, width: i32) -> Vec<(usize, Element)> {
        let mut children = Vec::new();
        if width == 0 {
            return children;
        }
        let parent = self.element.as_ref().unwrap();
        let depth = self.depth + 1;
        match (&self.state, &parent.content) {
            (State::Panel(_, height), Content::Panel(_, build)) => {
                let child = build(
                    model,
                    Vector2 {
                        x: width as f32,
                        y: *height as f32,
                    },
                );
                flatten(child, depth, parent.enabled, &mut children);
            }
            (State::List(_, _, view), Content::List(_, list)) => {
                let visible = view.visible();
                children.reserve(2 * visible.len());
                for index in visible {
                    let child = (list.build)(model, index);
                    let mut item = Element::new(Content::Item(list.stride));
                    item.key = Some(child.key.unwrap_or(Key::Position(index)));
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
}

impl Declarations {
    pub(crate) fn with_label_height(label: fn(&str, i32) -> i32) -> Self {
        Self {
            metrics: Metrics {
                width: 0,
                label: Some(label),
            },
            ..Default::default()
        }
    }

    pub(crate) fn empty_like(&self) -> Self {
        Self {
            metrics: self.metrics,
            ..Default::default()
        }
    }

    pub(crate) fn popup(&mut self) -> Option<(usize, Option<Element>, super::Callback<bool>)> {
        let mut open = self.entries.iter_mut().filter_map(|entry| {
            let element = entry.element.as_mut()?;
            let overlay = element.overlay.as_mut()?;
            element.enabled.then_some((entry.start, overlay))
        });
        let (index, overlay) = open.next()?;
        assert!(open.next().is_none(), "multiple open popups in one layer");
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

    pub(crate) fn scroll_target(&self, path: &[Id], delta: i32) -> Option<Id> {
        path.iter().copied().find(|target| {
            self.entries.iter().any(|entry| {
                matches!(&entry.state, State::List(id, _, view) if id == target && view.can_scroll(delta))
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
            if self.metrics.label.is_none() || !matches!(entry.state, State::Row(Role::Label, _)) {
                entry.element = None;
            }
        }
    }

    pub(crate) fn update(&mut self, change: Change, model: &dyn Any, width: i32) -> bool {
        let mut arrange = false;
        let mut targets = Vec::new();
        match change {
            Change::View(root) => {
                let resized = self.metrics.width != width;
                self.metrics.width = width;
                let mut rows = Vec::new();
                flatten(root, 0, true, &mut rows);
                if rows.len() == self.entries.len()
                    && self
                        .entries
                        .iter()
                        .zip(&rows)
                        .all(|(entry, (depth, element))| entry.matches(*depth, element))
                {
                    for (entry, (_, element)) in self.entries.iter_mut().zip(rows) {
                        let old = entry.element.replace(element);
                        if self.metrics.label.is_some() {
                            arrange |=
                                entry.remeasure(self.metrics, old.as_ref().filter(|_| !resized));
                        }
                    }
                    return arrange;
                }
                return self.replace(0..self.entries.len(), Id::default(), rows, model);
            }
            Change::Resize => {
                if width == self.metrics.width {
                    return false;
                }
                self.metrics.width = width;
                // A builder measures its new children, not the ones it replaces.
                let mut rebuilding = None;
                for (i, entry) in self.entries.iter_mut().enumerate() {
                    if rebuilding.is_some_and(|depth| entry.depth > depth) {
                        continue;
                    }
                    if let State::Panel(id, _) | State::List(id, ..) = entry.state {
                        targets.push((i, id));
                        rebuilding = Some(entry.depth);
                    } else {
                        rebuilding = None;
                        arrange |= entry.remeasure(self.metrics, None);
                    }
                }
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
        for (range, id) in ranges.into_iter().rev() {
            let children = self.entries[range.start].children(model, width);
            arrange |= self.replace(range.start + 1..range.end, id, children, model);
        }
        arrange
    }

    fn replace(
        &mut self,
        range: Range<usize>,
        parent: Id,
        children: Vec<(usize, Element)>,
        model: &dyn Any,
    ) -> bool {
        let start = self.position(range.start);
        let end = self.position(range.end);
        let old = &self.entries[range.clone()];
        let previous = old
            .iter()
            .filter_map(|entry| match &entry.state {
                State::List(id, _, view) => Some((*id, view)),
                _ => None,
            })
            .collect();
        let mut build = Build {
            model,
            metrics: self.metrics,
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
        build.visit_all(children);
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

    pub(crate) fn row(&self, i: usize) -> Declaration<'_> {
        let index = self.entries.partition_point(|entry| entry.start <= i) - 1;
        let entry = &self.entries[index];
        let State::Row(role, _) = entry.state else {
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
    metrics: Metrics,
    previous: HashMap<Id, &'a Viewport>,
    walk: tree::Walk<'a>,
    base: usize,
    next: usize,
    entries: Vec<Entry>,
}

impl Build<'_> {
    fn visit_all(&mut self, children: Vec<(usize, Element)>) {
        self.entries.reserve(children.len());
        for (depth, child) in children {
            self.visit(depth, child);
        }
    }

    fn visit(&mut self, depth: usize, element: Element) {
        let key = element.key;
        let mut identify = |kind| self.walk.push((depth - self.base, key, kind));
        let state = match &element.content {
            Content::Column(_) => {
                identify(Kind::Column);
                State::Column
            }
            Content::Panel(height, _) => State::Panel(identify(Kind::Panel), *height),
            Content::List(height, list) => {
                let id = identify(Kind::List);
                let view = Viewport::new(
                    list.count,
                    list.stride,
                    *height,
                    self.previous.get(&id).copied(),
                );
                State::List(id, *height, view)
            }
            Content::Item(height) => {
                identify(Kind::Item);
                State::Item(*height)
            }
            Content::Text(role, text, _) => {
                identify(Kind::Row(*role));
                State::Row(*role, self.metrics.height(*role, text))
            }
            Content::Field(..) => {
                identify(Kind::Row(Role::Field));
                State::Row(Role::Field, self.metrics.height(Role::Field, ""))
            }
        };
        let entry = Entry {
            depth,
            start: self.next,
            key,
            state,
            element: Some(element),
        };
        self.next = entry.end();
        let children = entry.children(self.model, self.metrics.width);
        self.entries.push(entry);
        self.visit_all(children);
    }
}
