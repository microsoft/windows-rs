//! Table tests of what the testing harness does not expose: the identity of the unexposed padding
//! node before a row's cells, the grid and cell coordinates assistive technology finds cells by,
//! and the scroll pattern and its events. The rest are in `tests/behavior/table.rs`.

use super::*;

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

fn items(items: Vec<u64>) -> Ui<Items> {
    let mut ui = new_ui(Items {
        items,
        selected: None,
        sort: None,
        widths: WIDTHS,
        resized: Vec::new(),
        opened: Vec::new(),
        sortable: true,
        resizable: true,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui
}

fn list_node(ui: &Ui<Items>) -> &Node {
    ui.root(MAIN)
}

/// The built rows, after the header.
fn rows(ui: &Ui<Items>) -> &[Node] {
    &list_node(ui).children[1..]
}

fn table_list(ui: &Ui<Items>) -> &ScrollState {
    list_node(ui).scroll().unwrap().0
}

#[test]
fn table_cells_need_no_box_for_their_role() {
    let mut ui = items(vec![1]);
    present(&mut ui);
    for cell in &rows(&ui)[0].children[1..] {
        assert!(cell.access.is_none());
    }
}

#[test]
fn reordered_rows_keep_their_padding_nodes() {
    // The padding before a row's cells is not exposed; a row that moves keeps it too.
    let ids = |ui: &Ui<Items>| -> Vec<(u64, NodeId)> {
        let mut rows: Vec<_> = rows(ui)
            .iter()
            .map(|row| {
                let Some(ElementKey::Explicit(key)) = row.key else {
                    panic!()
                };
                (key.0, row.children[0].id)
            })
            .collect();
        rows.sort_by_key(|(key, _)| *key);
        rows
    };
    let mut ui = items((0..20).collect());
    present(&mut ui);
    let before = ids(&ui);

    let mut next: Vec<u64> = (0..20).collect();
    next[..5].reverse();
    ui.queue(ItemsMessage::Set(next));
    ui.update();
    present(&mut ui);
    assert_eq!(ids(&ui), before);
}

#[test]
fn assistive_technology_finds_cells_by_row_and_column() {
    let mut ui = items((0..100).collect());
    ui.queue(ItemsMessage::Select(2));
    ui.update();
    present(&mut ui);
    let tree = ui.access(MAIN).unwrap();
    let table = tree
        .nodes
        .iter()
        .find(|node| node.role == Some(Role::Table))
        .unwrap();
    assert_eq!(table.grid, Some((100, 3)));
    let headers = tree.column_headers(table.id);
    let names: Vec<_> = headers
        .iter()
        .map(|&id| tree.get(id).unwrap().name.as_str())
        .collect();
    assert_eq!(names, ["Name", "Id", "Value"]);
    assert!(headers.iter().all(|&id| tree.get(id).unwrap().invokable));
    let header = tree.parent(headers[0]).unwrap();
    assert_eq!(tree.get(header).unwrap().role, Some(Role::Header));
    assert_eq!(tree.parent(header), Some(table.id));

    // Rows are the table's children after the header, and each holds one cell per column.
    let rows: Vec<_> = table
        .children
        .iter()
        .map(|&index| &tree.nodes[index])
        .filter(|node| node.id != header)
        .collect();
    assert!(rows.len() < 100);
    for (index, row) in rows.iter().enumerate() {
        assert!(row.invokable);
        let cells: Vec<_> = row.children.iter().map(|&i| &tree.nodes[i]).collect();
        assert_eq!(cells.len(), 3);
        for (column, cell) in cells.iter().enumerate() {
            assert_eq!(cell.role, Some(Role::Cell));
            assert_eq!(cell.cell, Some((index, column)));
            assert_eq!(tree.table_cell(table.id, index, column), Some(cell.id));
            assert_eq!(tree.table_of(cell.id), Some(table.id));
        }
    }
    // Cells in rows that are not built are not found.
    assert_eq!(tree.table_cell(table.id, 99, 0), None);
    assert_eq!(tree.table_cell(table.id, 0, 3), None);
}

/// The width of the columns of [`wide`]: the padding, then each column and its gap.
const EXTENT: f32 = (12.0 + 312.0 + 73.0 + 89.5f32).ceil();

/// A table whose columns are wider than the window, so it scrolls horizontally.
fn wide() -> Ui<Items> {
    let mut ui = items((0..100).collect());
    ui.queue(ItemsMessage::Resize(0, ColumnWidth::Fixed(300.0)));
    ui.update();
    present(&mut ui);
    ui
}

#[test]
fn assistive_technology_scrolls_the_columns() {
    let mut ui = wide();
    let tree = ui.access(MAIN).unwrap();
    let list = tree
        .nodes
        .iter()
        .find(|node| node.role == Some(Role::Table))
        .unwrap();
    let (id, scroll) = (list.id, list.scroll.unwrap());
    let extent = EXTENT as f64;
    assert_eq!(scroll.horizontal.percent, Some(0.0));
    assert_eq!(scroll.horizontal.view, 300.0 / extent * 100.0);
    assert_eq!(scroll.vertical.percent, Some(0.0));

    let action = Action::Scroll(Axis::Horizontal, Scroll::Percent(50.0));
    send(&mut ui, Event::Action { id, action });
    let (tree, events) = present(&mut ui).unwrap();
    let max = extent - 300.0;
    assert_eq!(table_list(&ui).offset_x, max / 2.0);
    assert_eq!(table_list(&ui).offset, 0.0);
    assert!(events.contains(&AccessEvent::Scroll(id, Axis::Horizontal)));
    assert!(!events.contains(&AccessEvent::Scroll(id, Axis::Vertical)));
    let list = tree.nodes.iter().find(|node| node.id == id).unwrap();
    assert_eq!(list.scroll.unwrap().horizontal.percent, Some(50.0));

    // Revealing a row, which spans the content, keeps the columns where they are.
    let row = rows(&ui)[3].id;
    send(
        &mut ui,
        Event::Action {
            id: row,
            action: Action::Reveal,
        },
    );
    present(&mut ui);
    assert_eq!(table_list(&ui).offset_x, max / 2.0);
}
