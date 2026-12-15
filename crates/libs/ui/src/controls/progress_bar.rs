use super::*;

/// A bar showing how much of a task is done. Created with [`progress_bar`].
pub struct ProgressBar {
    frame: Frame,
    fraction: f32,
}

/// Creates a progress bar showing `fraction` done, from 0.0 to 1.0.
pub fn progress_bar(fraction: f32) -> ProgressBar {
    ProgressBar {
        frame: Frame::default(),
        fraction,
    }
}

impl Framed for ProgressBar {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl From<ProgressBar> for Element {
    fn from(value: ProgressBar) -> Self {
        let fraction = if value.fraction.is_nan() {
            0.0
        } else {
            value.fraction.clamp(0.0, 1.0)
        };
        let stack = row()
            .role(Role::ProgressBar(RangeValue {
                value: fraction.into(),
                min: 0.0,
                max: 1.0,
                small_change: 0.0,
                large_change: 0.0,
            }))
            .align(Align::Center)
            .min_width(100.0)
            .min_height(4.0)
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
            );
        value.frame.apply(stack)
    }
}
