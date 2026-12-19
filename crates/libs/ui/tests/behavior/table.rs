use super::*;
use std::rc::Rc;

/// A table of items in the order given, with the selection held by item.
struct Items {
    items: Vec<u64>,
    selected: Option<u64>,
    sort: Option<(usize, SortOrder)>,
    widths: [ColumnWidth; 3],
    /// Every width the table reported, in order.
    resized: Vec<(usize, ColumnWidth)>,
    /// Every item opened, in order.
    opened: Vec<u64>,
    /// Whether the table declares `on_sort` and `on_resize`.
    sortable: bool,
    resizable: bool,
}

enum ItemsMessage {
    Select(usize),
    Open(usize),
    Set(Vec<u64>),
    Sort(usize),
    Resize(usize, ColumnWidth),
}

const WIDTHS: [ColumnWidth; 3] = [
    ColumnWidth::Fill(1.0),
    ColumnWidth::Fixed(61.0),
    ColumnWidth::Fixed(77.5),
];

fn table_columns(widths: [ColumnWidth; 3]) -> TableColumns {
    TableColumns::new([
        table_column("Name", widths[0]),
        table_column("Id", widths[1]).align(Align::End),
        table_column("Value", widths[2]).align(Align::End),
    ])
}

impl Component for Items {
    type Message = ItemsMessage;

    fn update(&mut self, message: ItemsMessage, _: &mut Context<Self>) {
        match message {
            ItemsMessage::Select(index) => self.selected = Some(self.items[index]),
            ItemsMessage::Open(index) => self.opened.push(self.items[index]),
            ItemsMessage::Set(items) => self.items = items,
            ItemsMessage::Resize(column, width) => {
                self.widths[column] = width;
                self.resized.push((column, width));
            }
            ItemsMessage::Sort(column) => {
                self.sort = Some(match self.sort {
                    Some((sorted, SortOrder::Descending)) if sorted == column => {
                        (column, SortOrder::Ascending)
                    }
                    _ => (column, SortOrder::Descending),
                });
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let columns = table_columns(self.widths);
        let row_columns = columns.clone();
        let list = cx
            .list(self.items.len(), 30.0, move |this: &Self, index, _| {
                let item = this.items[index];
                row_columns
                    .row([
                        label(format!("Item {item}")),
                        label(item.to_string()),
                        label("x"),
                    ])
                    .key(item)
                    .into()
            })
            .selected(
                self.selected
                    .and_then(|selected| self.items.iter().position(|item| *item == selected)),
            )
            .on_select(cx.callback(ItemsMessage::Select))
            .on_invoke(cx.callback(ItemsMessage::Open));
        let mut table = table(&columns, list).height(Length::Fill(1.0));
        if self.sortable {
            table = table.on_sort(cx.callback(ItemsMessage::Sort));
        }
        if self.resizable {
            table =
                table.on_resize(cx.callback(|(column, width)| ItemsMessage::Resize(column, width)));
        }
        match self.sort {
            Some((column, order)) => table.sorted(column, order).into(),
            None => table.into(),
        }
    }
}

fn items_with(items: Vec<u64>, sortable: bool, resizable: bool) -> Harness<Items> {
    Harness::new(Items {
        items,
        selected: None,
        sort: None,
        widths: WIDTHS,
        resized: Vec::new(),
        opened: Vec::new(),
        sortable,
        resizable,
    })
    .size(300.0, 300.0)
}

fn items(items: Vec<u64>) -> Harness<Items> {
    items_with(items, true, true)
}

/// The gap after each column, which is part of the column's cells but not of its header.
const GAP: f32 = 12.0;

/// The width of the vertical scrollbar.
const SCROLLBAR: f32 = 12.0;

fn is_row(found: &Found) -> bool {
    matches!(found.role(), Some(Role::TableRow))
}

fn is_selected_row(found: &Found) -> bool {
    is_row(found) && found.selected() == Some(true)
}

/// The built rows, in order.
fn table_rows<C: Component>(harness: &Harness<C>) -> Vec<Found> {
    harness.find_all(&Query::matching("a table row", is_row))
}

/// The cells of a row, in order.
fn cells<C: Component>(harness: &Harness<C>, row: &Found) -> Vec<Found> {
    harness.find_all(&Query::role(Role::Cell).inside(row))
}

/// Everything exposed inside an element.
fn descendants<C: Component>(harness: &Harness<C>, element: &Found) -> Vec<Found> {
    harness.find_all(&Query::matching("any element", |_| true).inside(element))
}

fn headers<C: Component>(harness: &Harness<C>) -> Vec<Found> {
    harness.find_all(&Query::role(Role::ColumnHeader))
}

fn header_names<C: Component>(harness: &Harness<C>) -> Vec<String> {
    headers(harness)
        .iter()
        .map(|header| header.name().to_string())
        .collect()
}

/// The top of the rows' viewport, under the header and the 1 DIP line below it.
fn rows_top<C: Component>(harness: &Harness<C>) -> f32 {
    harness.find(Query::role(Role::Header)).bounds().bottom + 1.0
}

/// The row of an item of [`Items`].
fn row_of(item: u64) -> Query {
    Query::name(&format!("Item {item} {item} x")).and(Query::matching("a table row", is_row))
}

/// The item of a row of [`Items`].
fn item(row: &Found) -> u64 {
    row.name().split(' ').nth(1).unwrap().parse().unwrap()
}

/// The items of the built rows, in order.
fn drawn(harness: &Harness<Items>) -> Vec<u64> {
    table_rows(harness).iter().map(item).collect()
}

/// How far the rows have scrolled, from where the first built row is.
fn offset(harness: &Harness<Items>) -> f64 {
    let first = &table_rows(harness)[0];
    let index = harness
        .component()
        .items
        .iter()
        .position(|item| *item == self::item(first))
        .unwrap();
    index as f64 * 30.0 - (first.bounds().top - rows_top(harness)) as f64
}

#[test]
fn header_and_row_cells_share_column_edges() {
    for scale in [1.0, 1.25, 1.5, 1.75] {
        let harness = items((0..20).collect()).scale(scale);
        let headers = headers(&harness);
        assert_eq!(headers.len(), 3);
        let rows = table_rows(&harness);
        assert!(!rows.is_empty());
        for row in &rows {
            let cells = cells(&harness, row);
            assert_eq!(cells.len(), 3);
            for (cell, header) in cells.iter().zip(&headers) {
                // A row's cell spans its column and the gap after it. The sum is compared within
                // a small fraction of a pixel for float error; a misplaced edge is a whole pixel.
                let (cell, header) = (cell.bounds(), header.bounds());
                assert_eq!(cell.left, header.left, "{scale}");
                assert!((cell.right - (header.right + GAP)).abs() < 0.01, "{scale}");
            }
            // Right-aligned columns end clear of the scrollbar.
            for cell in &cells[1..] {
                assert!(cell.bounds().right - GAP <= 300.0 - SCROLLBAR);
            }
        }
        // The name column takes the width the fixed columns leave.
        assert!(headers[0].bounds().width() > 100.0);
    }
}

#[test]
#[should_panic]
fn a_row_needs_a_cell_for_each_column() {
    let _ = table_columns(WIDTHS).row([label("one")]);
}

#[test]
#[should_panic]
fn a_row_takes_no_more_cells_than_columns() {
    let _ = table_columns(WIDTHS).row([label("a"), label("b"), label("c"), label("d")]);
}

#[test]
fn rows_reorder_under_a_scrolled_viewport_and_keep_the_selection() {
    let mut harness = items((0..100).collect());
    let viewport = 300.0 - rows_top(&harness) as f64;
    harness.wheel(row_of(3), -4.0);
    let offset = offset(&harness);
    assert!(offset > 0.0);

    let clicked = ((45.0 + offset) / 30.0).floor() as u64;
    harness.click(row_of(clicked));
    let selected = harness.component().selected.unwrap();
    assert_eq!(selected, clicked);

    // Reverse, remove, and insert: the viewport stays where it was, and the selection follows
    // its item to a row outside the viewport without scrolling to it.
    let mut next: Vec<u64> = (0..100).rev().filter(|item| item % 7 != 3).collect();
    next.insert(10, 1000);
    harness.send(ItemsMessage::Set(next.clone()));
    assert_eq!(self::offset(&harness), offset);
    let row = next.iter().position(|item| *item == selected).unwrap();
    let top = (offset / 30.0).floor() as usize;
    assert_eq!(drawn(&harness)[0], next[top]);
    assert!(!drawn(&harness).contains(&selected));
    assert!(
        harness
            .try_find(Query::matching("a selected row", is_selected_row))
            .is_none()
    );
    assert!((row as f64 * 30.0 + 30.0) <= offset || row as f64 * 30.0 >= offset + viewport);

    // Keyboard navigation continues from the item's new row and reveals it.
    harness.key(VirtualKey::Down);
    assert_eq!(harness.component().selected, Some(next[row + 1]));
    assert_eq!(harness.find(row_of(next[row + 1])).selected(), Some(true));
}

#[test]
fn reordered_rows_keep_their_elements_and_cells() {
    // UIA runtime ids come from node ids, so a row that moves within the viewport must keep its
    // elements for assistive technology to keep its place.
    let mut harness = items((0..20).collect());
    let before: Vec<_> = table_rows(&harness)
        .into_iter()
        .map(|row| {
            let cells = cells(&harness, &row);
            (row, cells)
        })
        .collect();
    assert!(before.len() > 5);

    let mut next: Vec<u64> = (0..20).collect();
    next[..5].reverse();
    harness.send(ItemsMessage::Set(next.clone()));
    assert_eq!(drawn(&harness)[..5], next[..5]);
    for (row, cells) in &before {
        assert_eq!(harness.find(row).name(), row.name());
        for cell in cells {
            assert_eq!(harness.find(cell).name(), cell.name());
        }
    }
}

#[test]
fn a_shorter_list_clamps_the_offset_and_drops_a_removed_selection() {
    let mut harness = items((0..100).collect());
    harness.wheel(row_of(3), -100.0);
    let viewport = 300.0 - rows_top(&harness) as f64;
    assert_eq!(offset(&harness), 3000.0 - viewport);
    assert_eq!(*drawn(&harness).last().unwrap(), 99);
    harness.click(row_of(99));
    assert_eq!(harness.component().selected, Some(99));

    harness.send(ItemsMessage::Set((0..20).collect()));
    assert_eq!(offset(&harness), 600.0 - viewport);
    assert_eq!(*drawn(&harness).last().unwrap(), 19);
    assert!(
        harness
            .try_find(Query::matching("a selected row", is_selected_row))
            .is_none()
    );
    // With no selection, Down selects the first row in view rather than one after a selection.
    let first = drawn(&harness)[0];
    harness.key(VirtualKey::Down);
    assert_eq!(harness.component().selected, Some(first));
}

#[test]
fn headers_request_sorting_without_moving() {
    let mut harness = items((0..20).collect());
    let before = headers(&harness);

    harness.click(&before[1]);
    assert_eq!(harness.component().sort, Some((1, SortOrder::Descending)));
    harness.click(&before[1]);
    assert_eq!(harness.component().sort, Some((1, SortOrder::Ascending)));
    assert_eq!(
        header_names(&harness),
        ["Name", "Id, sorted ascending", "Value"]
    );
    for (header, before) in headers(&harness).iter().zip(&before) {
        assert_eq!(header.bounds(), before.bounds());
    }

    harness.click(&before[0]);
    assert_eq!(harness.component().sort, Some((0, SortOrder::Descending)));
    assert_eq!(
        header_names(&harness),
        ["Name, sorted descending", "Id", "Value"]
    );
}

#[test]
fn headers_are_named_with_the_order_and_activate_from_the_keyboard() {
    let mut harness = items((0..20).collect());
    assert_eq!(focused(&harness), "Name");
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Enter);
    assert_eq!(harness.component().sort, Some((1, SortOrder::Descending)));
    assert_eq!(
        header_names(&harness),
        ["Name", "Id, sorted descending", "Value"]
    );
}

#[test]
fn rows_hold_a_cell_for_each_column_under_a_header() {
    let mut harness = items((0..100).collect());
    harness.send(ItemsMessage::Select(2));
    let header = harness.find(Query::role(Role::Header).inside(Query::role(Role::Table)));
    let names: Vec<_> = harness
        .find_all(&Query::role(Role::ColumnHeader).inside(&header))
        .iter()
        .map(|header| header.name().to_string())
        .collect();
    assert_eq!(names, ["Name", "Id", "Value"]);

    let rows = table_rows(&harness);
    assert!(!rows.is_empty() && rows.len() < 100);
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(
            (row.role(), row.selected()),
            (Some(Role::TableRow), Some(index == 2))
        );
        let cells = cells(&harness, row);
        assert_eq!(cells.len(), 3);
        for cell in &cells {
            // The labels that name a cell are not exposed again inside it.
            assert!(descendants(&harness, cell).is_empty());
        }
        assert_eq!(cells[0].name(), format!("Item {index}"));
        assert_eq!(cells[1].name(), index.to_string());
    }
}

/// Ctrl and the key, with Shift if `shift`.
fn ctrl(key: VirtualKey, shift: bool) -> Shortcut {
    let shortcut = Shortcut::new(key).ctrl();
    if shift { shortcut.shift() } else { shortcut }
}

#[test]
fn ctrl_arrows_resize_a_focused_header_from_its_laid_out_width() {
    let mut harness = items((0..20).collect());
    assert_eq!(focused(&harness), "Name");
    // The first column fills; resizing it starts from its laid-out width and makes it fixed.
    let name = headers(&harness)[0].bounds().width();
    harness.key(ctrl(VirtualKey::Right, false));
    harness.key(ctrl(VirtualKey::Left, true));
    harness.key(VirtualKey::Tab);
    harness.key(ctrl(VirtualKey::Left, false));
    let id = headers(&harness)[1].bounds().width();
    harness.key(ctrl(VirtualKey::Right, true));
    assert_eq!(
        harness.component().resized,
        [
            (0, ColumnWidth::Fixed(name + 20.0)),
            (0, ColumnWidth::Fixed(name + 15.0)),
            (1, ColumnWidth::Fixed(41.0)),
            (1, ColumnWidth::Fixed(id + 5.0)),
        ]
    );

    // The width keeps its minimum.
    for _ in 0..4 {
        harness.key(ctrl(VirtualKey::Left, false));
    }
    assert_eq!(harness.component().widths[1], ColumnWidth::Fixed(24.0));

    // On the rows, Ctrl+Left and Ctrl+Right leave the columns alone.
    let count = harness.component().resized.len();
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Tab);
    assert_eq!(harness.focused().unwrap().role(), Some(Role::Table));
    harness.key(ctrl(VirtualKey::Right, false));
    assert_eq!(harness.component().resized.len(), count);
}

#[test]
fn headers_are_tab_stops_with_a_resize_handler() {
    // Without sorting, resizing alone makes the headers Tab stops.
    let harness = items_with((0..20).collect(), false, true);
    let focused = harness.focused().unwrap();
    assert_eq!(
        (focused.role(), focused.name()),
        (Some(Role::ColumnHeader), "Name")
    );

    // Without resizing either, the first Tab stop is the table.
    let harness = items_with((0..20).collect(), false, false);
    assert_eq!(harness.focused().unwrap().role(), Some(Role::Table));
}

/// How far the columns have scrolled, from where the name header is.
fn offset_x(harness: &Harness<Items>, start: f32) -> f32 {
    start - headers(harness)[0].bounds().left
}

#[test]
fn the_keyboard_scrolls_columns_and_reveals_a_focused_header() {
    let mut harness = items((0..100).collect());
    // The columns are wider than the table, so it scrolls horizontally.
    harness.send(ItemsMessage::Resize(0, ColumnWidth::Fixed(300.0)));
    let start = headers(&harness)[0].bounds().left;
    harness.click(row_of(0));
    harness.key(VirtualKey::Right);
    harness.key(VirtualKey::Right);
    assert_eq!(offset_x(&harness, start), 32.0);
    harness.key(VirtualKey::Left);
    assert_eq!(offset_x(&harness, start), 16.0);
    // Left and Right leave the selection alone, and revealing a row, which spans the content,
    // keeps the columns where they are.
    assert_eq!(harness.component().selected, Some(0));
    harness.key(VirtualKey::Down);
    assert_eq!(harness.component().selected, Some(1));
    assert_eq!(offset_x(&harness, start), 16.0);

    // Tab reaches the headers before the rows; a header out of view scrolls into it.
    harness.send(ItemsMessage::Select(0));
    harness.key(VirtualKey::Left);
    assert_eq!(offset_x(&harness, start), 0.0);
    harness.key(Shortcut::new(VirtualKey::Tab).shift());
    assert_eq!(focused(&harness), "Value");
    let cell = headers(&harness)[2].bounds();
    assert!(cell.right <= 300.0 && cell.left >= 0.0, "{cell:?}");
    let offset = offset_x(&harness, start);
    assert!(offset > 0.0);

    // A header out of view to the left scrolls back into it.
    harness.key(Shortcut::new(VirtualKey::Tab).shift());
    harness.key(Shortcut::new(VirtualKey::Tab).shift());
    assert_eq!(focused(&harness), "Name");
    let cell = headers(&harness)[0].bounds();
    assert!(cell.left >= 0.0 && cell.right <= 300.0, "{cell:?}");
    assert!(offset_x(&harness, start) < offset);
}

#[test]
fn enter_and_assistive_technology_open_rows() {
    let mut harness = items((0..100).collect());
    harness.click(row_of(2));
    harness.key(VirtualKey::Enter);
    assert_eq!(harness.component().opened, [2]);

    // Without a selected row, Enter opens nothing.
    harness.send(ItemsMessage::Set((3..100).collect()));
    assert!(
        harness
            .try_find(Query::matching("a selected row", is_selected_row))
            .is_none()
    );
    harness.key(VirtualKey::Enter);
    assert_eq!(harness.component().opened, [2]);

    assert_eq!(item(&table_rows(&harness)[1]), 4);
    harness.invoke(row_of(4));
    assert_eq!(harness.component().opened, [2, 4]);
}

/// Groups of children shown as a tree table, with expansion and the selection held by key.
struct Groups {
    counts: Vec<u64>,
    expanded: Vec<bool>,
    selected: Option<u64>,
    /// Every expansion requested, by key, in order.
    expands: Vec<(u64, bool)>,
    widths: [ColumnWidth; 3],
}

enum GroupsMessage {
    Select(usize),
    Expand(usize, bool),
    Resize(usize, ColumnWidth),
}

/// A visible row of [`Groups`]: its key, where it sits in the tree, and its name.
struct GroupRow {
    key: u64,
    item: TreeItem,
    name: String,
}

impl Groups {
    /// The rows of the groups and of the children of expanded groups, in order. A group's key
    /// is `1000 * group`, and its children follow from `1000 * group + 1`.
    fn rows(&self) -> Vec<GroupRow> {
        let mut rows = Vec::new();
        for (group, &count) in self.counts.iter().enumerate() {
            let expanded = self.expanded[group];
            let key = 1000 * group as u64;
            rows.push(GroupRow {
                key,
                item: TreeItem {
                    depth: 0,
                    expanded: (count > 0).then_some(expanded),
                },
                name: format!("Group {group}"),
            });
            if expanded {
                rows.extend((1..=count).map(|child| GroupRow {
                    key: key + child,
                    item: TreeItem {
                        depth: 1,
                        expanded: None,
                    },
                    name: format!("Child {group}.{child}"),
                }));
            }
        }
        rows
    }
}

impl Component for Groups {
    type Message = GroupsMessage;

    fn update(&mut self, message: GroupsMessage, _: &mut Context<Self>) {
        let key = |index: usize| self.rows()[index].key;
        match message {
            GroupsMessage::Select(index) => self.selected = Some(key(index)),
            GroupsMessage::Expand(index, open) => {
                let key = key(index);
                self.expands.push((key, open));
                self.expanded[(key / 1000) as usize] = open;
            }
            GroupsMessage::Resize(column, width) => self.widths[column] = width,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let columns = table_columns(self.widths);
        let row_columns = columns.clone();
        let rows = Rc::new(self.rows());
        let selected = self
            .selected
            .and_then(|selected| rows.iter().position(|row| row.key == selected));
        let items = Rc::clone(&rows);
        let built = Rc::clone(&rows);
        let list = cx
            .list(rows.len(), 30.0, move |_, index, cx| {
                let row = &built[index];
                row_columns
                    .tree_row(
                        cx,
                        cx.callback(move |open| GroupsMessage::Expand(index, open)),
                        [
                            label(row.name.clone()),
                            label(row.key.to_string()),
                            label("x"),
                        ],
                    )
                    .key(row.key)
                    .into()
            })
            .tree(move |index| items[index].item)
            .selected(selected)
            .on_select(cx.callback(GroupsMessage::Select))
            .on_expand(cx.callback(|(index, open)| GroupsMessage::Expand(index, open)));
        table(&columns, list)
            .height(Length::Fill(1.0))
            .on_resize(cx.callback(|(column, width)| GroupsMessage::Resize(column, width)))
            .into()
    }
}

fn groups(counts: Vec<u64>) -> Harness<Groups> {
    let expanded = vec![false; counts.len()];
    Harness::new(Groups {
        counts,
        expanded,
        selected: None,
        expands: Vec::new(),
        widths: WIDTHS,
    })
    .size(300.0, 300.0)
}

/// The keys of the built rows, from their second cells.
fn group_keys(harness: &Harness<Groups>) -> Vec<u64> {
    table_rows(harness)
        .iter()
        .map(|row| cells(harness, row)[1].name().parse().unwrap())
        .collect()
}

/// The row of a group of [`Groups`].
fn group(group: u64) -> Query {
    Query::name(&format!("Group {group} {} x", group * 1000))
        .and(Query::matching("a table row", is_row))
}

#[test]
fn right_and_left_expand_collapse_and_move_between_parent_and_child() {
    let mut harness = groups(vec![2, 0, 100]);
    let name_left = headers(&harness)[0].bounds().left;
    harness.click(group(0));
    assert_eq!(harness.component().selected, Some(0));

    // Right expands a collapsed row, then selects its first child.
    harness.key(VirtualKey::Right);
    assert_eq!(harness.component().expands, [(0, true)]);
    assert_eq!(harness.component().selected, Some(0));
    harness.key(VirtualKey::Right);
    assert_eq!(harness.component().selected, Some(1));
    // A row without children ignores Right, and doesn't scroll the columns.
    harness.key(VirtualKey::Right);
    assert_eq!(harness.component().selected, Some(1));
    assert_eq!(headers(&harness)[0].bounds().left, name_left);

    // Left selects the parent, then collapses it.
    harness.key(VirtualKey::Left);
    assert_eq!(harness.component().selected, Some(0));
    harness.key(VirtualKey::Left);
    assert_eq!(harness.component().expands, [(0, true), (0, false)]);
    harness.key(VirtualKey::Left);
    assert_eq!(harness.component().expands, [(0, true), (0, false)]);
    assert_eq!(harness.component().selected, Some(0));

    // A group with no children can't expand.
    harness.key(VirtualKey::Down);
    assert_eq!(harness.component().selected, Some(1000));
    harness.key(VirtualKey::Right);
    assert_eq!(harness.component().expands.len(), 2);

    // Left from the last of many children selects a parent whose row isn't built, and scrolls
    // to it.
    harness.key(VirtualKey::Down);
    harness.key(VirtualKey::Right);
    harness.key(VirtualKey::End);
    assert_eq!(harness.component().selected, Some(2100));
    assert!(!group_keys(&harness).contains(&2000));
    harness.key(VirtualKey::Left);
    assert_eq!(harness.component().selected, Some(2000));
    assert!(group_keys(&harness).contains(&2000));
}

struct Mixed;

impl Component for Mixed {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let columns = TableColumns::new([
            table_column("Name", ColumnWidth::Fill(1.0)),
            table_column("Action", ColumnWidth::Fixed(100.0)),
        ]);
        let row_columns = columns.clone();
        let list = cx.list(1, 32.0, move |_, _, _| {
            row_columns
                .row([label("Report").into(), Element::from(button("Open"))])
                .into()
        });
        table(&columns, list).into()
    }
}

#[test]
fn cells_of_text_are_read_by_name_and_cells_with_controls_keep_them() {
    let harness = Harness::new(Mixed).size(300.0, 200.0);
    let cells = harness.find_all(&Query::role(Role::Cell));
    assert_eq!(cells.len(), 2);
    assert_eq!(cells[0].name(), "Report");
    assert!(descendants(&harness, &cells[0]).is_empty());
    let [button] = &descendants(&harness, &cells[1])[..] else {
        panic!()
    };
    assert_eq!(button.role(), Some(Role::Button));
    assert_eq!(button.name(), "Open");
}
