use super::*;

use std::ops::RangeInclusive;

const THUMB: f32 = 20.0;

/// A control for choosing a number in a range by dragging a thumb along a track, or with the
/// arrow, Page Up, Page Down, Home, and End keys. Created with [`slider`].
pub struct Slider {
    frame: Frame,
    value: f64,
    range: RangeInclusive<f64>,
    step: Option<f64>,
    on_change: Option<Callback<f64>>,
}

/// Creates a slider showing `value` within `range`.
///
/// A NaN value shows the start of the range. A range end before its start, or that is not
/// finite, is treated as the start; a start that is not finite is treated as zero.
pub fn slider(value: f64, range: RangeInclusive<f64>) -> Slider {
    let start = if range.start().is_finite() {
        *range.start()
    } else {
        0.0
    };
    let end = if range.end().is_finite() {
        range.end().max(start)
    } else {
        start
    };
    let value = if value.is_nan() { start } else { value };
    Slider {
        frame: Frame::default(),
        value,
        range: start..=end,
        step: None,
        on_change: None,
    }
}

impl Framed for Slider {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Slider {
    /// Restricts the value to multiples of `step` from the start of the range. The arrow keys
    /// move by one step, or by a hundredth of the range without one. A step that is not positive
    /// and finite is ignored.
    pub fn step(mut self, step: f64) -> Self {
        self.step = (step > 0.0 && step.is_finite()).then_some(step);
        self
    }

    /// Sets the handler invoked with the new value when dragging or a key changes it. Escape or
    /// lost capture during a drag keeps the value reached, as the Win32 trackbar and the WPF
    /// slider do, rather than restoring the value from before the drag.
    pub fn on_change(mut self, callback: Callback<f64>) -> Self {
        self.on_change = Some(callback);
        self
    }
}

impl From<Slider> for Element {
    fn from(value: Slider) -> Self {
        let (min, max) = (*value.range.start(), *value.range.end());
        let span = max - min;
        let current = value.value;
        let step = value.step;
        let snap = move |to: f64| {
            let to = step.map_or(to, |step| min + ((to - min) / step).round() * step);
            to.clamp(min, max)
        };
        let on_change = value.on_change;
        let set = move |to: f64| {
            let to = snap(to);
            if let Some(callback) = &on_change
                && to != current
            {
                callback.call(to);
            }
        };
        let change = |to: f64| {
            let set = set.clone();
            Callback::new(move |()| set(to))
        };
        let on_drag = Callback::new({
            let set = set.clone();
            move |drag: Drag| {
                if drag.phase != DragPhase::Cancel {
                    let fraction = if drag.width > THUMB {
                        ((drag.x - THUMB / 2.0) / (drag.width - THUMB)).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    set(min + f64::from(fraction) * span);
                }
            }
        });
        let small = step.unwrap_or(span / 100.0);
        let large = (span / 10.0).max(small);
        let fraction = if span > 0.0 {
            ((current - min) / span).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let track = |weight: f32, fill: Color, disabled: Color| {
            row()
                .width(Length::Fill(weight))
                .height(Length::Fixed(4.0))
                .corner_radius(2.0)
                .style(Style::new().fill(fill))
                .disabled(Style::new().fill(disabled))
        };
        let thumb = row()
            .width(Length::Fixed(THUMB))
            .height(Length::Fixed(THUMB))
            .corner_radius(THUMB / 2.0)
            .justify(Align::Center)
            .align(Align::Center)
            .style(
                Style::new()
                    .fill(Color::ControlFill)
                    .stroke(Color::ControlStroke),
            )
            .child(
                dot(12.0, Color::Accent, Color::AccentDisabled)
                    .hover(Style::new().fill(Color::AccentHover))
                    .pressed(Style::new().fill(Color::AccentPressed)),
            );
        let stack = row()
            .align(Align::Center)
            .min_width(120.0)
            .min_height(Metric::ControlHeight)
            .corner_radius(Metric::CornerRadius)
            .child(track(fraction, Color::Accent, Color::AccentDisabled))
            .child(thumb)
            .child(track(
                1.0 - fraction,
                Color::ControlStrongStroke,
                Color::ControlStrongStrokeDisabled,
            ))
            .role(Role::Slider)
            .range(RangeValue {
                value: current,
                min,
                max,
                small_change: small,
                large_change: large,
            })
            .on_set_value(Callback::new({
                let set = set.clone();
                move |to| set(to)
            }))
            .on_drag(on_drag)
            .on_key(VirtualKey::Left, change(current - small))
            .on_key(VirtualKey::Down, change(current - small))
            .on_key(VirtualKey::Right, change(current + small))
            .on_key(VirtualKey::Up, change(current + small))
            .on_key(VirtualKey::PageDown, change(current - large))
            .on_key(VirtualKey::PageUp, change(current + large))
            .on_key(VirtualKey::Home, change(min))
            .on_key(VirtualKey::End, change(max));
        value.frame.apply(stack)
    }
}
