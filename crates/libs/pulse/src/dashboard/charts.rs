use super::*;
use model::{HistoryPoint, SECOND};

const SPAN: usize = 30;
pub(super) const CPU: (u8, u8, u8) = (10, 148, 134);
pub(super) const MEMORY: (u8, u8, u8) = (139, 117, 232);
const DISK: (u8, u8, u8) = (184, 112, 12);
const NETWORK: (u8, u8, u8) = (50, 128, 204);
const GPU: (u8, u8, u8) = (208, 83, 126);
const GUIDE: Color = Color::Adaptive(128, 128, 128, 40, Contrast::Highlight);
const WINDOW: u64 = SPAN as u64 * SECOND;

pub(super) struct Timeline {
    ages: Vec<u64>,
    selected: Option<usize>,
}

impl Timeline {
    pub(super) fn new(app: &Monitor) -> Rc<Self> {
        Self::from_times(
            app.model.history.points.iter().rev().map(|p| p.sampled_at),
            app.history_age,
        )
    }

    pub(super) fn from_times(times: impl Iterator<Item = u64>, age: Option<usize>) -> Rc<Self> {
        let mut ages = Vec::with_capacity(times.size_hint().0);
        let mut times = times.peekable();
        if let Some(&latest) = times.peek() {
            for time in times {
                let age = latest - time;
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
        let target = age.unwrap_or(0) as u64 * SECOND;
        let selected = ages
            .iter()
            .enumerate()
            .filter(|&(_, &age)| age <= WINDOW && age.abs_diff(target) <= 3 * SECOND / 4)
            .min_by_key(|(_, age)| age.abs_diff(target))
            .map(|(index, _)| index);
        Rc::new(Self { ages, selected })
    }

    pub(super) fn samples(
        self: &Rc<Self>,
        app: &Monitor,
        read: impl Fn(&HistoryPoint) -> Option<f64>,
    ) -> Samples {
        self.series(app.model.history.points.iter().rev().map(read))
    }

    pub(super) fn series(self: &Rc<Self>, values: impl Iterator<Item = Option<f64>>) -> Samples {
        Samples {
            timeline: Rc::clone(self),
            points: values.take(self.ages.len()).collect(),
        }
    }
}

pub(super) struct Samples {
    timeline: Rc<Timeline>,
    points: Vec<Option<f64>>,
}

impl Samples {
    pub(super) fn value(&self) -> Option<f64> {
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

pub(super) fn percent(value: Option<f64>) -> String {
    value.map_or_else(|| "--".into(), |v| format!("{v:.1}%"))
}

pub(super) enum Chart {
    Preview,
    RatePreview,
    Plot,
    Scaled,
    Throughput(Samples, Option<f64>),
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

pub(super) fn chart(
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
    graph(values, (red, green, blue), style, age, start)
}

pub(super) fn graph(
    values: Samples,
    (red, green, blue): (u8, u8, u8),
    style: Chart,
    age: Option<usize>,
    start: Option<Instant>,
) -> Drawing {
    let (grid, scale) = match &style {
        Chart::Preview | Chart::Sparkline => (false, 1.0),
        Chart::Plot => (true, 1.0),
        Chart::Scaled => (true, rate_scale(values.peak())),
        Chart::RatePreview => (false, rate_scale(values.peak())),
        Chart::Throughput(_, peak) => (true, rate_scale(*peak)),
    };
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
                    let percent = (value * scale).clamp(0.0, 100.0) as f32;
                    let y = 3.0 + (draw.height() - 6.0) * (1.0 - percent / 100.0);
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
        if let Chart::Throughput(second, _) = &style {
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
    pub(super) const ALL: [Self; 5] = [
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

    fn preview(&self) -> Chart {
        match self {
            Self::Percent(_) => Chart::Preview,
            Self::Throughput(_) => Chart::RatePreview,
        }
    }
}

pub(super) fn preview(app: &Monitor, timeline: &Rc<Timeline>, kind: Resource) -> Stack {
    let (title, metric, color) = kind.summary();
    let values = metric.samples(app, timeline);
    let value = metric.format(values.value());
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
        .child(chart(app, values, color, metric.preview()).height(Length::Fixed(36.0)))
}

pub(super) fn plot(app: &Monitor, timeline: &Rc<Timeline>, inspect: Callback<Hover>) -> Stack {
    match app.resource {
        Resource::Disk => throughput(
            app,
            timeline,
            inspect,
            ("Read", Series::Throughput(|p| p.disk_read)),
            ("Write", Series::Throughput(|p| p.disk_write)),
        ),
        Resource::Network => throughput(
            app,
            timeline,
            inspect,
            ("Receive", Series::Throughput(|p| p.received)),
            ("Send", Series::Throughput(|p| p.sent)),
        ),
        kind => resource(app, timeline, inspect, kind),
    }
}

pub(super) fn resource(
    app: &Monitor,
    timeline: &Rc<Timeline>,
    inspect: Callback<Hover>,
    kind: Resource,
) -> Stack {
    let (title, metric, color) = kind.summary();
    let values = metric.samples(app, timeline);
    let value = metric.format(values.value());
    let graph = |values, height, style| {
        column()
            .name(format!("{title} history"))
            .width(Length::Fill(1.0))
            .height(height)
            .child(chart(app, values, color, style).height(height))
            .on_hover(inspect)
    };
    let heading = app
        .history_age
        .map_or_else(|| title.to_string(), |age| format!("{title}, {age} s ago"));
    if !app.performance {
        return column()
            .width(Length::Fill(1.0))
            .spacing(2.0)
            .child(caption(heading))
            .child(label(value).size(21.0))
            .child(graph(values, Length::Fixed(24.0), metric.preview()));
    }

    let axis = row()
        .spacing(8.0)
        .child(caption("30 s ago").width(Length::Fill(1.0)));
    let axis = if app.history_age.is_some()
        && let Some(Some(now)) = values.points.first()
    {
        axis.child(caption(format!("{title} now")))
            .child(caption(metric.format(Some(*now))))
    } else {
        axis.child(caption("Now"))
    };
    let peak = metric.format(values.peak());
    panel()
        .height(Length::Fill(1.0))
        .padding(16.0)
        .spacing(6.0)
        .child(
            row()
                .align(Align::Center)
                .spacing(12.0)
                .child(label(heading).size(18.0))
                .child(caption(format!("30 s peak  {peak}")).width(Length::Fill(1.0)))
                .child(label(value).size(24.0)),
        )
        .child(graph(values, Length::Fill(1.0), Chart::Plot))
        .child(axis)
}

fn throughput(
    app: &Monitor,
    timeline: &Rc<Timeline>,
    inspect: Callback<Hover>,
    (incoming, first): (&str, Series),
    (outgoing, second): (&str, Series),
) -> Stack {
    let (name, _, color @ (r, g, b)) = app.resource.summary();
    let input = first.samples(app, timeline);
    let output = second.samples(app, timeline);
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
                    chart(app, input, color, Chart::Throughput(output, peak))
                        .height(Length::Fill(1.0)),
                )
                .on_hover(inspect),
        )
        .child(axis)
}

fn rate_scale(peak: Option<f64>) -> f64 {
    100.0 / peak.unwrap_or_default().max(1.0)
}

fn rate(bytes: u64) -> String {
    let mut text = byte_size(bytes);
    text.push_str("/s");
    text
}

pub(super) fn inspection(age: Option<usize>, report: Callback<Option<usize>>) -> Callback<Hover> {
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
