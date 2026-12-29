use super::*;
use model::Item;

pub const COLUMNS: [(Column, ColumnWidth); 6] = [
    (Column::Name, ColumnWidth::Fill(1.0)),
    (Column::Pid, ColumnWidth::Fixed(64.0)),
    (Column::Cpu, ColumnWidth::Fixed(80.0)),
    (Column::WorkingSet, ColumnWidth::Fixed(112.0)),
    (Column::Private, ColumnWidth::Fixed(104.0)),
    (Column::Threads, ColumnWidth::Fixed(72.0)),
];

pub(super) fn view(app: &Monitor, cx: &ViewContext<Monitor>, inset: f32) -> (Stack, Stack) {
    let model = &app.model;
    let timeline = charts::Timeline::new(app);
    let inspect = charts::inspection(app.history_age, cx.callback(Message::Inspect));
    let tiles = Resource::ALL.map(|kind| {
        let tile = charts::resource(app, &timeline, inspect.clone(), kind);
        match kind {
            Resource::Disk => tile.tooltip("Physical disk read + write"),
            Resource::Network => tile.tooltip("Receive + send on active hardware interfaces"),
            Resource::Gpu => tile.tooltip("Busiest GPU engine"),
            _ => tile,
        }
    });
    let cards = panel()
        .padding_xy(14.0, (inset / 2.0).min(8.0))
        .child(row().spacing(20.0).children(tiles));
    let threads: u64 = model.processes.values().map(|p| u64::from(p.threads)).sum();
    let (count, threads) = if app.received.is_some() {
        (
            format!("{} processes", model.processes.len()),
            format!("{threads} threads"),
        )
    } else {
        ("Processes".into(), String::new())
    };
    let heading = row()
        .align(Align::Center)
        .padding_xy(16.0, (inset - 4.0).min(12.0))
        .spacing(12.0)
        .child(label(count).size(18.0))
        .child(caption(threads).width(Length::Fill(1.0)))
        .child(
            tabs(
                Arrangement::ALL.map(Arrangement::label),
                Arrangement::ALL
                    .iter()
                    .position(|a| *a == model.arrangement)
                    .unwrap(),
            )
            .on_select(cx.callback(Message::Arrange)),
        );
    let mut body = panel()
        .height(Length::Fill(1.0))
        .padding_xy(4.0, 4.0)
        .child(heading);
    let selected = model.selected_row();
    if model.rows.is_empty() {
        let status = if model.processes.is_empty() {
            if app.stopped.is_some() {
                "No processes"
            } else {
                "Collecting processes..."
            }
        } else {
            "No matching processes"
        };
        body = body.child(row().padding(20.0).child(label(status)));
    } else {
        body = body.child(process_table(app, cx, selected));
    }
    if let Some(index) = selected {
        body = body.on_key(VirtualKey::Escape, cx.callback(|()| Message::CloseDetails));
        body = body.child(details(&model.rows[index].item, app, cx).padding_xy(14.0, inset / 2.0));
    }
    (cards, body)
}

fn details(item: &Item, monitor: &Monitor, cx: &ViewContext<Monitor>) -> Stack {
    let app = metadata::lookup(&monitor.catalog.entries, item);
    let (name, identity) = match item {
        Item::Process(process) => (&process.name, format!("PID {}", process.id.pid)),
        Item::Group(group) => (&group.name, format!("{} processes", group.members.len())),
    };
    let field = |column: Column| {
        let text = match item.value(column) {
            Some(bytes) if column == Column::PeakWorkingSet => byte_size(bytes),
            Some(value) => value.to_string(),
            None => "--".into(),
        };
        column_value(column.label(), text)
    };
    row()
        .spacing(24.0)
        .align(Align::Center)
        .style(Style::new().fill(Color::SubtleFillHover))
        .corner_radius(8.0)
        .child(
            column()
                .width(Length::Fill(1.0))
                .spacing(3.0)
                .child(
                    row()
                        .align(Align::Center)
                        .spacing(8.0)
                        .child(
                            label(name.clone())
                                .ellipsis()
                                .tooltip(name.clone())
                                .width(Length::Fill(1.0)),
                        )
                        .child(caption(identity)),
                )
                .children(
                    app.filter(|_| monitor.mode == Mode::Live)
                        .map(|a| caption(a.path.clone()).ellipsis().tooltip(a.path.clone())),
                ),
        )
        .child(field(Column::Handles))
        .child(field(Column::PeakWorkingSet))
        .child(button("Close details").on_click(cx.callback(|()| Message::CloseDetails)))
}

fn name_cell(item: &Item, entries: &metadata::Batch) -> Element {
    let (name, count) = match item {
        Item::Process(process) => (&process.name, None),
        Item::Group(group) => (&group.name, Some(group.members.len())),
    };
    let app = metadata::lookup(entries, item);
    let glyph: Element = match app.and_then(|a| a.icon.as_ref()) {
        Some(source) => image(source)
            .width(Length::Fixed(18.0))
            .height(Length::Fixed(18.0))
            .into(),
        None => row()
            .width(Length::Fixed(18.0))
            .height(Length::Fixed(18.0))
            .align(Align::Center)
            .justify(Align::Center)
            .corner_radius(5.0)
            .style(Style::new().fill(Color::SubtleFillPressed))
            .child(icon('\u{ECAA}').size(14.0).color(Color::TextSecondary))
            .into(),
    };
    let text = if let Some(title) = app
        .and_then(|a| a.title.as_ref())
        .filter(|t| !t.eq_ignore_ascii_case(name))
    {
        label(title.clone()).span(span(format!(" {name}")).color(Color::TextSecondary))
    } else {
        label(name.clone())
    };
    row()
        .width(Length::Fill(1.0))
        .align(Align::Center)
        .spacing(7.0)
        .child(glyph)
        .child(text.ellipsis().width(Length::Fill(1.0)))
        .children(count.map(|count| {
            row()
                .padding_xy(6.0, 1.0)
                .corner_radius(8.0)
                .style(Style::new().fill(Color::SubtleFillPressed))
                .child(caption(count.to_string()))
        }))
        .into()
}

fn heat(text: String, (r, g, b): (u8, u8, u8), percent: f64) -> Element {
    row()
        .width(Length::Fill(1.0))
        .justify(Align::End)
        .padding_xy(4.0, 3.0)
        .style(Style::new().fill(Color::Adaptive(
            r,
            g,
            b,
            (percent * 10.0).min(72.0) as u8,
            Contrast::Transparent,
        )))
        .child(label(text).ellipsis())
        .into()
}

fn cell(item: &Item, column: Column, entries: &metadata::Batch, memory: Option<u64>) -> Element {
    if column == Column::Name {
        return name_cell(item, entries);
    }
    let Some(value) = item.value(column) else {
        return caption("--").into();
    };
    match column {
        Column::Cpu => {
            let percent = value as f64 / 10.0;
            heat(format!("{percent:.1}%"), charts::CPU, percent)
        }
        Column::WorkingSet => heat(
            byte_size(value),
            charts::MEMORY,
            memory.map_or(0.0, |total| value as f64 / total as f64 * 100.0),
        ),
        Column::Private => label(byte_size(value)).ellipsis().into(),
        Column::Pid => caption(value.to_string()).ellipsis().into(),
        _ => label(value.to_string()).ellipsis().into(),
    }
}

fn process_table(app: &Monitor, cx: &ViewContext<Monitor>, selection: Option<usize>) -> Element {
    let model = &app.model;
    let columns = TableColumns::new(COLUMNS.iter().zip(app.widths).map(|(&(column, _), width)| {
        let header = table_column(column.label(), width);
        if column == Column::Name {
            header
        } else {
            header.align(Align::End)
        }
    }));
    let cells = columns.clone();
    let selected = Rc::clone(&model.rows);
    let memory = model
        .history
        .latest
        .as_ref()
        .and_then(|s| s.memory.as_ref())
        .map(|m| m.total);
    let mut list = cx
        .list(model.rows.len(), 30.0, move |app, index, cx| {
            let item = &app.model.rows[index].item;
            let values =
                COLUMNS.map(|(column, _)| cell(item, column, &app.catalog.entries, memory));
            let row = if cx.tree_item().is_some() {
                cells.tree_row(cx, values)
            } else {
                cells.row(values)
            };
            row.key(item.key()).into()
        })
        .name("Processes")
        .selected(selection)
        .on_select(
            cx.callback(move |index: usize| Message::Select(selected[index].item.selection())),
        );
    if model.arrangement != Arrangement::Flat {
        let tree = Rc::clone(&model.rows);
        let expanded = Rc::clone(&model.rows);
        list = list
            .tree(move |index| TreeItem {
                depth: tree[index].depth,
                expanded: tree[index].expanded,
            })
            .on_expand(cx.callback(move |(index, open): (usize, bool)| {
                Message::Expand(expanded[index].item.selection(), open)
            }));
    }
    let sorted = COLUMNS
        .iter()
        .position(|(column, _)| *column == model.sort)
        .unwrap();
    table(&columns, list)
        .id("processes")
        .key(app.search_generation)
        .sorted(
            sorted,
            if model.ascending {
                SortOrder::Ascending
            } else {
                SortOrder::Descending
            },
        )
        .on_sort(cx.callback(|index: usize| Message::Sort(COLUMNS[index].0)))
        .on_resize(cx.callback(|(index, width)| Message::Resize(index, width)))
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
        .into()
}
