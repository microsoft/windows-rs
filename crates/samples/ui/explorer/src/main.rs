#![windows_subsystem = "windows"]

//! Browses a folder as a tree table. Folders load in the background when first expanded;
//! collapsing a folder that is still loading cancels its load.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use windows_ui::*;

/// A directory entry, read on a background thread.
#[derive(Clone)]
struct Info {
    name: String,
    path: PathBuf,
    folder: bool,
    size: Option<u64>,
}

type Listing = std::result::Result<Vec<Info>, String>;

fn list(path: &Path) -> Listing {
    let entries = std::fs::read_dir(path).map_err(|error| error.to_string())?;
    Ok(entries
        .filter_map(|entry| entry.ok())
        .map(|entry| {
            // Follow links so directory symlinks and junctions show as folders; a broken link
            // shows as the link itself.
            let metadata = std::fs::metadata(entry.path())
                .or_else(|_| entry.metadata())
                .ok();
            let folder = metadata.as_ref().is_some_and(|metadata| metadata.is_dir());
            Info {
                name: entry.file_name().to_string_lossy().into_owned(),
                path: entry.path(),
                folder,
                size: metadata.filter(|_| !folder).map(|metadata| metadata.len()),
            }
        })
        .collect())
}

/// An entry and, for a folder, its children once loaded (as indices into `Explorer::entries`).
struct Entry {
    info: Info,
    children: Option<std::result::Result<Vec<usize>, String>>,
    expanded: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Column {
    Name,
    Type,
    Size,
}

const COLUMNS: [Column; 3] = [Column::Name, Column::Type, Column::Size];

impl Column {
    fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Type => "Type",
            Self::Size => "Size",
        }
    }
}

/// A shown row: an entry at a depth, with its expander state (`None` for no chevron).
#[derive(Clone, Copy)]
struct Row {
    id: usize,
    depth: usize,
    expanded: Option<bool>,
}

#[derive(Clone)]
enum Message {
    Up,
    Filter(String),
    Select(usize),
    Expand(usize, bool),
    Invoke(usize),
    Loaded(Option<usize>, Listing),
    Sort(usize),
    Resize(usize, ColumnWidth),
}

struct Explorer {
    folder: PathBuf,
    entries: Vec<Entry>,
    roots: Option<std::result::Result<Vec<usize>, String>>,
    loads: HashMap<Option<usize>, Task>,
    filter: String,
    selected: Option<usize>,
    sort: Column,
    ascending: bool,
    widths: [ColumnWidth; 3],
    rows: Rc<[Row]>,
}

impl Explorer {
    fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            entries: Vec::new(),
            roots: None,
            loads: HashMap::new(),
            filter: String::new(),
            selected: None,
            sort: Column::Name,
            ascending: true,
            widths: [
                ColumnWidth::Fixed(360.0),
                ColumnWidth::Fixed(160.0),
                ColumnWidth::Fixed(120.0),
            ],
            rows: Rc::from([]),
        }
    }

    /// Starts listing `folder`, the root when `None`. A load already running for it continues.
    fn load(&mut self, folder: Option<usize>, cx: &mut Context<Self>) {
        if self.loads.contains_key(&folder) {
            return;
        }
        let path = match folder {
            Some(id) => self.entries[id].info.path.clone(),
            None => self.folder.clone(),
        };
        let task = cx.spawn(async move {
            let listing = background(move || list(&path)).await;
            Message::Loaded(folder, listing)
        });
        self.loads.insert(folder, task);
    }

    fn loaded(&mut self, folder: Option<usize>, listing: Listing) {
        self.loads.remove(&folder);
        let children = listing.map(|infos| {
            infos
                .into_iter()
                .map(|info| {
                    self.entries.push(Entry {
                        info,
                        children: None,
                        expanded: false,
                    });
                    self.entries.len() - 1
                })
                .collect()
        });
        match folder {
            Some(id) => self.entries[id].children = Some(children),
            None => self.roots = Some(children),
        }
    }

    fn compare(&self, a: usize, b: usize) -> Ordering {
        let (a, b) = (&self.entries[a].info, &self.entries[b].info);
        let order = match self.sort {
            Column::Name => Ordering::Equal,
            Column::Type => kind(a).cmp(&kind(b)),
            Column::Size => a.size.cmp(&b.size),
        }
        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        // Folders come first in either direction.
        b.folder.cmp(&a.folder).then(if self.ascending {
            order
        } else {
            order.reverse()
        })
    }

    /// Flattens the loaded tree into rows. While filtering, entries whose name contains the
    /// filter are shown with their ancestors, loaded folders are searched whether expanded or
    /// not, and no row has a chevron, since expanding would not change what is shown.
    fn refresh(&mut self) {
        let filter = self.filter.to_lowercase();
        let mut rows = Vec::new();
        if let Some(Ok(roots)) = &self.roots {
            self.flatten(roots, 0, &filter, &mut rows);
        }
        self.rows = rows.into();
    }

    fn flatten(&self, ids: &[usize], depth: usize, filter: &str, rows: &mut Vec<Row>) {
        let mut ids = ids.to_vec();
        ids.sort_by(|&a, &b| self.compare(a, b));
        for id in ids {
            let entry = &self.entries[id];
            let children = match &entry.children {
                Some(Ok(children)) => children.as_slice(),
                _ => &[],
            };
            if filter.is_empty() {
                let expanded = entry.info.folder.then_some(entry.expanded);
                rows.push(Row {
                    id,
                    depth,
                    expanded,
                });
                if entry.expanded {
                    self.flatten(children, depth + 1, filter, rows);
                }
            } else {
                let mut inner = Vec::new();
                self.flatten(children, depth + 1, filter, &mut inner);
                if !inner.is_empty() || entry.info.name.to_lowercase().contains(filter) {
                    rows.push(Row {
                        id,
                        depth,
                        expanded: None,
                    });
                    rows.append(&mut inner);
                }
            }
        }
    }

    fn expand(&mut self, id: usize, open: bool, cx: &mut Context<Self>) {
        let entry = &mut self.entries[id];
        if !entry.info.folder {
            return;
        }
        entry.expanded = open;
        if !open {
            self.loads.remove(&Some(id));
        } else if entry.children.is_none() {
            self.load(Some(id), cx);
        }
    }

    fn status(&self) -> String {
        let loading = self.loads.len();
        let selected = self.selected.map(|id| &self.entries[id]);
        let mut status = match selected {
            Some(entry) => match &entry.children {
                Some(Err(error)) => format!("{}: {error}", entry.info.path.display()),
                _ => entry.info.path.display().to_string(),
            },
            None => format!("{} items", self.rows.len()),
        };
        if loading > 0 {
            status.push_str(&format!(" - loading {loading}"));
        }
        status
    }
}

fn kind(info: &Info) -> String {
    if info.folder {
        return "File folder".into();
    }
    match Path::new(&info.name).extension() {
        Some(extension) => format!("{} file", extension.to_string_lossy().to_uppercase()),
        None => "File".into(),
    }
}

fn size(bytes: u64) -> String {
    format!("{} KB", bytes.div_ceil(1024))
}

impl Component for Explorer {
    type Message = Message;

    fn start(&mut self, cx: &mut Context<Self>) {
        self.load(None, cx);
    }

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Up => {
                if let Some(parent) = self.folder.parent() {
                    *self = Self {
                        sort: self.sort,
                        ascending: self.ascending,
                        widths: self.widths,
                        ..Self::new(parent.to_path_buf())
                    };
                    self.load(None, cx);
                }
            }
            Message::Filter(filter) => self.filter = filter,
            Message::Select(id) => {
                self.selected = Some(id);
                return;
            }
            Message::Expand(id, open) => self.expand(id, open, cx),
            Message::Invoke(id) => self.expand(id, !self.entries[id].expanded, cx),
            Message::Loaded(folder, listing) => self.loaded(folder, listing),
            Message::Sort(index) => {
                let column = COLUMNS[index];
                self.ascending = column != self.sort || !self.ascending;
                self.sort = column;
            }
            Message::Resize(index, width) => {
                self.widths[index] = width;
                return;
            }
        }
        self.refresh();
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let columns = TableColumns::new(COLUMNS.iter().zip(self.widths).map(|(column, width)| {
            let header = table_column(column.label(), width);
            if *column == Column::Size {
                header.align(Align::End)
            } else {
                header
            }
        }));
        let row_columns = columns.clone();
        let message = |make: fn(usize) -> Message| {
            let rows = Rc::clone(&self.rows);
            cx.callback(move |index: usize| make(rows[index].id))
        };
        let tree = Rc::clone(&self.rows);
        let expand = Rc::clone(&self.rows);
        let list = cx
            .list(
                self.rows.len(),
                Metric::ControlHeight,
                move |app: &Self, index, cx| {
                    let row = app.rows[index];
                    let info = &app.entries[row.id].info;
                    let cells = [
                        label(info.name.clone()).ellipsis(),
                        label(kind(info)).ellipsis(),
                        label(info.size.map_or_default(size)).ellipsis(),
                    ];
                    row_columns.tree_row(cx, cells).key(row.id).into()
                },
            )
            .tree(move |index| TreeItem {
                depth: tree[index].depth,
                expanded: tree[index].expanded,
            })
            .selected(
                self.selected
                    .and_then(|id| self.rows.iter().position(|row| row.id == id)),
            )
            .on_select(message(Message::Select))
            .on_expand(cx.callback(move |(index, open): (usize, bool)| {
                Message::Expand(expand[index].id, open)
            }))
            .on_invoke(message(Message::Invoke))
            .name("Files");
        let table = table(&columns, list)
            .sorted(
                COLUMNS
                    .iter()
                    .position(|column| *column == self.sort)
                    .unwrap(),
                if self.ascending {
                    SortOrder::Ascending
                } else {
                    SortOrder::Descending
                },
            )
            .on_sort(cx.callback(Message::Sort))
            .on_resize(cx.callback(|(index, width)| Message::Resize(index, width)))
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0));
        let body: Element = match &self.roots {
            Some(Err(error)) => label(format!("Cannot open this folder: {error}"))
                .wrap()
                .into(),
            _ => table.into(),
        };
        column()
            .padding(16.0)
            .spacing(12.0)
            .child(
                row()
                    .spacing(8.0)
                    .align(Align::Center)
                    .child(
                        button("Up")
                            .enabled(self.folder.parent().is_some())
                            .on_click(cx.message(Message::Up)),
                    )
                    .child(
                        label(self.folder.display().to_string())
                            .ellipsis()
                            .width(Length::Fill(2.0)),
                    )
                    .child(
                        text_field(self.filter.clone())
                            .placeholder("Filter loaded items")
                            .width(Length::Fill(1.0))
                            .on_change(cx.callback(Message::Filter)),
                    ),
            )
            .child(body)
            .child(label(self.status()).ellipsis())
            .into()
    }
}

fn main() -> Result<()> {
    let folder = match std::env::args_os().nth(1) {
        Some(folder) => std::path::absolute(folder).unwrap(),
        None => std::env::current_dir().unwrap(),
    };
    Application::new("Explorer")
        .size(800.0, 600.0)
        .run(Explorer::new(folder))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use windows_ui::testing::*;

    const TIMEOUT: Duration = Duration::from_secs(10);

    /// A new folder holding `alpha\inner.txt`, `alpha\deep\needle.rs`, `beta.txt`, and `zeta\`.
    fn folder(test: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("ui-explorer-{}-{test}", std::process::id()));
        _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("alpha").join("deep")).unwrap();
        std::fs::create_dir_all(root.join("zeta")).unwrap();
        std::fs::write(root.join("alpha").join("inner.txt"), "x").unwrap();
        std::fs::write(root.join("alpha").join("deep").join("needle.rs"), "x").unwrap();
        std::fs::write(root.join("beta.txt"), "x").unwrap();
        root
    }

    fn names(explorer: &Explorer) -> Vec<&str> {
        explorer
            .rows
            .iter()
            .map(|row| explorer.entries[row.id].info.name.as_str())
            .collect()
    }

    fn open(harness: &mut Harness<Explorer>, name: &str) {
        harness.click(Query::name(name));
        harness.key(VirtualKey::Right);
        harness.wait_until(TIMEOUT, |explorer| explorer.loads.is_empty());
    }

    #[test]
    fn selecting_a_sorted_row_keeps_the_listing_and_opens_the_same_folder() {
        let root = folder("invoke");
        let mut harness = Harness::new(Explorer::new(root.clone())).size(800.0, 480.0);
        harness.wait_until(TIMEOUT, |explorer| explorer.roots.is_some());
        let filter = harness.find(Query::role(Role::Edit)).bounds();
        assert_eq!(filter.right, 800.0 - 16.0);
        let mut harness = harness.size(320.0, 480.0);
        assert!(
            harness
                .find(Query::name(&root.display().to_string()))
                .is_visible()
        );
        harness.send(Message::Sort(0));
        let rows = Rc::clone(&harness.component().rows);
        harness.click(Query::name("alpha"));
        assert!(Rc::ptr_eq(&rows, &harness.component().rows));
        assert_eq!(harness.component().selected, Some(rows[1].id));
        harness.key(VirtualKey::Enter);
        harness.wait_until(TIMEOUT, |explorer| explorer.loads.is_empty());
        assert_eq!(
            names(&harness.component()),
            ["zeta", "alpha", "deep", "inner.txt", "beta.txt"]
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn folders_load_when_expanded_and_sort_before_files() {
        let root = folder("expand");
        let mut harness = Harness::new(Explorer::new(root.clone()));
        harness.wait_until(TIMEOUT, |explorer| explorer.roots.is_some());
        assert_eq!(names(&harness.component()), ["alpha", "zeta", "beta.txt"]);
        open(&mut harness, "alpha");
        assert_eq!(
            names(&harness.component()),
            ["alpha", "deep", "inner.txt", "zeta", "beta.txt"]
        );
        harness.key(VirtualKey::Left);
        assert_eq!(names(&harness.component()), ["alpha", "zeta", "beta.txt"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn filter_shows_matches_with_their_ancestors_in_collapsed_folders() {
        let root = folder("filter");
        let mut harness = Harness::new(Explorer::new(root.clone()));
        harness.wait_until(TIMEOUT, |explorer| explorer.roots.is_some());
        open(&mut harness, "alpha");
        open(&mut harness, "deep");
        harness.click(Query::name("alpha"));
        harness.key(VirtualKey::Left);
        harness.click(Query::role(Role::Edit));
        harness.type_text("needle");
        assert_eq!(names(&harness.component()), ["alpha", "deep", "needle.rs"]);
        harness.type_text("x");
        assert!(names(&harness.component()).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn junctions_to_folders_list_as_folders() {
        let root = folder("junction");
        let status = std::process::Command::new("cmd")
            .arg("/c")
            .arg("mklink")
            .arg("/J")
            .arg(root.join("link"))
            .arg(root.join("alpha"))
            .output()
            .unwrap()
            .status;
        assert!(status.success());
        let listing = list(&root).unwrap();
        let link = listing.iter().find(|info| info.name == "link").unwrap();
        assert!(link.folder);
        assert_eq!(link.size, None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_folder_that_cannot_be_read_shows_the_error() {
        let root = folder("missing").join("missing");
        let mut harness = Harness::new(Explorer::new(root));
        harness.wait_until(TIMEOUT, |explorer| explorer.roots.is_some());
        harness.find(Query::matching("the error", |found| {
            found.name().starts_with("Cannot open this folder")
        }));
    }
}
