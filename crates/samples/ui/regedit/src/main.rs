#![windows_subsystem = "windows"]

mod registry;
mod view;
mod watch;

use std::collections::HashMap;
use std::rc::Rc;
use windows_ui::*;

#[cfg(test)]
mod tests;

#[derive(Clone)]
struct KeyRow {
    id: usize,
    path: Rc<str>,
    depth: usize,
    expanded: Option<bool>,
    error: Option<Rc<str>>,
}

impl KeyRow {
    fn new(id: usize, path: impl Into<Rc<str>>, depth: usize) -> Self {
        Self {
            id,
            path: path.into(),
            depth,
            expanded: Some(false),
            error: None,
        }
    }

    fn name(&self) -> &str {
        self.path.rsplit('\\').next().unwrap()
    }
}

enum Message {
    Watch(bool),
    Compare(bool),
    Snapshot(std::result::Result<watch::Snapshot, String>),
    Changed(std::result::Result<(), String>),
    Modify(usize),
    Edit(usize, Action),
    Reverse(usize),
    Written(std::result::Result<registry::Item, String>),
    Address(String),
    Location,
    Up,
    Results,
    Go,
    History(usize),
    ResetAddress,
    Select(usize),
    Expand(usize, bool),
    Children(usize, Result<Vec<String>>),
    Values(Result<Vec<registry::Item>>),
    Filter(String),
    Value(usize),
    Sort(usize),
    Line(usize, usize),
    Refresh,
    Find,
    Resize(usize, ColumnWidth),
}

enum Action {
    Draft(String),
    Cancel,
    Save,
}

struct Edit {
    id: usize,
    index: usize,
    text: String,
    reversing: bool,
    error: Option<String>,
    write: Option<Task>,
}

struct Undo {
    id: usize,
    index: usize,
    text: String,
    redo: bool,
}

#[derive(Clone, Copy)]
struct Inspection {
    index: usize,
    key: usize,
    line: usize,
}

impl Inspection {
    fn new(base: usize, index: usize) -> Self {
        Self {
            index,
            key: base + index,
            line: 0,
        }
    }
}

struct Browser {
    edit: Option<Edit>,
    undo: Option<Undo>,
    address: Option<String>,
    history: Vec<Rc<str>>,
    position: usize,
    destination: Option<(String, Option<usize>)>,
    navigation_error: Option<String>,
    // The tree is flat in display order. A branch owns the contiguous deeper rows after it.
    keys: Rc<Vec<KeyRow>>,
    next_id: usize,
    selected: usize,
    loads: HashMap<usize, Task>,
    read: Option<Task>,
    values: Vec<Rc<registry::Item>>,
    watch: Option<watch::Watch>,
    watch_error: Option<String>,
    base: usize,
    restore: Option<String>,
    sort: usize,
    order: SortOrder,
    sorted: Vec<usize>,
    error: Option<String>,
    filter: String,
    visible: Rc<[usize]>,
    inspection: Option<Inspection>,
    widths: [ColumnWidth; 3],
}

impl Browser {
    fn new() -> Self {
        let keys = registry::HIVES
            .iter()
            .enumerate()
            .map(|(id, &name)| KeyRow::new(id, name, 0))
            .collect();
        Self {
            edit: None,
            undo: None,
            address: None,
            history: vec![registry::HIVES[0].into()],
            position: 0,
            destination: None,
            navigation_error: None,
            keys: Rc::new(keys),
            next_id: registry::HIVES.len(),
            selected: 0,
            loads: HashMap::new(),
            read: None,
            values: Vec::new(),
            watch: None,
            watch_error: None,
            base: 0,
            restore: None,
            sort: 0,
            order: SortOrder::Ascending,
            sorted: Vec::new(),
            error: None,
            filter: String::new(),
            visible: Rc::from([]),
            inspection: None,
            widths: [
                ColumnWidth::Fixed(180.0),
                ColumnWidth::Fixed(148.0),
                ColumnWidth::Fill(1.0),
            ],
        }
    }

    fn index(&self, id: usize) -> Option<usize> {
        self.keys.iter().position(|key| key.id == id)
    }

    fn current(&self) -> &KeyRow {
        &self.keys[self.index(self.selected).unwrap()]
    }

    fn reset_address(&mut self) {
        self.destination = None;
        self.address = None;
        self.navigation_error = None;
    }

    fn select(&mut self, id: usize, position: Option<usize>, cx: &Context<Self>) {
        self.reset_address();
        if id != self.selected {
            self.selected = id;
            if let Some(position) = position {
                self.position = position;
            } else {
                self.history.truncate(self.position + 1);
                self.history.push(self.current().path.clone());
                self.position += 1;
            }
            self.restore = None;
            self.read_values(cx);
        }
    }

    fn navigate(&mut self, cx: &Context<Self>) {
        let Some((path, position)) = self.destination.take() else {
            return;
        };
        self.navigation_error = None;
        let mut prefix = String::new();
        let mut parts = path.trim_end_matches('\\').split('\\').peekable();
        if parts
            .peek()
            .is_some_and(|name| name.eq_ignore_ascii_case("Computer"))
        {
            parts.next();
        }
        while let Some(part) = parts.next() {
            if prefix.is_empty() {
                let aliases = ["HKCR", "HKCU", "HKLM", "HKU", "HKCC"];
                let hive = aliases
                    .iter()
                    .position(|alias| alias.eq_ignore_ascii_case(part));
                prefix.push_str(hive.map_or(part, |i| registry::HIVES[i]));
            } else {
                prefix.push('\\');
                prefix.push_str(part);
            }
            let Some(index) = self
                .keys
                .iter()
                .position(|key| registry::same_path(&key.path, &prefix))
            else {
                self.navigation_error = Some(format!("Key not found: {prefix}"));
                return;
            };
            let key = &self.keys[index];
            if parts.peek().is_none() {
                self.select(key.id, position, cx);
                cx.focus("keys");
                cx.reveal("keys");
                return;
            }
            if let Some(error) = &key.error {
                self.navigation_error = Some(format!("Cannot open {prefix}: {error}"));
                return;
            }
            if key.expanded == Some(false) || self.loads.contains_key(&key.id) {
                self.destination = Some((path, position));
                if key.expanded == Some(false) {
                    self.expand(index, cx);
                }
                return;
            }
        }
    }

    fn read_values(&mut self, cx: &Context<Self>) {
        self.watch = None;
        self.watch_error = None;
        self.undo = None;
        self.error = None;
        // A row id identifies one value in one snapshot, even across queued invocations.
        self.base += self.values.len();
        self.values.clear();
        self.sorted.clear();
        self.visible = Rc::from([]);
        self.inspection = None;
        let path = self.current().path.to_string();
        // Replacing the task also discards its result if it is already queued.
        self.read = Some(cx.spawn(async move {
            Message::Values(background(move || registry::values(&path)).await)
        }));
    }

    fn begin_edit(&mut self, index: usize, text: String, reversing: bool) {
        self.reset_address();
        self.edit = Some(Edit {
            id: self.next_id,
            index,
            text,
            reversing,
            error: None,
            write: None,
        });
        self.next_id += 1;
    }

    fn save(&mut self, cx: &Context<Self>) {
        let path = self.current().path.to_string();
        let edit = self.edit.as_mut().unwrap();
        edit.error = None;
        let item = &self.values[edit.index];
        let change = registry::Change {
            name: item.name.clone(),
            ty: item.raw.ty(),
            before: item.edit.clone().unwrap(),
            after: edit.text.clone(),
        };
        edit.write =
            Some(cx.spawn(async move {
                Message::Written(background(move || change.apply(&path)).await)
            }));
    }

    fn sort_values(&mut self, cx: &Context<Self>) {
        self.sorted = (0..self.values.len()).collect();
        match self.sort {
            0 => (), // Registry reads are already in name order.
            1 => self
                .sorted
                .sort_by_cached_key(|&i| registry::kind(self.values[i].raw.ty())),
            _ => self
                .sorted
                .sort_by(|&a, &b| self.values[a].data.cmp(&self.values[b].data)),
        }
        if self.order == SortOrder::Descending {
            self.sorted.reverse();
        }
        self.filter_values(cx);
    }

    fn selection(&self) -> Option<usize> {
        let index = self.inspection?.index;
        self.visible.iter().position(|&i| i == index)
    }

    fn selected_id(&self) -> Option<usize> {
        self.selection().map(|row| self.base + self.visible[row])
    }

    fn current_undo(&self) -> Option<&Undo> {
        self.undo
            .as_ref()
            .filter(|undo| self.selected_id() == Some(self.base + undo.index))
    }

    fn filter_values(&mut self, cx: &Context<Self>) {
        let filter = self.filter.to_lowercase();
        if let Some(watch) = &mut self.watch {
            watch.filter(&filter);
        }
        self.visible = self
            .sorted
            .iter()
            .copied()
            .filter(|&i| {
                filter.is_empty() || self.values[i].title().to_lowercase().contains(&filter)
            })
            .collect();
        if self.selection().is_some() {
            cx.reveal("values");
        }
    }

    fn collapse(&mut self, index: usize, cx: &Context<Self>) {
        let keys = Rc::make_mut(&mut self.keys);
        let depth = keys[index].depth;
        let count = keys[index + 1..]
            .iter()
            .take_while(|row| row.depth > depth)
            .count();
        let id = keys[index].id;
        self.loads.remove(&id);
        keys[index].expanded = Some(false);
        keys[index].error = None;
        let mut removed = false;
        for row in keys.drain(index + 1..index + 1 + count) {
            self.loads.remove(&row.id);
            removed |= row.id == self.selected;
        }
        if removed {
            self.select(id, None, cx);
            cx.reveal("keys");
        }
    }

    fn expand(&mut self, index: usize, cx: &Context<Self>) {
        let key = &mut Rc::make_mut(&mut self.keys)[index];
        key.expanded = Some(true);
        key.error = None;
        let id = key.id;
        let path = key.path.to_string();
        self.loads.insert(
            id,
            cx.spawn(async move {
                Message::Children(id, background(move || registry::children(&path)).await)
            }),
        );
    }

    fn children(&mut self, id: usize, result: Result<Vec<String>>) {
        self.loads.remove(&id);
        let index = self.index(id).unwrap();
        let keys = Rc::make_mut(&mut self.keys);
        match result {
            Err(error) => {
                keys[index].expanded = Some(false);
                keys[index].error = Some(error.to_string().into());
            }
            Ok(names) if names.is_empty() => keys[index].expanded = None,
            Ok(names) => {
                let parent = keys[index].path.clone();
                let depth = keys[index].depth + 1;
                keys.splice(
                    index + 1..index + 1,
                    names.into_iter().map(|name| {
                        let id = self.next_id;
                        self.next_id += 1;
                        KeyRow::new(id, format!(r"{parent}\{name}"), depth)
                    }),
                );
            }
        }
    }
}

impl Component for Browser {
    type Message = Message;

    fn start(&mut self, cx: &mut Context<Self>) {
        cx.focus("keys");
        self.read_values(cx);
    }

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Changed(Err(error)) | Message::Snapshot(Err(error)) => {
                self.watch = None;
                self.watch_error = Some(error);
            }
            Message::Changed(Ok(())) => self.rescan(cx),
            Message::Snapshot(Ok(snapshot)) => self.snapshot(snapshot, cx),
            Message::Children(id, result) => {
                self.children(id, result);
                self.navigate(cx);
            }
            Message::Written(result) => match result {
                Ok(item) => {
                    let edit = self.edit.take().unwrap();
                    let old = std::mem::replace(&mut self.values[edit.index], Rc::new(item));
                    self.undo = Some(Undo {
                        id: self.next_id,
                        index: edit.index,
                        text: old.edit.clone().unwrap(),
                        redo: edit.reversing && !self.undo.as_ref().unwrap().redo,
                    });
                    self.next_id += 1;
                    if let Some(watch) = &mut self.watch {
                        watch.compare(&self.values);
                    }
                    self.rescan(cx);
                    self.sort_values(cx);
                    cx.focus("values");
                }
                Err(error) => {
                    let edit = self.edit.as_mut().unwrap();
                    edit.write = None;
                    edit.error = Some(error);
                    if !edit.reversing {
                        cx.focus("draft");
                    }
                }
            },
            Message::Edit(id, action) => {
                let Some(edit) = &mut self.edit else { return };
                // Dropping the delivery task cannot cancel a registry commit.
                if edit.id != id || edit.write.is_some() {
                    return;
                }
                match action {
                    Action::Cancel => {
                        self.edit = None;
                        if self
                            .watch
                            .as_ref()
                            .is_some_and(|watch| watch.task.is_none())
                        {
                            self.rescan(cx);
                        }
                    }
                    Action::Draft(text) if !edit.reversing => {
                        edit.text = text;
                        edit.error = None;
                    }
                    Action::Save if !edit.reversing => self.save(cx),
                    _ => (),
                }
            }
            _ if self.edit.is_some() => (),
            Message::Watch(on) => {
                if on && !self.can_watch() {
                    return;
                }
                self.watch_error = None;
                self.watch = on.then(|| watch::Watch::new(&self.values));
                self.rescan(cx);
            }
            Message::Compare(show) => {
                if let Some(watch) = &mut self.watch {
                    watch.comparing = show;
                    if !show {
                        cx.reveal("values");
                    }
                }
            }
            Message::Modify(id) | Message::Value(id) => {
                let Some(index) = id.checked_sub(self.base).filter(|&i| i < self.values.len())
                else {
                    return;
                };
                if self.inspection.is_none_or(|current| current.index != index) {
                    self.inspection = Some(Inspection::new(self.base, index));
                }
                cx.reveal("values");
                let item = &self.values[index];
                if matches!(message, Message::Modify(_)) && item.editable(&self.current().path) {
                    self.begin_edit(index, item.edit.clone().unwrap(), false);
                }
            }
            Message::Reverse(id) => {
                if let Some(undo) = self.current_undo().filter(|undo| undo.id == id) {
                    self.begin_edit(undo.index, undo.text.clone(), true);
                    self.save(cx);
                }
            }
            Message::Address(text) => {
                self.reset_address();
                self.address = Some(text);
            }
            Message::Location => {
                cx.focus("address");
                let path = self.address.as_deref().unwrap_or(&self.current().path);
                cx.select_text("address", 0..path.len());
            }
            Message::Up => {
                if let Some((parent, _)) = self.current().path.rsplit_once('\\') {
                    self.destination = Some((parent.to_string(), None));
                    self.navigate(cx);
                }
            }
            Message::Results => {
                if self.watch.as_ref().is_some_and(|watch| watch.comparing) {
                    cx.focus("changes");
                    return;
                }
                if let Some(&index) = self.visible.first() {
                    if self.selection().is_none() {
                        self.inspection = Some(Inspection::new(self.base, index));
                    }
                    cx.focus("values");
                    cx.reveal("values");
                }
            }
            Message::ResetAddress => self.reset_address(),
            Message::Go => {
                if let Some(path) = &self.address {
                    self.destination = Some((path.clone(), None));
                    self.navigate(cx);
                }
            }
            Message::History(position) => {
                if let Some(path) = self.history.get(position) {
                    self.destination = Some((path.to_string(), Some(position)));
                    self.navigate(cx);
                }
            }
            Message::Select(id) => {
                if self.index(id).is_some() {
                    self.select(id, None, cx);
                }
            }
            Message::Expand(id, open) => {
                self.reset_address();
                if let Some(index) = self.index(id)
                    && self.keys[index].expanded == Some(!open)
                {
                    if open {
                        self.expand(index, cx);
                    } else {
                        self.collapse(index, cx);
                    }
                }
            }
            Message::Values(result) => {
                self.read = None;
                let restore = self.restore.take();
                match result {
                    Ok(values) => {
                        self.inspection = restore
                            .and_then(|name| values.iter().position(|item| item.name == name))
                            .map(|index| Inspection::new(self.base, index));
                        self.values = values.into_iter().map(Rc::new).collect();
                    }
                    Err(error) => self.error = Some(error.to_string()),
                }
                self.sort_values(cx);
            }
            Message::Refresh => {
                self.reset_address();
                let index = self.index(self.selected).unwrap();
                let open = self.keys[index].expanded == Some(true);
                self.collapse(index, cx);
                if open {
                    self.expand(index, cx);
                }
                if let Some(current) = self.inspection {
                    self.restore = Some(self.values[current.index].name.clone());
                }
                self.read_values(cx);
            }
            Message::Filter(text) => {
                self.filter = text;
                self.filter_values(cx);
            }
            Message::Find => {
                cx.focus("filter");
                cx.select_text("filter", 0..self.filter.len());
            }
            Message::Line(id, line) => {
                if self.selected_id() == Some(id) {
                    self.inspection.as_mut().unwrap().line = line;
                }
            }
            Message::Sort(column) => {
                self.order = if self.sort == column && self.order == SortOrder::Ascending {
                    SortOrder::Descending
                } else {
                    SortOrder::Ascending
                };
                self.sort = column;
                self.sort_values(cx);
            }
            Message::Resize(index, width) => self.widths[index] = width,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        view::browser(self, cx)
    }
}

fn main() -> Result<()> {
    Application::new("Registry Editor")
        .size(1100.0, 700.0)
        .run(Browser::new())
}
