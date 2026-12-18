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

/// The rows' viewport, under the header.
fn rows_viewport(ui: &Ui<Items>) -> Rect {
    table_list(ui).viewport
}

fn table_list(ui: &Ui<Items>) -> &ListState {
    match &list_node(ui).kind {
        NodeKind::List(list) => list,
        _ => panic!(),
    }
}

/// The keys of the built rows, in order.
fn drawn(ui: &Ui<Items>) -> Vec<u64> {
    rows(ui).iter().map(|row| row.key.unwrap().0).collect()
}

#[test]
fn header_and_row_cells_share_column_edges() {
    for scale in [1.0, 1.25, 1.5, 1.75] {
        let mut ui = items((0..20).collect());
        ui.set_scale(MAIN, scale);
        present(&mut ui);
        let rows = rows(&ui);
        assert!(!rows.is_empty());
        for row in rows {
            assert_eq!(row.children.len(), 4);
            for column in 0..3 {
                let (slot, head) = (&row.children[column + 1], header_slot(&ui, column));
                assert_eq!(
                    (slot.bounds.left, slot.bounds.right),
                    (head.bounds.left, head.bounds.right),
                    "{scale}"
                );
                let (cell, head) = (&slot.children[0], &head.children[0]);
                assert_eq!(
                    (cell.bounds.left, cell.bounds.right),
                    (head.bounds.left, head.bounds.right),
                    "{scale}"
                );
            }
            // Right-aligned columns end their text at the column edge, clear of the scrollbar.
            for column in 1..3 {
                let cell = row_cell(row, column);
                assert_eq!(cell.children[0].bounds.right, cell.bounds.right);
                assert!(cell.bounds.right <= 300.0 - theme::SCROLLBAR_WIDTH);
            }
        }
        // The name column takes the width the fixed columns leave.
        assert!(header_cell(&ui, 0).bounds.width() > 100.0);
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
    let mut ui = items((0..100).collect());
    present(&mut ui);
    let viewport = rows_viewport(&ui).height();
    wheel_at(&mut ui, Vector2::new(100.0, 150.0), -12.0);
    ui.prepare();
    let offset = table_list(&ui).offset;
    assert!(offset > 0.0);
    present(&mut ui);

    let point = Vector2::new(100.0, rows_viewport(&ui).top + 45.0);
    click_at(&mut ui, point);
    let selected = ui.component().selected.unwrap();
    assert_eq!(selected, ((45.0 + offset) / 30.0).floor() as u64);

    // Reverse, remove, and insert: the viewport stays where it was, and the selection follows
    // its item to a row outside the viewport without scrolling to it.
    let mut next: Vec<u64> = (0..100).rev().filter(|item| item % 7 != 3).collect();
    next.insert(10, 1000);
    ui.queue(ItemsMessage::Set(next.clone()));
    ui.update();
    present(&mut ui);
    assert_eq!(table_list(&ui).offset, offset);
    let row = next.iter().position(|item| *item == selected).unwrap();
    assert_eq!(table_list(&ui).selected, Some(row));
    let top = (offset / 30.0).floor() as usize;
    assert_eq!(drawn(&ui)[0], next[top]);
    assert!(!drawn(&ui).contains(&selected));
    assert!((row as f64 * 30.0 + 30.0) <= offset || row as f64 * 30.0 >= offset + viewport as f64);

    // Keyboard navigation continues from the item's new row and reveals it.
    key(&mut ui, VirtualKey::Down, false);
    assert_eq!(ui.component().selected, Some(next[row + 1]));
    ui.prepare();
    assert!(drawn(&ui).contains(&next[row + 1]));
}

#[test]
fn reordered_rows_keep_their_nodes_and_cells() {
    // UIA runtime ids come from node ids, so a row that moves within the viewport must keep its
    // nodes for assistive technology to keep its place.
    let ids = |ui: &Ui<Items>| -> Vec<(u64, Vec<NodeId>)> {
        let mut rows: Vec<_> = rows(ui)
            .iter()
            .map(|row| {
                let cells = row.children.iter().map(|cell| cell.id);
                (
                    row.key.unwrap().0,
                    core::iter::once(row.id).chain(cells).collect(),
                )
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
fn a_shorter_list_clamps_the_offset_and_drops_a_removed_selection() {
    let mut ui = items((0..100).collect());
    present(&mut ui);
    wheel_at(&mut ui, Vector2::new(100.0, 150.0), -300.0);
    present(&mut ui);
    let viewport = rows_viewport(&ui).height() as f64;
    assert_eq!(table_list(&ui).offset, 3000.0 - viewport);
    let bottom = rows_viewport(&ui).bottom;
    click_at(&mut ui, Vector2::new(100.0, bottom - 5.0));
    assert_eq!(ui.component().selected, Some(99));

    ui.queue(ItemsMessage::Set((0..20).collect()));
    ui.update();
    present(&mut ui);
    assert_eq!(table_list(&ui).offset, 600.0 - viewport);
    assert_eq!(table_list(&ui).selected, None);
    assert_eq!(*drawn(&ui).last().unwrap(), 19);
}

fn click_header(ui: &mut Ui<Items>, column: usize) {
    let rect = header_cell(ui, column).bounds;
    let center = Vector2::new(
        (rect.left + rect.right) / 2.0,
        (rect.top + rect.bottom) / 2.0,
    );
    click_at(ui, center);
}

/// The text of a header cell and its chevron, if it has one.
fn header_parts<'a>(cell: &'a Node, header: &str) -> (&'a Node, Option<&'a Node>) {
    let (text, rest): (Vec<_>, Vec<_>) = cell.children[0].children.iter().partition(
        |node| matches!(&node.kind, NodeKind::Label { text, .. } if text.string == header),
    );
    assert_eq!((text.len(), rest.len() <= 1), (1, true));
    (text[0], rest.first().copied())
}

/// The space a column takes in the header: its cell, then the gap that resizes it.
fn header_slot(ui: &Ui<Items>, column: usize) -> &Node {
    &list_node(ui).children[0].children[0].children[column + 1]
}

fn header_cell(ui: &Ui<Items>, column: usize) -> &Node {
    &header_slot(ui, column).children[0]
}

fn row_cell(row: &Node, column: usize) -> &Node {
    &row.children[column + 1].children[0]
}

#[test]
fn headers_request_sorting_and_show_the_order_without_moving_their_text() {
    let mut ui = items((0..20).collect());
    present(&mut ui);
    let before: Vec<_> = (0..3)
        .map(|column| header_cell(&ui, column).bounds)
        .collect();

    click_header(&mut ui, 1);
    assert_eq!(ui.component().sort, Some((1, SortOrder::Descending)));
    present(&mut ui);
    click_header(&mut ui, 1);
    assert_eq!(ui.component().sort, Some((1, SortOrder::Ascending)));
    present(&mut ui);

    // The chevron sits on the inner side, so the text still ends at the column edge the cells
    // end at, and the columns keep their edges.
    let cell = header_cell(&ui, 1);
    let (text, chevron) = header_parts(cell, "Id");
    assert_eq!(text.bounds.right, cell.bounds.right);
    assert!(chevron.unwrap().bounds.right <= text.bounds.left);
    let row = &rows(&ui)[0];
    assert_eq!(row_cell(row, 1).children[0].bounds.right, cell.bounds.right);
    for (column, bounds) in before.iter().enumerate() {
        assert_eq!(header_cell(&ui, column).bounds, *bounds);
    }

    click_header(&mut ui, 0);
    assert_eq!(ui.component().sort, Some((0, SortOrder::Descending)));
    present(&mut ui);
    let cell = header_cell(&ui, 0);
    let (text, chevron) = header_parts(cell, "Name");
    assert_eq!(text.bounds.left, cell.bounds.left);
    assert!(text.bounds.right <= chevron.unwrap().bounds.left);
    assert!(header_parts(header_cell(&ui, 1), "Id").1.is_none());

    // A narrow column trims its text rather than pushing the chevron past the column edge.
    ui.resize(MAIN, Vector2::new(200.0, 300.0));
    present(&mut ui);
    let cell = header_cell(&ui, 0);
    let (text, chevron) = header_parts(cell, "Name");
    let chevron = chevron.unwrap();
    assert!(cell.bounds.right - cell.bounds.left < 30.0);
    assert!(text.bounds.right <= chevron.bounds.left);
    assert!(chevron.bounds.right <= cell.bounds.right);
}

#[test]
fn headers_are_named_with_the_order_and_activate_from_the_keyboard() {
    let mut ui = items((0..20).collect());
    present(&mut ui);
    send(&mut ui, Event::FocusIn);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.component().sort, Some((1, SortOrder::Descending)));
    present(&mut ui);

    let tree = ui.access(MAIN).unwrap();
    let headers: Vec<_> = tree
        .nodes
        .iter()
        .filter(|node| node.role == Some(Role::ColumnHeader))
        .map(|node| node.name.as_str())
        .collect();
    assert_eq!(headers, ["Name", "Id, sorted descending", "Value"]);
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
        assert_eq!(row.role, Some(Role::TableRow(index == 2)));
        assert!(row.invokable);
        let cells: Vec<_> = row.children.iter().map(|&i| &tree.nodes[i]).collect();
        assert_eq!(cells.len(), 3);
        for (column, cell) in cells.iter().enumerate() {
            assert_eq!(cell.role, Some(Role::Cell));
            assert_eq!(cell.cell, Some((index, column)));
            assert_eq!(tree.table_cell(table.id, index, column), Some(cell.id));
            assert_eq!(tree.table_of(cell.id), Some(table.id));
            // The labels that name a cell are not exposed again inside it.
            assert!(cell.children.is_empty());
        }
        assert_eq!(cells[0].name, format!("Item {index}"));
        assert_eq!(cells[1].name, index.to_string());
    }
    // Cells in rows that are not built are not found.
    assert_eq!(tree.table_cell(table.id, 99, 0), None);
    assert_eq!(tree.table_cell(table.id, 0, 3), None);
}

/// A point in the gap after a column's header, which resizes the column. It is off the middle,
/// so a resize that assumed where the gap was pressed would jump.
fn grip(ui: &Ui<Items>, column: usize) -> Vector2 {
    let slot = header_slot(ui, column).bounds;
    let cell = header_cell(ui, column).bounds;
    Vector2::new(cell.right + 3.0, (slot.top + slot.bottom) / 2.0)
}

/// Whether two positions in DIPs are the same device pixel, allowing for rounding in the
/// conversion.
fn same_pixel(a: f32, b: f32, scale: f32) -> bool {
    ((a - b) * scale).abs() < 1e-3
}

/// Drags the gap after a column's header by whole device pixels, as pointer positions arrive,
/// checking that the column's edge in the header and the rows follows the pointer.
fn drag_edge(ui: &mut Ui<Items>, column: usize, scale: f32) {
    let edge = header_slot(ui, column).bounds.right;
    let start = grip(ui, column);
    let reported = ui.component().resized.len();
    send(ui, down(start));
    // Pressing reports nothing, so the column does not jump.
    assert_eq!(ui.component().resized.len(), reported);
    let mut point = start;
    for pixels in [8.0, 40.0, -30.0] {
        let dx = pixels / scale;
        point = Vector2::new(start.x + dx, start.y + 50.0);
        send(ui, Event::PointerMove(point));
        present(ui);
        let slot = header_slot(ui, column).bounds;
        assert!(
            same_pixel(slot.right, edge + dx, scale),
            "{scale} {column} {pixels}"
        );
        let row = &rows(ui)[0].children[column + 1];
        assert_eq!(row.bounds.right, slot.right);
        let cell = header_cell(ui, column).bounds;
        assert_eq!(row.children[0].bounds.right, cell.right);
    }
    send(ui, Event::PointerUp(point));
    let (resized, width) = *ui.component().resized.last().unwrap();
    assert_eq!((resized, width), (column, ui.component().widths[column]));
    assert!(matches!(width, ColumnWidth::Fixed(_)));
    present(ui);
    let right = header_slot(ui, column).bounds.right;
    assert!(same_pixel(right, point.x - start.x + edge, scale));
}

#[test]
fn dragging_the_gap_after_a_header_moves_the_column_edge_with_the_pointer() {
    for scale in [1.0, 1.25, 1.5, 1.75] {
        let mut ui = items((0..20).collect());
        ui.set_scale(MAIN, scale);
        present(&mut ui);
        // The filling name column becomes fixed, so the columns after it follow too.
        drag_edge(&mut ui, 0, scale);
        drag_edge(&mut ui, 1, scale);
        drag_edge(&mut ui, 2, scale);
        // Dragging is not a click: the order is unchanged.
        assert_eq!(ui.component().sort, None);
    }
}

#[test]
fn a_resized_column_keeps_a_minimum_width_and_a_canceled_drag_keeps_the_last_width() {
    let mut ui = items((0..20).collect());
    present(&mut ui);
    let start = grip(&ui, 2);
    send(&mut ui, down(start));
    send(
        &mut ui,
        Event::PointerMove(Vector2::new(start.x - 200.0, start.y)),
    );
    assert_eq!(ui.component().widths[2], ColumnWidth::Fixed(24.0));
    present(&mut ui);
    assert_eq!(header_cell(&ui, 2).bounds.width(), 24.0);
    send(&mut ui, Event::PointerCancel);
    send(&mut ui, Event::PointerMove(start));
    assert_eq!(ui.component().resized.len(), 1);
    assert_eq!(ui.component().widths[2], ColumnWidth::Fixed(24.0));
}

/// The width of a label as last measured, when it had room for all its text.
fn natural(label: &Node) -> f32 {
    assert!(matches!(label.kind, NodeKind::Label { .. }));
    label.desired.x
}

#[test]
fn a_double_press_on_the_gap_fits_the_column_to_its_widest_built_cell() {
    for scale in [1.0, 1.25, 1.5] {
        // The last item is wider than any other but is not built until scrolled to.
        let mut items_list: Vec<u64> = (0..40).collect();
        items_list.push(123_456_789_012);
        let mut ui = items(items_list);
        ui.set_scale(MAIN, scale);
        present(&mut ui);
        assert!(!drawn(&ui).contains(&123_456_789_012));
        let widest = rows(&ui)
            .iter()
            .map(|row| natural(&row_cell(row, 0).children[0]))
            .fold(0.0, f32::max);
        let name = natural(header_parts(header_cell(&ui, 0), "Name").0);
        assert!(widest > name, "{scale}");
        let value = natural(header_parts(header_cell(&ui, 2), "Value").0);

        // The first press of a double press is a drag that leaves the width as it is.
        let grip_0 = grip(&ui, 0);
        press(&mut ui, grip_0, 1);
        press(&mut ui, grip_0, 2);
        // The release after the double press does not undo the fit.
        assert_eq!(ui.component().resized.len(), 2, "{scale}");
        let ColumnWidth::Fixed(width) = ui.component().widths[0] else {
            panic!()
        };
        assert!(same_pixel(width, widest, scale), "{scale}");
        present(&mut ui);
        assert!(same_pixel(
            header_cell(&ui, 0).bounds.width(),
            widest,
            scale
        ));
        for row in rows(&ui) {
            let cell = row_cell(row, 0);
            assert!(same_pixel(cell.bounds.width(), widest, scale));
            assert!(cell.children[0].bounds.width() >= natural(&cell.children[0]));
        }

        // A header wider than its cells sets the width, which narrows the column.
        let grip_2 = grip(&ui, 2);
        press(&mut ui, grip_2, 2);
        let ColumnWidth::Fixed(width) = ui.component().widths[2] else {
            panic!()
        };
        assert!(same_pixel(width, value, scale), "{scale}");
        assert!(value < 77.5);
        present(&mut ui);
        assert!(same_pixel(header_cell(&ui, 2).bounds.width(), value, scale));
    }
}

#[test]
fn the_resize_gap_shows_its_cursor_and_leaves_focus_and_tab_stops_alone() {
    let mut ui = items((0..20).collect());
    present(&mut ui);
    let center = |rect: Rect| Vector2::new((rect.left + rect.right) / 2.0, rect.top + 10.0);
    let (cell, gap) = (center(header_cell(&ui, 1).bounds), grip(&ui, 1));
    send(&mut ui, Event::PointerMove(cell));
    assert_eq!(ui.cursor(MAIN), Some(Cursor::Arrow));
    send(&mut ui, Event::PointerMove(gap));
    assert_eq!(ui.cursor(MAIN), Some(Cursor::ResizeHorizontal));

    // Focus stays on the list while resizing, and the cursor follows the drag over the rows.
    let row = rows(&ui)[0].bounds;
    click_at(&mut ui, center(row));
    let focused = ui.window(MAIN).input.focused();
    assert!(focused.is_some());
    send(&mut ui, down(gap));
    send(&mut ui, Event::PointerMove(center(row)));
    assert_eq!(ui.cursor(MAIN), Some(Cursor::ResizeHorizontal));
    send(&mut ui, Event::PointerUp(center(row)));
    assert_eq!(ui.window(MAIN).input.focused(), focused);
    assert_eq!(ui.cursor(MAIN), Some(Cursor::Arrow));
}

fn ctrl_key(ui: &mut Ui<Items>, key: VirtualKey, shift: bool) {
    send(
        ui,
        Event::KeyDown {
            key,
            shift,
            ctrl: true,
            alt: false,
        },
    );
    send(ui, Event::KeyUp { key });
}

#[test]
fn ctrl_arrows_resize_a_focused_header_from_its_laid_out_width() {
    let mut ui = items((0..20).collect());
    present(&mut ui);
    send(&mut ui, Event::FocusIn);
    present(&mut ui);
    // The first column fills; resizing it starts from its laid-out width and makes it fixed.
    let name = header_cell(&ui, 0).bounds.width();
    ctrl_key(&mut ui, VirtualKey::Right, false);
    present(&mut ui);
    ctrl_key(&mut ui, VirtualKey::Left, true);
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    present(&mut ui);
    ctrl_key(&mut ui, VirtualKey::Left, false);
    present(&mut ui);
    let id = header_cell(&ui, 1).bounds.width();
    ctrl_key(&mut ui, VirtualKey::Right, true);
    assert_eq!(
        ui.component().resized,
        [
            (0, ColumnWidth::Fixed(name + 20.0)),
            (0, ColumnWidth::Fixed(name + 15.0)),
            (1, ColumnWidth::Fixed(41.0)),
            (1, ColumnWidth::Fixed(id + 5.0)),
        ]
    );

    // The width keeps its minimum.
    for _ in 0..4 {
        ctrl_key(&mut ui, VirtualKey::Left, false);
        present(&mut ui);
    }
    assert_eq!(ui.component().widths[1], ColumnWidth::Fixed(24.0));

    // On the rows, Ctrl+Left and Ctrl+Right leave the columns alone.
    let count = ui.component().resized.len();
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    ctrl_key(&mut ui, VirtualKey::Right, false);
    present(&mut ui);
    assert_eq!(ui.component().resized.len(), count);
}

#[test]
fn headers_resize_only_with_a_handler_and_are_tab_stops_with_one() {
    // Without sorting, resizing alone makes the headers Tab stops.
    let mut ui = items((0..20).collect());
    ui.component_mut().sortable = false;
    ui.update();
    present(&mut ui);
    send(&mut ui, Event::FocusIn);
    assert_eq!(
        ui.window(MAIN).input.focused(),
        Some(header_cell(&ui, 0).id)
    );

    // Without resizing either, the first Tab stop is the list, and nothing resizes.
    let mut ui = items((0..20).collect());
    ui.component_mut().sortable = false;
    ui.component_mut().resizable = false;
    ui.update();
    present(&mut ui);
    send(&mut ui, Event::FocusIn);
    assert_eq!(ui.window(MAIN).input.focused(), Some(list_node(&ui).id));
    let tree = ui.access(MAIN).unwrap();
    assert!(tree.nodes.iter().all(|node| !node.resizable));
}

#[test]
fn assistive_technology_resizes_columns() {
    let mut ui = items((0..20).collect());
    present(&mut ui);
    let tree = ui.access(MAIN).unwrap();
    let headers: Vec<_> = tree
        .nodes
        .iter()
        .filter(|node| node.role == Some(Role::ColumnHeader))
        .collect();
    assert_eq!(headers.len(), 3);
    assert!(headers.iter().all(|node| node.resizable));
    assert!(
        tree.nodes
            .iter()
            .filter(|node| node.role != Some(Role::ColumnHeader))
            .all(|node| !node.resizable)
    );
    let id = headers[2].id;
    let action = Action::SetWidth(100.0);
    send(&mut ui, Event::Action { id, action });
    let action = Action::SetWidth(3.0);
    send(&mut ui, Event::Action { id, action });
    assert_eq!(
        ui.component().resized,
        [
            (2, ColumnWidth::Fixed(100.0)),
            (2, ColumnWidth::Fixed(24.0))
        ]
    );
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

fn wheel_x(ui: &mut Ui<Items>, point: Vector2, lines: f32) {
    send(
        ui,
        Event::Wheel {
            point,
            amount: WheelAmount::Lines(lines),
            notches: 0.0,
            axis: Axis::Horizontal,
            ctrl: false,
        },
    );
}

#[test]
fn columns_wider_than_the_table_scroll_the_header_and_rows_together() {
    let mut ui = wide();
    let list = table_list(&ui);
    // The content is as wide as the columns, rounded up to whole pixels, and a horizontal
    // scrollbar under the rows takes space from them. The vertical scrollbar spans only the rows.
    let extent = EXTENT;
    assert_eq!(list.extent_x, extent);
    let viewport = list.viewport;
    assert_eq!(viewport.bottom, 300.0 - theme::SCROLLBAR_WIDTH);
    assert_eq!(viewport.top, list_node(&ui).children[0].bounds.bottom);
    assert_eq!(list.scrollbar().unwrap().track.top, viewport.top);
    assert_eq!(list.scrollbar_x().unwrap().track.top, viewport.bottom);
    let edges = |ui: &Ui<Items>| {
        let head = header_slot(ui, 2).bounds;
        let row = rows(ui)[0].children[3].bounds;
        assert_eq!((head.left, head.right), (row.left, row.right));
        head.left
    };
    let left = edges(&ui);

    // Wheel rotation toward the user scrolls toward the end, as tilting right does.
    let point = Vector2::new(100.0, 150.0);
    wheel_x(&mut ui, point, -1.0);
    present(&mut ui);
    let offset = table_list(&ui).offset_x;
    assert_eq!(offset, theme::SCROLL_LINE as f64);
    assert_eq!(edges(&ui), left - offset as f32);
    assert_eq!(table_list(&ui).offset, 0.0);

    // Scrolling stops at the end of the columns.
    wheel_x(&mut ui, point, -100.0);
    present(&mut ui);
    let max = (extent - 300.0) as f64;
    assert_eq!(table_list(&ui).offset_x, max);
    assert_eq!(header_slot(&ui, 2).bounds.right, 300.0);

    // A table that fits has no horizontal scrollbar and ignores horizontal scrolling.
    ui.queue(ItemsMessage::Resize(0, ColumnWidth::Fill(1.0)));
    ui.update();
    present(&mut ui);
    let list = table_list(&ui);
    assert_eq!((list.offset_x, list.extent_x), (0.0, 300.0));
    assert_eq!(list.viewport.bottom, 300.0);
    assert!(list.scrollbar_x().is_none());
    wheel_x(&mut ui, point, -1.0);
    present(&mut ui);
    assert_eq!(table_list(&ui).offset_x, 0.0);
}

#[test]
fn rows_scrolled_under_the_header_take_no_input() {
    let mut ui = wide();
    wheel_at(&mut ui, Vector2::new(100.0, 150.0), -0.5);
    present(&mut ui);
    let viewport = rows_viewport(&ui);
    assert!(table_list(&ui).offset % 30.0 != 0.0);
    // The first row reaches above the viewport, behind the header's padding, which is not
    // pressable.
    assert!(rows(&ui)[0].bounds.top < viewport.top);
    click_at(&mut ui, Vector2::new(4.0, viewport.top - 2.0));
    assert_eq!(ui.component().selected, None);
    click_at(&mut ui, Vector2::new(4.0, viewport.top + 2.0));
    assert!(ui.component().selected.is_some());
}

#[test]
fn the_horizontal_scrollbar_drags_and_pages() {
    let mut ui = wide();
    let bar = table_list(&ui).scrollbar_x().unwrap();
    let max = bar.max_offset;
    let y = (bar.track.top + bar.track.bottom) / 2.0;

    // The thumb follows the pointer along the track.
    let start = Vector2::new(bar.thumb.left + 4.0, y);
    send(&mut ui, down(start));
    let room = bar.track.width() - bar.thumb.width();
    let dx = room / 2.0;
    send(
        &mut ui,
        Event::PointerMove(Vector2::new(start.x + dx, y + 40.0)),
    );
    send(
        &mut ui,
        Event::PointerUp(Vector2::new(start.x + dx, y + 40.0)),
    );
    present(&mut ui);
    let offset = table_list(&ui).offset_x;
    assert!((offset - max / 2.0).abs() < 1.0, "{offset} {max}");
    assert_eq!(table_list(&ui).offset, 0.0);

    // Pressing the track before the thumb pages toward the start.
    let bar = table_list(&ui).scrollbar_x().unwrap();
    click_at(&mut ui, Vector2::new(bar.track.left + 1.0, y));
    present(&mut ui);
    assert_eq!(table_list(&ui).offset_x, 0.0);
    assert_eq!(ui.component().selected, None);
}

#[test]
fn the_keyboard_scrolls_columns_and_reveals_a_focused_header() {
    let mut ui = wide();
    let top = rows_viewport(&ui).top;
    click_at(&mut ui, Vector2::new(100.0, top + 10.0));
    key(&mut ui, VirtualKey::Right, false);
    key(&mut ui, VirtualKey::Right, false);
    present(&mut ui);
    assert_eq!(table_list(&ui).offset_x, 2.0 * theme::SCROLL_LINE as f64);
    key(&mut ui, VirtualKey::Left, false);
    present(&mut ui);
    assert_eq!(table_list(&ui).offset_x, theme::SCROLL_LINE as f64);
    // Left and Right leave the selection alone, and revealing a row, which spans the content,
    // keeps the columns where they are.
    assert_eq!(ui.component().selected, Some(0));
    key(&mut ui, VirtualKey::Down, false);
    present(&mut ui);
    assert_eq!(ui.component().selected, Some(1));
    assert_eq!(table_list(&ui).offset_x, theme::SCROLL_LINE as f64);

    // Tab reaches the headers before the rows; a header out of view scrolls into it.
    ui.queue(ItemsMessage::Select(0));
    key(&mut ui, VirtualKey::Left, false);
    present(&mut ui);
    assert_eq!(table_list(&ui).offset_x, 0.0);
    key(&mut ui, VirtualKey::Tab, true);
    present(&mut ui);
    let cell = header_cell(&ui, 2).bounds;
    assert!(cell.right <= 300.0 && cell.left >= 0.0, "{cell:?}");
    assert!(table_list(&ui).offset_x > 0.0);

    // A header out of view to the left scrolls back into it.
    let offset = table_list(&ui).offset_x;
    key(&mut ui, VirtualKey::Tab, true);
    key(&mut ui, VirtualKey::Tab, true);
    present(&mut ui);
    let cell = header_cell(&ui, 0).bounds;
    assert!(cell.left >= 0.0 && cell.right <= 300.0, "{cell:?}");
    assert!(table_list(&ui).offset_x < offset);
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

fn press(ui: &mut Ui<Items>, point: Vector2, clicks: u32) {
    let shift = false;
    send(
        ui,
        Event::PointerDown {
            point,
            clicks,
            shift,
            drag_distance: Vector2::new(4.0, 4.0),
        },
    );
    send(ui, Event::PointerUp(point));
}

#[test]
fn a_double_press_opens_the_row_both_presses_hit() {
    let mut ui = items((0..100).collect());
    present(&mut ui);
    let top = rows_viewport(&ui).top;
    let first = Vector2::new(100.0, top + 28.0);
    press(&mut ui, first, 1);
    assert!(ui.component().opened.is_empty());
    press(&mut ui, first, 2);
    assert_eq!(ui.component().selected, Some(0));
    assert_eq!(ui.component().opened, [0]);
    // A third press selects without opening again.
    press(&mut ui, first, 3);
    assert_eq!(ui.component().opened, [0]);

    // A double press across the edge between two rows selects the second and opens neither.
    press(&mut ui, first, 1);
    press(&mut ui, Vector2::new(100.0, top + 32.0), 2);
    assert_eq!(ui.component().selected, Some(1));
    assert_eq!(ui.component().opened, [0]);

    // Rows that change between the presses put another item under the second.
    press(&mut ui, first, 1);
    ui.queue(ItemsMessage::Set((0..100).rev().collect()));
    ui.update();
    present(&mut ui);
    press(&mut ui, first, 2);
    assert_eq!(ui.component().selected, Some(99));
    assert_eq!(ui.component().opened, [0]);

    // A press on the scrollbar in between ends the sequence.
    press(&mut ui, first, 1);
    let thumb = table_list(&ui).scrollbar().unwrap().thumb;
    let center = Vector2::new(
        (thumb.left + thumb.right) / 2.0,
        (thumb.top + thumb.bottom) / 2.0,
    );
    press(&mut ui, center, 1);
    present(&mut ui);
    assert_eq!(table_list(&ui).offset, 0.0);
    press(&mut ui, first, 2);
    assert_eq!(ui.component().opened, [0]);
    press(&mut ui, first, 2);
    assert_eq!(ui.component().opened, [0, 99]);
}

#[test]
fn enter_and_assistive_technology_open_rows() {
    let mut ui = items((0..100).collect());
    present(&mut ui);
    let top = rows_viewport(&ui).top;
    click_at(&mut ui, Vector2::new(100.0, top + 65.0));
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.component().opened, [2]);

    // Without a selected row, Enter opens nothing.
    ui.queue(ItemsMessage::Set((3..100).collect()));
    ui.update();
    present(&mut ui);
    assert_eq!(table_list(&ui).selected, None);
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.component().opened, [2]);

    let row = rows(&ui)[1].id;
    let tree = ui.access(MAIN).unwrap();
    assert!(
        tree.nodes
            .iter()
            .any(|node| node.id == row && node.invokable)
    );
    send(
        &mut ui,
        Event::Action {
            id: row,
            action: Action::Click,
        },
    );
    assert_eq!(ui.component().opened, [2, 4]);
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

/// Builds the rows of its parent's tree list through a child context.
struct RowBuilder;

impl Component for RowBuilder {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        column().into()
    }
}

struct Delegating {
    rows: RowBuilder,
}

impl Component for Delegating {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let columns = table_columns(WIDTHS);
        let row_columns = columns.clone();
        let list = cx
            .list(2, 30.0, move |_, index, cx| {
                let cx = cx.child(|parent: &Self| &parent.rows, |()| ());
                let cells = [label(format!("Row {index}")), label("1"), label("2")];
                row_columns
                    .tree_row(&cx, Callback::new(|_| {}), cells)
                    .into()
            })
            .tree(|depth| TreeItem {
                depth,
                expanded: None,
            });
        table(&columns, list).height(Length::Fill(1.0)).into()
    }
}

#[test]
fn tree_rows_can_be_built_through_a_child_context() {
    let mut ui = new_ui(Delegating { rows: RowBuilder });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.access(MAIN).unwrap();
    let (tree, _) = present(&mut ui).unwrap();
    let levels: Vec<_> = tree
        .nodes
        .iter()
        .filter(|node| matches!(node.role, Some(Role::TableRow(_))))
        .map(|node| node.level)
        .collect();
    assert_eq!(levels, [Some(1), Some(2)]);
}

fn groups(counts: Vec<u64>) -> Ui<Groups> {
    let expanded = vec![false; counts.len()];
    let mut ui = new_ui(Groups {
        counts,
        expanded,
        selected: None,
        expands: Vec::new(),
        widths: WIDTHS,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
}

fn group_rows(ui: &Ui<Groups>) -> &[Node] {
    &ui.root(MAIN).children[1..]
}

fn group_list(ui: &Ui<Groups>) -> &ListState {
    match &ui.root(MAIN).kind {
        NodeKind::List(list) => list,
        _ => panic!(),
    }
}

/// The first cell's indent, chevron, and content.
fn tree_parts(row: &Node) -> (&Node, &Node, &Node) {
    let first = &row_cell(row, 0).children[0];
    (&first.children[0], &first.children[1], &first.children[2])
}

fn center(rect: Rect) -> Vector2 {
    Vector2::new(
        (rect.left + rect.right) / 2.0,
        (rect.top + rect.bottom) / 2.0,
    )
}

fn group_keys(ui: &Ui<Groups>) -> Vec<u64> {
    group_rows(ui)
        .iter()
        .map(|row| row.key.unwrap().0)
        .collect()
}

fn update(ui: &mut Ui<Groups>) {
    ui.update();
    present(ui);
}

#[test]
fn the_chevron_expands_and_collapses_its_row_and_children_are_indented() {
    let mut ui = groups(vec![2, 0, 3]);
    assert_eq!(group_keys(&ui), [0, 1000, 2000]);
    // A group without children keeps the chevron's space, so names line up.
    let names: Vec<_> = group_rows(&ui)
        .iter()
        .map(|row| tree_parts(row).2.bounds.left)
        .collect();
    assert!(names.iter().all(|&left| left == names[0]));
    assert!(tree_parts(&group_rows(&ui)[1]).1.children.is_empty());

    let chevron = center(tree_parts(&group_rows(&ui)[2]).1.bounds);
    move_to(&mut ui, chevron);
    // The row stays hovered over the chevron.
    assert_eq!(
        ui.window(MAIN).input.hovered_row,
        Some((ui.root(MAIN).id, 2))
    );
    click_at(&mut ui, chevron);
    update(&mut ui);
    assert_eq!(ui.component().expands, [(2000, true)]);
    assert_eq!(group_keys(&ui), [0, 1000, 2000, 2001, 2002, 2003]);
    // Clicking the chevron does not select its row.
    assert_eq!(ui.component().selected, None);
    let rows = group_rows(&ui);
    let (group, child) = (tree_parts(&rows[2]).2, tree_parts(&rows[3]).2);
    assert_eq!(child.bounds.left - group.bounds.left, 20.0);
    assert!(tree_parts(&rows[3]).1.children.is_empty());

    let chevron = center(tree_parts(&group_rows(&ui)[2]).1.bounds);
    click_at(&mut ui, chevron);
    update(&mut ui);
    assert_eq!(ui.component().expands, [(2000, true), (2000, false)]);
    assert_eq!(group_keys(&ui), [0, 1000, 2000]);
}

#[test]
fn right_and_left_expand_collapse_and_move_between_parent_and_child() {
    let mut ui = groups(vec![2, 0, 100]);
    let point = Vector2::new(150.0, rows_top(&ui) + 15.0);
    click_at(&mut ui, point);
    update(&mut ui);
    assert_eq!(ui.component().selected, Some(0));

    // Right expands a collapsed row, then selects its first child.
    key(&mut ui, VirtualKey::Right, false);
    update(&mut ui);
    assert_eq!(ui.component().expands, [(0, true)]);
    assert_eq!(ui.component().selected, Some(0));
    key(&mut ui, VirtualKey::Right, false);
    update(&mut ui);
    assert_eq!(ui.component().selected, Some(1));
    // A row without children ignores Right, and doesn't scroll the columns.
    key(&mut ui, VirtualKey::Right, false);
    update(&mut ui);
    assert_eq!(ui.component().selected, Some(1));
    assert_eq!(group_list(&ui).offset_x, 0.0);

    // Left selects the parent, then collapses it.
    key(&mut ui, VirtualKey::Left, false);
    update(&mut ui);
    assert_eq!(ui.component().selected, Some(0));
    key(&mut ui, VirtualKey::Left, false);
    update(&mut ui);
    assert_eq!(ui.component().expands, [(0, true), (0, false)]);
    key(&mut ui, VirtualKey::Left, false);
    update(&mut ui);
    assert_eq!(ui.component().expands, [(0, true), (0, false)]);
    assert_eq!(ui.component().selected, Some(0));

    // A group with no children can't expand.
    key(&mut ui, VirtualKey::Down, false);
    update(&mut ui);
    assert_eq!(ui.component().selected, Some(1000));
    key(&mut ui, VirtualKey::Right, false);
    update(&mut ui);
    assert_eq!(ui.component().expands.len(), 2);

    // Left from the last of many children selects a parent whose row isn't built, and scrolls
    // to it.
    key(&mut ui, VirtualKey::Down, false);
    key(&mut ui, VirtualKey::Right, false);
    update(&mut ui);
    key(&mut ui, VirtualKey::End, false);
    update(&mut ui);
    assert_eq!(ui.component().selected, Some(2100));
    assert!(!group_keys(&ui).contains(&2000));
    key(&mut ui, VirtualKey::Left, false);
    update(&mut ui);
    assert_eq!(ui.component().selected, Some(2000));
    assert!(group_keys(&ui).contains(&2000));
}

fn rows_top(ui: &Ui<Groups>) -> f32 {
    group_list(ui).viewport.top
}

fn move_to(ui: &mut Ui<Groups>, point: Vector2) {
    send(ui, Event::PointerMove(point));
}

#[test]
fn assistive_technology_sees_levels_and_expands_rows() {
    let mut ui = groups(vec![2, 0]);
    ui.queue(GroupsMessage::Expand(0, true));
    update(&mut ui);
    let tree = ui.access(MAIN).unwrap();
    let rows: Vec<_> = group_rows(&ui)
        .iter()
        .map(|row| tree.get(row.id).unwrap())
        .collect();
    let states: Vec<_> = rows.iter().map(|row| (row.level, row.expanded)).collect();
    assert_eq!(
        states,
        [
            (Some(1), Some(true)),
            (Some(2), None),
            (Some(2), None),
            (Some(1), None)
        ]
    );
    let (group, child) = (rows[0].id, rows[1].id);
    for (id, open) in [(group, true), (child, true), (group, false)] {
        send(
            &mut ui,
            Event::Action {
                id,
                action: Action::Expand(open),
            },
        );
    }
    update(&mut ui);
    // Expanding an expanded row and a row without children ask for nothing.
    assert_eq!(ui.component().expands, [(0, true), (0, false)]);
    assert_eq!(group_keys(&ui), [0, 1000]);
}

#[test]
fn fitting_a_tree_column_includes_the_indent_and_chevron() {
    let mut ui = groups(vec![3, 0]);
    let chevron = center(tree_parts(&group_rows(&ui)[0]).1.bounds);
    click_at(&mut ui, chevron);
    update(&mut ui);
    assert_eq!(group_keys(&ui), [0, 1, 2, 3, 1000]);

    let header = &ui.root(MAIN).children[0].children[0].children[1];
    let cell = header.children[0].bounds;
    let grip = Vector2::new(cell.right + 3.0, center(header.bounds).y);
    let shift = false;
    for clicks in [1, 2] {
        let point = grip;
        send(
            &mut ui,
            Event::PointerDown {
                point,
                clicks,
                shift,
                drag_distance: Vector2::new(4.0, 4.0),
            },
        );
        send(&mut ui, Event::PointerUp(point));
    }
    update(&mut ui);
    // Each name ends within its cell, untrimmed, and the deepest one ends at its edge.
    let mut furthest = 0.0f32;
    for row in group_rows(&ui) {
        let (cell, name) = (row_cell(row, 0).bounds, tree_parts(row).2);
        assert!(name.bounds.width() >= natural(name));
        assert!(name.bounds.right <= cell.right);
        furthest = furthest.max(name.bounds.right - cell.right);
    }
    assert_eq!(furthest, 0.0);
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
    let mut ui = new_ui(Mixed);
    ui.resize(MAIN, Vector2::new(300.0, 200.0));
    present(&mut ui);
    let tree = ui.access(MAIN).unwrap();
    let cells: Vec<_> = tree
        .nodes
        .iter()
        .filter(|node| node.role == Some(Role::Cell))
        .collect();
    assert_eq!(cells.len(), 2);
    assert_eq!(cells[0].name, "Report");
    assert!(cells[0].children.is_empty());
    let [button] = cells[1].children[..] else {
        panic!()
    };
    assert_eq!(tree.nodes[button].role, Some(Role::Button));
    assert_eq!(tree.nodes[button].name, "Open");
}
