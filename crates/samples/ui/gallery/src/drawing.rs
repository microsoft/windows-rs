use super::*;
use std::time::Duration;

/// A load history drawn as a chart, sampled by a timer while recording. Dragging over the chart or
/// pressing the arrow keys inspects a sample.
#[derive(Default)]
pub struct Chart {
    samples: Vec<f32>,
    /// The task that takes the next sample while recording.
    recording: Option<Task>,
    /// The inspected sample, or the latest when `None`.
    selected: Option<usize>,
    /// How many samples have been taken.
    taken: u32,
}

#[derive(Clone)]
pub enum ChartMessage {
    Record,
    Sample,
    Select(usize),
}

const CHART_SAMPLES: usize = 60;
const CHART_WIDTH: f32 = 360.0;
const CHART_HEIGHT: f32 = 120.0;

fn sample(cx: &Context<Chart>) -> Task {
    let timer = cx.timer(Duration::from_millis(200));
    cx.spawn(async move {
        timer.await;
        ChartMessage::Sample
    })
}

impl Chart {
    /// A made-up load percentage: two waves and some noise.
    fn next(&mut self) -> f32 {
        self.taken += 1;
        let t = self.taken as f32 * 0.2;
        let noise = (self.taken.wrapping_mul(2_654_435_761) >> 22) as f32 / 1024.0 - 0.5;
        (50.0 + 25.0 * (t * 0.7).sin() + 12.0 * (t * 2.3).sin() + 10.0 * noise).clamp(0.0, 100.0)
    }
}

impl Component for Chart {
    type Message = ChartMessage;

    fn update(&mut self, message: ChartMessage, cx: &mut Context<Self>) {
        match message {
            ChartMessage::Record => {
                if self.recording.take().is_none() {
                    self.recording = Some(sample(cx));
                }
            }
            ChartMessage::Sample => {
                let value = self.next();
                self.samples.push(value);
                if self.samples.len() > CHART_SAMPLES {
                    self.samples.remove(0);
                    self.selected = self.selected.map(|index| index.saturating_sub(1));
                }
                // Samples arrive only while recording: pausing drops the task.
                self.recording = Some(sample(cx));
            }
            ChartMessage::Select(index) => {
                self.selected = (index + 1 < self.samples.len()).then_some(index);
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let count = self.samples.len();
        let selected = self.selected.unwrap_or(count.saturating_sub(1));
        let status = match self.samples.get(selected) {
            Some(value) => format!("Sample {} of {count}: {value:.0}%", selected + 1),
            None => "No samples".to_string(),
        };
        let samples = self.samples.clone();
        let chart = drawing(move |draw| {
            let (width, height) = (draw.width(), draw.height());
            for line in 1..4 {
                let y = (height * line as f32 / 4.0).round() + 0.5;
                draw.line((0.0, y), (width, y), 1.0, Color::ControlStroke);
            }
            let step = width / (CHART_SAMPLES - 1) as f32;
            let start = CHART_SAMPLES - samples.len();
            let points: Vec<_> = samples
                .iter()
                .enumerate()
                .map(|(index, value)| {
                    (
                        (start + index) as f32 * step,
                        height * (1.0 - value / 100.0),
                    )
                })
                .collect();
            if let (Some(first), Some(last)) = (points.first(), points.last()) {
                let mut area = points.clone();
                area.extend([(last.0, height), (first.0, height)]);
                draw.polygon(&area, Color::SubtleFillPressed);
                draw.polyline(&points, 2.0, Color::Accent);
                let x = points[selected].0;
                draw.line((x, 0.0), (x, height), 1.0, Color::Text);
            }
            draw.stroke(
                0.5,
                0.5,
                width - 1.0,
                height - 1.0,
                1.0,
                Color::ControlStrongStroke,
            );
        })
        .width(Length::Fixed(CHART_WIDTH))
        .height(Length::Fixed(CHART_HEIGHT));

        let select = |index: usize| cx.message(ChartMessage::Select(index));
        let last = count.saturating_sub(1);
        let mut scrubber = column()
            .child(chart)
            .name("Load history")
            .value(status.clone());
        if count > 0 {
            let start = CHART_SAMPLES - count;
            let pick = cx.callback(move |drag: Drag| {
                let step = CHART_WIDTH / (CHART_SAMPLES - 1) as f32;
                let index = ((drag.x / step).round() as usize).clamp(start, CHART_SAMPLES - 1);
                ChartMessage::Select(index - start)
            });
            scrubber = scrubber
                .role(Role::Slider)
                .range(RangeValue {
                    value: selected as f64,
                    min: 0.0,
                    max: last as f64,
                    small_change: 1.0,
                    large_change: 10.0,
                })
                .on_drag(pick)
                .on_set_value(cx.callback(move |to: f64| {
                    ChartMessage::Select((to.round().max(0.0) as usize).min(last))
                }))
                .on_key(VirtualKey::Left, select(selected.saturating_sub(1)))
                .on_key(VirtualKey::Right, select((selected + 1).min(last)))
                .on_key(VirtualKey::Home, select(0))
                .on_key(VirtualKey::End, select(last));
        }

        let history = card("Load history")
            .child(
                row()
                    .spacing(8.0)
                    .align(Align::Center)
                    .child(
                        button(if self.recording.is_some() {
                            "Pause"
                        } else {
                            "Record"
                        })
                        .width(Length::Fixed(80.0))
                        .on_click(cx.message(ChartMessage::Record)),
                    )
                    .child(label(status)),
            )
            .child(scrubber);
        cards([history])
    }
}
