use super::*;
use std::rc::Rc;

/// Space between the table's left edge and its first cell.
const PADDING: f32 = 12.0;
/// Space after each cell. The header uses it as the handle for resizing the column, and after the
/// last column it matches the width of the list's scrollbar, which is drawn over the right edge
/// of the rows.
const GAP: f32 = 12.0;
/// The narrowest width a column can be resized to.
const MIN_WIDTH: f32 = 24.0;
/// How far each level of a tree is indented, and the width of the chevron that expands a row.
const INDENT: f32 = 20.0;

/// A column of a [`table`]: its header, width, and the placement of its cells. Created with
/// [`table_column`].
#[derive(Clone, Debug)]
pub struct TableColumn {
    header: String,
    width: ColumnWidth,
    align: Align,
}

/// The width of a [`TableColumn`]. Columns are not sized to their content, since every row must
/// share the column's edges; to fit a column to its content, double-press the divider after its
/// header (see [`Table::on_resize`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColumnWidth {
    /// A width in device-independent pixels.
    Fixed(f32),
    /// A share of the width the fixed columns leave, by weight, as [`Length::Fill`].
    Fill(f32),
}

/// Creates a table column with cells at the start of their width.
pub fn table_column(header: impl Into<String>, width: ColumnWidth) -> TableColumn {
    TableColumn {
        header: header.into(),
        width,
        align: Align::Start,
    }
}

impl TableColumn {
    /// Sets where the header and cells are placed within the column's width, such as `End` for
    /// numbers.
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }
}

/// The columns of a [`table`], shared by its header and rows so that their cells line up.
/// Cloning shares the columns.
#[derive(Clone)]
pub struct TableColumns(Rc<[TableColumn]>);

impl TableColumns {
    /// Collects the columns once so the header and row builders can share them.
    pub fn new(columns: impl IntoIterator<Item = TableColumn>) -> Self {
        Self(columns.into_iter().collect())
    }

    /// Lays out one row of a table with one cell for each column, in order. Key the row by the
    /// item it shows so its state follows the item when rows move.
    ///
    /// # Panics
    ///
    /// Panics if the number of cells is not the number of columns.
    pub fn row<E: Into<Element>>(&self, cells: impl IntoIterator<Item = E>) -> Stack {
        let mut cells = cells.into_iter();
        let row = self.line(|index, column| {
            let cell = cell_of(column, cells.next().unwrap().into());
            slot(column, index).role(Role::Cell).children([cell, gap()])
        });
        assert!(cells.next().is_none());
        row
    }

    /// Lays out one row of a table whose list is a [`List::tree`], like [`row`](Self::row),
    /// with the context the list passes to the row. The first cell is indented by the row's
    /// depth and starts with a chevron, or a space of the same width if the row has no
    /// children. Clicking the chevron asks the list's [`on_expand`](crate::List::on_expand) to
    /// expand or collapse the row, through [`expand_row`](ViewContext::expand_row); it does not
    /// take focus or select the row, since the list's Left and Right keys expand and collapse the
    /// selected row. The row stays hovered while the pointer is over the chevron.
    ///
    /// # Panics
    ///
    /// Panics if `cx` is not building a row of a [`List::tree`], or if the number of cells is
    /// not the number of columns.
    pub fn tree_row<C: Component, E: Into<Element>>(
        &self,
        cx: &ViewContext<C>,
        cells: impl IntoIterator<Item = E>,
    ) -> Stack {
        let item = cx.tree_item().unwrap();
        let mut cells = cells.into_iter().map(Into::into);
        let first = cells.next().unwrap();
        let toggle = row()
            .width(Length::Fixed(INDENT))
            .height(Length::Fixed(INDENT))
            .justify(Align::Center)
            .align(Align::Center);
        let toggle = match item.expanded {
            Some(expanded) => toggle
                .focusable(false)
                .on_click({
                    let expand = cx.expand_row().unwrap();
                    Callback::new(move |()| expand.call(!expanded))
                })
                .style(Style::new().foreground(Color::TextSecondary))
                .hover(Style::new().foreground(Color::TextHover))
                .child(
                    icon(if expanded {
                        CHEVRON_DOWN_GLYPH
                    } else {
                        CHEVRON_RIGHT_GLYPH
                    })
                    .size(8.0),
                ),
            None => toggle,
        };
        let first = panel(TreeCell(INDENT * item.depth as f32))
            .width(Length::Fill(1.0))
            .child(toggle)
            .child(first);
        self.row(std::iter::once(first.into()).chain(cells))
    }

    fn line(&self, mut cell: impl FnMut(usize, &TableColumn) -> Stack) -> Stack {
        let padding = row().width(Length::Fixed(PADDING));
        let cells = self.0.iter().enumerate().map(|(i, column)| cell(i, column));
        row()
            .align(Align::Center)
            .children(std::iter::once(padding).chain(cells))
    }

    fn header(
        &self,
        sort: Option<(usize, SortOrder)>,
        on_sort: Option<&Callback<usize>>,
        on_resize: Option<&Callback<(usize, ColumnWidth)>>,
    ) -> Stack {
        self.line(|index, column| {
            let order = sort
                .filter(|(sorted, _)| *sorted == index)
                .map(|(_, order)| order);
            header_cell(column, index, order, on_sort, on_resize)
        })
        .width(Length::Fill(1.0))
        .min_height(Metric::ControlHeight)
        .role(Role::Header)
    }
}

/// The space a column takes in the header and in each row: its cell, then the gap after it. A
/// fixed width includes the gap, so dragging the gap moves the column's right edge by exactly
/// the distance dragged. A `Fill` column keeps the narrowest resizable width, so columns wider
/// than the table scroll rather than shrink away. The slots of a column are a fit group, so the
/// header can measure the widest one.
fn slot(column: &TableColumn, index: usize) -> Stack {
    let slot = row().height(Length::Fill(1.0)).fit_group(index);
    match column.width {
        ColumnWidth::Fixed(width) => slot.width(Length::Fixed(width + GAP)),
        ColumnWidth::Fill(weight) => slot.width(Length::Fill(weight)).min_width(MIN_WIDTH + GAP),
    }
}

/// The chevron and content share the space after the indent. Either can exceed the column
/// when it is narrowed, so place both within the cell.
struct TreeCell(f32);

impl Layout for TreeCell {
    type Child = ();

    fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
        let mut size = Vector2::new(children.rounding().ceil(self.0), 0.0);
        for index in 0..children.len() {
            let child = children.measure(index, width - size.x);
            size.x += child.x;
            size.y = size.y.max(child.y);
        }
        size
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        let mut x = children.rounding().ceil(self.0);
        for index in 0..children.len() {
            let slot = Rect::from_xywh(x, 0.0, (size.x - x).max(0.0), size.y);
            children.place_in(index, slot, Align::Start, Align::Center);
            x += children.desired(index).x;
        }
    }
}

fn gap() -> Stack {
    row().width(Length::Fixed(GAP))
}

/// The header of a column: its text and, when the table is sorted by it, a chevron on the side
/// away from the column's alignment edge so the text stays in line with the cells. Dragging the
/// gap after it resizes the column, and a double press on the gap fits the column to its widest
/// cell among the header and the rows the list has built.
fn header_cell(
    column: &TableColumn,
    index: usize,
    order: Option<SortOrder>,
    on_sort: Option<&Callback<usize>>,
    on_resize: Option<&Callback<(usize, ColumnWidth)>>,
) -> Stack {
    let text = label(column.header.clone())
        .size(Metric::CaptionFontSize)
        .ellipsis();
    let chevron = order.map(|order| {
        icon(match order {
            SortOrder::Ascending => CHEVRON_UP_GLYPH,
            SortOrder::Descending => CHEVRON_DOWN_GLYPH,
        })
        .size(8.0)
    });
    let content = row().spacing(4.0).align(Align::Center);
    // Rows measure other children before `Fill` ones, so a filling start-aligned label is trimmed
    // to leave room for the chevron after it.
    let content = if column.align == Align::End {
        content.children(chevron).child(text)
    } else {
        content
            .width(Length::Fill(1.0))
            .child(text.width(Length::Fill(1.0)))
            .children(chevron)
    };
    let cell = cell_of(column, content.into())
        .role(Role::ColumnHeader)
        .height(Length::Fill(1.0))
        .style(Style::new().foreground(Color::TextSecondary));
    let cell = match order {
        Some(SortOrder::Ascending) => cell.name(format!("{}, sorted ascending", column.header)),
        Some(SortOrder::Descending) => cell.name(format!("{}, sorted descending", column.header)),
        None => cell,
    };
    let cell = match on_sort {
        Some(on_sort) => {
            let on_sort = on_sort.clone();
            cell.hover(Style::new().foreground(Color::TextHover))
                .pressed(Style::new().foreground(Color::TextSecondary))
                .disabled(Style::new().foreground(Color::TextDisabled))
                .on_click(Callback::new(move |()| on_sort.call(index)))
        }
        None => cell,
    };
    // The header resizes its column from the keyboard and assistive technology, so it takes
    // focus even when it does not sort.
    let cell = match on_resize {
        Some(on_resize) => {
            let on_resize = on_resize.clone();
            cell.focusable(true)
                .on_set_width(Callback::new(move |width: f32| {
                    on_resize.call((index, ColumnWidth::Fixed(width.max(MIN_WIDTH))));
                }))
        }
        None => cell,
    };
    let divider = row()
        .width(Length::Fixed(1.0))
        .height(Length::Fixed(16.0))
        .style(Style::new().fill(Color::ControlStroke))
        .hover(Style::new().fill(Color::ControlStrongStroke))
        .pressed(Style::new().fill(Color::Accent));
    let gap = gap()
        .height(Length::Fill(1.0))
        .justify(Align::Center)
        .align(Align::Center)
        .child(divider);
    let slot = slot(column, index)
        .align(Align::Center)
        .children([cell, gap]);
    match on_resize {
        // The slot takes presses that its cell does not, which are those on the gap.
        Some(on_resize) => {
            let on_resize = on_resize.clone();
            slot.focusable(false)
                .cursor(Cursor::ResizeHorizontal)
                .on_drag(Callback::new(move |drag: Drag| {
                    let width = match (drag.clicks, drag.phase, drag.fit) {
                        (2, DragPhase::Start, Some(fit)) => fit - GAP,
                        (2, ..) => return,
                        (_, DragPhase::Move | DragPhase::End, _) => {
                            drag.start_width + drag.dx - GAP
                        }
                        _ => return,
                    };
                    on_resize.call((index, ColumnWidth::Fixed(width.max(MIN_WIDTH))));
                }))
        }
        None => slot,
    }
}

/// Places a cell's content in the column's space before its gap.
fn cell_of(column: &TableColumn, cell: Element) -> Stack {
    row()
        .width(Length::Fill(1.0))
        .justify(column.align)
        .align(Align::Center)
        .child(cell)
}

/// The direction a [`table`] is sorted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortOrder {
    Ascending,
    Descending,
}

/// A list of rows under a header, with cells in columns. Created with [`table`]. The header stays
/// in place as the rows scroll, and the header and rows scroll horizontally together when the
/// columns are wider than the table.
///
/// Key rows by item and pass the selected item's current index to [`List::selected`]. Reordering
/// rows or declaring a selection does not scroll the table. Each column's cell
/// padding and gap are a fixed 12 DIPs, since a column's width includes its gap. Assistive
/// technology sees a data grid: a header of column headers, and rows whose cells report their
/// row and column. A cell holding only text is named by that text and its label is not exposed
/// again, so a screen reader reads it once.
pub struct Table {
    frame: Frame,
    columns: TableColumns,
    list: List,
    sort: Option<(usize, SortOrder)>,
    on_sort: Option<Callback<usize>>,
    on_resize: Option<Callback<(usize, ColumnWidth)>>,
}

/// Creates a table from its columns and a list of rows built with [`TableColumns::row`]. The list
/// fills the space under the header and keeps its selection, keyboard navigation, and
/// virtualization. The table inherits the list's width and height unless set on the table.
///
/// Clone the columns for the row builder. The component handles [`on_sort`](Table::on_sort)
/// by changing the order of the data, not the columns.
///
/// ```
/// # use windows_ui::*;
/// # enum Message { Sort(usize) }
/// # fn files<C: Component<Message = Message>>(cx: &ViewContext<C>) {
/// let columns = TableColumns::new([
///     table_column("Name", ColumnWidth::Fill(1.0)),
///     table_column("Size", ColumnWidth::Fixed(100.0)),
/// ]);
/// let cells = columns.clone();
/// let files = [(1usize, "Notes", "2 KB"), (2, "Photo", "1 MB")];
/// let rows = cx.list(files.len(), 36.0, move |_, index, _| {
///     let (id, name, size) = files[index];
///     cells.row([label(name), label(size)]).key(id).into()
/// });
/// table(&columns, rows).on_sort(cx.callback(Message::Sort));
/// # }
/// ```
pub fn table(columns: &TableColumns, list: List) -> Table {
    Table {
        frame: Frame::default(),
        columns: columns.clone(),
        list,
        sort: None,
        on_sort: None,
        on_resize: None,
    }
}

impl Framed for Table {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Table {
    /// Shows the header of the column at `column` as the one the rows are sorted by, in `order`.
    /// The table does not sort; the rows are shown in the order the list builds them.
    pub fn sorted(mut self, column: usize, order: SortOrder) -> Self {
        self.sort = Some((column, order));
        self
    }

    /// Sets the handler invoked with a column's index when its header is clicked, or activated
    /// with Space or Enter. The application decides the new order and declares it with
    /// [`sorted`](Self::sorted).
    pub fn on_sort(mut self, callback: Callback<usize>) -> Self {
        self.on_sort = Some(callback);
        self
    }

    /// Sets the handler invoked with a column's index and new width as the pointer drags the
    /// divider after its header, or as Ctrl+Left and Ctrl+Right (with Shift, in smaller steps)
    /// are pressed while the header has focus. The application stores the width and declares
    /// it in the columns; without a handler, the columns cannot be resized. With one, headers
    /// are Tab stops and assistive technology can resize them, as with
    /// [`on_set_width`](Framed::on_set_width).
    ///
    /// The width is `Fixed`, at least 24, and grows the column by the distance dragged. Columns
    /// with `Fill` widths take up the difference, so the column's edge follows the pointer when
    /// no `Fill` column comes before it. Resizing a `Fill` column makes it `Fixed`.
    ///
    /// A double press on the divider reports the width that fits the column's header and the
    /// cells of the rows the list has built, which are those in view. Fitting from the keyboard
    /// is not supported. Escape or lost capture during a drag keeps the width reached, as Win32
    /// and Explorer column headers do.
    pub fn on_resize(mut self, callback: Callback<(usize, ColumnWidth)>) -> Self {
        self.on_resize = Some(callback);
        self
    }
}

impl From<Table> for Element {
    fn from(value: Table) -> Self {
        let separator = row()
            .width(Length::Fill(1.0))
            .height(Length::Fixed(1.0))
            .style(Style::new().fill(Color::ControlStroke));
        let header = column()
            .child(value.columns.header(
                value.sort,
                value.on_sort.as_ref(),
                value.on_resize.as_ref(),
            ))
            .child(separator);
        value
            .frame
            .apply(value.list.header(header).role(Role::Table))
    }
}
