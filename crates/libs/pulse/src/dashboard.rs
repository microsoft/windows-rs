use super::*;
use model::{HistoryPoint, Item, Reading, SECOND};

pub const THEME: Theme = Theme {
    metrics: Metrics {
        font_size: 13.0,
        corner_radius: 6.0,
        ..Metrics::COMPACT
    },
    ..Theme::FLUENT
};

pub const COLUMNS: [(Column, ColumnWidth); 6] = [
    (Column::Name, ColumnWidth::Fill(1.0)),
    (Column::Pid, ColumnWidth::Fixed(64.0)),
    (Column::Cpu, ColumnWidth::Fixed(80.0)),
    (Column::WorkingSet, ColumnWidth::Fixed(112.0)),
    (Column::Private, ColumnWidth::Fixed(104.0)),
    (Column::Threads, ColumnWidth::Fixed(72.0)),
];

fn panel() -> Stack {
    column().width(Length::Fill(1.0)).corner_radius(12.0).style(
        Style::new()
            .fill(Color::ControlFill)
            .stroke(Color::ControlStroke),
    )
}

fn caption(text: impl Into<String>) -> Label {
    label(text)
        .size(Metric::CaptionFontSize)
        .color(Color::TextSecondary)
}

const SPAN: usize = 30;
const CPU: (u8, u8, u8) = (10, 148, 134);
const MEMORY: (u8, u8, u8) = (139, 117, 232);
const DISK: (u8, u8, u8) = (184, 112, 12);
const NETWORK: (u8, u8, u8) = (50, 128, 204);
const GPU: (u8, u8, u8) = (208, 83, 126);
const GUIDE: Color = Color::Adaptive(128, 128, 128, 40, Contrast::Highlight);
const WINDOW: u64 = SPAN as u64 * SECOND;

struct Timeline {
    ages: Vec<u64>,
    selected: Option<usize>,
}

impl Timeline {
    fn new(app: &Monitor) -> Rc<Self> {
        let history = &app.model.history.points;
        let mut ages = Vec::with_capacity(history.len());
        if let Some(latest) = history.back() {
            for point in history.iter().rev() {
                let age = latest.sampled_at - point.sampled_at;
                // Don't draw across a pause longer than the entire plot.
                if ages.last().is_some_and(|&last| age - last > WINDOW) {
                    break;
                }
                ages.push(age);
                // Include the endpoint of the segment crossing the left edge.
                if age >= WINDOW {
                    break;
                }
            }
        }
        // Snap to an actual observation within 750 ms, never to an interpolated value.
        let target = app.history_age.unwrap_or(0) as u64 * SECOND;
        let selected = ages
            .iter()
            .enumerate()
            .filter(|&(_, &age)| age <= WINDOW && age.abs_diff(target) <= 3 * SECOND / 4)
            .min_by_key(|(_, age)| age.abs_diff(target))
            .map(|(index, _)| index);
        Rc::new(Self { ages, selected })
    }

    fn samples(
        self: &Rc<Self>,
        app: &Monitor,
        read: impl Fn(&HistoryPoint) -> Option<f64>,
    ) -> Samples {
        let points = app
            .model
            .history
            .points
            .iter()
            .rev()
            .take(self.ages.len())
            .map(read)
            .collect();
        Samples {
            timeline: Rc::clone(self),
            points,
        }
    }
}

struct Samples {
    timeline: Rc<Timeline>,
    points: Vec<Option<f64>>,
}

impl Samples {
    fn value(&self) -> Option<f64> {
        self.points[self.timeline.selected?]
    }

    fn peak(&self) -> Option<f64> {
        self.points
            .iter()
            .zip(&self.timeline.ages)
            .filter(|&(_, &age)| age <= WINDOW)
            .filter_map(|(value, _)| *value)
            .reduce(f64::max)
    }
}

fn percent(value: Option<f64>) -> String {
    value.map_or_else(|| "--".into(), |v| format!("{v:.1}%"))
}

enum Chart {
    Preview,
    Plot,
    Throughput(Samples),
    Sparkline,
}

fn dashed_line(draw: &Draw, points: &[(f32, f32)], color: Color) {
    for pair in points.windows(2) {
        let (x, y) = pair[0];
        let (dx, dy) = (pair[1].0 - x, pair[1].1 - y);
        let count = (dx.hypot(dy) / 12.0).round().max(1.0);
        let at = |i: f32| (x + dx * i / count, y + dy * i / count);
        for i in 0..count as usize {
            draw.line(at(i as f32), at(i as f32 + 0.6), 2.0, color);
        }
    }
}

// Anchor every plot to the sample. Skip missed frames and let the next sample paint
// the one-second boundary instead of requesting two paints together.
fn scroll(start: Instant, now: Instant, request: impl FnOnce(Instant)) -> f32 {
    const FRAMES: u32 = 30;
    let elapsed = now.saturating_duration_since(start);
    let step = Duration::from_secs(1) / FRAMES;
    let next = elapsed.as_nanos() / step.as_nanos() + 1;
    if next < u128::from(FRAMES) {
        request(start + step * next as u32);
    }
    elapsed.as_secs_f32().min(1.0)
}

fn chart(
    app: &Monitor,
    values: Samples,
    (red, green, blue): (u8, u8, u8),
    style: Chart,
) -> Drawing {
    let age = app.history_age;
    let start = app.received.filter(|_| {
        app.performance
            && app.smooth
            && age.is_none()
            && !app.paused
            && app.stopped.is_none()
            && values.points.iter().any(Option::is_some)
    });
    let grid = matches!(style, Chart::Plot | Chart::Throughput(_));
    let graph = drawing(move |draw| {
        let shift = if let Some(start) = start.filter(|_| grid && draw.animate()) {
            scroll(start, draw.now(), |when| draw.request_frame_at(when))
        } else {
            0.0
        };
        if grid {
            for i in 0..=4 {
                let y = 3.0 + (draw.height() - 6.0) * i as f32 / 4.0;
                draw.fill(3.0, y, draw.width() - 6.0, 1.0, GUIDE);
            }
            for i in 0..=6 {
                let x = 3.0 + (draw.width() - 6.0) * i as f32 / 6.0;
                draw.fill(x, 3.0, 1.0, draw.height() - 6.0, GUIDE);
            }
        }
        let color = Color::Adaptive(red, green, blue, 255, Contrast::Text);
        let plot = |points: &mut Vec<(f32, f32)>, dashed: bool| {
            if let (Some(&(start, _)), Some(&(end, _))) = (points.first(), points.last()) {
                if points.len() == 1 {
                    draw.fill_ellipse(start, points[0].1, 2.0, 2.0, color);
                    points.clear();
                    return;
                }
                if dashed {
                    dashed_line(draw, points, color);
                } else {
                    draw.polyline(points, 2.0, color);
                }
                if !dashed && !matches!(style, Chart::Sparkline) {
                    points.extend([(end, draw.height()), (start, draw.height())]);
                    draw.polygon(
                        points,
                        Color::Adaptive(red, green, blue, 28, Contrast::Transparent),
                    );
                }
                points.clear();
            }
        };
        let x_at =
            |seconds: f32| 3.0 + (draw.width() - 6.0) * (1.0 - (seconds + shift) / SPAN as f32);
        let timeline = &values.timeline;
        if let Some(index) = age {
            let x = x_at(
                timeline
                    .selected
                    .map_or(index as f32, |i| timeline.ages[i] as f32 / SECOND as f32),
            );
            draw.line(
                (x, 0.0),
                (x, draw.height()),
                1.0,
                Color::ControlStrongStroke,
            );
        }
        let mut points = Vec::with_capacity(timeline.ages.len() + 2);
        let mut trace = |values: &Samples, dashed| {
            for (index, &sample) in values.points.iter().enumerate() {
                if let Some(value) = sample {
                    let x = x_at(timeline.ages[index] as f32 / SECOND as f32);
                    let y = 3.0
                        + (draw.height() - 6.0) * (1.0 - value.clamp(0.0, 100.0) as f32 / 100.0);
                    if Some(index) == timeline.selected {
                        draw.fill_ellipse(x, y, 3.0, 3.0, color);
                    }
                    points.push((x, y));
                } else {
                    plot(&mut points, dashed);
                }
            }
            plot(&mut points, dashed);
        };
        trace(&values, false);
        if let Chart::Throughput(second) = &style {
            trace(second, true);
        }
    })
    .width(Length::Fill(1.0));
    // A preview or sparkline moves as one image. The larger plots have a stationary grid.
    if let Some(start) = start.filter(|_| !grid) {
        graph.viewport(move |view| {
            let shift = if view.animate() {
                scroll(start, view.now(), |when| view.request_frame_at(when))
            } else {
                0.
            };
            let x = (view.width() - 6.) * shift / SPAN as f32;
            view.set_offset(-x, 0.);
        })
    } else {
        graph
    }
}

#[derive(Clone, Copy)]
pub enum Resource {
    Processor,
    Memory,
    Disk,
    Network,
    Gpu,
}

impl Resource {
    const ALL: [Self; 5] = [
        Self::Processor,
        Self::Memory,
        Self::Disk,
        Self::Network,
        Self::Gpu,
    ];

    fn summary(self) -> (&'static str, Series, (u8, u8, u8)) {
        match self {
            Self::Processor => ("Processor", Series::Percent(|p| p.cpu), CPU),
            Self::Memory => ("Memory", Series::Percent(|p| p.memory), MEMORY),
            Self::Disk => (
                "Disk",
                Series::Throughput(|p| p.disk_read?.checked_add(p.disk_write?)),
                DISK,
            ),
            Self::Network => (
                "Network",
                Series::Throughput(|p| p.received?.checked_add(p.sent?)),
                NETWORK,
            ),
            Self::Gpu => ("GPU", Series::Percent(|p| p.gpu), GPU),
        }
    }
}

enum Series {
    Percent(fn(&HistoryPoint) -> Option<f64>),
    Throughput(fn(&HistoryPoint) -> Option<u64>),
}

impl Series {
    fn samples(&self, app: &Monitor, timeline: &Rc<Timeline>) -> Samples {
        timeline.samples(app, |point| match self {
            Self::Percent(read) => read(point),
            Self::Throughput(read) => read(point).map(|bytes| bytes as f64),
        })
    }

    fn format(&self, value: Option<f64>) -> String {
        match self {
            Self::Percent(_) => percent(value),
            Self::Throughput(_) => value.map_or_else(|| "--".into(), |v| rate(v as u64)),
        }
    }

    fn scale(&self, values: &mut Samples, peak: Option<f64>) {
        if matches!(self, Self::Throughput(_)) {
            let scale = 100.0 / peak.unwrap_or_default().max(1.0);
            for value in values.points.iter_mut().flatten() {
                *value *= scale;
            }
        }
    }
}

fn resource(
    app: &Monitor,
    timeline: &Rc<Timeline>,
    inspect: Callback<Hover>,
    (title, metric, color): (&str, Series, (u8, u8, u8)),
) -> Stack {
    let mut values = metric.samples(app, timeline);
    let age = app.history_age;
    let name = format!("{title} history");
    let latest = if app.performance && age.is_some() {
        values
            .points
            .first()
            .copied()
            .flatten()
            .map(|value| (format!("{title} now"), metric.format(Some(value))))
    } else {
        None
    };
    let title = age.map_or_else(|| title.to_string(), |age| format!("{title}, {age} s ago"));
    let peak = values.peak();
    let value = metric.format(values.value());
    metric.scale(&mut values, peak);
    let (height, style) = if app.performance {
        (Length::Fill(1.0), Chart::Plot)
    } else {
        (Length::Fixed(24.0), Chart::Preview)
    };
    let graph = column()
        .name(name)
        .width(Length::Fill(1.0))
        .height(height)
        .child(chart(app, values, color, style).height(height))
        .on_hover(inspect);
    if app.performance {
        let axis = row()
            .spacing(8.0)
            .child(caption("30 s ago").width(Length::Fill(1.0)));
        let axis = match latest {
            Some((title, value)) => axis.child(caption(title)).child(caption(value)),
            None => axis.child(caption("Now")),
        };
        return panel()
            .height(height)
            .padding(16.0)
            .spacing(6.0)
            .child(
                row()
                    .align(Align::Center)
                    .spacing(12.0)
                    .child(label(title).size(18.0))
                    .child(
                        caption(format!("30 s peak  {}", metric.format(peak)))
                            .width(Length::Fill(1.0)),
                    )
                    .child(label(value).size(24.0)),
            )
            .child(graph)
            .child(axis);
    }
    column()
        .width(Length::Fill(1.0))
        .spacing(2.0)
        .child(caption(title))
        .child(label(value).size(21.0))
        .child(graph)
}

fn throughput(
    app: &Monitor,
    timeline: &Rc<Timeline>,
    inspect: Callback<Hover>,
    (incoming, first): (&str, Series),
    (outgoing, second): (&str, Series),
) -> Stack {
    let (name, _, color @ (r, g, b)) = app.resource.summary();
    let mut input = first.samples(app, timeline);
    let mut output = second.samples(app, timeline);
    let peak = input
        .peak()
        .into_iter()
        .chain(output.peak())
        .reduce(f64::max);
    let title = app.history_age.map_or_else(
        || format!("{name} throughput"),
        |age| format!("{name}, {age} s ago"),
    );
    let readout = |label_text: &str, series: &Series, values: &Samples, dashed| {
        let marker = drawing(move |draw| {
            let color = Color::Adaptive(r, g, b, 255, Contrast::Text);
            let points = [(0.0, 4.0), (36.0, 4.0)];
            if dashed {
                dashed_line(draw, &points, color);
            } else {
                draw.line(points[0], points[1], 2.0, color);
            }
        })
        .width(Length::Fixed(36.0))
        .height(Length::Fixed(8.0));
        row()
            .align(Align::Center)
            .spacing(8.0)
            .width(Length::Fill(1.0))
            .child(marker)
            .child(caption(label_text))
            .child(label(series.format(values.value())).size(19.0))
    };
    let legend = row()
        .child(readout(incoming, &first, &input, false))
        .child(readout(outgoing, &second, &output, true));
    let mut axis = row()
        .spacing(8.0)
        .child(caption("30 s ago").width(Length::Fill(1.0)));
    if app.history_age.is_some()
        && let (Some(Some(received)), Some(Some(sent))) =
            (input.points.first(), output.points.first())
    {
        axis = axis
            .child(caption(format!("{incoming} now")))
            .child(caption(first.format(Some(*received))))
            .child(caption(format!("{outgoing} now")))
            .child(caption(second.format(Some(*sent))));
    } else {
        axis = axis.child(caption("Now"));
    }
    first.scale(&mut input, peak);
    second.scale(&mut output, peak);
    panel()
        .height(Length::Fill(1.0))
        .padding(16.0)
        .spacing(8.0)
        .child(
            row()
                .align(Align::Center)
                .child(label(title).size(18.0).width(Length::Fill(1.0)))
                .child(caption(format!("30 s peak  {}", first.format(peak)))),
        )
        .child(legend)
        .child(
            column()
                .name(format!("{name} history"))
                .width(Length::Fill(1.0))
                .height(Length::Fill(1.0))
                .child(
                    chart(app, input, color, Chart::Throughput(output)).height(Length::Fill(1.0)),
                )
                .on_hover(inspect),
        )
        .child(axis)
}

fn rate(bytes: u64) -> String {
    let mut text = byte_size(bytes);
    text.push_str("/s");
    text
}

fn byte_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = "B";
    for next in ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    format!("{value:.1} {unit}")
}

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

fn performance(app: &Monitor, cx: &ViewContext<Monitor>) -> Stack {
    let timeline = Timeline::new(app);
    let previews = Rc::clone(&timeline);
    let inspect = inspection(app.history_age, cx.callback(Message::Inspect));
    let rail = cx
        .list(Resource::ALL.len(), 60.0, move |app: &Monitor, index, _| {
            let (title, metric, color) = Resource::ALL[index].summary();
            let mut values = metric.samples(app, &previews);
            let value = metric.format(values.value());
            let peak = values.peak();
            metric.scale(&mut values, peak);
            row()
                .padding_xy(12.0, 6.0)
                .align(Align::Center)
                .spacing(8.0)
                .child(
                    column()
                        .width(Length::Fixed(94.0))
                        .spacing(3.0)
                        .child(label(title).size(15.0))
                        .child(caption(value)),
                )
                .child(chart(app, values, color, Chart::Preview).height(Length::Fixed(36.0)))
                .into()
        })
        .name("Resources")
        .width(Length::Fixed(216.0))
        .height(Length::Fill(1.0))
        .selected(Some(app.resource as usize))
        .on_select(cx.callback(|index: usize| Message::Resource(Resource::ALL[index])));
    let mut body = column()
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
        .spacing(12.0);
    let latest = app.model.history.latest.as_ref();
    body = body.child(match app.resource {
        Resource::Disk => throughput(
            app,
            &timeline,
            inspect,
            ("Read", Series::Throughput(|p| p.disk_read)),
            ("Write", Series::Throughput(|p| p.disk_write)),
        ),
        Resource::Network => throughput(
            app,
            &timeline,
            inspect,
            ("Receive", Series::Throughput(|p| p.received)),
            ("Send", Series::Throughput(|p| p.sent)),
        ),
        _ => resource(app, &timeline, inspect, app.resource.summary()),
    });
    let details = panel().padding_xy(16.0, 12.0).spacing(8.0);
    body = match app.resource {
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

fn inspection(age: Option<usize>, report: Callback<Option<usize>>) -> Callback<Hover> {
    // Charts share the last reported second: a leave and a move can arrive in one turn.
    let last = Cell::new(age);
    Callback::new(move |hover: Hover| {
        let age = (hover.phase == HoverPhase::Move)
            .then(|| ((1.0 - hover.fraction_x()) * SPAN as f32).round() as usize);
        if last.replace(age) != age {
            report.call(age);
        }
    })
}

#[test]
fn a_sweep_reports_each_second_once() {
    let reports = Rc::new(std::cell::RefCell::new(Vec::new()));
    let output = Rc::clone(&reports);
    let inspect = inspection(
        None,
        Callback::new(move |age| output.borrow_mut().push(age)),
    );
    for x in 0..300 {
        inspect.call(Hover {
            phase: HoverPhase::Move,
            x: x as f32 + 0.5,
            y: 5.0,
            width: 300.0,
            height: 10.0,
        });
    }
    assert!(
        reports
            .borrow()
            .iter()
            .copied()
            .eq((0..=SPAN).rev().map(Some))
    );
}

const COMMAND_SIZE: f32 = 28.0;

pub fn title_command(name: &str, glyph: char) -> Stack {
    subtle(row())
        .align(Align::Center)
        .justify(Align::Center)
        .width(Length::Fixed(COMMAND_SIZE))
        .height(Length::Fixed(COMMAND_SIZE))
        .name(name)
        .child(icon(glyph).size(16.0))
}

fn page_tabs(app: &Monitor, cx: &ViewContext<Monitor>) -> Stack {
    let tab = |name, performance| {
        let selected = app.performance == performance;
        let tab = if selected {
            row().style(
                Style::new()
                    .fill(Color::ControlFill)
                    .stroke(Color::Adaptive(0, 0, 0, 0, Contrast::Highlight)),
            )
        } else {
            subtle(row())
                .corner_radius(0.0)
                .style(Style::new().foreground(Color::TextSecondary))
                .hover(Style::new().fill(Color::SubtleFillSelected))
        };
        tab.align(Align::Center)
            .padding_xy(14.0, 0.0)
            .height(Length::Fixed(COMMAND_SIZE))
            .role(Role::Tab)
            .selected(selected)
            .on_click(cx.callback(move |()| Message::Performance(performance)))
            .child(label(name))
    };
    row()
        .role(Role::TabList)
        .roving(Roving::Select)
        .spacing(4.0)
        .child(tab("Processes", false))
        .child(tab("Performance", true))
}

fn search_bar(app: &Monitor, size: Vector2, cx: &ViewContext<Monitor>) -> Element {
    let status = if app.unavailable {
        "Unavailable".into()
    } else if let Some(outline) = &app.outline {
        format!("PID {}", outline.target.pid)
    } else if app.stopped.is_some() {
        "Stopped".into()
    } else if app.paused {
        "Paused".into()
    } else {
        match app.mode {
            Mode::Demo => "Demo",
            Mode::Replay => "Replay",
            Mode::Live => "",
        }
        .into()
    };
    let clear = cx.callback(|()| Message::Search(String::new()));
    let field = text_input(app.model.filter.clone())
        .id("search")
        .name("Search processes")
        .placeholder("Search processes")
        .padding_xy(COMMAND_SIZE, 0.0)
        .corner_radius(Metric::CornerRadius)
        .style(Style::new().fill(Color::ControlAltFill))
        .focused(Style::new().stroke(Color::Accent))
        .on_key(VirtualKey::Enter, cx.callback(|()| Message::OpenFirst))
        .on_key(VirtualKey::Escape, clear.clone())
        .on_change(cx.callback(Message::Search));
    let end: Element = if app.model.filter.is_empty() {
        row().padding_xy(8.0, 0.0).child(caption("Ctrl+F")).into()
    } else {
        title_command("Clear search", '\u{E711}')
            .tooltip("Clear search")
            .on_click(clear)
            .into()
    };
    let adornments = row()
        .align(Align::Center)
        .child(
            row()
                .padding_xy(8.0, 0.0)
                .child(icon('\u{E721}').size(12.0).color(Color::TextSecondary)),
        )
        .child(row().width(Length::Fill(1.0)))
        .child(end);
    row()
        .align(Align::Center)
        .spacing(8.0)
        .child(caption(status).width(Length::Fill(1.0)))
        .child(
            grid()
                .width(Length::Fixed((size.x * 0.6).clamp(200.0, 360.0)))
                .height(Length::Fixed(COMMAND_SIZE))
                .columns([Length::Fill(1.0)])
                .rows([Length::Fill(1.0)])
                .cell(0, 0, field)
                .cell(0, 0, adornments),
        )
        .into()
}

pub fn view(app: &Monitor, cx: &ViewContext<Monitor>) -> Element {
    let find = Shortcut::new(VirtualKey::Letter(b'F')).ctrl();
    let search = cx.callback(|()| Message::Find);
    let (action, glyph) = if app.paused {
        ("Resume", '\u{E768}')
    } else {
        ("Pause", '\u{E769}')
    };
    let toolbar = row()
        .on_key(find, search.clone())
        .padding_xy(12.0, 4.0)
        .align(Align::Center)
        .spacing(8.0)
        .child(icon('\u{E9D9}').color(Color::AccentText).size(22.0))
        .child(page_tabs(app, cx))
        .child(
            cx.responsive(search_bar)
                .width(Length::Fill(1.0))
                .height(Length::Fixed(COMMAND_SIZE)),
        )
        .children((app.mode == Mode::Live).then(|| finder::control(app, cx)))
        .child(
            title_command(action, glyph)
                .tooltip(action)
                .enabled(app.stopped.is_none())
                .on_click(cx.callback(|()| Message::Pause)),
        );
    window(cx.responsive(page).on_key(find, search))
        .title_bar(toolbar)
        .min_width(800.0)
        .min_height(420.0)
        .into()
}

fn page(app: &Monitor, size: Vector2, cx: &ViewContext<Monitor>) -> Element {
    // Share extra height between the table and the surrounding whitespace up to 540 DIPs.
    let inset = (8.0 + (size.y - 420.0) / 10.0).clamp(8.0, 20.0);
    let mut page = column().padding(inset).spacing(inset.min(16.0));
    if app.performance {
        page = page.child(performance(app, cx));
    } else {
        let (cards, body) = processes(app, cx, inset);
        page = page.child(cards).child(body);
    }
    if let Some(status) = &app.stopped {
        page = page.child(label(status.clone()).wrap());
    }
    page.into()
}

fn processes(app: &Monitor, cx: &ViewContext<Monitor>, inset: f32) -> (Stack, Stack) {
    let model = &app.model;
    let timeline = Timeline::new(app);
    let inspect = inspection(app.history_age, cx.callback(Message::Inspect));
    let tiles = Resource::ALL.map(|kind| {
        let tile = resource(app, &timeline, inspect.clone(), kind.summary());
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
                ["Groups", "Tree", "List"],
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
        body = body.child(process_table(app, cx));
    }
    if let Some(index) = model.selected_row() {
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

fn column_value(name: &str, value: String) -> Stack {
    column()
        .spacing(3.0)
        .child(caption(name))
        .child(label(value))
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
        .child(label(text))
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
            heat(format!("{percent:.1}%"), CPU, percent)
        }
        Column::WorkingSet => heat(
            byte_size(value),
            MEMORY,
            memory.map_or(0.0, |total| value as f64 / total as f64 * 100.0),
        ),
        Column::Private => label(byte_size(value)).into(),
        Column::Pid => caption(value.to_string()).into(),
        _ => label(value.to_string()).into(),
    }
}

fn process_table(app: &Monitor, cx: &ViewContext<Monitor>) -> Element {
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
        .selected(model.selected_row())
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
