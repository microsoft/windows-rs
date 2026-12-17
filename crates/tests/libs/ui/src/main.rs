#![windows_subsystem = "windows"]

use windows_ui::*;

#[derive(Default)]
struct Controls {
    checked: bool,
    volume: f64,
    extra: bool,
    name: String,
    fruit: Option<usize>,
    details: bool,
    visits: u32,
    notes: String,
    confirming: bool,
    edited: bool,
    closing: bool,
    inspecting: bool,
    pinned: bool,
    row: Option<usize>,
    tab: usize,
    sorted: Option<usize>,
    opened: Option<usize>,
    collapsed: bool,
    /// The Id column's width, once resized.
    id_width: Option<Length>,
    // A file dialog the inspector window owns, closed by dropping the task.
    file: Option<Task>,
}

#[derive(Clone)]
enum Message {
    Check(bool),
    Volume(f64),
    Add,
    Name(String),
    Fruit(usize),
    Details(bool),
    Visit,
    Notes(String),
    Confirm(bool),
    Discard,
    Close,
    Inspect(bool),
    Pin(bool),
    Row(usize),
    Tab(usize),
    Sort(usize),
    Open(usize),
    Expand(bool),
    Resize(Length),
    Choose,
    Chosen,
    Forget,
}

impl Component for Controls {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Check(checked) => self.checked = checked,
            Message::Volume(volume) => self.volume = volume,
            Message::Add => self.extra = true,
            Message::Name(name) => self.name = name,
            Message::Fruit(fruit) => self.fruit = Some(fruit),
            Message::Details(details) => self.details = details,
            Message::Visit => self.visits += 1,
            Message::Notes(notes) => {
                self.notes = notes;
                self.edited = true;
            }
            Message::Confirm(confirming) => {
                self.confirming = confirming;
                self.closing = false;
            }
            Message::Discard => {
                self.notes.clear();
                self.edited = false;
                self.confirming = false;
                if self.closing {
                    cx.exit();
                }
            }
            // Edited notes are confirmed before closing.
            Message::Close if self.edited => {
                self.confirming = true;
                self.closing = true;
            }
            Message::Close => cx.exit(),
            Message::Inspect(inspecting) => self.inspecting = inspecting,
            Message::Pin(pinned) => self.pinned = pinned,
            Message::Row(row) => self.row = Some(row),
            Message::Tab(tab) => self.tab = tab,
            Message::Sort(column) => self.sorted = Some(column),
            Message::Open(row) => self.opened = Some(row),
            Message::Expand(open) => self.collapsed = !open,
            Message::Resize(width) => self.id_width = Some(width),
            Message::Choose => {
                let choice = cx.choose_file(FileDialog::open().title("Fixture file").owner(1u32));
                self.file = Some(cx.spawn(async move {
                    _ = choice.await;
                    Message::Chosen
                }));
            }
            Message::Chosen | Message::Forget => self.file = None,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let root = row()
            .padding(24.0)
            .spacing(24.0)
            .child(self.form(cx))
            .child(self.collections(cx))
            .children(self.confirming.then(|| {
                dialog("Discard notes?", label("The notes are cleared.").wrap())
                    .id("dialog")
                    .primary_button("Discard", cx.message(Message::Discard))
                    .close_button("Keep")
                    .on_close(cx.message(Message::Confirm(false)))
            }));
        let mut main = window(root)
            .key(0u32)
            .on_close(cx.callback(|_| Message::Close));
        if self.edited {
            main = main.title("windows-ui test fixture (edited)");
        }
        let inspector = self.inspecting.then(|| {
            window(
                column()
                    .padding(24.0)
                    .spacing(12.0)
                    .child(label(format!("Name [{}]", self.name)).id("inspector-name"))
                    .child(
                        button("Choose file")
                            .id("choose")
                            .on_click(cx.message(Message::Choose)),
                    ),
            )
            .key(1u32)
            .title("Inspector")
            .size(240.0, 160.0)
            .min_width(200.0)
            .max_height(if self.pinned { 200.0 } else { 240.0 })
            .minimizable(!self.pinned)
            .always_on_top(self.pinned)
            .on_close(cx.callback(|_| Message::Inspect(false)))
        });
        windows(std::iter::once(main).chain(inspector))
    }
}

impl Controls {
    /// The left column: buttons, values, and fields.
    fn form(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .width(Length::Fill(1.0))
            .spacing(12.0)
            .child(
                check_box(self.checked, "Remember me")
                    .id("check")
                    .on_change(cx.callback(Message::Check)),
            )
            .child(button("Add").id("add").on_click(cx.message(Message::Add)))
            .child(
                button("Inspect")
                    .id("inspect")
                    .on_click(cx.message(Message::Inspect(true))),
            )
            // In the main window, so pinning the inspector acts on a window that is not active.
            .child(
                check_box(self.pinned, "Pin inspector")
                    .id("pin")
                    .on_change(cx.callback(Message::Pin)),
            )
            .child(button("Disabled").id("disabled").enabled(false))
            .child(
                slider(self.volume, 0.0..=100.0)
                    .id("volume")
                    .name("Volume")
                    .on_change(cx.callback(Message::Volume)),
            )
            .child(label(format!("Volume {}", self.volume)).id("volume-label"))
            .child(
                text_field(self.name.clone())
                    .id("name")
                    .name("Name")
                    .on_change(cx.callback(Message::Name)),
            )
            .child(label(format!("Hello {}", self.name)).id("greeting"))
            .child(text_field("Read only").id("fixed"))
            .child(
                combo_box(["Apple", "Pear"], self.fruit)
                    .id("fruit")
                    .name("Fruit")
                    .on_select(cx.callback(Message::Fruit)),
            )
            .child(
                expander("Details", self.details, label("Shown"))
                    .on_toggle(cx.callback(Message::Details)),
            )
            .child(context_menu(
                label("Visit the ")
                    .span(span("site").on_click(cx.message(Message::Visit)))
                    .span(format!(", visited {}", self.visits))
                    .id("visits"),
                [menu_item("Visit again")
                    .id("visit-again")
                    .on_click(cx.message(Message::Visit))],
            ))
            .children(self.extra.then(|| label("Extra").id("extra")))
            .into()
    }

    /// The right column: tabs, a list, a table, notes, and the file and discard actions.
    fn collections(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .width(Length::Fill(1.0))
            .spacing(12.0)
            .child(
                tabs(["One", "Two"], self.tab)
                    .id("tabs")
                    .on_select(cx.callback(Message::Tab)),
            )
            .child(
                cx.list(30, 20.0, |_: &Self, index, _| {
                    label(format!("Row {index}")).into()
                })
                .id("rows")
                .name("Rows")
                .height(Length::Fixed(100.0))
                .selected(self.row)
                .on_select(cx.callback(Message::Row)),
            )
            .child(self.table(cx))
            .child(
                scroll_view(
                    text_area(self.notes.clone())
                        .id("notes")
                        .name("Notes")
                        .on_change(cx.callback(Message::Notes)),
                )
                .id("notes-view")
                .height(Length::Fixed(80.0)),
            )
            .child(
                row()
                    .spacing(12.0)
                    .child(
                        button("Forget file")
                            .id("forget")
                            .on_click(cx.message(Message::Forget)),
                    )
                    .child(
                        label(if self.file.is_some() {
                            "Choosing"
                        } else {
                            "Idle"
                        })
                        .id("file"),
                    ),
            )
            .child(
                button("Discard notes")
                    .id("discard")
                    .on_click(cx.message(Message::Confirm(true))),
            )
            .into()
    }

    /// A table of 30 items whose headers sort and whose rows open, with a label showing both.
    /// Item 0 is a tree row whose children are items 1 and 2. Rows are keyed by item, and
    /// sorting reverses the items, keeping children under their parent. Resizing any column sets
    /// the Id column's width.
    fn table(&self, cx: &mut ViewContext<Self>) -> Element {
        let columns = TableColumns::new([
            table_column("Name", Length::Fill(1.0)),
            table_column("Id", self.id_width.unwrap_or(Length::Fixed(40.0))).align(Align::End),
        ]);
        let row_columns = columns.clone();
        let (collapsed, sorted) = (self.collapsed, self.sorted.is_some());
        let ordered = |items: Vec<usize>| {
            if sorted {
                items.into_iter().rev().collect()
            } else {
                items
            }
        };
        let mut items = Vec::new();
        for item in ordered(std::iter::once(0).chain(3..30).collect()) {
            let expanded = (item == 0).then_some(!collapsed);
            items.push((item, TreeItem { depth: 0, expanded }));
            if item == 0 && !collapsed {
                for child in ordered(vec![1, 2]) {
                    items.push((
                        child,
                        TreeItem {
                            depth: 1,
                            expanded: None,
                        },
                    ));
                }
            }
        }
        let items = std::rc::Rc::new(items);
        let tree_items = items.clone();
        let list = cx
            .list(items.len(), 20.0, move |_: &Self, index, cx| {
                let (item, tree) = items[index];
                row_columns
                    .tree_row(
                        tree,
                        cx.callback(Message::Expand),
                        [label(format!("Item {item}")), label(item.to_string())],
                    )
                    .key(item as u64)
                    .into()
            })
            .tree(move |index| tree_items[index].1)
            .on_invoke(cx.callback(Message::Open))
            .on_expand(cx.callback(|(_, open): (usize, bool)| Message::Expand(open)));
        let table = table(&columns, list)
            .id("table")
            .name("Items")
            .height(Length::Fixed(160.0))
            .on_sort(cx.callback(Message::Sort))
            .on_resize(cx.callback(|(_, width): (usize, Length)| Message::Resize(width)));
        let table = match self.sorted {
            Some(column) => table.sorted(column, SortOrder::Descending),
            None => table,
        };
        column()
            .spacing(4.0)
            .child(table)
            .child(
                label(format!(
                    "Sorted {:?}, opened {:?}, collapsed {}",
                    self.sorted, self.opened, self.collapsed
                ))
                .id("table-state"),
            )
            .child(label(format!("Id width {:?}", self.id_width)).id("table-width"))
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("windows-ui test fixture")
        .size(720.0, 620.0)
        .run(Controls {
            notes: (1..=20)
                .map(|line| format!("line {line}\n"))
                .collect::<String>()
                + "last",
            ..Default::default()
        })
}
