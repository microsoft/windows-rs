use super::*;
use charts::*;
use model::Reading;

fn reading_status<T>(name: &str, reading: Option<&Reading<T>>, description: &str) -> Label {
    match reading {
        Some(Reading::Value(_)) => caption(description),
        Some(Reading::Unavailable(error)) => {
            caption(format!("{name}: unavailable")).tooltip(error.clone())
        }
        Some(Reading::Pending) => caption(format!("{name}: awaiting second sample")),
        None => caption(format!("{name}: not recorded")),
    }
}

pub(super) fn view(app: &Monitor, cx: &ViewContext<Monitor>) -> Stack {
    let timeline = Timeline::new(app);
    let previews = Rc::clone(&timeline);
    let inspect = inspection(app.history_age, cx.callback(Message::Inspect));
    let rail = cx
        .list(Resource::ALL.len(), 60.0, move |app: &Monitor, index, _| {
            preview(app, &previews, Resource::ALL[index]).into()
        })
        .name("Resources")
        .width(Length::Fixed(216.0))
        .height(Length::Fill(1.0))
        .selected(Some(app.resource as usize))
        .on_select(cx.callback(|index: usize| Message::Resource(Resource::ALL[index])));
    let latest = app.model.history.latest.as_ref();
    let body = column()
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
        .spacing(12.0)
        .child(plot(app, &timeline, inspect));
    let details = panel().padding_xy(16.0, 12.0).spacing(8.0);
    let body = match app.resource {
        Resource::Processor if !app.model.history.groups.is_empty() => body.child(
            cx.responsive(move |app, size, _| processor_groups(app, &timeline, size))
                .width(Length::Fill(1.0))
                .height(Length::Fill(1.7)),
        ),
        Resource::Processor => body.child(
            details
                .height(Length::Fill(1.0))
                .child(
                    row()
                        .align(Align::Center)
                        .child(
                            label("Logical processors")
                                .size(16.0)
                                .width(Length::Fill(1.0)),
                        )
                        .child(caption("NUMA node:CPU")),
                )
                .child(
                    cx.responsive(move |app, size, _| logical_processors(app, &timeline, size))
                        .width(Length::Fill(1.0))
                        .height(Length::Fill(1.0)),
                ),
        ),
        Resource::Memory => {
            if let Some(memory) = latest.and_then(|p| p.memory.as_ref()) {
                let used = memory.percent() as f32 / 100.0;
                let (r, g, b) = MEMORY;
                body.child(
                    details
                        .child(label("Physical memory now").size(15.0))
                        .child(
                            drawing(move |draw| {
                                draw.fill(
                                    0.0,
                                    0.0,
                                    draw.width(),
                                    draw.height(),
                                    Color::Adaptive(128, 128, 128, 40, Contrast::Transparent),
                                );
                                draw.fill(
                                    0.0,
                                    0.0,
                                    draw.width() * used,
                                    draw.height(),
                                    Color::Adaptive(r, g, b, 255, Contrast::Text),
                                );
                            })
                            .height(Length::Fixed(6.0))
                            .width(Length::Fill(1.0)),
                        )
                        .child(
                            row()
                                .child(
                                    column_value(
                                        "In use",
                                        byte_size(memory.total - memory.available),
                                    )
                                    .width(Length::Fill(1.0)),
                                )
                                .child(
                                    column_value("Available", byte_size(memory.available))
                                        .width(Length::Fill(1.0)),
                                )
                                .child(
                                    column_value("Total", byte_size(memory.total))
                                        .width(Length::Fill(1.0)),
                                ),
                        ),
                )
            } else if let Some(error) = latest.and_then(|s| s.memory_error.as_ref()) {
                body.child(caption("Memory: unavailable").tooltip(error.clone()))
            } else {
                body
            }
        }
        _ if app.received.is_none() => body,
        Resource::Disk => body.child(reading_status(
            "Disk",
            latest.and_then(|p| p.disk.as_ref()),
            "All physical disks",
        )),
        Resource::Network => body.child(reading_status(
            "Network",
            latest.and_then(|p| p.network.as_ref()),
            "Active hardware network interfaces",
        )),
        Resource::Gpu => body.child(reading_status(
            "GPU",
            latest.and_then(|p| p.gpu.as_ref()),
            "Busiest GPU engine across all hardware adapters",
        )),
    };
    row()
        .height(Length::Fill(1.0))
        .spacing(16.0)
        .child(
            grid()
                .height(Length::Fill(1.0))
                .rows([Length::Fill(1.0), Length::Auto])
                .row_spacing(8.0)
                // Keep Resources immediately before the processor grid in the tab order.
                .cell(
                    1,
                    0,
                    toggle_switch(app.smooth, "Smooth graphs")
                        .on_change(cx.callback(Message::Smooth)),
                )
                .cell(0, 0, rail),
        )
        .child(body)
}

fn processor_groups(app: &Monitor, timeline: &Rc<Timeline>, size: Vector2) -> Element {
    let groups = &app.model.history.groups;
    let max_columns = ((size.x - 48.0) as usize / 176).max(1);
    // Widen the graphs until removing another column would add a row to some group.
    let mut columns = 1;
    let mut visible = Vec::with_capacity(groups.len());
    for group in groups {
        let threads = group.threads.len();
        let rows = threads.div_ceil(max_columns);
        columns = columns.max(threads.div_ceil(rows));
        visible.push(rows);
    }
    let count = groups.len() as f32;
    let available = size.y - (count - 1.0) * 10.0;
    let (padding, gap, header) = if available < count * 120.0 {
        (4.0, 4.0, 38.0)
    } else {
        (10.0, 8.0, 44.0)
    };
    let space = available - (2.0 * padding + gap + header) * count;
    // A scrollable grid needs two rows for one wheel notch and room to drag the thumb.
    let total: usize = visible.iter().sum();
    let capacity = (space / 24.0) as usize;
    let scroll_page = capacity < visible.iter().map(|&n| n.min(2)).sum();
    if !scroll_page {
        for _ in capacity..total {
            *visible.iter_mut().max().unwrap() -= 1;
        }
    }
    let row_height = (space / visible.iter().sum::<usize>() as f32)
        .floor()
        .clamp(24.0, 64.0);
    let mut cards = column().spacing(10.0).width(Length::Fill(1.0));
    for (rank, (group, rows)) in groups.iter().zip(visible).enumerate() {
        let (title, color) = if rank == 0 {
            ("Performance cores".to_string(), (145, 111, 225))
        } else if rank == groups.len() - 1 {
            ("Efficiency cores".to_string(), (48, 132, 210))
        } else {
            (format!("Core class {}", group.class), (184, 112, 12))
        };
        let topology = app.model.history.topology();
        let scrolling = rows * columns < group.threads.len();
        let mut cells = grid()
            .columns(vec![Length::Fill(1.0); columns])
            .padding_xy(if scrolling { 10.0 } else { 0.0 }, 0.0)
            .column_spacing(20.0)
            .row_spacing(4.0);
        for (index, &id) in group.threads.iter().enumerate() {
            let number = id.number as usize;
            let core = topology[number];
            let values = timeline.samples(app, |point| {
                if point.topology.get(number) != Some(&core) {
                    return None;
                }
                point.logical_cpu(id)
            });
            let value = percent(values.value());
            let name = format!("{title}, CPU {number}, core {}", core.core);
            let cell = row()
                .align(Align::Center)
                .spacing(6.0)
                .key(id.number)
                .focusable(true)
                .name(format!("{name}, {value}"))
                .tooltip(&name)
                .child(label(format!("CPU {number}   {value}")).width(Length::Fixed(96.0)))
                .child(
                    chart(app, values, color, Chart::Sparkline)
                        .height(Length::Fixed(row_height - 4.0)),
                );
            cells = cells.cell(index / columns, index % columns, cell);
        }
        let height = rows as f32 * row_height;
        let content: Element = if scrolling {
            scroll_view(cells).height(Length::Fixed(height)).into()
        } else {
            cells.height(Length::Fixed(height)).into()
        };
        let card = panel()
            .key(u32::from(group.class))
            .roving(Roving::Focus)
            .padding_xy(16.0, padding)
            .spacing(gap)
            .child(group_header(app, timeline, group, &title, color, header))
            .child(content);
        cards = cards.child(card);
    }
    if scroll_page {
        scroll_view(cards).into()
    } else {
        cards.into()
    }
}

fn group_header(
    app: &Monitor,
    timeline: &Rc<Timeline>,
    group: &model::CoreGroup,
    title: &str,
    color: (u8, u8, u8),
    height: f32,
) -> Stack {
    let topology = app.model.history.topology();
    let values = timeline.samples(app, |point| point.class_usage(topology, group.class));
    let usage = percent(values.value());
    let cores = group.cores;
    let threads = group.threads.len();
    let core_unit = if cores == 1 { "core" } else { "cores" };
    let thread_unit = if threads == 1 { "thread" } else { "threads" };
    row()
        .align(Align::Center)
        .spacing(12.0)
        .height(Length::Fixed(height))
        .child(
            column()
                .width(Length::Fixed(152.0))
                .child(label(title).size(17.0))
                .child(caption(format!(
                    "{cores} {core_unit}, {threads} {thread_unit}"
                ))),
        )
        .child(chart(app, values, color, Chart::Preview).height(Length::Fixed(height - 4.0)))
        .child(
            row()
                .justify(Align::End)
                .width(Length::Fixed(68.0))
                .child(label(&usage).size(20.0).name(format!("{title}, {usage}"))),
        )
}

fn logical_processors(app: &Monitor, timeline: &Rc<Timeline>, size: Vector2) -> Element {
    let ids = app.model.history.logical_ids();
    if ids.len() == 0 {
        return caption("No logical processor data").into();
    }
    let columns = ((size.x - 16.0) as usize / 190).clamp(1, ids.len());
    let rows = ids.len().div_ceil(columns);
    let height = ((size.y + 4.0) / rows as f32 - 4.0)
        .floor()
        .clamp(28.0, 48.0);
    let mut cells = grid()
        .padding_xy(8.0, 0.0)
        .columns(vec![Length::Fill(1.0); columns])
        .column_spacing(20.0)
        .row_spacing(4.0);
    for (index, id) in ids.enumerate() {
        let values = timeline.samples(app, |point| point.logical_cpu(id));
        let value = percent(values.value());
        let cell = row()
            .align(Align::Center)
            .spacing(6.0)
            .child(
                label(format!("N{}:{}   {value}", id.node, id.number)).width(Length::Fixed(100.0)),
            )
            .child(chart(app, values, CPU, Chart::Sparkline).height(Length::Fixed(height)));
        cells = cells.cell(index / columns, index % columns, cell);
    }
    scroll_view(cells).into()
}
