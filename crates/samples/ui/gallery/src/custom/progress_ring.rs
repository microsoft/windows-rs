use std::f32::consts::{PI, TAU};
use windows_ui::*;

/// A ring that turns while it is shown, or stands still when the system turns animation off.
/// Like an indeterminate `progress_bar`, it repaints without rebuilding the view.
pub fn progress_ring(size: f32) -> Stack {
    const SECONDS: f32 = 2.0;
    const SEGMENTS: u8 = 48;
    let line = (size / 10.0).max(2.0);
    let ring = drawing(move |draw| {
        let radius = (size - line) / 2.0;
        // Where the arc starts and how long it is, in turns.
        let (start, length) = if draw.animate() {
            draw.request_frame();
            let phase = draw.elapsed().as_secs_f32() % SECONDS / SECONDS;
            (phase * 2.0, 0.5 * (phase * PI).sin())
        } else {
            (0.0, 0.75)
        };
        let points: Vec<_> = (0..=SEGMENTS)
            .map(|index| {
                let turn = start + length * f32::from(index) / f32::from(SEGMENTS);
                let (sin, cos) = (turn * TAU).sin_cos();
                (size / 2.0 + radius * sin, size / 2.0 - radius * cos)
            })
            .collect();
        draw.polyline(&points, line, Color::Accent);
        for (x, y) in [points[0], points[points.len() - 1]] {
            draw.fill_ellipse(x, y, line / 2.0, line / 2.0, Color::Accent);
        }
    });
    let size = Length::Fixed(size);
    row()
        .role(Role::ProgressBar)
        .child(ring.width(size).height(size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use windows_ui::testing::*;

    struct Ring;

    impl Component for Ring {
        type Message = ();

        fn update(&mut self, (): (), _: &mut Context<Self>) {}

        fn view(&self, _: &mut ViewContext<Self>) -> Element {
            progress_ring(32.0).name("Working").into()
        }
    }

    #[test]
    fn the_ring_turns_unless_animation_is_off() {
        let mut ui = Harness::new(Ring).size(32.0, 32.0);
        let ring = ui.find(Query::role(Role::ProgressBar));
        assert_eq!(ring.name(), "Working");
        let mut turns = |on| {
            ui.set_animate(on);
            ui.advance(Duration::from_millis(500));
            let before = ui.screenshot();
            ui.advance(Duration::from_millis(500));
            before.pixels() != ui.screenshot().pixels()
        };
        assert!(turns(true));
        assert!(!turns(false));
    }
}
