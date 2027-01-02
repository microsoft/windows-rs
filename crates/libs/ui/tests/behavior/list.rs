use super::*;
use std::cell::Cell;
use std::rc::Rc;

fn heading(name: &str) -> Query {
    Query::role(Role::Text).and(Query::name(name))
}

fn group(i: usize) -> (usize, String) {
    (i, format!("Group {i}"))
}

// WinUI 2.6.4 ListView with IsTabStop off on ListViewHeaderItem: Down from the last
// item in a group selects the next item. Group headers don't count as items.
#[test]
fn group_headers_scroll_with_rows_but_are_not_items() {
    let mut ui = app(|cx| {
        cx.list(4, 40.0, |_, i, _| label(format!("Item {i}")).into())
            .group_headers([0, 2], 24.0, group)
            .selected(Some(1))
            .on_select(cx.callback(|i| i as u32))
            .on_invoke(cx.callback(|i| 10 + i as u32))
            .into()
    });
    let header = ui.find(heading("Group 2"));
    assert!(!header.is_focusable());
    assert_eq!(header.selected(), None);
    assert_eq!(header.bounds().top, 104.0);
    assert_eq!(header.bounds().bottom, 128.0);
    ui.double_click(&header);
    assert!(ui.component().clicks.is_empty());
    ui.focus(Query::role(Role::List));
    ui.key(VirtualKey::Down);
    assert_eq!(ui.component().clicks, [2]);
    let row = ui.find(Query::name("Item 2").and(Query::role(Role::ListItem)));
    assert_eq!(row.position(), Some((3, 4)));
    assert_eq!(row.bounds().top, header.bounds().bottom);
    ui.double_click(Query::name("Item 2").and(Query::role(Role::ListItem)));
    assert_eq!(ui.component().clicks.last(), Some(&12));
}

#[test]
fn grouped_rows_keep_their_group_when_the_heading_scrolls_away() {
    // WinUI ListView exposes the group's items under a named Group automation peer.
    let mut ui = app(|cx| {
        let built = Cell::new(false);
        cx.list(20, 40.0, |_, i, _| label(format!("Item {i}")).into())
            .group_headers([0, 10], 24.0, move |i| {
                if i == 0 {
                    assert!(!built.replace(true), "rebuilt a retained group");
                }
                group(i)
            })
            .into()
    })
    .size(300.0, 120.0);
    let held = ui.find(Query::role(Role::Group).and(Query::name("Group 0")));
    ui.wheel(Query::role(Role::List), -1.0);
    assert!(ui.try_find(heading("Group 0")).is_none());
    let rows = ui.find_all(&Query::role(Role::ListItem));
    assert!(!rows.is_empty());
    assert_eq!(
        ui.find_all(&Query::role(Role::ListItem).inside(&held))
            .len(),
        rows.len()
    );
}

#[test]
fn grouped_headings_pass_context_requests_to_the_page() {
    let mut ui = app(|cx| {
        let list = cx
            .list(4, 40.0, |_, i, _| label(format!("Item {i}")).into())
            .group_headers([0], 24.0, |i| (i, "Today".into()))
            .selected(Some(1))
            .on_select(cx.callback(|i| i as u32));
        context_menu(
            column().child(context_menu(list, [menu_item("Row command")])),
            [menu_item("Page command")],
        )
        .into()
    });
    ui.right_click(heading("Today"));
    ui.find(Query::name("Page command"));
    assert!(ui.try_find(Query::name("Row command")).is_none());
    assert!(ui.component().clicks.is_empty());
}

#[test]
fn grouped_paging_starts_from_the_offscreen_selection() {
    for (wheel, key, expected) in [
        (20.0, VirtualKey::PageDown, 14),
        (-20.0, VirtualKey::PageUp, 6),
    ] {
        let mut ui = app(|cx| {
            cx.list(30, 40.0, |_, i, _| label(format!("Item {i}")).into())
                .group_headers((0..30).step_by(2), 20.0, group)
                .selected(Some(10))
                .on_select(cx.callback(|i| i as u32))
                .into()
        })
        .size(300.0, 200.0);
        ui.focus(Query::role(Role::List));
        ui.wheel(Query::role(Role::List), wheel);
        assert!(ui.try_find(Query::selected(true)).is_none());
        ui.key(key);
        assert_eq!(ui.component().clicks, [expected]);
    }
}

#[test]
fn paging_a_grouped_list_counts_the_space_taken_by_headers() {
    // WinUI 2.6.4 ListView, six pairs with non-sticky, non-focusable headers.
    // Page Down reaches the last complete row, then the end of the next page.
    struct Groups(usize);
    impl Component for Groups {
        type Message = usize;
        fn update(&mut self, index: usize, _: &Context<Self>) {
            self.0 = index;
        }
        fn view(&self, cx: &ViewContext<Self>) -> Element {
            cx.list(12, 40.0, |_, i, _| label(format!("Item {i}")).into())
                .group_headers([0, 2, 4, 6, 8, 10], 48.0, group)
                .selected(Some(self.0))
                .on_select(cx.callback(|i| i))
                .into()
        }
    }
    let mut ui = Harness::new(Groups(1)).size(300.0, 320.0).scale(1.5);
    ui.focus(Query::role(Role::List));
    for (key, index) in [
        (VirtualKey::PageDown, 3),
        (VirtualKey::PageDown, 9),
        (VirtualKey::PageUp, 5),
        (VirtualKey::PageUp, 0),
    ] {
        ui.key(key);
        assert_eq!(ui.component().0, index);
        let focused = ui.focused().unwrap();
        assert!(focused.bounds().top >= 0.0 && focused.bounds().bottom <= 320.0);
    }
}

#[test]
fn a_half_pixel_header_does_not_hide_the_first_painted_row() {
    let ui = app(|cx| {
        cx.list(101, 1e-18, |_, i, _| label(format!("Item {i}")).into())
            .group_headers([0], 0.5, |i| (i, "Group".into()))
            .into()
    });
    let rows = ui.find_all(&Query::role(Role::ListItem));
    assert!(ui.try_find(heading("Group")).is_none());
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].bounds().height(), 1.0);
}

#[test]
fn visible_headers_do_not_realize_the_collapsed_rows_between_them() {
    let ui = app(|cx| {
        cx.list(100_001, 0.000001, |_, i, _| {
            panic!("built invisible row {i}")
        })
        .group_headers([0, 100_000], 40.0, group)
        .into()
    });
    assert_eq!(ui.find(heading("Group 0")).bounds().bottom, 40.0);
    assert_eq!(ui.find(heading("Group 100000")).bounds().top, 40.0);
}

#[test]
fn group_headers_are_built_only_when_they_cover_pixels() {
    let ui = app(|cx| {
        cx.list(5, 30.0, |_, i, _| label(format!("Item {i}")).into())
            .group_headers([1, 2, 3, 4], 0.25, group)
            .into()
    });
    assert_eq!(ui.find_all(&Query::role(Role::Group)).len(), 4);
    for i in 1..=4 {
        assert_eq!(
            ui.try_find(heading(&format!("Group {i}"))).is_some(),
            i == 3
        );
    }
    assert_eq!(ui.find(Query::name("Item 0")).bounds().top, 0.0);
    assert_eq!(ui.find(Query::name("Item 3")).bounds().top, 91.0);
    assert_eq!(ui.find(Query::name("Item 4")).bounds().top, 121.0);
}

#[test]
fn a_focused_row_survives_when_only_its_header_is_visible() {
    let mut ui = app(|cx| {
        cx.list(4, 40.0, |_, i, _| {
            row().child(button(format!("Open {i}"))).into()
        })
        .group_headers([1], 24.0, |i| (i, "Yesterday".into()))
        .into()
    })
    .size(300.0, 60.0);
    let list = || Query::role(Role::List);
    ui.wheel(list(), -0.5);
    let button = ui.find(Query::role(Role::Button).and(Query::name("Open 1")));
    ui.focus(&button);
    ui.wheel(list(), 1.0);
    assert!(ui.find(heading("Yesterday")).is_visible());
    assert!(!ui.find(&button).is_visible());
    assert!(ui.find(&button).is_focused());
    ui.wheel(list(), -0.5);
    assert!(ui.find(&button).is_visible());
    assert!(ui.find(&button).is_focused());
}

#[test]
fn a_visible_header_does_not_build_its_offscreen_row() {
    let mut ui = app(|cx| {
        column()
            .child(
                cx.list(100_000, 40.0, |_, i, _| {
                    assert!(matches!(i, 0 | 99_998 | 99_999), "built row {i}");
                    label(format!("Item {i}")).into()
                })
                .group_headers([0, 1, 20_000, 50_000, 99_999], 24.0, |i| {
                    assert_ne!(i, 20_000, "named a group with no built entries");
                    group(i)
                })
                .height(Length::Fixed(72.0))
                .on_select(cx.callback(|i| i as u32)),
            )
            .into()
    });
    assert!(ui.find(heading("Group 0")).is_visible());
    assert!(ui.find(heading("Group 1")).is_visible());
    ui.focus(Query::role(Role::List));
    ui.key(VirtualKey::End);
    assert_eq!(ui.component().clicks, [99_999]);
    assert!(ui.try_find(heading("Group 50000")).is_none());
    assert_eq!(ui.find(Query::name("Item 99998")).bounds().bottom, 8.0);
    assert_eq!(ui.find(Query::name("Item 99999")).bounds().bottom, 72.0);
    ui.key(VirtualKey::Home);
    assert_eq!(ui.find(heading("Group 0")).bounds().top, 0.0);
}

#[test]
fn end_selects_an_unbuilt_row_before_revealing_it() {
    struct Rows {
        order: Rc<Vec<String>>,
        last_built: Rc<Cell<bool>>,
        selected: Option<String>,
    }

    impl Component for Rows {
        type Message = String;

        fn update(&mut self, message: String, _: &Context<Self>) {
            self.selected = Some(message);
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            let built = self.last_built.clone();
            let order = self.order.clone();
            cx.list(self.order.len(), 30.0, |app, index, _| {
                if index == app.order.len() - 1 {
                    app.last_built.set(true);
                }
                label(&app.order[index]).key(1000 + index).into()
            })
            .selected(
                self.selected
                    .as_ref()
                    .and_then(|s| self.order.iter().position(|v| v == s)),
            )
            .on_select(cx.callback(move |index: usize| {
                assert!(!built.get());
                order[index].clone()
            }))
            .height(Length::Fill(1.0))
            .into()
        }
    }

    let mut ui = Harness::new(Rows {
        order: Rc::new((0..100).rev().map(|i| format!("Group {i}")).collect()),
        last_built: Rc::default(),
        selected: None,
    })
    .size(320.0, 160.0);
    ui.focus(Query::role(Role::List));
    ui.key(VirtualKey::End);
    assert_eq!(ui.component().selected.as_deref(), Some("Group 0"));
    let row = ui.focused().unwrap();
    assert_eq!(row.name(), "Group 0");
    assert_eq!(row.selected(), Some(true));
    assert!(row.is_visible());
}

#[derive(Default)]
struct Feed {
    built: Cell<usize>,
    clicks: Vec<usize>,
    appended: bool,
    replace: bool,
}

enum FeedMessage {
    Click(usize),
    Append,
    Replace,
}

impl Component for Feed {
    type Message = FeedMessage;

    fn update(&mut self, message: FeedMessage, _: &Context<Self>) {
        match message {
            FeedMessage::Click(row) => self.clicks.push(row),
            FeedMessage::Append => self.appended = true,
            FeedMessage::Replace => self.replace = true,
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        column()
            .child(
                cx.list(30 + usize::from(self.appended), 40.0, |app, index, cx| {
                    app.built.set(app.built.get() + 1);
                    let key = if index == 1 && app.replace {
                        99
                    } else {
                        index + 1
                    };
                    let message = key + app.clicks.len() * 100;
                    popup(button(format!("r{key}")), button("inside"))
                        .open(false, cx.callback(move |_| FeedMessage::Click(message)))
                        .key(key)
                        .into()
                })
                .height(Length::Fixed(200.0))
                .width(Length::Fill(1.0)),
            )
            .child(button("Other"))
            .into()
    }
}

fn away() -> Harness<Feed> {
    let mut ui = Harness::new(Feed::default()).size(300.0, 240.0);
    let button = ui.find(Query::name("r2").and(Query::role(Role::Button)));
    ui.focus(&button);
    ui.component().built.set(0);
    ui.wheel(&button, -8.0);
    assert!(!ui.find(&button).is_visible());
    assert_eq!(focused(&ui), "r2");
    assert_eq!(ui.component().built.get(), 5);
    ui
}

/// WinUI 2.6.4 ListView keeps the button focused offscreen. Returning to the first
/// page does not undo an explicit focus change.
#[test]
fn scrolling_back_preserves_focus_unless_it_moved() {
    fn back(mut ui: Harness<Feed>, expected: &str) {
        ui.wheel(Query::role(Role::List), 20.0);
        assert_eq!(focused(&ui), expected);
    }

    back(away(), "r2");
    let mut ui = away();
    ui.focus(Query::name("Other"));
    back(ui, "Other");
}

#[test]
fn tab_follows_tree_order_from_an_offscreen_button() {
    let mut ui = away();
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "r25");
}

#[test]
fn the_offscreen_button_still_receives_keyboard_input() {
    let mut ui = away();
    ui.component().built.set(0);
    ui.key(VirtualKey::Space);
    ui.key(VirtualKey::Space);
    assert_eq!(ui.component().clicks, [2, 102]);
    assert_eq!(ui.component().built.get(), 12);
    ui.send(FeedMessage::Append);
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.component().clicks, [2, 102, 202]);
    // A replacement at the same index must not inherit the old button's focus.
    ui.send(FeedMessage::Replace);
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.component().clicks, [2, 102, 202]);
}

#[test]
fn focus_survives_partial_scroll_without_rebuilding_the_returning_button() {
    let mut ui = Harness::new(Feed::default()).size(300.0, 240.0);
    ui.focus(Query::name("r2").and(Query::role(Role::Button)));
    assert_eq!(focused(&ui), "r2");
    ui.component().built.set(0);
    ui.wheel(Query::role(Role::List), -1.0);
    assert_eq!(ui.component().built.get(), 3);
    ui.wheel(Query::role(Role::List), 1.0);
    // The two overlapping buttons and the focused one already exist.
    assert_eq!(ui.component().built.get(), 5);
    assert_eq!(focused(&ui), "r2");
}

/// `count` rows "Row n", 30 high, in a list filling a 300 by 300 window, which records the
/// selected row and counts the rows it builds. Rows are labels, or buttons if `buttons`.
struct Rows {
    count: usize,
    selected: Option<usize>,
    built: Rc<Cell<usize>>,
    buttons: bool,
}

impl Component for Rows {
    type Message = usize;

    fn update(&mut self, index: usize, _: &Context<Self>) {
        self.selected = Some(index);
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let built = Rc::clone(&self.built);
        cx.list(self.count, 30.0, move |this: &Self, index, _| {
            built.set(built.get() + 1);
            if this.buttons {
                button(format!("Row {index}"))
                    .width(Length::Fill(1.0))
                    .into()
            } else {
                label(format!("Row {index}")).into()
            }
        })
        .selected(self.selected)
        .on_select(cx.callback(|index| index))
        .into()
    }
}

fn rows(count: usize) -> Harness<Rows> {
    rows_in(count).size(300.0, 300.0)
}

/// `count` rows in the harness's default 800 by 600 window.
fn rows_in(count: usize) -> Harness<Rows> {
    Harness::new(Rows {
        count,
        selected: None,
        built: Rc::default(),
        buttons: false,
    })
}

fn is_row(found: &Found) -> bool {
    matches!(found.role(), Some(Role::ListItem))
}

/// The list's rows, in order.
fn row_elements<C: Component>(harness: &Harness<C>) -> Vec<Found> {
    harness.find_all(&Query::matching("a list row", is_row))
}

/// The row named `name`.
fn row_named(name: &str) -> Query {
    Query::name(name).and(Query::matching("a list row", is_row))
}

struct Recent {
    songs: Vec<usize>,
    requested: Option<usize>,
    playing: Option<usize>,
}

enum Playback {
    Play(usize),
    Loaded,
}

impl Component for Recent {
    type Message = Playback;

    fn update(&mut self, message: Playback, _: &Context<Self>) {
        match message {
            Playback::Play(index) => self.requested = Some(self.songs[index]),
            Playback::Loaded => {
                let song = self.requested.take().unwrap();
                self.playing = Some(song);
                self.songs.retain(|&id| id != song);
                self.songs.insert(0, song);
            }
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        cx.list(self.songs.len(), 40.0, |this, index, _| {
            let song = this.songs[index];
            row()
                .key(song)
                .name(format!("Song {song}"))
                .child(label(format!("Song {song}")).width(Length::Fill(1.0)))
                .child(button("..."))
                .into()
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

#[test]
fn a_song_moves_to_the_top_only_when_loaded() {
    // #5206: click the row beside its button. The click does not change the selection.
    for start in [0, 3] {
        let mut ui = Harness::new(Recent {
            songs: (0..start + 5).collect(),
            requested: None,
            playing: None,
        })
        .size(300.0, 200.0);
        if start != 0 {
            ui.wheel(row_named("Song 0"), -1.0);
        }
        let before = row_elements(&ui);
        let song = start + 2;
        assert_eq!(before[2].name(), format!("Song {song}"));
        ui.click(&before[2]);
        assert_eq!(ui.component().requested, Some(song));
        assert_eq!(ui.find(&before[2]).selected(), Some(false));

        ui.send(Playback::Loaded);
        assert_eq!(ui.find(&before[1]).bounds().top, before[2].bounds().top);
        assert_eq!(ui.find(&before[1]).name(), before[1].name());
        if start != 0 {
            assert!(ui.try_find(&before[2]).is_none());
            assert_eq!(ui.focused().unwrap().role(), Some(Role::List));
            ui.wheel(&before[1], 1.0);
        }
        let first = &row_elements(&ui)[0];
        assert_eq!(first.name(), format!("Song {song}"));
        assert_eq!(first.selected(), Some(true));
        ui.key(VirtualKey::Down);
        assert_eq!(ui.component().requested, Some(0));
    }
}

#[test]
fn shrinking_the_list_keeps_the_open_popup_inside_the_window() {
    struct Menu;
    impl Component for Menu {
        type Message = ();
        fn update(&mut self, (): (), _: &Context<Self>) {}
        fn view(&self, cx: &ViewContext<Self>) -> Element {
            cx.list(30, 40.0, |_, index, cx| {
                popup(button(format!("r{index}")), button("Menu"))
                    .open(index == 4, cx.callback(|_| ()))
                    .into()
            })
            .height(Length::Fill(1.0))
            .into()
        }
    }
    let ui = Harness::new(Menu).size(300.0, 240.0);
    assert!(ui.find(Query::name("Menu")).is_visible());
    let ui = ui.size(300.0, 80.0);
    let menu = ui.find(Query::name("Menu"));
    assert!(menu.is_visible());
    assert!(menu.bounds().bottom <= 80.0);
}

#[test]
fn scrolling_reuses_fields_without_shared_sessions() {
    struct Fields(Cell<usize>, String);

    impl Component for Fields {
        type Message = String;

        fn update(&mut self, text: String, _: &Context<Self>) {
            self.1 = text;
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            cx.list(10_000, 40.0, |this, index, cx| {
                this.0.set(this.0.get() + 1);
                let field = if index == 3 {
                    text_field(this.1.clone()).on_change(cx.callback(|text: String| text))
                } else {
                    text_field("same")
                };
                row().child(field.name(format!("Field {index}"))).into()
            })
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0))
            .into()
        }
    }

    let mut ui = Harness::new(Fields(Cell::new(0), "same".into())).size(300.0, 200.0);
    let field = ui.find(Query::name("Field 3"));
    ui.focus(&field);
    ui.key(VirtualKey::Home);
    ui.key(VirtualKey::Right);
    ui.component().0.set(0);
    ui.wheel(&field, -1.0);
    assert_eq!(ui.find(&field).bounds().top, 0.0);
    assert_eq!(ui.find(&field).selection(), Some(1..1));
    assert_eq!(focused(&ui), "Field 3");
    assert_eq!(ui.component().0.get(), 3);
    ui.wheel(&field, -4.0);
    assert!(!ui.find(&field).is_visible());
    ui.type_text("x");
    assert_eq!(ui.find(&field).text(), Some("sxame"));
    assert!(ui.find(&field).is_visible());
}

struct Projects {
    order: Vec<usize>,
    lookup: Option<ProjectLookup>,
}

type ProjectLookup = fn(&[usize], Key) -> Option<usize>;

impl Component for Projects {
    type Message = Vec<usize>;

    fn update(&mut self, order: Self::Message, _: &Context<Self>) {
        self.order = order;
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let list = cx
            .list(self.order.len(), 40.0, |app, index, _| {
                let key = app.order[index];
                row()
                    .key(key)
                    .child(button(format!("Project {key}")))
                    .into()
            })
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0));
        let list = match self.lookup {
            Some(lookup) => list.find(cx.builder(move |app, key, _| lookup(&app.order, key))),
            None => list,
        };
        column()
            .child(button("before"))
            .child(list)
            .child(button("after"))
            .into()
    }
}

fn projects(lookup: Option<ProjectLookup>) -> Harness<Projects> {
    let mut ui = Harness::new(Projects {
        order: (1..=30).collect(),
        lookup,
    })
    .size(300.0, 280.0);
    ui.focus(project_button());
    ui
}

fn project_button() -> Query {
    Query::name("Project 4").and(Query::role(Role::Button))
}

fn project_index(rows: &[usize], key: Key) -> Option<usize> {
    rows.iter().position(|&id| Key::from(id) == key)
}

#[test]
fn deleting_a_row_focuses_the_list_not_another_action() {
    for lookup in [None, Some(project_index as ProjectLookup)] {
        let mut ui = projects(lookup);
        ui.send((1..=30).filter(|&id| id != 4).collect());
        assert!(ui.find(Query::role(Role::List)).is_focused());
        ui.key(VirtualKey::Tab);
        assert_eq!(focused(&ui), "Project 1");
        ui.send(vec![]);
        assert!(ui.find(Query::role(Role::List)).is_focused());
    }
}

#[test]
fn deleting_an_offscreen_row_focuses_the_list() {
    let mut ui = projects(Some(project_index));
    ui.wheel(project_button(), -8.0);
    assert!(!ui.find(project_button()).is_visible());
    ui.send(vec![1, 2, 3, 5, 6]);
    assert!(ui.find(Query::role(Role::List)).is_focused());
}

#[test]
fn holding_enter_on_delete_does_not_activate_the_next_button_or_selection() {
    struct Items(Vec<usize>, Option<usize>);
    impl Component for Items {
        type Message = usize;
        fn update(&mut self, index: usize, _: &Context<Self>) {
            self.0.remove(index);
        }
        fn view(&self, cx: &ViewContext<Self>) -> Element {
            cx.list(self.0.len(), 40.0, |app, index, cx| {
                let id = app.0[index];
                row()
                    .key(id)
                    .child(button(format!("Delete {id}")).on_click(cx.message(index)))
                    .into()
            })
            .selected(self.1)
            .on_invoke(cx.callback(|index| index))
            .height(Length::Fill(1.0))
            .width(Length::Fill(1.0))
            .into()
        }
    }
    for selected in [None, Some(3)] {
        let mut ui = Harness::new(Items((1..=10).collect(), selected)).size(300.0, 280.0);
        ui.focus(Query::name("Delete 4").and(Query::role(Role::Button)));
        for repeat in 0..5 {
            if repeat == 2 {
                ui.key(VirtualKey::Modifier);
            }
            ui.keyboard(Keyboard::Down(VirtualKey::Enter.into()));
        }
        ui.keyboard(Keyboard::Up(VirtualKey::Enter));
        assert_eq!(ui.component().0, [1, 2, 3, 5, 6, 7, 8, 9, 10]);
        if selected.is_some() {
            assert_eq!(ui.focused().unwrap().role(), Some(Role::ListItem));
            ui.key(VirtualKey::Enter);
            assert_eq!(ui.component().0, [1, 2, 3, 6, 7, 8, 9, 10]);
        } else {
            assert!(ui.find(Query::role(Role::List)).is_focused());
        }
    }
}

#[test]
fn an_unchanged_row_does_not_search_the_model() {
    let mut ui = projects(Some(|_, _| panic!("unexpected lookup")));
    ui.send((1..=30).collect());
    assert_eq!(focused(&ui), "Project 4");
}

/// WinUI 2.6.4 ListView keeps focus through inserts above the button without scrolling.
#[test]
fn a_moved_button_keeps_focus_but_a_reinserted_button_does_not() {
    let mut ui = projects(Some(project_index));
    let original = ui.component().order.clone();
    let mut rows: Vec<_> = (100..110).chain(1..=30).collect();
    ui.send(rows.clone());
    assert_eq!(focused(&ui), "Project 4");
    assert!(!ui.find(project_button()).is_visible());
    ui.send(original.clone());
    assert_eq!(focused(&ui), "Project 4");
    assert!(ui.find(project_button()).is_visible());
    ui.send(rows.clone());
    rows[13] = 99;
    ui.send(rows);
    ui.send(original);
    assert!(!ui.find(project_button()).is_focused());
}

#[test]
#[should_panic(expected = "outside the list")]
fn a_lookup_cannot_return_the_end_of_the_list() {
    projects(Some(|rows, _| Some(rows.len()))).send((1..=30).rev().collect());
}

#[test]
#[should_panic(expected = "list lookup returned the wrong row")]
fn a_lookup_cannot_return_another_rows_index() {
    projects(Some(|_, _| Some(0))).send((1..=30).rev().collect());
}

#[test]
fn an_edit_follows_its_key_through_churn_in_a_scrolled_list() {
    struct Fields(Vec<usize>);

    impl Component for Fields {
        type Message = Vec<usize>;

        fn update(&mut self, order: Vec<usize>, _: &Context<Self>) {
            self.0 = order;
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            cx.list(self.0.len(), 40.0, |this, index, _| {
                let id = this.0[index];
                row()
                    .key(id)
                    .child(text_field("same").name(format!("Field {id}")))
                    .into()
            })
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0))
            .into()
        }
    }

    let mut ui = Harness::new(Fields((0..12).collect())).size(300.0, 200.0);
    ui.wheel(Query::name("Field 1"), -1.0);
    let field = ui.find(Query::name("Field 5"));
    ui.click(&field);
    ui.key(VirtualKey::Home);
    ui.key(VirtualKey::Right);
    assert_eq!(ui.find(&field).selection(), Some(1..1));

    // Remove, insert and reorder. Equal text must not transfer the caret to the old index.
    ui.send(vec![0, 1, 2, 8, 5, 12, 4, 6, 7, 9, 10, 11]);
    let moved = ui.find(&field);
    assert_eq!(moved.bounds().top, field.bounds().top - 40.0);
    assert_eq!(focused(&ui), "Field 5");
    assert_eq!(moved.selection(), Some(1..1));
    assert_eq!(ui.find(Query::name("Field 12")).selection(), Some(0..0));
}

struct Messages {
    keys: Vec<usize>,
    selected: Option<usize>,
}

impl Component for Messages {
    type Message = (Vec<usize>, usize);

    fn update(&mut self, (keys, index): Self::Message, cx: &Context<Self>) {
        self.keys = keys;
        self.selected = Some(index);
        cx.reveal("messages");
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let list = cx
            .list(self.keys.len(), 30.0, |this, index, _| {
                let key = this.keys[index];
                label(key.to_string()).key(key).into()
            })
            .id("messages")
            .width(Length::Fill(1.0))
            .height(Length::Fixed(300.0))
            .selected(self.selected);
        column().child(list).into()
    }
}

#[test]
fn replacing_the_middle_of_a_list_keeps_both_ends_and_reveals_the_append() {
    let mut ui = Harness::new(Messages {
        keys: (0..9).collect(),
        selected: None,
    });
    let before = row_elements(&ui);
    // #5146 reduced: remove seven at index 1, insert there, append and reveal the append.
    // The app declares the resulting order once, not the intermediate collection mutations.
    ui.send((vec![0, 9, 8, 10], 3));
    assert_eq!(ui.find(&before[0]).position(), Some((1, 4)));
    assert_eq!(ui.find(&before[8]).position(), Some((3, 4)));
    assert!(ui.try_find(&before[1]).is_none());
    assert_eq!(ui.find(row_named("9")).position(), Some((2, 4)));
    assert_eq!(ui.find(row_named("10")).selected(), Some(true));
}

#[test]
fn replacing_keyed_rows_reveals_the_new_selection_in_the_same_update() {
    // #5146, seed 1. Use 0..60 for messages and 60..66 for headers.
    fn items(state: &mut u64) -> Vec<usize> {
        let mut next = |bound| {
            *state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (*state >> 33) as usize % bound
        };
        let count = 12 + next(8);
        let mut keys = Vec::new();
        while keys.len() < count {
            let key = if next(5) == 0 { 60 + next(6) } else { next(60) };
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        keys
    }

    let mut state = 1;
    let mut ui = Harness::new(Messages {
        keys: items(&mut state),
        selected: None,
    })
    .size(600.0, 400.0);
    assert_eq!(ui.find(Query::id("messages")).bounds().height(), 300.0);
    for round in 0..300 {
        let keys = items(&mut state);
        let index = (state >> 40) as usize % keys.len();
        ui.send((keys, index));
        let keys = &ui.component().keys;
        let rows = row_elements(&ui);
        assert_eq!(rows.len(), 10, "round {round}");
        let first = rows[0].position().unwrap().0 - 1;
        assert!(
            (first..first + rows.len()).contains(&index),
            "round {round}"
        );
        for (i, row) in (first..).zip(rows) {
            assert_eq!(row.name(), keys[i].to_string(), "round {round}");
            assert_eq!(row.selected(), Some(i == index), "round {round}");
        }
    }
}

struct MixedKeys(usize);

impl Component for MixedKeys {
    type Message = ();

    fn update(&mut self, _: (), _: &Context<Self>) {}

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        cx.list(40, 30.0, |this, index, _| {
            let row = label(format!("Row {index}"));
            match index {
                0 => row.key(1u64),
                5 => row.key(50u64),
                20 => row.key(this.0),
                _ => row,
            }
            .into()
        })
        .into()
    }
}

#[test]
fn implicit_row_positions_do_not_alias_explicit_keys() {
    let mut ui = Harness::new(MixedKeys(100)).size(300.0, 300.0);
    let rows = row_elements(&ui);
    ui.send(());
    for row in &rows {
        assert_eq!(ui.find(row).name(), row.name());
    }
}

#[test]
#[should_panic(expected = "duplicate sibling key")]
fn entering_rows_cannot_duplicate_a_retained_key() {
    let mut ui = Harness::new(MixedKeys(50));
    assert_eq!(row_elements(&ui).len(), 20);
    ui.wheel(row_named("Row 3"), -1.0);
}

/// How far the list has scrolled, from where its first built row is.
fn offset(harness: &Harness<Rows>) -> f64 {
    let first = &row_elements(harness)[0];
    let index: f64 = first.name()["Row ".len()..].parse().unwrap();
    index * 30.0 - first.bounds().top as f64
}

#[test]
fn list_builds_and_arranges_only_visible_rows() {
    // The larger list's height rounds down by two pixels in f32.
    for count in [10_000, 2_000_003] {
        // Shrinking the window drops rows without rebuilding those still visible.
        let harness = rows_in(count);
        assert_eq!(row_elements(&harness).len(), 20);
        assert_eq!(harness.component().built.get(), 20);
        let mut harness = harness.size(300.0, 300.0);
        assert_eq!(row_elements(&harness).len(), 10);
        let built = harness.component().built.get();
        assert_eq!(built, 20);

        // The list is the first Tab stop, so it has focus.
        assert_eq!(harness.focused().unwrap().role(), Some(Role::List));
        harness.key(VirtualKey::End);
        assert_eq!(harness.component().selected, Some(count - 1));
        assert_eq!(offset(&harness), (count * 30 - 300) as f64);
        let last = row_elements(&harness).pop().unwrap();
        assert_eq!(last.name(), format!("Row {}", count - 1));
        assert_eq!(last.bounds().bottom, 300.0);
        // Selecting rebuilds the view, then the new range is built: one viewport each.
        assert!(harness.component().built.get() - built <= 20);
    }
}

#[test]
fn wheel_scrolls_by_lines_and_clamps() {
    let mut harness = rows(100);
    let built = harness.component().built.get();

    harness.wheel(row_named("Row 3"), -1.0);
    assert_eq!(offset(&harness), 90.0);
    assert_eq!(harness.component().built.get() - built, 3);
    harness.wheel(row_named("Row 3"), 10.0);
    assert_eq!(offset(&harness), 0.0);
    assert_eq!(harness.component().built.get() - built, 6);
    harness.wheel(row_named("Row 3"), -100.0);
    assert_eq!(offset(&harness), 2700.0);
}

#[test]
fn an_out_of_range_selection_navigates_from_the_first_visible_row() {
    for index in [100, usize::MAX] {
        let mut ui = rows(100);
        ui.wheel(row_named("Row 3"), -4.0);
        let first = row_elements(&ui)[0].position().unwrap().0 - 1;
        assert!(first > 0);

        ui.send(index);
        assert_eq!(ui.component().selected, Some(index));
        ui.key(VirtualKey::Down);
        assert_eq!(ui.component().selected, Some(first));
    }
}

#[test]
fn keyboard_moves_selection_and_reveals_it() {
    let mut harness = rows(100);

    harness.key(VirtualKey::Down);
    assert_eq!(harness.component().selected, Some(0));
    harness.key(VirtualKey::PageDown);
    assert_eq!(harness.component().selected, Some(10));
    assert_eq!(offset(&harness), 30.0);

    harness.key(VirtualKey::Up);
    harness.key(VirtualKey::Up);
    assert_eq!(harness.component().selected, Some(8));
    assert_eq!(offset(&harness), 30.0);

    harness.key(VirtualKey::PageUp);
    assert_eq!(harness.component().selected, Some(0));
    assert_eq!(offset(&harness), 0.0);
}

#[test]
fn row_clicks_select_the_row_drawn_after_a_scroll() {
    let mut harness = rows(100);

    harness.wheel(row_named("Row 3"), -1.0);
    // Row 3 is now the first row, at the top of the list.
    assert_eq!(harness.find(row_named("Row 3")).bounds().top, 0.0);
    harness.click(row_named("Row 3"));
    assert_eq!(harness.component().selected, Some(3));
}

#[test]
fn invoking_a_button_row_clicks_it_when_the_list_has_no_invoke_callback() {
    let mut harness = app(|cx| {
        cx.list(3, 30.0, |_, index, cx| {
            button(format!("Row {index}"))
                .on_click(cx.message(index as u32))
                .into()
        })
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
        .into()
    });

    harness.invoke(row_named("Row 1"));
    assert_eq!(harness.component().clicks, [1]);
}

#[test]
fn rows_keep_identity_across_small_scrolls() {
    let mut harness = rows(100);
    let before = row_elements(&harness);

    // A third of a notch is one line, which in a list is one row.
    harness.wheel(row_named("Row 0"), -1.0 / 3.0);
    let after = row_elements(&harness);
    assert_eq!(after[0].name(), "Row 1");
    assert!(harness.try_find(&before[0]).is_none());
    for (row, moved) in before[1..].iter().zip(&after) {
        // The query from an element matches only the same element in later frames.
        let kept = harness.find(row);
        assert_eq!(kept.name(), row.name());
        assert_eq!(moved.name(), row.name());
        assert_eq!(kept.bounds(), moved.bounds());
    }
}

/// Turns the wheel by `amount` over the middle of the list's top rows.
fn wheel_by<C: Component>(harness: &mut Harness<C>, amount: WheelAmount) {
    harness.pointer(Pointer::Wheel {
        at: Vector2::new(100.0, 100.0),
        amount,
        horizontal: false,
    });
}

/// Presses and releases the primary button at a point.
fn click_at<C: Component>(harness: &mut Harness<C>, point: Vector2) {
    harness.pointer(Pointer::Down(point, 1));
    harness.pointer(Pointer::Up(point));
}

#[test]
fn wheel_scrolls_by_pages_and_clamps() {
    let mut harness = rows(100);

    wheel_by(&mut harness, WheelAmount::Pages(-1.0));
    assert_eq!(offset(&harness), 300.0);
    wheel_by(&mut harness, WheelAmount::Pages(-100.0));
    assert_eq!(offset(&harness), 2700.0);
}

#[test]
fn scrollbar_track_pages_and_thumb_drags() {
    for buttons in [false, true] {
        let mut harness = Harness::new(Rows {
            count: 100,
            selected: None,
            built: Rc::default(),
            buttons,
        })
        .size(300.0, 300.0);

        // The thumb is 30 high at the top of the track; pressing below it pages down.
        click_at(&mut harness, Vector2::new(294.0, 200.0));
        assert_eq!(offset(&harness), 300.0);
        assert_eq!(harness.component().selected, None);

        // Thumb top is 300 / 2700 * 270 = 30. Grab it 5 below its top and drag to the middle.
        harness.pointer(Pointer::Down(Vector2::new(294.0, 35.0), 1));
        harness.pointer(Pointer::Move(Vector2::new(294.0, 140.0)));
        assert_eq!(offset(&harness), 1350.0);
        harness.pointer(Pointer::Move(Vector2::new(294.0, 1000.0)));
        assert_eq!(offset(&harness), 2700.0);
        harness.pointer(Pointer::Up(Vector2::new(294.0, 1000.0)));
        // The release ends the drag: moving back no longer scrolls.
        harness.pointer(Pointer::Move(Vector2::new(294.0, 140.0)));
        assert_eq!(offset(&harness), 2700.0);
        assert_eq!(harness.component().selected, None);
    }
}

#[test]
fn the_last_row_is_clickable_up_to_its_rounded_bottom() {
    let mut harness = rows(1).scale(1.25);
    let bottom = row_elements(&harness)[0].bounds().bottom;
    // The row ends at device pixel 38, not 37.5.
    assert_eq!(bottom, 38.0 / 1.25);
    click_at(&mut harness, Vector2::new(100.0, bottom));
    assert_eq!(harness.component().selected, None);
    click_at(&mut harness, Vector2::new(100.0, 30.0));
    assert_eq!(harness.component().selected, Some(0));
}

#[test]
fn row_clicks_follow_rows_rounded_to_device_pixels() {
    for (scale, lines) in [1.0, 1.25, 1.5]
        .into_iter()
        .flat_map(|s| [(s, 0.153), (s, 0.27)])
        .chain([(1.25, 0.36)])
    {
        let mut harness = rows(100).scale(scale);
        // The content moves by a whole number of pixels even at a fractional offset.
        wheel_by(&mut harness, WheelAmount::Lines(-lines));
        assert_ne!(offset(&harness), f64::from(lines * 30.0));
        let drawn: Vec<_> = row_elements(&harness)
            .iter()
            .map(|row| {
                let index: usize = row.name()["Row ".len()..].parse().unwrap();
                (index, row.bounds())
            })
            .collect();
        // Adjacent rows must share an edge.
        for pair in drawn.windows(2) {
            assert_eq!(pair[0].1.bottom, pair[1].1.top, "{scale} {lines}");
        }
        // Tenths of device pixels land between true and rounded edges.
        for tenth in 0..(3000.0 * scale) as u32 {
            let y = tenth as f32 / 10.0 / scale;
            let (index, _) = drawn
                .iter()
                .find(|(_, bounds)| bounds.top <= y && y < bounds.bottom)
                .unwrap();
            click_at(&mut harness, Vector2::new(100.0, y));
            assert_eq!(harness.component().selected, Some(*index), "{scale} {y}");
        }
    }
}

/// A first row whose content is taller than the row height, over empty rows.
struct Tall;

impl Component for Tall {
    type Message = ();

    fn update(&mut self, _: (), _: &Context<Self>) {}

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        cx.list(3, 30.0, |_: &Self, index, _: &ViewContext<Self>| {
            let content = column().height(Length::Fixed(60.0));
            let content = if index == 0 {
                content.style(Style::new().fill(Color::rgb(255, 0, 0)))
            } else {
                content
            };
            column().child(content).into()
        })
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
        .into()
    }
}

#[test]
fn keyboard_selection_starts_at_the_first_painted_fractional_row() {
    fn check<const ROW: u32>(scale: f32, lines: u32) {
        let mut ui = app(|cx| {
            cx.list(20, ROW as f32 / 10.0, |_, i, _| {
                label(format!("Item {i}")).into()
            })
            .on_select(cx.callback(|i| i as u32))
            .into()
        })
        .scale(scale);
        wheel_by(&mut ui, WheelAmount::Lines(-(lines as f32)));
        let item = Query::role(Role::ListItem).and(Query::name(&format!("Item {lines}")));
        assert_eq!(ui.find(item).bounds().top, 0.0, "{ROW} {scale} {lines}");
        ui.key(VirtualKey::Down);
        assert_eq!(ui.component().clicks, [lines]);
    }
    for lines in [1, 3] {
        check::<404>(1.0, lines);
        check::<405>(1.0, lines);
        check::<300>(1.25, lines);
    }
}

#[test]
fn revealing_a_row_requires_an_allocated_pixel() {
    fn check<const INDEX: usize>() -> Harness<App> {
        let mut ui = app(|cx| {
            let list = cx
                .list(1000, 0.5, |_, i, _| label(format!("Row {i}")).into())
                .selected(Some(INDEX))
                .height(Length::Fixed(100.0));
            column().child(button("Before")).child(list).into()
        });
        ui.key(VirtualKey::Tab);
        ui
    }

    // Row 402 spans pixels 201..202. Both edges of row 403 round to 202.
    assert!(check::<402>().find(row_named("Row 402")).is_visible());
    assert!(check::<403>().find(row_named("Row 1")).is_visible());
}

#[test]
fn scrolling_translates_fractional_rows_without_resizing_them() {
    let mut ui = app(|cx| {
        cx.list(10, 40.5, |_, i, _| {
            column()
                .key(i + 1)
                .child(button(format!("Item {i}")).height(Length::Fill(1.0)))
                .into()
        })
        .into()
    })
    .size(300.0, 60.0);
    let item = Query::role(Role::Button).and(Query::name("Item 1"));
    let height = ui.find(item.clone()).bounds().height();
    ui.focus(item.clone());
    let bounds = ui.find(item).bounds();
    assert_eq!((bounds.height(), bounds.bottom), (height, 60.0));
}

#[test]
fn a_fixed_height_row_cannot_cover_the_next_row() {
    let mut ui = app(|cx| {
        cx.list(8, 40.0, |_, index, cx| {
            if index % 2 == 1 {
                return label("Second").into();
            }
            let content = column().height(Length::Fixed(40.0)).child(
                row()
                    .style(Style::new().fill(Color::rgb(255, 0, 0)))
                    .height(Length::Fixed(80.0))
                    .on_click(cx.message(100 + index as u32)),
            );
            let wrap =
                |child: Element| grid().columns([Length::Fill(1.0)]).cell(0, 0, child).into();
            match index {
                0 => content.into(),
                2 => wrap(content.into()),
                4 => wrap(wrap(content.into())),
                _ => scroll_view(content).height(Length::Fixed(40.0)).into(),
            }
        })
        .on_select(cx.callback(|index| index as u32))
        .into()
    })
    .size(300.0, 320.0);
    let image = ui.screenshot();
    for edge in [40, 120, 200, 280] {
        assert_eq!(image.pixel(150, edge - 1), [255, 0, 0]);
        assert_ne!(image.pixel(150, edge), [255, 0, 0]);
        click_at(&mut ui, Vector2::new(50.0, edge as f32 + 20.0));
        click_at(&mut ui, Vector2::new(50.0, edge as f32 - 20.0));
    }
    assert_eq!(ui.component().clicks, [1, 100, 3, 102, 5, 104, 7, 106]);
}

#[test]
fn a_clipped_button_keeps_its_tab_stop_but_cannot_receive_clicks_outside_the_row() {
    // WinUI 2.6.4 ListView: Tab reaches a fully clipped button and Enter invokes it.
    let mut ui = app(|cx| {
        cx.list(1, 40.0, |_, _, cx| {
            column()
                .height(Length::Fixed(40.0))
                .child(row().height(Length::Fixed(50.0)))
                .child(button("Action").on_click(cx.message(1)))
                .into()
        })
        .into()
    });
    click_at(&mut ui, Vector2::new(20.0, 60.0));
    assert!(ui.component().clicks.is_empty());
    ui.focus(Query::role(Role::List));
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "Action");
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.component().clicks, [1]);
}

#[test]
fn a_panel_rearranged_on_its_own_keeps_the_row_boundary() {
    struct Move(Option<std::time::Instant>);

    impl Layout for Move {
        type Child = ();

        fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
            children.measure(0, width);
            Vector2::new(width, 40.0)
        }

        fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
            let start = *self.0.get_or_insert(children.now());
            let y = if children.now() == start {
                children.request_frame();
                0.0
            } else {
                20.0
            };
            children.place(0, Rect::from_xywh(0.0, y, size.x, 20.0));
        }
    }

    let mut ui = app(|cx| {
        cx.list(1, 40.0, |_, _, _| {
            let ink = row()
                .height(Length::Fixed(40.0))
                .style(Style::new().fill(Color::rgb(255, 0, 0)));
            panel(Move(None))
                .child(column().height(Length::Fixed(20.0)).child(ink))
                .into()
        })
        .into()
    });
    ui.set_animate(true);
    let red = [255, 0, 0];
    assert_eq!(ui.screenshot().pixel(100, 10), red);
    ui.advance(Duration::from_millis(16));
    let image = ui.screenshot();
    assert_ne!(image.pixel(100, 10), red);
    assert_eq!(image.pixel(100, 39), red);
    assert_ne!(image.pixel(100, 40), red);
}

#[test]
fn an_overflowing_row_accepts_clicks_on_its_first_pixel() {
    let mut ui = app(|cx| {
        let list = cx.list(4, 40.5, |_, index, cx| {
            button(format!("Row {index}"))
                .height(Length::Fixed(60.0))
                .on_click(cx.message(index as u32))
                .into()
        });
        column()
            .child(column().height(Length::Fixed(40.0)))
            .child(list.height(Length::Fill(1.0)))
            .into()
    })
    .scale(1.5);
    let edge = 121.0 / 1.5;
    assert_eq!(ui.find(row_named("Row 1")).bounds().top, edge);
    click_at(&mut ui, Vector2::new(20.0, edge));
    assert_eq!(ui.component().clicks, [1]);
}

#[test]
fn a_fractional_row_clips_to_its_allocated_pixels() {
    let ui = app(|cx| {
        cx.list(4, 40.6, |_, i, _| {
            let content = column().height(Length::Fixed(41.0));
            let content = if i == 1 {
                content.style(Style::new().fill(Color::rgb(255, 0, 0)))
            } else {
                content
            };
            column().child(content).into()
        })
        .into()
    });
    let image = ui.screenshot();
    assert_eq!(image.pixel(150, 80), [255, 0, 0]);
    assert_ne!(image.pixel(150, 81), [255, 0, 0]);
}

#[test]
fn rows_taller_than_the_row_height_are_clipped_to_their_row() {
    let harness = Harness::new(Tall).size(300.0, 300.0);
    let screenshot = harness.screenshot();
    assert_eq!(screenshot.pixel(150, 15), [255, 0, 0]);
    assert_ne!(screenshot.pixel(150, 45), [255, 0, 0]);
}
