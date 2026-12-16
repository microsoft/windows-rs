use crate::model::{Model, Row, SortColumn};
use crate::{Message, TaskManager};
use std::rc::Rc;
use windows_ui::*;

const ROW_HEIGHT: f32 = 32.0;

/// The initial column widths. They are fixed, as in Task Manager, so that resizing a column
/// moves the columns after it rather than the ones before.
pub const WIDTHS: [Length; 5] = [
    Length::Fixed(240.0),
    Length::Fixed(72.0),
    Length::Fixed(72.0),
    Length::Fixed(128.0),
    Length::Fixed(104.0),
];

fn columns(widths: &[Length; 5]) -> TableColumns {
    TableColumns::new([
        table_column("Name", widths[0]),
        table_column("PID", widths[1]).align(Align::End),
        table_column("CPU", widths[2]).align(Align::End),
        table_column("Working set (MB)", widths[3]).align(Align::End),
        table_column("Private (MB)", widths[4]).align(Align::End),
    ])
}

fn megabytes(bytes: Option<u64>) -> String {
    bytes.map_or_else(
        || "--".into(),
        |bytes| format!("{:.1}", bytes as f64 / 1_048_576.0),
    )
}

fn percent(tenths: Option<u32>) -> String {
    tenths.map_or_else(
        || "--".into(),
        |tenths| format!("{:.1}%", f64::from(tenths) / 10.0),
    )
}

/// The row's place in the tree: groups are expandable, and their members are indented.
fn tree_item(row: &Row) -> TreeItem {
    match row {
        Row::Group(_, expanded) => TreeItem {
            depth: 0,
            expanded: Some(*expanded),
        },
        Row::Process(_, member) => TreeItem {
            depth: usize::from(*member),
            expanded: None,
        },
    }
}

/// A group shows its name, member count, and totals, without a PID.
fn cells(row: &Row) -> [Label; 5] {
    match row {
        Row::Group(group, _) => [
            label(format!("{} ({})", group.name, group.members.len())).ellipsis(),
            label(""),
            label(percent(group.cpu_tenths)),
            label(megabytes(group.working_set)),
            label(megabytes(group.private_bytes)),
        ],
        Row::Process(process, _) => [
            label(process.name.clone()).ellipsis(),
            label(process.id.pid.to_string()),
            label(percent(process.cpu_tenths)),
            label(megabytes(process.working_set)),
            label(megabytes(process.private_bytes)),
        ],
    }
}

/// The processes in a table, in the model's sort order, with columns of the given widths.
/// Processes that share a name are grouped under an expandable row. Rows are keyed by process
/// or group, so the selection follows its row as rows move.
pub fn table_view(model: &Model, widths: &[Length; 5], cx: &ViewContext<TaskManager>) -> Element {
    let columns = columns(widths);
    let rows = Rc::clone(&model.rows);
    let items = Rc::clone(&model.rows);
    let selected = Rc::clone(&model.rows);
    let expanded = Rc::clone(&model.rows);
    let row_columns = columns.clone();
    let list = cx
        .list(rows.len(), ROW_HEIGHT, move |_, index, _| {
            let row = &rows[index];
            row_columns
                .tree_row(tree_item(row), cells(row))
                .key(row.key())
                .into()
        })
        .tree(move |index| tree_item(&items[index]))
        .selected(model.selected_row())
        .on_select(cx.callback(move |index: usize| Message::Select(selected[index].selection())))
        .on_expand(
            cx.callback(move |(index, open): (usize, bool)| match &expanded[index] {
                Row::Group(group, _) => Message::Expand(group.name.clone(), open),
                Row::Process(..) => unreachable!(),
            }),
        );
    let sorted = SortColumn::ALL
        .iter()
        .position(|column| *column == model.sort)
        .unwrap();
    let order = if model.ascending {
        SortOrder::Ascending
    } else {
        SortOrder::Descending
    };
    table(&columns, list)
        .sorted(sorted, order)
        .on_sort(cx.callback(|index: usize| Message::Sort(SortColumn::ALL[index])))
        .on_resize(cx.callback(|(index, width)| Message::Resize(index, width)))
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
        .into()
}
