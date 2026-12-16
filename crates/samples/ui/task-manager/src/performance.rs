use crate::model::{HISTORY_SECONDS, History, HistoryPoint, ProcessorId, SECOND};
use std::rc::Rc;
use windows_canvas::{Brush, ColorF, Ellipse, PathBuilder, Rect, Vector2};
use windows_text::TextFormat;
use windows_ui::canvas::{CanvasContext, canvas};
use windows_ui::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Metric {
    #[default]
    Cpu,
    Memory,
}

impl Metric {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "Memory",
        }
    }

    fn value(self, point: &HistoryPoint) -> Option<f64> {
        match self {
            Self::Cpu => point.cpu,
            Self::Memory => point.memory,
        }
    }

    /// The latest value, formatted.
    pub fn summary(self, history: &History) -> String {
        history
            .points
            .back()
            .and_then(|point| self.value(point))
            .map_or_else(|| "--".into(), |value| format!("{value:.1}%"))
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CpuView {
    #[default]
    Overall,
    Logical,
}

pub fn description(history: &History, metric: Metric, cpu_view: CpuView) -> String {
    let Some(latest) = &history.latest else {
        return "System metrics are not available in this recording or have not arrived yet."
            .into();
    };
    match (metric, cpu_view) {
        (Metric::Cpu, CpuView::Logical) => {
            if let Some(error) = &latest.logical_cpu_error {
                return format!("Logical CPU unavailable: {error}");
            }
            let Some(cpus) = &latest.logical_cpus else {
                return "Waiting for logical processor data. Version-1 and version-2 recordings \
                        do not contain it."
                    .into();
            };
            let errors: Vec<_> = cpus.iter().filter(|cpu| cpu.error.is_some()).collect();
            if let Some(first) = errors.first() {
                return format!(
                    "{} counters unavailable. N{}:{}: {}",
                    errors.len(),
                    first.id.node,
                    first.id.number,
                    first.error.as_deref().unwrap()
                );
            }
            format!(
                "{} logical processors. Labels are NUMA node:number. Processor time, not \
                 frequency-adjusted utilization.",
                cpus.len()
            )
        }
        (Metric::Cpu, CpuView::Overall) => latest.cpu_error.as_ref().map_or_else(
            || {
                if latest.cpu_percent.is_some() {
                    "Total processor time across logical processors. Not frequency-adjusted \
                     utilization."
                        .into()
                } else {
                    "Waiting for two CPU samples at least a second apart.".into()
                }
            },
            |error| format!("CPU unavailable: {error}"),
        ),
        (Metric::Memory, _) => match &latest.memory {
            Some(memory) => format!(
                "{:.1} GB in use  |  {:.1} GB available  |  {:.1} GB total physical",
                (memory.total - memory.available) as f64 / 1_073_741_824.0,
                memory.available as f64 / 1_073_741_824.0,
                memory.total as f64 / 1_073_741_824.0,
            ),
            None => format!(
                "Memory unavailable: {}",
                latest.memory_error.as_deref().unwrap()
            ),
        },
    }
}

/// A plot's grid and line runs, in coordinates local to its `width` by `height` area. Missing
/// observations split the line into runs.
struct Plot {
    columns: usize,
    rows: usize,
    runs: Vec<Vec<(f32, f32)>>,
}

/// The fewest seconds of history the chart zooms in to.
pub const MIN_SPAN: f64 = 10.0;

/// The span after `notches` of Ctrl+wheel. Turning away from the user zooms in by 20% a notch,
/// so a touchpad's fractions of a notch zoom smoothly.
pub fn zoom(span: f64, notches: f32) -> f64 {
    (span * 0.8f64.powf(f64::from(notches))).clamp(MIN_SPAN, HISTORY_SECONDS as f64)
}

fn age(latest: &HistoryPoint, point: &HistoryPoint) -> f64 {
    (latest.sampled_at - point.sampled_at) as f64 / SECOND as f64
}

/// The sample nearest the pointer at `fraction` of the chart's width, as its age in seconds
/// and value.
pub fn inspect(
    history: &History,
    metric: Metric,
    span: f64,
    fraction: f32,
) -> Option<(f64, Option<f64>)> {
    let latest = history.points.back()?;
    let target = (1.0 - f64::from(fraction)) * span;
    history
        .points
        .iter()
        .map(|point| (age(latest, point), metric.value(point)))
        .filter(|(age, _)| *age <= span)
        .min_by(|a, b| (a.0 - target).abs().total_cmp(&(b.0 - target).abs()))
}

fn plot(
    history: &History,
    series: Series,
    span: f64,
    width: f32,
    height: f32,
    dense: bool,
) -> Plot {
    let (columns, rows) = if dense {
        (
            ((width / 40.0) as usize).clamp(1, 12),
            ((height / 20.0) as usize).clamp(1, 10),
        )
    } else {
        (12, 10)
    };
    let mut runs = Vec::new();
    if let Some(latest) = history.points.back() {
        let mut run = Vec::new();
        for point in &history.points {
            let age = age(latest, point);
            if age > span {
                continue;
            }
            match series.value(point) {
                Some(value) => run.push((
                    width - width * (age / span) as f32,
                    height - height * value as f32 / 100.0,
                )),
                None if run.is_empty() => {}
                None => runs.push(std::mem::take(&mut run)),
            }
        }
        if !run.is_empty() {
            runs.push(run);
        }
    }
    Plot {
        columns,
        rows,
        runs,
    }
}

#[derive(Clone, Copy)]
enum Series {
    Metric(Metric),
    Logical(ProcessorId),
}

impl Series {
    fn value(self, point: &HistoryPoint) -> Option<f64> {
        match self {
            Self::Metric(metric) => metric.value(point),
            Self::Logical(id) => point.logical_cpu(id),
        }
    }
}

fn logical_label(history: &History, id: ProcessorId, value: bool) -> String {
    let mut text = format!("N{}:{}", id.node, id.number);
    if value {
        let value = history
            .points
            .back()
            .and_then(|point| point.logical_cpu(id));
        text.push_str(&value.map_or_else(|| "  --".into(), |value| format!("  {value:.0}%")));
    }
    text
}

/// The chart for the selected metric and view, showing the last `span` seconds. In the
/// overall view, `hover` is where the pointer is across its width, which the chart marks.
pub fn chart(
    history: &Rc<History>,
    metric: Metric,
    cpu_view: CpuView,
    span: f64,
    hover: Option<f32>,
    format: &Rc<TextFormat>,
) -> Stack {
    let history = Rc::clone(history);
    let (name, chart) = if metric == Metric::Cpu && cpu_view == CpuView::Logical {
        let format = Rc::clone(format);
        (
            "Logical processor usage",
            canvas(move |ctx| draw_logical(ctx, &history, span, &format)),
        )
    } else {
        (
            "Usage history",
            canvas(move |ctx| {
                let rect = Rect::from_xywh(1.0, 1.0, ctx.width() - 2.0, ctx.height() - 2.0);
                let series = Series::Metric(metric);
                let plots = Plots::new(ctx)?.add(rect, &history, series, span, false);
                let brushes = Brushes::new(ctx)?;
                plots.draw(ctx, &brushes)?;
                if let Some((age, value)) =
                    hover.and_then(|fraction| inspect(&history, metric, span, fraction))
                {
                    let x = rect.right - rect.width() * (age / span) as f32;
                    ctx.draw_line(
                        Vector2::new(x, rect.top),
                        Vector2::new(x, rect.bottom),
                        &brushes.text,
                        1.0,
                    );
                    if let Some(value) = value {
                        let y = rect.bottom - rect.height() * value as f32 / 100.0;
                        let dot = Ellipse::circle(Vector2::new(x, y), 3.5);
                        ctx.fill_ellipse(&dot, &brushes.line);
                    }
                }
                Ok(())
            }),
        )
    };
    column()
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
        .name(name)
        .child(chart.width(Length::Fill(1.0)).height(Length::Fill(1.0)))
}

struct Brushes {
    grid: Brush,
    line: Brush,
    fill: Brush,
    text: Brush,
}

impl Brushes {
    fn new(ctx: &CanvasContext) -> Result<Self> {
        let line = ctx.color(Color::Accent);
        Ok(Self {
            grid: ctx.create_solid_brush(ctx.color(Color::ControlStroke))?,
            line: ctx.create_solid_brush(line)?,
            fill: ctx.create_solid_brush(ColorF::new(line.r, line.g, line.b, 0.12))?,
            text: ctx.create_solid_brush(ctx.color(Color::Text))?,
        })
    }
}

/// Every logical-processor plot and label in one canvas, in a grid fitted to its aspect ratio.
fn draw_logical(
    ctx: &CanvasContext,
    history: &History,
    span: f64,
    format: &TextFormat,
) -> Result<()> {
    let (width, height) = (ctx.width(), ctx.height());
    let count = history.logical_ids().len();
    if count == 0 || width < 4.0 || height < 4.0 {
        return Ok(());
    }
    let brushes = Brushes::new(ctx)?;
    let mut plots = Plots::new(ctx)?;
    let columns = ((count as f32 * width / height).sqrt().round() as usize).clamp(1, count);
    let rows = count.div_ceil(columns);
    let cell_width = width / columns as f32;
    let cell_height = height / rows as f32;
    let header = if cell_width >= 48.0 && cell_height >= 40.0 {
        20.0
    } else {
        0.0
    };
    for (index, id) in history.logical_ids().enumerate() {
        let left = (index % columns) as f32 * cell_width;
        let top = (index / columns) as f32 * cell_height;
        if header > 0.0 {
            ctx.draw_text(
                &logical_label(history, id, cell_width >= 100.0),
                format,
                &Rect::from_xywh(left + 4.0, top, cell_width - 8.0, header),
                &brushes.text,
            );
        }
        if cell_width > 8.0 && cell_height > header + 8.0 {
            let rect = Rect::from_xywh(
                left + 4.0,
                top + header + 2.0,
                cell_width - 8.0,
                cell_height - header - 8.0,
            );
            plots = plots.add(rect, history, Series::Logical(id), span, true);
        }
    }
    plots.draw(ctx, &brushes)
}

/// The paths for any number of plots, so a frame draws each brush once.
struct Plots {
    grid: PathBuilder,
    fill: PathBuilder,
    line: PathBuilder,
    /// Runs of one observation.
    dots: Vec<Vector2>,
    scale: f32,
    /// The grid stroke width in whole device pixels, so grid lines stay sharp at any scale.
    pixels: f32,
}

impl Plots {
    fn new(ctx: &CanvasContext) -> Result<Self> {
        Ok(Self {
            grid: PathBuilder::new(ctx.device())?,
            fill: PathBuilder::new(ctx.device())?,
            line: PathBuilder::new(ctx.device())?,
            dots: Vec::new(),
            scale: ctx.scale(),
            pixels: ctx.scale().round().max(1.0),
        })
    }

    /// Moves a grid line's center so its stroke covers whole device pixels. Canvas origins are
    /// on device pixels because layout rounds element edges.
    fn snap(&self, value: f32) -> f32 {
        let offset = if self.pixels % 2.0 == 1.0 { 0.5 } else { 0.0 };
        ((value * self.scale - offset).round() + offset) / self.scale
    }

    fn add(
        mut self,
        rect: Rect,
        history: &History,
        series: Series,
        span: f64,
        dense: bool,
    ) -> Self {
        let plot = plot(history, series, span, rect.width(), rect.height(), dense);
        let (left, top) = (self.snap(rect.left), self.snap(rect.top));
        let (right, bottom) = (self.snap(rect.right), self.snap(rect.bottom));
        for column in 1..plot.columns {
            let x = self.snap(rect.left + rect.width() * column as f32 / plot.columns as f32);
            self.grid = (self.grid.begin_hollow(Vector2::new(x, top)))
                .line_to(Vector2::new(x, bottom))
                .end_open();
        }
        for row in 1..plot.rows {
            let y = self.snap(rect.top + rect.height() * row as f32 / plot.rows as f32);
            self.grid = (self.grid.begin_hollow(Vector2::new(left, y)))
                .line_to(Vector2::new(right, y))
                .end_open();
        }
        self.grid = (self.grid.begin_hollow(Vector2::new(left, top)))
            .line_to(Vector2::new(right, top))
            .line_to(Vector2::new(right, bottom))
            .line_to(Vector2::new(left, bottom))
            .close();
        let at = |(x, y): (f32, f32)| Vector2::new(rect.left + x, rect.top + y);
        for run in &plot.runs {
            let (first, last) = (at(run[0]), at(run[run.len() - 1]));
            if run.len() == 1 {
                self.dots.push(first);
                continue;
            }
            let mut fill = self.fill.begin(Vector2::new(first.x, rect.bottom));
            let mut line = self.line.begin_hollow(first);
            for point in run.iter().map(|point| at(*point)) {
                fill = fill.line_to(point);
                line = line.line_to(point);
            }
            self.fill = fill.line_to(Vector2::new(last.x, rect.bottom)).close();
            self.line = line.end_open();
        }
        self
    }

    fn draw(self, ctx: &CanvasContext, brushes: &Brushes) -> Result<()> {
        ctx.draw_path(&self.grid.build()?, &brushes.grid, self.pixels / self.scale);
        ctx.fill_path(&self.fill.build()?, &brushes.fill);
        ctx.draw_path(&self.line.build()?, &brushes.line, 1.5);
        for dot in self.dots {
            ctx.fill_ellipse(&Ellipse::circle(dot, 1.5), &brushes.line);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;
    use crate::source::demo;

    #[test]
    fn missing_observations_split_runs_without_filling_gaps() {
        let mut model = Model::default();
        for sequence in 1..=6 {
            let mut frame = demo(sequence, 2);
            if sequence == 4 {
                let system = frame.system.as_mut().unwrap();
                system.cpu_percent = None;
            }
            model.apply(frame).unwrap();
        }
        // The first sample has no CPU value; the fourth is missing.
        let plot = plot(
            &model.history,
            Series::Metric(Metric::Cpu),
            HISTORY_SECONDS as f64,
            100.0,
            50.0,
            false,
        );
        let lengths: Vec<_> = plot.runs.iter().map(Vec::len).collect();
        assert_eq!(lengths, [2, 2]);
        let last = plot.runs[1][1];
        assert_eq!(last.0, 100.0);
        assert!((0.0..=50.0).contains(&last.1));
    }

    #[test]
    fn zooming_shows_and_inspects_only_the_recent_span() {
        let mut model = Model::default();
        for sequence in 1..=30 {
            model.apply(demo(sequence, 2)).unwrap();
        }
        let history = &model.history;
        let series = Series::Metric(Metric::Cpu);
        let all = plot(history, series, HISTORY_SECONDS as f64, 100.0, 50.0, false);
        let recent = plot(history, series, MIN_SPAN, 100.0, 50.0, false);
        let count = |plot: &Plot| plot.runs.iter().map(Vec::len).sum::<usize>();
        assert_eq!(count(&recent), MIN_SPAN as usize + 1);
        assert!(count(&all) > count(&recent));
        assert!(recent.runs[0][0].0.abs() < 1e-3);

        assert_eq!(zoom(MIN_SPAN, 5.0), MIN_SPAN);
        assert_eq!(zoom(HISTORY_SECONDS as f64, -5.0), HISTORY_SECONDS as f64);
        assert!(zoom(30.0, 1.0) < 30.0);

        let (age, value) = inspect(history, Metric::Cpu, MIN_SPAN, 0.0).unwrap();
        assert_eq!(age, MIN_SPAN);
        assert!(value.is_some());
        assert_eq!(inspect(history, Metric::Cpu, MIN_SPAN, 1.0).unwrap().0, 0.0);
    }
}
