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
const HEADER_HEIGHT: f32 = 32.0;
/// How far each level of a tree is indented, and the width of the chevron that expands a row.
const INDENT: f32 = 20.0;

/// A column of a [`table`]: its header, width, and the placement of its cells. Created with
/// [`table_column`].
#[derive(Clone, Debug)]
pub struct TableColumn {
    header: String,
    width: Length,
    align: Align,
}

/// Creates a table column with cells at the start of their width.
pub fn table_column(header: impl Into<String>, width: Length) -> TableColumn {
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
        let mut row = self.line();
        let mut cells = cells.into_iter();
        for column in self.0.iter() {
            let cell = cell_of(column, cells.next().unwrap().into());
            row = row.child(slot(column).role(Role::Cell).child(cell).child(gap()));
        }
        assert!(cells.next().is_none());
        row
    }

    /// Lays out one row of a table whose list is a [`List::tree`], like [`row`](Self::row).
    /// The first cell is indented by the item's depth and starts with a chevron that expands or
    /// collapses the row when clicked, or a space of the same width if the item has no
    /// children.
    ///
    /// # Panics
    ///
    /// Panics if the number of cells is not the number of columns.
    pub fn tree_row<E: Into<Element>>(
        &self,
        item: TreeItem,
        cells: impl IntoIterator<Item = E>,
    ) -> Stack {
        let mut cells = cells.into_iter().map(Into::into);
        let first = cells.next().unwrap();
        let toggle = row()
            .width(Length::Fixed(INDENT))
            .height(Length::Fixed(INDENT))
            .justify(Align::Center)
            .align(Align::Center);
        let toggle = match item.expanded {
            Some(expanded) => toggle
                .expands_row()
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
        let first = row()
            .width(Length::Fill(1.0))
            .align(Align::Center)
            .child(row().width(Length::Fixed(INDENT * item.depth as f32)))
            .child(toggle)
            .child(first);
        self.row(std::iter::once(first.into()).chain(cells))
    }

    fn line(&self) -> Stack {
        row()
            .align(Align::Center)
            .child(row().width(Length::Fixed(PADDING)))
    }

    fn header(
        &self,
        sort: Option<(usize, SortOrder)>,
        on_sort: Option<&Callback<usize>>,
        on_resize: Option<&Callback<(usize, Length)>>,
    ) -> Stack {
        self.0
            .iter()
            .enumerate()
            .fold(self.line(), |row, (index, column)| {
                let order = sort
                    .filter(|(sorted, _)| *sorted == index)
                    .map(|(_, order)| order);
                row.child(header_cell(
                    column,
                    order,
                    on_sort.map(|on_sort| (on_sort, index)),
                    on_resize.map(|on_resize| (on_resize, index)),
                ))
            })
            .width(Length::Fill(1.0))
            .height(Length::Fixed(HEADER_HEIGHT))
            .role(Role::Header)
    }
}

/// The space a column takes in the header and in each row: its cell, then the gap after it. A
/// fixed width includes the gap, so dragging the gap moves the column's right edge by exactly
/// the distance dragged. A `Fill` column keeps the narrowest resizable width, so columns wider
/// than the table scroll rather than shrink away.
fn slot(column: &TableColumn) -> Stack {
    let slot = row().height(Length::Fill(1.0));
    match column.width {
        Length::Fixed(width) => slot.width(Length::Fixed(width + GAP)),
        Length::Fill(weight) => slot.width(Length::Fill(weight)).min_width(MIN_WIDTH + GAP),
        Length::Auto => slot,
    }
}

fn gap() -> Stack {
    row().width(Length::Fixed(GAP))
}

/// The header of a column: its text and, when the table is sorted by it, a chevron on the side
/// away from the column's alignment edge so the text stays in line with the cells. Dragging the
/// gap after it resizes the column.
fn header_cell(
    column: &TableColumn,
    order: Option<SortOrder>,
    on_sort: Option<(&Callback<usize>, usize)>,
    on_resize: Option<(&Callback<(usize, Length)>, usize)>,
) -> Stack {
    let text = label(column.header.clone()).size(12.0).ellipsis();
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
        Some((on_sort, index)) => {
            let on_sort = on_sort.clone();
            cell.hover(Style::new().foreground(Color::TextHover))
                .pressed(Style::new().foreground(Color::TextSecondary))
                .disabled(Style::new().foreground(Color::TextDisabled))
                .on_click(Callback::new(move |()| on_sort.call(index)))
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
    let slot = slot(column).align(Align::Center).child(cell).child(gap);
    match on_resize {
        // The slot takes presses that its cell does not, which are those on the gap.
        Some((on_resize, index)) => {
            let on_resize = on_resize.clone();
            slot.focusable(false)
                .cursor(Cursor::ResizeHorizontal)
                .on_drag(Callback::new(move |drag: Drag| {
                    if matches!(drag.phase, DragPhase::Move | DragPhase::End) {
                        let width = (drag.start_width + drag.dx - GAP).max(MIN_WIDTH);
                        on_resize.call((index, Length::Fixed(width)));
                    }
                }))
        }
        None => slot,
    }
}

/// Places a cell's content in the column's space before its gap.
fn cell_of(column: &TableColumn, cell: Element) -> Stack {
    row()
        .width(match column.width {
            Length::Auto => Length::Auto,
            _ => Length::Fill(1.0),
        })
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
pub struct Table {
    frame: Frame,
    columns: TableColumns,
    list: List,
    sort: Option<(usize, SortOrder)>,
    on_sort: Option<Callback<usize>>,
    on_resize: Option<Callback<(usize, Length)>>,
}

/// Creates a table from its columns and a list of rows built with [`TableColumns::row`]. The list
/// fills the space under the header and keeps its selection, keyboard navigation, and
/// virtualization.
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
    /// divider after its header. The application stores the width and declares it in the
    /// columns; without a handler, the columns cannot be resized.
    ///
    /// The width is `Fixed`, at least 24, and grows the column by the distance dragged. Columns
    /// with `Fill` widths take up the difference, so the column's edge follows the pointer when
    /// no `Fill` column comes before it. Resizing a `Fill` column makes it `Fixed`.
    pub fn on_resize(mut self, callback: Callback<(usize, Length)>) -> Self {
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
        let list = value
            .list
            .header(header)
            .role(Role::Table)
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0));
        value.frame.apply(list)
    }
}
