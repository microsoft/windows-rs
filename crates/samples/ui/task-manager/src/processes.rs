use crate::model::{Column, Item, Model, ProcessId, Row};
use crate::{Message, TaskManager};
use std::rc::Rc;
use windows_ui::*;

/// The initial width of each column, by `Column`. They are fixed, as in Task Manager, so that
/// resizing a column moves the columns after it rather than the ones before.
pub fn widths() -> [ColumnWidth; Column::ALL.len()] {
    Column::ALL.map(|column| {
        ColumnWidth::Fixed(match column {
            Column::Name => 240.0,
            Column::Pid | Column::Session | Column::Priority | Column::Cpu => 72.0,
            Column::ParentPid | Column::Threads | Column::Handles => 88.0,
            Column::Private | Column::Virtual => 104.0,
            Column::WorkingSet | Column::PagedPool => 128.0,
            Column::NonPagedPool => 152.0,
            Column::PeakWorkingSet => 168.0,
        })
    })
}

fn columns(model: &Model, widths: &[ColumnWidth; Column::ALL.len()]) -> TableColumns {
    TableColumns::new(model.columns.iter().map(|&column| {
        let header = table_column(column.label(), widths[column as usize]);
        if column == Column::Name {
            header
        } else {
            header.align(Align::End)
        }
    }))
}

/// The text of a cell. A group shows its name and member count.
fn text(item: &Item, column: Column) -> String {
    if column == Column::Name {
        return match item {
            Item::Group(group) => format!("{} ({})", group.name, group.members.len()),
            Item::Process(process) => process.name.clone(),
        };
    }
    let Some(value) = item.value(column) else {
        return match (item, column) {
            (Item::Group(_), Column::Pid) => String::new(),
            _ => "--".into(),
        };
    };
    match column {
        Column::Cpu => format!("{:.1}%", value as f64 / 10.0),
        Column::WorkingSet | Column::PeakWorkingSet | Column::Private | Column::Virtual => {
            format!("{:.1}", value as f64 / 1_048_576.0)
        }
        Column::PagedPool | Column::NonPagedPool => format!("{:.0}", value as f64 / 1024.0),
        _ => value.to_string(),
    }
}

fn tree_item(row: &Row) -> TreeItem {
    TreeItem {
        depth: row.depth,
        expanded: row.expanded,
    }
}

/// The processes in a table, filtered, arranged, and sorted by the model, with its columns at
/// the given widths. Rows are keyed by process or group, so the selection follows its row as
/// rows move. Opening a process shows its details; opening a group expands or collapses it.
/// The context menu acts on the selected row; a secondary click selects the row first.
pub fn table_view(
    model: &Model,
    widths: &[ColumnWidth; Column::ALL.len()],
    live: bool,
    inspected: &[ProcessId],
    cx: &ViewContext<TaskManager>,
) -> Element {
    let columns = columns(model, widths);
    let shown: Rc<[Column]> = model.columns.iter().copied().collect();
    let rows = Rc::clone(&model.rows);
    let items = Rc::clone(&model.rows);
    let selected = Rc::clone(&model.rows);
    let expanded = Rc::clone(&model.rows);
    let invoked = Rc::clone(&model.rows);
    let row_columns = columns.clone();
    let list = cx
        .list(rows.len(), Metric::ControlHeight, move |_, index, cx| {
            let row = &rows[index];
            let cells = shown.iter().map(|&column| {
                let cell = label(text(&row.item, column));
                if column == Column::Name {
                    cell.ellipsis()
                } else {
                    cell
                }
            });
            row_columns
                .tree_row(
                    cx,
                    {
                        let selection = row.item.selection();
                        cx.callback(move |open| Message::Expand(selection.clone(), open))
                    },
                    cells,
                )
                .key(row.item.key())
                .into()
        })
        .tree(move |index| tree_item(&items[index]))
        .selected(model.selected_row())
        .on_select(
            cx.callback(move |index: usize| Message::Select(selected[index].item.selection())),
        )
        .on_expand(cx.callback(move |(index, open): (usize, bool)| {
            Message::Expand(expanded[index].item.selection(), open)
        }))
        .on_invoke(cx.callback(move |index: usize| {
            let row = &invoked[index];
            match (&row.item, row.expanded) {
                (Item::Process(_), _) => Message::Open,
                (Item::Group(_), Some(open)) => Message::Expand(row.item.selection(), !open),
                (Item::Group(_), None) => Message::Open,
            }
        }));
    let sorted = model
        .columns
        .iter()
        .position(|column| *column == model.sort);
    let order = if model.ascending {
        SortOrder::Ascending
    } else {
        SortOrder::Descending
    };
    let visible = model.columns.clone();
    let sort = visible.clone();
    let mut table = table(&columns, list.name("Processes"))
        .on_sort(cx.callback(move |index: usize| Message::Sort(sort[index])))
        .on_resize(cx.callback(move |(index, width)| Message::Resize(visible[index], width)))
        .on_key(VirtualKey::Delete, cx.callback(|()| Message::End(false)))
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0));
    if let Some(sorted) = sorted {
        table = table.sorted(sorted, order);
    }
    let selected = model.selected_process().map(|process| process.id);
    let process = selected.is_some();
    let end = process && live;
    let compare = selected.is_some_and(|id| !inspected.is_empty() && !inspected.contains(&id));
    context_menu(
        table,
        [
            menu_item("Details")
                .shortcut("Enter")
                .enabled(process)
                .on_click(cx.callback(move |()| Message::Open)),
            menu_item("Compare with details")
                .enabled(compare)
                .on_click(cx.callback(move |()| Message::Compare)),
            menu_separator(),
            menu_item("End task")
                .shortcut("Delete")
                .enabled(end)
                .on_click(cx.callback(move |()| Message::End(false))),
            menu_item("End process tree")
                .enabled(end)
                .on_click(cx.callback(move |()| Message::End(true))),
        ],
    )
    .into()
}

/// A menu of the columns, each checked while shown. The name is always shown.
pub fn columns_menu(model: &Model, cx: &ViewContext<TaskManager>) -> Popup {
    menu(
        button("Columns"),
        Column::ALL.into_iter().map(|column| {
            let shown = model.columns.contains(&column);
            menu_item(column.label())
                .checked(shown)
                .enabled(column != Column::Name)
                .on_click(cx.callback(move |()| Message::ShowColumn(column, !shown)))
        }),
    )
}
