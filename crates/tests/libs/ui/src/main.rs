#![windows_subsystem = "windows"]

use windows_ui::*;

mod ime;
mod picker;
mod resize;
mod software;
mod title_bar;

struct Windowless(bool);

impl Component for Windowless {
    type Message = bool;

    fn start(&mut self, cx: &Context<Self>) {
        let timer = cx.timer(std::time::Duration::from_millis(10));
        cx.spawn(async move {
            timer.await;
            true
        })
        .detach();
    }

    fn update(&mut self, open: bool, cx: &Context<Self>) {
        self.0 = open;
        if !open {
            cx.spawn(background(|| {
                std::io::stdin().read_line(&mut String::new()).unwrap();
                true
            }))
            .detach();
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        windows(
            self.0
                .then(|| window(label("Open")).on_close(cx.callback(|_| false))),
        )
    }
}

struct Owned(bool);

impl Component for Owned {
    type Message = bool;

    fn update(&mut self, open: bool, cx: &Context<Self>) {
        if !open {
            cx.exit();
        } else if self.0 {
            cx.activate(1u32);
        } else {
            self.0 = true;
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        // A posted close request can reach the owner even while it is minimized.
        let main = window(label("Owner"))
            .key(0u32)
            .on_close(cx.callback(|_| true));
        let inspector = self.0.then(|| {
            window(label("Details"))
                .key(1u32)
                .owner(0u32)
                .title("Inspector")
                .on_close(cx.callback(|_| false))
        });
        windows(std::iter::once(main).chain(inspector))
    }
}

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
    id_width: Option<ColumnWidth>,
    // A file dialog the inspector window owns, closed by dropping the task.
    file: Option<Task>,
    /// The placement the last close request reported.
    closed: Option<Placement>,
    /// Background work, and its result once delivered.
    work: Option<Task>,
    worked: Option<u32>,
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
    Close(Placement),
    Inspect(bool),
    Work,
    Worked(u32),
    Pin(bool),
    Row(usize),
    Tab(usize),
    Sort(usize),
    Open(usize),
    Expand(bool),
    Resize(ColumnWidth),
    Choose,
    Chosen,
    Forget,
}

impl Component for Controls {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &Context<Self>) {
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
            Message::Close(placement) if self.edited => {
                self.closed = Some(placement);
                self.confirming = true;
                self.closing = true;
            }
            Message::Close(placement) => {
                println!("{placement:?}");
                cx.exit();
            }
            Message::Inspect(inspecting) => {
                self.inspecting = inspecting;
                if inspecting {
                    cx.focus("inspector-editor");
                }
            }
            // The work waits for a line on standard input, so the test decides when it ends, and
            // its result arrives from another thread.
            Message::Work => {
                self.work = Some(cx.spawn(async {
                    Message::Worked(
                        background(|| {
                            let mut line = String::new();
                            std::io::stdin().read_line(&mut line).unwrap();
                            line.trim().parse().unwrap()
                        })
                        .await,
                    )
                }));
            }
            Message::Worked(result) => {
                self.work = None;
                self.worked = Some(result);
            }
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

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        assert!(
            !self.closing || self.confirming,
            "view after discard and exit"
        );
        let root = row()
            .on_key(VirtualKey::Period, cx.message(Message::Volume(1.0)))
            .on_key(VirtualKey::Slash, cx.message(Message::Volume(2.0)))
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
        let mut main = window(root).key(0u32).on_close(cx.callback(Message::Close));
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
                    )
                    .child(
                        cx.responsive(|this: &Self, _, cx| {
                            text_field(this.name.clone())
                                .id("inspector-editor")
                                .name(format!("Name, {} visits", this.visits))
                                .on_change(cx.callback(Message::Name))
                                .into()
                        })
                        .width(Length::Fill(1.0))
                        .height(Length::Fixed(32.0)),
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
    fn form(&self, cx: &ViewContext<Self>) -> Element {
        column()
            .width(Length::Fill(1.0))
            .spacing(12.0)
            .child(
                check_box(self.checked, "Remember me")
                    .id("check")
                    .access_key('R')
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
            .children(self.extra.then(|| {
                row()
                    .id("extra")
                    .cursor(Cursor::Crosshair)
                    .on_click(cx.message(Message::Visit))
                    .child(label("Extra"))
            }))
            .into()
    }

    /// The right column: tabs, a list, a table, notes, the file, discard, and work actions, and
    /// the last close request's placement.
    fn collections(&self, cx: &ViewContext<Self>) -> Element {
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
                    if index == 13 {
                        return row()
                            .name("Row 13")
                            .child(button("Action").id("row-action"))
                            .into();
                    }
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
                        split_button("Visit", [menu_item("Visit later").id("visit-later")])
                            .id("visit")
                            .on_click(cx.message(Message::Visit)),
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
                row()
                    .spacing(12.0)
                    .child(
                        button("Discard notes")
                            .id("discard")
                            .on_click(cx.message(Message::Confirm(true))),
                    )
                    .child(
                        button("Work")
                            .id("work")
                            .on_click(cx.message(Message::Work)),
                    )
                    .child(
                        label(match (&self.work, self.worked) {
                            (Some(_), _) => "Working".to_string(),
                            (None, worked) => format!("Worked {worked:?}"),
                        })
                        .id("worked"),
                    ),
            )
            .child(label(format!("Closed {:?}", self.closed)).id("closed"))
            .into()
    }

    /// A table of 30 items whose headers sort and whose rows open, with a label showing both.
    /// Item 0 is a tree row whose children are items 1 and 2. Rows are keyed by item, and
    /// sorting reverses the items, keeping children under their parent. Resizing any column sets
    /// the Id column's width.
    fn table(&self, cx: &ViewContext<Self>) -> Element {
        let columns = TableColumns::new([
            table_column("Name", ColumnWidth::Fill(1.0)),
            table_column("Id", self.id_width.unwrap_or(ColumnWidth::Fixed(40.0))).align(Align::End),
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
                let (item, _) = items[index];
                row_columns
                    .tree_row(cx, [label(format!("Item {item}")), label(item.to_string())])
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
            .on_resize(cx.callback(|(_, width): (usize, ColumnWidth)| Message::Resize(width)));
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

// #5206: the click starts loading. Only completion selects the song and moves it to the top.
struct Recent {
    songs: [usize; 5],
    playing: Option<usize>,
    loading: Option<Task>,
}

enum Playback {
    Play(usize),
    Loaded(usize),
}

impl Component for Recent {
    type Message = Playback;

    fn update(&mut self, message: Playback, cx: &Context<Self>) {
        match message {
            Playback::Play(index) => {
                let song = self.songs[index];
                self.loading = Some(cx.spawn(async move {
                    background(|| {
                        assert_ne!(std::io::stdin().read_line(&mut String::new()).unwrap(), 0);
                    })
                    .await;
                    Playback::Loaded(song)
                }));
            }
            Playback::Loaded(song) => {
                self.loading = None;
                self.playing = Some(song);
                let index = self.songs.iter().position(|&item| item == song).unwrap();
                self.songs[..=index].rotate_right(1);
            }
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        cx.list(self.songs.len(), 40.0, |this, index, _| {
            let song = this.songs[index];
            let title = ["One", "Two", "Three", "Four", "Five"][song];
            row()
                .key(song)
                .id(title)
                .name(title)
                .child(label(title).width(Length::Fill(1.0)))
                .child(button("..."))
                .into()
        })
        .id("songs")
        .name(if self.loading.is_some() {
            "Loading"
        } else {
            "Recent"
        })
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
        .selected(
            self.songs
                .iter()
                .position(|&song| Some(song) == self.playing),
        )
        .on_select(cx.callback(Playback::Play))
        .into()
    }
}

#[derive(Default)]
struct Startup {
    task: Option<Task>,
    settings: String,
}

impl Component for Startup {
    type Message = bool;

    fn start(&mut self, cx: &Context<Self>) {
        let animate = cx.animate();
        self.task = Some(cx.spawn(async move { animate }));
    }

    fn update(&mut self, start: bool, cx: &Context<Self>) {
        self.settings = format!("{start} {}", cx.animate());
    }

    fn view(&self, _: &ViewContext<Self>) -> Element {
        label(self.settings.clone()).id("animation").into()
    }
}

#[derive(Default)]
struct Repairs {
    ends: bool,
    middle: bool,
}

impl Component for Repairs {
    type Message = ();

    fn update(&mut self, (): (), _: &Context<Self>) {
        if self.ends == self.middle {
            self.ends = !self.ends;
        } else {
            self.middle = !self.middle;
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let marker = |id: &'static str, color| {
            row()
                .style(Style::new().fill(color))
                .child(label("   ").id(id).width(Length::Fixed(60.0)))
        };
        let red = Color::rgb(255, 0, 0);
        let blue = Color::rgb(0, 0, 255);
        column()
            .padding(40.0)
            .spacing(40.0)
            .child(marker("first", if self.ends { red } else { blue }))
            .child(marker(
                "middle",
                if self.middle {
                    Color::rgb(255, 255, 255)
                } else {
                    Color::rgb(0, 255, 0)
                },
            ))
            .child(marker("last", if self.ends { blue } else { red }))
            .child(button("Swap").id("swap").on_click(cx.message(())))
            .into()
    }
}

struct InitialFocus(String);

impl Component for InitialFocus {
    type Message = String;

    fn start(&mut self, cx: &Context<Self>) {
        cx.focus("editor");
        cx.select_text("editor", 1..3);
    }

    fn update(&mut self, name: String, _: &Context<Self>) {
        self.0 = name;
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        column()
            .child(button("Cancel"))
            .child(
                cx.responsive(|this: &Self, size, cx| {
                    if size.x < 400.0 {
                        label("Narrow").id("narrow").into()
                    } else {
                        text_field(this.0.clone())
                            .id("editor")
                            .on_change(cx.callback(|name| name))
                            .into()
                    }
                })
                .width(Length::Fill(1.0))
                .height(Length::Fixed(40.0)),
            )
            .into()
    }
}

fn main() -> Result<()> {
    if std::env::args().any(|arg| arg == "--recent") {
        return Application::new("Recent").size(400.0, 240.0).run(Recent {
            songs: [0, 1, 2, 3, 4],
            playing: None,
            loading: None,
        });
    }
    let application = Application::new("windows-ui test fixture").size(720.0, 620.0);
    if std::env::args().any(|arg| arg == "--software") {
        return application
            .software_rendering()
            .run(software::Software::default());
    }
    if std::env::args().any(|arg| arg == "--windowless") {
        return application.keep_alive(true).run(Windowless(false));
    }
    if std::env::args().any(|arg| arg == "--ime") {
        return application.run(ime::Fields::default());
    }
    if std::env::args().any(|arg| arg == "--no-ime") {
        return application.run(ime::Fields::disabled());
    }
    let application = match placement() {
        Some(placement) => application.placement(placement),
        None => application,
    };
    if std::env::args().any(|arg| arg == "--startup") {
        return application.run(Startup::default());
    }
    if std::env::args().any(|arg| arg == "--repairs") {
        return application.run(Repairs::default());
    }
    if std::env::args().any(|arg| arg == "--destroy-picker") {
        return picker::run(application);
    }
    if std::env::args().any(|arg| arg == "--initial-focus") {
        return application.run(InitialFocus("Alice".into()));
    }
    if std::env::args().any(|arg| arg == "--resize") {
        return application.run(resize::Resize::default());
    }
    if std::env::args().any(|arg| arg == "--owned") {
        return application.run(Owned(false));
    }
    if std::env::args().any(|arg| arg == "--hidden") {
        return application.run(resize::Hidden::new(
            std::env::args().any(|arg| arg == "--resize-first"),
        ));
    }
    if std::env::args().any(|arg| arg == "--destroy-on-resize") {
        return application.run(resize::Destroy::new(resize::Mode::Resize));
    }
    if std::env::args().any(|arg| arg == "--destroy-on-restyle") {
        return application.run(resize::Destroy::new(resize::Mode::Restyle));
    }
    if std::env::args().any(|arg| arg == "--destroy-on-paint") {
        return application.run(resize::Destroy::new(resize::Mode::Paint));
    }
    if std::env::args().any(|arg| arg == "--title-bar") {
        return application.run(title_bar::TitleBar {
            shown: true,
            maximizable: !std::env::args().any(|arg| arg == "--no-maximize"),
            resizable: !std::env::args().any(|arg| arg == "--no-resize"),
            menu: false,
            sheet: false,
        });
    }
    application.run(Controls {
        notes: (1..=20)
            .map(|line| format!("line {line}\n"))
            .collect::<String>()
            + "last",
        ..Default::default()
    })
}

/// The placement given as `--placement x,y,w,h,maximized`.
fn placement() -> Option<Placement> {
    let mut args = std::env::args()
        .skip_while(|arg| arg != "--placement")
        .skip(1);
    let values: Vec<i32> = args
        .next()?
        .split(',')
        .map(|value| value.parse().unwrap())
        .collect();
    let [x, y, width, height, maximized] = values[..] else {
        panic!("--placement x,y,w,h,maximized");
    };
    Some(Placement {
        x,
        y,
        width,
        height,
        maximized: maximized != 0,
    })
}
