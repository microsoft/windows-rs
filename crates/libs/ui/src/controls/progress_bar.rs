use super::*;

/// A bar showing how much of a task is done. Created with [`progress_bar`].
pub struct ProgressBar {
    frame: Frame,
    fraction: f32,
    indeterminate: bool,
}

/// Creates a progress bar showing `fraction` done, from 0.0 to 1.0.
pub fn progress_bar(fraction: f32) -> ProgressBar {
    ProgressBar {
        frame: Frame::default(),
        fraction,
        indeterminate: false,
    }
}

impl ProgressBar {
    /// Shows that work is underway without showing how much is done, ignoring the fraction: a
    /// segment sweeps across the bar, or stands still in its middle when the system turns
    /// animation off. Assistive technology reads a progress bar with no value.
    ///
    /// The segment is a [`drawing`] that asks for frames, so it repaints without rebuilding the
    /// view and keeps the window animating only while it is visible.
    pub fn indeterminate(mut self) -> Self {
        self.indeterminate = true;
        self
    }
}

impl Framed for ProgressBar {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The time a segment takes to sweep across an indeterminate bar.
const SWEEP: f32 = 2.0;

/// The width of the sweeping segment as a share of the bar.
const SEGMENT: f32 = 0.4;

fn sweep(draw: &Draw) {
    let width = draw.width();
    let segment = width * SEGMENT;
    let left = if draw.animate() {
        draw.request_frame();
        let phase = draw.elapsed().as_secs_f32() % SWEEP / SWEEP;
        (width + segment) * phase - segment
    } else {
        (width - segment) / 2.0
    };
    draw.fill(left, 0.0, segment, draw.height(), Color::Accent);
}

impl From<ProgressBar> for Element {
    fn from(value: ProgressBar) -> Self {
        let stack = row().align(Align::Center).min_width(100.0).min_height(4.0);
        let stack = if value.indeterminate {
            stack.role(Role::ProgressBar).child(
                drawing(sweep)
                    .width(Length::Fill(1.0))
                    .height(Length::Fixed(4.0)),
            )
        } else {
            let fraction = if value.fraction.is_nan() {
                0.0
            } else {
                value.fraction.clamp(0.0, 1.0)
            };
            stack
                .role(Role::ProgressBar)
                .range(RangeValue {
                    value: fraction.into(),
                    min: 0.0,
                    max: 1.0,
                    small_change: 0.0,
                    large_change: 0.0,
                })
                .child(
                    row()
                        .width(Length::Fill(fraction))
                        .height(Length::Fixed(4.0))
                        .corner_radius(2.0)
                        .style(Style::new().fill(Color::Accent))
                        .disabled(Style::new().fill(Color::AccentDisabled)),
                )
                .child(
                    row()
                        .width(Length::Fill(1.0 - fraction))
                        .height(Length::Fixed(1.0))
                        .style(Style::new().fill(Color::ControlStrongStroke))
                        .disabled(Style::new().fill(Color::ControlStrongStrokeDisabled)),
                )
        };
        value.frame.apply(stack)
    }
}
