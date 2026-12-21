use super::*;
use std::ops::Range;

/// Arranges children in rows and columns. Created with [`grid`].
///
/// Each column and row is a [`Length`]: `Auto` fits the widest or tallest child in it, `Fixed`
/// is a size in device-independent pixels, and `Fill` takes a weighted share of the room left
/// after the others. Columns and rows a child uses without declaring them are `Auto`. Each
/// column's width is decided before its children's heights, so text in a `Fill` or `Fixed`
/// column wraps to that column. A child spanning several `Auto` tracks widens or heightens the
/// last of them when it does not fit.
///
/// Children stretch to fill their cells unless [`align`](Self::align) or
/// [`justify`](Self::justify) say otherwise or the child has a `Fixed` size; a child larger than
/// its cell is clipped to it. Keyboard focus moves through children in the order they are added,
/// not by cell.
///
/// ```no_run
/// # use windows_ui::*;
/// let form: Element = grid()
///     .columns([Length::Auto, Length::Fill(1.0)])
///     .spacing(8.0)
///     .cell(0, 0, label("Name"))
///     .cell(0, 1, text_field(String::new()))
///     .cell(1, 0, label("Notes"))
///     .cell(1, 1, text_area(String::new()))
///     .into();
/// ```
pub struct Grid {
    frame: Frame,
    layout: GridLayout,
    children: Vec<(GridCell, Element)>,
}

impl Framed for Grid {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// Creates an empty grid.
pub fn grid() -> Grid {
    Grid {
        frame: Frame::default(),
        layout: GridLayout {
            columns: Vec::new(),
            rows: Vec::new(),
            column_spacing: 0.0,
            row_spacing: 0.0,
            padding: Vector2::zero(),
            align: Align::Stretch,
            justify: Align::Stretch,
            widths: Vec::new(),
            inner: None,
        },
        children: Vec::new(),
    }
}

impl Grid {
    /// Sets the width of each column, from the left.
    pub fn columns(mut self, columns: impl IntoIterator<Item = Length>) -> Self {
        self.layout.columns = columns.into_iter().map(checked).collect();
        self
    }

    /// Sets the height of each row, from the top.
    pub fn rows(mut self, rows: impl IntoIterator<Item = Length>) -> Self {
        self.layout.rows = rows.into_iter().map(checked).collect();
        self
    }

    /// Sets the gap between adjacent columns and between adjacent rows.
    pub fn spacing(self, spacing: f32) -> Self {
        self.column_spacing(spacing).row_spacing(spacing)
    }

    /// Sets the gap between adjacent columns.
    pub fn column_spacing(mut self, spacing: f32) -> Self {
        self.layout.column_spacing = extent(spacing);
        self
    }

    /// Sets the gap between adjacent rows.
    pub fn row_spacing(mut self, spacing: f32) -> Self {
        self.layout.row_spacing = extent(spacing);
        self
    }

    /// Sets the space between each of the grid's edges and its cells.
    pub fn padding(self, padding: f32) -> Self {
        self.padding_xy(padding, padding)
    }

    /// Sets the space between the grid's left and right edges and its cells, and between its top
    /// and bottom edges and its cells.
    pub fn padding_xy(mut self, x: f32, y: f32) -> Self {
        self.layout.padding = Vector2::new(extent(x), extent(y));
        self
    }

    /// Sets where children are placed vertically within their cells. The default is `Stretch`.
    pub fn align(mut self, align: Align) -> Self {
        self.layout.align = align;
        self
    }

    /// Sets where children are placed horizontally within their cells. The default is `Stretch`.
    pub fn justify(mut self, justify: Align) -> Self {
        self.layout.justify = justify;
        self
    }

    /// Adds a child in the cell at a row and column, counted from zero.
    pub fn cell(self, row: usize, column: usize, child: impl Into<Element>) -> Self {
        self.cell_span(row, column, 1, 1, child)
    }

    /// Adds a child that spans `rows` rows and `columns` columns from the cell at a row and
    /// column. A span of zero is one. A grid has at most 10,000 rows and columns: a cell past
    /// them is in the last one, and a span ends there, as CSS clamps an overly large grid.
    pub fn cell_span(
        mut self,
        row: usize,
        column: usize,
        rows: usize,
        columns: usize,
        child: impl Into<Element>,
    ) -> Self {
        let (row, column) = (row.min(MAX_TRACKS - 1), column.min(MAX_TRACKS - 1));
        let cell = GridCell {
            row,
            column,
            rows: rows.clamp(1, MAX_TRACKS - row),
            columns: columns.clamp(1, MAX_TRACKS - column),
        };
        self.children.push((cell, child.into()));
        self
    }
}

impl From<Grid> for Element {
    fn from(value: Grid) -> Self {
        let mut grid = value
            .children
            .into_iter()
            .fold(panel(value.layout), |grid, (cell, child)| {
                grid.child_with(cell, child)
            });
        *grid.frame() = value.frame;
        grid.into()
    }
}

/// The most rows or columns a child's cell can reach.
const MAX_TRACKS: usize = 10_000;

/// A builder number as a size: negative, NaN, and infinite values become zero.
fn extent(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

fn checked(length: Length) -> Length {
    match length {
        Length::Auto => Length::Auto,
        Length::Fixed(size) => Length::Fixed(extent(size)),
        Length::Fill(weight) => Length::Fill(extent(weight)),
    }
}

/// The tracks a grid child occupies: its first row and column, and how many of each it spans.
#[derive(Clone, Copy)]
struct GridCell {
    row: usize,
    column: usize,
    rows: usize,
    columns: usize,
}

impl Default for GridCell {
    fn default() -> Self {
        Self {
            row: 0,
            column: 0,
            rows: 1,
            columns: 1,
        }
    }
}

impl GridCell {
    fn columns(&self) -> Range<usize> {
        self.column..self.column.saturating_add(self.columns)
    }

    fn rows(&self) -> Range<usize> {
        self.row..self.row.saturating_add(self.rows)
    }
}

struct GridLayout {
    columns: Vec<Length>,
    rows: Vec<Length>,
    column_spacing: f32,
    row_spacing: f32,
    padding: Vector2,
    align: Align,
    justify: Align,
    /// The column widths last computed, and the width inside the padding they were computed for.
    widths: Vec<f32>,
    inner: Option<f32>,
}

fn track(tracks: &[Length], index: usize) -> Length {
    tracks.get(index).copied().unwrap_or(Length::Auto)
}

/// The size of a run of tracks and the gaps between them.
fn total(sizes: &[f32], spacing: f32) -> f32 {
    sizes.iter().sum::<f32>() + sizes.len().saturating_sub(1) as f32 * spacing
}

/// Where each track starts, from `origin`.
fn starts(sizes: &[f32], origin: f32, spacing: f32) -> Vec<f32> {
    let mut at = origin;
    sizes
        .iter()
        .map(|size| {
            let start = at;
            at += size + spacing;
            start
        })
        .collect()
}

impl GridLayout {
    /// The number of rows and columns: those declared, and any more the children's cells use.
    /// A modal overlay is not a child the layout sees, so its cell adds no track.
    fn counts(&self, cells: &[GridCell]) -> (usize, usize) {
        cells.iter().fold(
            (self.rows.len(), self.columns.len()),
            |(rows, columns), cell| (rows.max(cell.rows().end), columns.max(cell.columns().end)),
        )
    }

    fn spacing(&self, pixels: Rounding) -> Vector2 {
        Vector2::new(
            pixels.round(self.column_spacing),
            pixels.round(self.row_spacing),
        )
    }

    fn padding(&self, pixels: Rounding) -> Vector2 {
        Vector2::new(pixels.round(self.padding.x), pixels.round(self.padding.y))
    }

    /// Computes the column widths for the width inside the padding, measuring each child against
    /// the width it can have, as a row measures its children: `Fixed` columns first, then `Auto`
    /// columns in order against what remains, then children spanning columns other than `Fill`,
    /// which widen the last `Auto` column they span. `Fill` columns share the rest, and their
    /// children are measured at that width. With no width limit, `Fill` columns are `Auto`.
    /// Returns each child's desired size.
    fn measure_columns(
        &mut self,
        inner: f32,
        cells: &[GridCell],
        pixels: Rounding,
        measure: &mut dyn FnMut(usize, f32) -> Vector2,
    ) -> Vec<Vector2> {
        let (_, count) = self.counts(cells);
        let spacing = self.spacing(pixels).x;
        let kinds: Vec<_> = (0..count)
            .map(|column| match track(&self.columns, column) {
                Length::Fill(_) if !inner.is_finite() => Length::Auto,
                length => length,
            })
            .collect();
        let mut widths: Vec<_> = kinds
            .iter()
            .map(|kind| match kind {
                Length::Fixed(width) => pixels.ceil(*width),
                _ => 0.0,
            })
            .collect();
        let mut used = total(&widths, spacing);
        let mut sizes = vec![Vector2::zero(); cells.len()];
        let fills = |cell: &GridCell| {
            kinds[cell.columns()]
                .iter()
                .any(|kind| matches!(kind, Length::Fill(_)))
        };
        let single = |cell: &GridCell| cell.columns == 1 && kinds[cell.column] == Length::Auto;

        for column in 0..count {
            if kinds[column] != Length::Auto {
                continue;
            }
            let room = (inner - used).max(0.0);
            let mut width = 0.0f32;
            for (index, _) in cells
                .iter()
                .enumerate()
                .filter(|(_, cell)| cell.columns == 1 && cell.column == column)
            {
                sizes[index] = measure(index, room);
                width = width.max(sizes[index].x);
            }
            widths[column] = width;
            used += width;
        }

        for (index, cell) in cells.iter().enumerate() {
            if fills(cell) || single(cell) {
                continue;
            }
            let spanned = total(&widths[cell.columns()], spacing);
            match cell
                .columns()
                .rev()
                .find(|&column| kinds[column] == Length::Auto)
            {
                Some(last) => {
                    let room = spanned + (inner - used).max(0.0);
                    sizes[index] = measure(index, room);
                    let excess = (sizes[index].x - spanned).max(0.0);
                    widths[last] += excess;
                    used += excess;
                }
                None => sizes[index] = measure(index, spanned),
            }
        }

        let weights: f32 = kinds
            .iter()
            .map(|kind| match kind {
                Length::Fill(weight) => *weight,
                _ => 0.0,
            })
            .sum();
        let mut share = pixels.shares((inner - used).max(0.0), weights);
        for (width, kind) in widths.iter_mut().zip(&kinds) {
            if let Length::Fill(weight) = kind {
                *width = share(*weight);
            }
        }
        for (index, cell) in cells.iter().enumerate().filter(|(_, cell)| fills(cell)) {
            sizes[index] = measure(index, total(&widths[cell.columns()], spacing));
        }

        self.widths = widths;
        self.inner = Some(inner);
        sizes
    }

    /// The height of each row from its children's desired heights. `Fill` rows take their
    /// content's height here; arrange shares out the room. A child spanning rows heightens the
    /// last `Auto` row it spans, or else the last `Fill` row.
    fn measure_rows(&self, cells: &[GridCell], sizes: &[Vector2], pixels: Rounding) -> Vec<f32> {
        let (count, _) = self.counts(cells);
        let spacing = self.spacing(pixels).y;
        let kinds: Vec<_> = (0..count).map(|row| track(&self.rows, row)).collect();
        let mut heights: Vec<_> = kinds
            .iter()
            .map(|kind| match kind {
                Length::Fixed(height) => pixels.ceil(*height),
                _ => 0.0,
            })
            .collect();
        for (cell, size) in cells.iter().zip(sizes).filter(|(cell, _)| cell.rows == 1) {
            if !matches!(kinds[cell.row], Length::Fixed(_)) {
                heights[cell.row] = heights[cell.row].max(size.y);
            }
        }
        for (cell, size) in cells.iter().zip(sizes).filter(|(cell, _)| cell.rows > 1) {
            let excess = size.y - total(&heights[cell.rows()], spacing);
            let target = cell
                .rows()
                .rev()
                .find(|&row| kinds[row] == Length::Auto)
                .or_else(|| {
                    cell.rows()
                        .rev()
                        .find(|&row| matches!(kinds[row], Length::Fill(_)))
                });
            if let (Some(row), true) = (target, excess > 0.0) {
                heights[row] += excess;
            }
        }
        heights
    }
}

impl Layout for GridLayout {
    type Child = GridCell;

    fn measure(&mut self, width: f32, children: &mut Measure<GridCell>) -> Vector2 {
        let pixels = children.rounding();
        let padding = self.padding(pixels);
        let inner = (width - 2.0 * padding.x).max(0.0);
        let cells: Vec<_> = (0..children.len()).map(|i| *children.data(i)).collect();
        let sizes = self.measure_columns(inner, &cells, pixels, &mut |index, width| {
            children.measure(index, width)
        });
        let heights = self.measure_rows(&cells, &sizes, pixels);
        let spacing = self.spacing(pixels);
        Vector2::new(
            total(&self.widths, spacing.x) + 2.0 * padding.x,
            total(&heights, spacing.y) + 2.0 * padding.y,
        )
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange<GridCell>) {
        let pixels = children.rounding();
        let padding = self.padding(pixels);
        let inner = Vector2::new(
            (size.x - 2.0 * padding.x).max(0.0),
            (size.y - 2.0 * padding.y).max(0.0),
        );
        let cells: Vec<_> = (0..children.len()).map(|i| *children.data(i)).collect();
        // Measured at another width, as when the parent stretches the grid: the columns, and the
        // heights of children that wrap, change with it.
        let sizes = if self
            .inner
            .is_none_or(|measured| (inner.x - measured).abs() > 1e-3)
        {
            self.measure_columns(inner.x, &cells, pixels, &mut |index, width| {
                children.measure(index, width)
            })
        } else {
            (0..children.len()).map(|i| children.desired(i)).collect()
        };
        let mut heights = self.measure_rows(&cells, &sizes, pixels);
        let spacing = self.spacing(pixels);

        let mut fixed = total(&heights, spacing.y);
        let mut weights = 0.0;
        for (row, height) in heights.iter().enumerate() {
            if let Length::Fill(weight) = track(&self.rows, row) {
                weights += weight;
                fixed -= height;
            }
        }
        if weights > 0.0 {
            let mut share = pixels.shares((inner.y - fixed).max(0.0), weights);
            for (row, height) in heights.iter_mut().enumerate() {
                if let Length::Fill(weight) = track(&self.rows, row) {
                    *height = share(weight);
                }
            }
        }

        let lefts = starts(&self.widths, padding.x, spacing.x);
        let tops = starts(&heights, padding.y, spacing.y);
        for (index, cell) in cells.iter().enumerate() {
            let (last_column, last_row) = (cell.columns().end - 1, cell.rows().end - 1);
            let slot = Rect::new(
                lefts[cell.column],
                tops[cell.row],
                lefts[last_column] + self.widths[last_column],
                tops[last_row] + heights[last_row],
            );
            children.place_in(index, slot, self.justify, self.align);
        }
    }
}
