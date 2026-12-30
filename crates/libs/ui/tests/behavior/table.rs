use super::*;
use std::rc::Rc;

/// A table of items in the order given, with the selection held by item.
struct Items {
    items: Rc<[u64]>,
    selected: Option<u64>,
    move_on_reselect: bool,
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
    MoveOnReselect,
    Select(u64),
    Open(u64),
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
            ItemsMessage::MoveOnReselect => self.move_on_reselect = true,
            ItemsMessage::Select(item) => {
                if self.move_on_reselect && self.selected == Some(item) {
                    let index = self.items.iter().position(|&id| id == item).unwrap();
                    Rc::make_mut(&mut self.items).swap(0, index);
                }
                self.selected = Some(item);
            }
            ItemsMessage::Open(item) => self.opened.push(item),
            ItemsMessage::Set(items) => self.items = items.into(),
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
        let message = |make: fn(u64) -> ItemsMessage| {
            let items = Rc::clone(&self.items);
            cx.callback(move |index: usize| make(items[index]))
        };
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
            .on_select(message(ItemsMessage::Select))
            .on_invoke(message(ItemsMessage::Open));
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
        items: items.into(),
        selected: None,
        move_on_reselect: false,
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

/// The runs of drawn columns in `area` on a screen of `scale` device pixels per DIP: columns
/// with a pixel that differs from the area's top left, split where 6 DIPs or more are blank,
/// which is wider than a space. Each run is its left and right edge in DIPs.
fn ink_runs<C: Component>(harness: &Harness<C>, area: Rect, scale: f32) -> Vec<(f32, f32)> {
    let screenshot = harness.screenshot();
    let (width, height) = (screenshot.width(), screenshot.height());
    let left = (area.left * scale).ceil() as u32;
    let top = (area.top * scale).ceil() as u32;
    let right = ((area.right * scale).floor() as u32).min(width);
    let bottom = ((area.bottom * scale).floor() as u32).min(height);
    let blank = (6.0 * scale).ceil() as u32;
    let background = screenshot.pixel(left, top);
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for x in left..right {
        if (top..bottom).any(|y| screenshot.pixel(x, y) != background) {
            match runs.last_mut() {
                Some((_, end)) if x - *end < blank => *end = x + 1,
                _ => runs.push((x, x + 1)),
            }
        }
    }
    runs.iter()
        .map(|&(left, right)| (left as f32 / scale, right as f32 / scale))
        .collect()
}

/// The left and right edges of everything drawn in `area`, as [`ink_runs`] finds it.
fn ink<C: Component>(harness: &Harness<C>, area: Rect, scale: f32) -> Option<(f32, f32)> {
    let runs = ink_runs(harness, area, scale);
    Some((runs.first()?.0, runs.last()?.1))
}

/// Whether two drawn edges in DIPs are within a device pixel, which glyphs placed at different
/// fractions of a pixel can differ by.
fn same_ink(a: f32, b: f32, scale: f32) -> bool {
    (a - b).abs() <= 1.0 / scale + 1e-3
}

/// How a label draws its text with room for all of it: its width, and the left and right edges
/// of what it draws, from its own left edge.
#[derive(Clone, Copy, Debug)]
struct Natural {
    width: f32,
    left: f32,
    right: f32,
}

impl Natural {
    /// Where a label that ends at `edge` stops drawing.
    fn ink_end(&self, edge: f32) -> f32 {
        edge - (self.width - self.right)
    }

    /// Whether `ink` is this label's text, drawn whole, by a label that ends at `edge`.
    fn ends_at(&self, ink: (f32, f32), edge: f32, scale: f32) -> bool {
        self.whole(ink, scale) && same_ink(ink.1, self.ink_end(edge), scale)
    }

    /// Whether `ink` is as wide as this label's text, drawn whole.
    fn whole(&self, ink: (f32, f32), scale: f32) -> bool {
        same_ink(ink.1 - ink.0, self.right - self.left, scale)
    }
}

/// How labels draw `texts` with room for all their text, at `scale`, in the caption size headers
/// use if `caption`.
fn natural(texts: &[String], caption: bool, scale: f32) -> Vec<Natural> {
    let labels = texts.to_vec();
    let harness = built(move || {
        column()
            .align(Align::Start)
            .children(labels.iter().map(|text| {
                let label = label(text.clone());
                if caption {
                    label.size(Metric::CaptionFontSize)
                } else {
                    label
                }
            }))
            .into()
    })
    .size(300.0, 1000.0)
    .scale(scale);
    texts
        .iter()
        .map(|text| {
            let bounds = harness.find(Query::name(text)).bounds();
            let (left, right) = ink(&harness, bounds, scale).unwrap();
            Natural {
                width: bounds.width(),
                left: left - bounds.left,
                right: right - bounds.left,
            }
        })
        .collect()
}

/// Whether two positions in DIPs are the same device pixel, allowing for rounding in the
/// conversion.
fn same_pixel(a: f32, b: f32, scale: f32) -> bool {
    ((a - b) * scale).abs() < 1e-3
}

/// Presses and releases the primary button at a point, as press `clicks` of a sequence.
fn press<C: Component>(harness: &mut Harness<C>, point: Vector2, clicks: u32) {
    harness.pointer(Pointer::Down(point, clicks));
    harness.pointer(Pointer::Up(point));
}

/// A point in the gap after a column's header, which resizes the column. It is off the middle,
/// so a resize that assumed where the gap was pressed would jump.
fn grip<C: Component>(harness: &Harness<C>, column: usize) -> Vector2 {
    let header = headers(harness)[column].bounds();
    Vector2::new(header.right + 3.0, (header.top + header.bottom) / 2.0)
}

fn center(rect: Rect) -> Vector2 {
    Vector2::new(
        (rect.left + rect.right) / 2.0,
        (rect.top + rect.bottom) / 2.0,
    )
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
            // Right-aligned columns end their text at the column edge, clear of the scrollbar.
            let texts: Vec<_> = cells[1..]
                .iter()
                .map(|cell| cell.name().to_string())
                .collect();
            for (cell, natural) in cells[1..].iter().zip(natural(&texts, false, scale)) {
                let edge = cell.bounds().right - GAP;
                assert!(edge <= 300.0 - SCROLLBAR);
                // The text, short of the scrollbar, which the last cell's gap runs under.
                let area = Rect {
                    right: cell.bounds().right.min(300.0 - SCROLLBAR),
                    ..cell.bounds()
                };
                let ink = ink(&harness, area, scale).unwrap();
                assert!(natural.ends_at(ink, edge, scale), "{scale} {ink:?} {edge}");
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
fn shrinking_a_table_keeps_the_focused_header_in_view() {
    let mut ui = items((0..100).collect());
    ui.send(ItemsMessage::Resize(0, ColumnWidth::Fixed(300.0)));
    ui.click(row_of(0));
    ui.key(Shortcut::new(VirtualKey::Tab).shift());
    assert_eq!(focused(&ui), "Value");
    let before = ui.focused().unwrap().bounds();
    assert!(before.left >= 0.0 && before.right <= 300.0 && before.right > 200.0);
    ui = ui.size(200.0, 300.0);
    assert_eq!(focused(&ui), "Value");
    let after = ui.focused().unwrap().bounds();
    assert!(after.left >= 0.0 && after.right <= 200.0, "{after:?}");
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

/// The runs drawn in the header of a column, with the pointer away from it.
fn header_ink(harness: &mut Harness<Items>, column: usize) -> Vec<(f32, f32)> {
    harness.pointer(Pointer::Leave);
    let header = headers(harness)[column].bounds();
    ink_runs(harness, header, 1.0)
}

#[test]
fn sorted_headers_place_the_chevron_without_moving_their_text() {
    let mut harness = items((0..20).collect());
    let unsorted: Vec<_> = (0..3)
        .map(|column| header_ink(&mut harness, column))
        .collect();
    assert!(unsorted.iter().all(|runs| runs.len() == 1), "{unsorted:?}");
    harness.click(&headers(&harness)[1]);
    harness.click(&headers(&harness)[1]);
    assert_eq!(harness.component().sort, Some((1, SortOrder::Ascending)));

    // The chevron sits on the inner side, so the text still ends at the column edge the cells
    // end at.
    let header = headers(&harness)[1].bounds();
    let runs = header_ink(&mut harness, 1);
    let [chevron, text] = runs[..] else {
        panic!("{runs:?}")
    };
    assert_eq!(text, unsorted[1][0]);
    let id = natural(&["Id".into()], true, 1.0)[0];
    assert!(id.ends_at(text, header.right, 1.0), "{text:?}");
    assert!(chevron.1 <= text.0);
    let row = &table_rows(&harness)[0];
    let cell = cells(&harness, row)[1].bounds();
    let ink = ink(&harness, cell, 1.0).unwrap();
    let digit = natural(&["0".into()], false, 1.0)[0];
    assert!(digit.ends_at(ink, header.right, 1.0), "{ink:?}");

    harness.click(&headers(&harness)[0]);
    assert_eq!(harness.component().sort, Some((0, SortOrder::Descending)));
    let runs = header_ink(&mut harness, 0);
    let [text, chevron] = runs[..] else {
        panic!("{runs:?}")
    };
    assert_eq!(text, unsorted[0][0]);
    assert!(text.1 <= chevron.0);
    assert_eq!(header_ink(&mut harness, 1), unsorted[1]);

    // A narrow column trims its text rather than pushing the chevron past the column edge,
    // which the area up to the divider in the gap after it would show.
    harness = harness.size(200.0, 300.0);
    harness.pointer(Pointer::Leave);
    let header = headers(&harness)[0].bounds();
    assert!(header.width() < 30.0);
    let area = Rect {
        right: header.right + GAP / 2.0 - 1.0,
        ..header
    };
    let runs = ink_runs(&harness, area, 1.0);
    let [text, chevron] = runs[..] else {
        panic!("{runs:?}")
    };
    assert!(text.0 >= header.left && text.1 <= chevron.0);
    assert!(chevron.1 <= header.right);
}

/// Drags the gap after a column's header by whole device pixels, as pointer positions arrive,
/// checking that the column's edge in the header and the rows follows the pointer.
fn drag_edge(harness: &mut Harness<Items>, column: usize, scale: f32) {
    let edge = headers(harness)[column].bounds().right;
    let start = grip(harness, column);
    let reported = harness.component().resized.len();
    harness.pointer(Pointer::Down(start, 1));
    // Pressing reports nothing, so the column does not jump.
    assert_eq!(harness.component().resized.len(), reported);
    let mut point = start;
    for pixels in [8.0, 40.0, -30.0] {
        let dx = pixels / scale;
        point = Vector2::new(start.x + dx, start.y + 50.0);
        harness.pointer(Pointer::Move(point));
        let header = headers(harness)[column].bounds();
        assert!(
            same_pixel(header.right, edge + dx, scale),
            "{scale} {column} {pixels}"
        );
        let cell = cells(harness, &table_rows(harness)[0])[column].bounds();
        assert!((cell.right - (header.right + GAP)).abs() < 0.01);
        // Right-aligned text follows the edge in the rows.
        if column > 0 {
            let area = Rect {
                right: cell.right.min(300.0 - SCROLLBAR),
                ..cell
            };
            let ink = ink(harness, area, scale).unwrap();
            let text = cells(harness, &table_rows(harness)[0])[column]
                .name()
                .to_string();
            let natural = natural(&[text], false, scale)[0];
            assert!(
                natural.ends_at(ink, header.right, scale),
                "{scale} {column} {pixels}"
            );
        }
    }
    harness.pointer(Pointer::Up(point));
    let (resized, width) = *harness.component().resized.last().unwrap();
    assert_eq!(
        (resized, width),
        (column, harness.component().widths[column])
    );
    assert!(matches!(width, ColumnWidth::Fixed(_)));
    let right = headers(harness)[column].bounds().right;
    assert!(same_pixel(right, point.x - start.x + edge, scale));
}

#[test]
fn dragging_the_gap_after_a_header_moves_the_column_edge_with_the_pointer() {
    for scale in [1.0, 1.25, 1.5, 1.75] {
        let mut harness = items((0..20).collect()).scale(scale);
        // The filling name column becomes fixed, so the columns after it follow too.
        drag_edge(&mut harness, 0, scale);
        drag_edge(&mut harness, 1, scale);
        drag_edge(&mut harness, 2, scale);
        // Dragging is not a click: the order is unchanged.
        assert_eq!(harness.component().sort, None);
    }
}

#[test]
fn a_resized_column_keeps_a_minimum_width_and_a_canceled_drag_keeps_the_last_width() {
    let mut harness = items((0..20).collect());
    let start = grip(&harness, 2);
    harness.pointer(Pointer::Down(start, 1));
    harness.pointer(Pointer::Move(Vector2::new(start.x - 200.0, start.y)));
    assert_eq!(harness.component().widths[2], ColumnWidth::Fixed(24.0));
    assert_eq!(headers(&harness)[2].bounds().width(), 24.0);
    harness.pointer(Pointer::Cancel);
    harness.pointer(Pointer::Move(start));
    assert_eq!(harness.component().resized.len(), 1);
    assert_eq!(harness.component().widths[2], ColumnWidth::Fixed(24.0));
}

#[test]
fn a_double_press_on_the_gap_fits_the_column_to_its_widest_built_cell() {
    for scale in [1.0, 1.25, 1.5] {
        // The last item is wider than any other but is not built until scrolled to.
        let mut list: Vec<u64> = (0..40).collect();
        list.push(123_456_789_012);
        let mut harness = items(list).scale(scale);
        assert!(!drawn(&harness).contains(&123_456_789_012));
        let names: Vec<_> = drawn(&harness)
            .iter()
            .map(|item| format!("Item {item}"))
            .collect();
        let natural_names = natural(&names, false, scale);
        let widest = natural_names.iter().map(|n| n.width).fold(0.0, f32::max);
        let headers_natural = natural(&["Name".into(), "Value".into()], true, scale);
        let (name, value) = (headers_natural[0].width, headers_natural[1].width);
        assert!(widest > name, "{scale}");

        // The first press of a double press is a drag that leaves the width as it is.
        let grip_0 = grip(&harness, 0);
        press(&mut harness, grip_0, 1);
        press(&mut harness, grip_0, 2);
        // The release after the double press does not undo the fit.
        assert_eq!(harness.component().resized.len(), 2, "{scale}");
        let ColumnWidth::Fixed(width) = harness.component().widths[0] else {
            panic!()
        };
        assert!(same_pixel(width, widest, scale), "{scale}");
        assert!(same_pixel(
            headers(&harness)[0].bounds().width(),
            widest,
            scale
        ));
        // Each name is drawn whole.
        harness.pointer(Pointer::Leave);
        for row in table_rows(&harness) {
            let cell = cells(&harness, &row)[0].bounds();
            assert!(same_pixel(cell.width() - GAP, widest, scale));
            let ink = ink(&harness, cell, scale).unwrap();
            let index = names
                .iter()
                .position(|name| *name == cells(&harness, &row)[0].name());
            let natural = natural_names[index.unwrap()];
            assert!(natural.whole(ink, scale), "{scale} {}", row.name());
        }

        // A header wider than its cells sets the width, which narrows the column.
        let grip_2 = grip(&harness, 2);
        press(&mut harness, grip_2, 2);
        let ColumnWidth::Fixed(width) = harness.component().widths[2] else {
            panic!()
        };
        assert!(same_pixel(width, value, scale), "{scale}");
        assert!(value < 77.5);
        assert!(same_pixel(
            headers(&harness)[2].bounds().width(),
            value,
            scale
        ));
    }
}

#[test]
fn the_resize_gap_shows_its_cursor_and_leaves_focus_alone() {
    let mut harness = items((0..20).collect());
    let header = headers(&harness)[1].bounds();
    let gap = grip(&harness, 1);
    harness.pointer(Pointer::Move(Vector2::new(
        (header.left + header.right) / 2.0,
        header.top + 10.0,
    )));
    assert_eq!(harness.cursor(), Some(Cursor::Arrow));
    harness.pointer(Pointer::Move(gap));
    assert_eq!(harness.cursor(), Some(Cursor::ResizeHorizontal));

    // Focus stays where the press on a row put it while resizing, and the cursor follows the drag
    // over the rows.
    let row = center(table_rows(&harness)[0].bounds());
    press(&mut harness, row, 1);
    let focused = harness.focused().unwrap();
    harness.pointer(Pointer::Down(gap, 1));
    harness.pointer(Pointer::Move(row));
    assert_eq!(harness.cursor(), Some(Cursor::ResizeHorizontal));
    harness.pointer(Pointer::Up(row));
    let after = harness.focused().unwrap();
    assert_eq!(
        (after.role(), after.name()),
        (focused.role(), focused.name())
    );
    assert_eq!(harness.cursor(), Some(Cursor::Arrow));
}

#[test]
fn headers_resize_only_with_a_handler() {
    let harness = items_with((0..20).collect(), false, false);
    let resizable = Query::matching("a resizable element", Found::is_resizable);
    assert!(harness.try_find(resizable).is_none());
}

#[test]
fn assistive_technology_resizes_columns() {
    let mut harness = items((0..20).collect());
    let resizable = harness.find_all(&Query::matching("a resizable element", Found::is_resizable));
    assert_eq!(resizable.len(), 3);
    assert!(
        resizable
            .iter()
            .all(|found| found.role() == Some(Role::ColumnHeader))
    );
    let header = &headers(&harness)[2];
    harness.set_width(header, 100.0);
    harness.set_width(header, 3.0);
    assert_eq!(
        harness.component().resized,
        [
            (2, ColumnWidth::Fixed(100.0)),
            (2, ColumnWidth::Fixed(24.0))
        ]
    );
}

/// The width of the columns of [`wide`]: the padding, then each column and its gap, rounded up
/// to whole pixels.
const EXTENT: f32 = (12.0 + 312.0 + 73.0 + 89.5f32).ceil();

/// A table whose columns are wider than the window, so it scrolls horizontally.
fn wide() -> Harness<Items> {
    let mut harness = items((0..100).collect());
    harness.send(ItemsMessage::Resize(0, ColumnWidth::Fixed(300.0)));
    harness
}

fn wheel_x<C: Component>(harness: &mut Harness<C>, lines: f32) {
    harness.pointer(Pointer::Wheel {
        at: Vector2::new(100.0, 150.0),
        amount: WheelAmount::Lines(lines),
        horizontal: true,
    });
}

/// The bottom of the last built row once the rows have scrolled to their end, which is the
/// bottom of their viewport.
fn rows_bottom(harness: &mut Harness<Items>) -> f32 {
    harness.wheel(row_of(drawn(harness)[0]), -1000.0);
    table_rows(harness).last().unwrap().bounds().bottom
}

#[test]
fn columns_wider_than_the_table_scroll_the_header_and_rows_together() {
    let mut harness = wide();
    let start = headers(&harness)[0].bounds().left;
    let edges = |harness: &Harness<Items>| {
        let header = headers(harness)[2].bounds();
        let cell = cells(harness, &table_rows(harness)[0])[2].bounds();
        assert_eq!(header.left, cell.left);
        assert!((cell.right - (header.right + GAP)).abs() < 0.01);
        header.left
    };
    let left = edges(&harness);

    // Wheel rotation toward the user scrolls toward the end, as tilting right does.
    wheel_x(&mut harness, -1.0);
    assert_eq!(offset_x(&harness, start), 16.0);
    assert_eq!(edges(&harness), left - 16.0);
    assert_eq!(offset(&harness), 0.0);

    // Scrolling stops at the end of the columns, which are as wide as their content.
    wheel_x(&mut harness, -100.0);
    assert_eq!(offset_x(&harness, start), EXTENT - 300.0);
    assert_eq!(headers(&harness)[2].bounds().right + GAP, 300.0);

    // The vertical scrollbar spans only the rows: its thumb starts at their top, so a press
    // there takes neither a page nor a row.
    let top = rows_top(&harness);
    press(
        &mut harness,
        Vector2::new(300.0 - SCROLLBAR / 2.0, top + 1.0),
        1,
    );
    assert_eq!(offset(&harness), 0.0);
    assert_eq!(harness.component().selected, None);
    // A horizontal scrollbar under the rows takes space from them.
    assert_eq!(rows_bottom(&mut harness), 300.0 - SCROLLBAR);

    // A table that fits has no horizontal scrollbar and ignores horizontal scrolling.
    harness.send(ItemsMessage::Resize(0, ColumnWidth::Fill(1.0)));
    assert_eq!(offset_x(&harness, start), 0.0);
    assert_eq!(rows_bottom(&mut harness), 300.0);
    wheel_x(&mut harness, -1.0);
    assert_eq!(offset_x(&harness, start), 0.0);
}

#[test]
fn a_fill_column_narrowed_by_fixed_columns_keeps_its_minimum_width_and_gap() {
    let mut harness = items((0..3).collect());
    harness.send(ItemsMessage::Resize(1, ColumnWidth::Fixed(400.0)));
    let headers = headers(&harness);
    assert_eq!(headers[0].bounds().width(), 24.0);
    assert_eq!(headers[1].bounds().left - headers[0].bounds().right, GAP);
}

#[test]
fn rows_scrolled_under_the_header_take_no_input() {
    let mut harness = wide();
    harness.pointer(Pointer::Wheel {
        at: Vector2::new(100.0, 150.0),
        amount: WheelAmount::Lines(-0.5),
        horizontal: false,
    });
    let top = rows_top(&harness);
    assert!(offset(&harness) % 30.0 != 0.0);
    // The first row reaches above the viewport, behind the header's padding, which is not
    // pressable.
    assert!(table_rows(&harness)[0].bounds().top < top);
    press(&mut harness, Vector2::new(4.0, top - 2.0), 1);
    assert_eq!(harness.component().selected, None);
    press(&mut harness, Vector2::new(4.0, top + 2.0), 1);
    assert!(harness.component().selected.is_some());
}

#[test]
fn the_horizontal_scrollbar_drags_and_pages() {
    let mut harness = wide();
    let start = headers(&harness)[0].bounds().left;
    // The track spans the window under the rows, and the thumb is as long as the window is
    // wide relative to the columns.
    let y = 300.0 - SCROLLBAR / 2.0;
    let max = EXTENT - 300.0;
    let room = 300.0 - 300.0 * 300.0 / EXTENT;

    // The thumb follows the pointer along the track.
    let from = Vector2::new(4.0, y);
    let to = Vector2::new(4.0 + room / 2.0, y + 40.0);
    harness.pointer(Pointer::Down(from, 1));
    harness.pointer(Pointer::Move(to));
    harness.pointer(Pointer::Up(to));
    let offset_x = offset_x(&harness, start);
    assert!((offset_x - max / 2.0).abs() < 1.0, "{offset_x} {max}");
    assert_eq!(offset(&harness), 0.0);

    // Pressing the track before the thumb pages toward the start.
    press(&mut harness, Vector2::new(1.0, y), 1);
    assert_eq!(self::offset_x(&harness, start), 0.0);
    assert_eq!(harness.component().selected, None);
}

#[test]
fn reselecting_a_row_moves_it_without_opening_its_replacement() {
    let mut harness = items(vec![101, 202]);
    harness.send(ItemsMessage::MoveOnReselect);
    harness.double_click(table_rows(&harness).remove(1));
    assert_eq!(&*harness.component().items, &[202, 101]);
    assert_eq!(harness.component().opened, [202]);
}

#[test]
fn a_double_press_opens_the_row_both_presses_hit() {
    let mut harness = items((0..100).collect());
    let top = rows_top(&harness);
    let first = Vector2::new(100.0, top + 28.0);
    press(&mut harness, first, 1);
    assert!(harness.component().opened.is_empty());
    press(&mut harness, first, 2);
    assert_eq!(harness.component().selected, Some(0));
    assert_eq!(harness.component().opened, [0]);
    // A third press selects without opening again.
    press(&mut harness, first, 3);
    assert_eq!(harness.component().opened, [0]);

    // A double press across the edge between two rows selects the second and opens neither.
    press(&mut harness, first, 1);
    press(&mut harness, Vector2::new(100.0, top + 32.0), 2);
    assert_eq!(harness.component().selected, Some(1));
    assert_eq!(harness.component().opened, [0]);

    // Rows that change between the presses put another item under the second.
    press(&mut harness, first, 1);
    harness.send(ItemsMessage::Set((0..100).rev().collect()));
    press(&mut harness, first, 2);
    assert_eq!(harness.component().selected, Some(99));
    assert_eq!(harness.component().opened, [0]);

    // A press on the scrollbar thumb, at the top of the track, in between ends the sequence.
    press(&mut harness, first, 1);
    press(
        &mut harness,
        Vector2::new(300.0 - SCROLLBAR / 2.0, top + 12.0),
        1,
    );
    assert_eq!(offset(&harness), 0.0);
    press(&mut harness, first, 2);
    assert_eq!(harness.component().opened, [0]);
    press(&mut harness, first, 2);
    assert_eq!(harness.component().opened, [0, 99]);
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

/// The first cell of a tree row: its indent, chevron, and name.
fn first_cell(harness: &Harness<Groups>, row: &Found) -> Rect {
    cells(harness, row)[0].bounds()
}

/// The center of the chevron of a group's row.
fn chevron(harness: &Harness<Groups>, row: &Found) -> Vector2 {
    let cell = first_cell(harness, row);
    Vector2::new(cell.left + 10.0, (cell.top + cell.bottom) / 2.0)
}

/// The runs drawn in the first cell of each row, with the pointer away from them.
fn first_cell_ink(harness: &mut Harness<Groups>) -> Vec<Vec<(f32, f32)>> {
    harness.pointer(Pointer::Leave);
    table_rows(harness)
        .iter()
        .map(|row| ink_runs(harness, first_cell(harness, row), 1.0))
        .collect()
}

#[test]
fn the_chevron_expands_and_collapses_its_row_and_children_are_indented() {
    let mut harness = groups(vec![2, 0, 3]);
    assert_eq!(group_keys(&harness), [0, 1000, 2000]);
    // A group without children draws no chevron but keeps its space, so names line up.
    let ink = first_cell_ink(&mut harness);
    let counts: Vec<_> = ink.iter().map(Vec::len).collect();
    assert_eq!(counts, [2, 1, 2]);
    let names: Vec<_> = ink.iter().map(|runs| runs.last().unwrap().0).collect();
    assert!(names.iter().all(|&left| left == names[0]), "{names:?}");

    // The row stays hovered over the chevron: its background is the one the pointer over the
    // rest of the row gives it.
    let row = harness.find(group(2));
    let point = chevron(&harness, &row);
    let cell = cells(&harness, &row)[2].bounds();
    let background = Vector2::new(cell.left + 2.0, point.y);
    let pixel = |harness: &Harness<Groups>| {
        let screenshot = harness.screenshot();
        screenshot.pixel(background.x as u32, background.y as u32)
    };
    let rest = pixel(&harness);
    harness.pointer(Pointer::Move(background));
    let hovered = pixel(&harness);
    assert_ne!(hovered, rest);
    harness.pointer(Pointer::Move(point));
    assert_eq!(pixel(&harness), hovered);

    press(&mut harness, point, 1);
    assert_eq!(harness.component().expands, [(2000, true)]);
    assert_eq!(group_keys(&harness), [0, 1000, 2000, 2001, 2002, 2003]);
    // Clicking the chevron does not select its row.
    assert_eq!(harness.component().selected, None);
    let ink = first_cell_ink(&mut harness);
    let (group, child) = (ink[2].last().unwrap(), &ink[3]);
    assert_eq!(child.len(), 1);
    assert_eq!(child[0].0 - group.0, 20.0);

    press(&mut harness, point, 1);
    assert_eq!(harness.component().expands, [(2000, true), (2000, false)]);
    assert_eq!(group_keys(&harness), [0, 1000, 2000]);
}

#[test]
fn assistive_technology_sees_levels_and_expands_rows() {
    let mut harness = groups(vec![2, 0]);
    harness.send(GroupsMessage::Expand(0, true));
    let rows = table_rows(&harness);
    let states: Vec<_> = rows
        .iter()
        .map(|row| (row.level(), row.expanded()))
        .collect();
    assert_eq!(
        states,
        [
            (Some(1), Some(true)),
            (Some(2), None),
            (Some(2), None),
            (Some(1), None)
        ]
    );
    let (group, child) = (&rows[0], &rows[1]);
    harness.expand(group, true);
    harness.expand(child, true);
    harness.expand(group, false);
    // Expanding an expanded row and a row without children ask for nothing.
    assert_eq!(harness.component().expands, [(0, true), (0, false)]);
    assert_eq!(group_keys(&harness), [0, 1000]);
}

#[test]
fn narrowing_a_tree_column_keeps_indented_content_out_of_the_next_cell() {
    let mut ui = groups(vec![1]);
    ui.send(GroupsMessage::Expand(0, true));
    let second = |ui: &Harness<Groups>| {
        let cell = cells(ui, &table_rows(ui)[1])[1].bounds();
        ink_runs(ui, cell, 1.0)
            .into_iter()
            .map(|(start, end)| (start - cell.left, end - cell.left))
            .collect::<Vec<_>>()
    };
    let header = &headers(&ui)[0];
    ui.set_width(header, 160.0);
    let wide = second(&ui);
    ui.set_width(header, 24.0);
    assert_eq!(second(&ui), wide);
}

#[test]
fn fitting_a_tree_column_includes_the_indent_and_chevron() {
    let mut harness = groups(vec![3, 0]);
    let point = chevron(&harness, &harness.find(group(0)));
    press(&mut harness, point, 1);
    assert_eq!(group_keys(&harness), [0, 1, 2, 3, 1000]);

    let grip = grip(&harness, 0);
    press(&mut harness, grip, 1);
    press(&mut harness, grip, 2);
    // Each name ends within its column, drawn whole, and the deepest one ends at its edge.
    let names: Vec<_> = table_rows(&harness)
        .iter()
        .map(|row| cells(&harness, row)[0].name().to_string())
        .collect();
    let natural = natural(&names, false, 1.0);
    let edge = headers(&harness)[0].bounds().right;
    let ink = first_cell_ink(&mut harness);
    let mut furthest = f32::MIN;
    for (runs, natural) in ink.iter().zip(&natural) {
        let name = *runs.last().unwrap();
        assert!(natural.whole(name, 1.0), "{runs:?} {natural:?}");
        // Where the name's label ends, from where its text does.
        let end = name.1 + natural.width - natural.right;
        assert!(end <= edge + 1.0, "{end} {edge}");
        furthest = furthest.max(end);
    }
    assert!(same_ink(furthest, edge, 1.0), "{furthest} {edge}");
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
                row_columns.tree_row(&cx, cells).into()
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
    let harness = Harness::new(Delegating { rows: RowBuilder }).size(300.0, 300.0);
    let levels: Vec<_> = table_rows(&harness).iter().map(Found::level).collect();
    assert_eq!(levels, [Some(1), Some(2)]);
}
