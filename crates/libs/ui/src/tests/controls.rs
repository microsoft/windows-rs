//! Control tests that need internal state: the parts of a slider and progress bar, which the
//! harness does not expose, whether the window is animating, and live regions. The rest are in
//! `tests/behavior/controls.rs`.

use super::*;

#[derive(Default)]
struct Gauges {
    value: f64,
    log: Vec<f64>,
}

impl Component for Gauges {
    type Message = f64;

    fn update(&mut self, value: f64, _: &mut Context<Self>) {
        self.value = value;
        self.log.push(value);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(button("Before"))
            .child(
                slider(self.value, 0.0..=100.0)
                    .step(5.0)
                    .width(Length::Fixed(220.0))
                    .on_change(cx.callback(|value| value)),
            )
            .child(progress_bar(0.25).width(Length::Fixed(200.0)))
            .child(progress_bar(1.5).width(Length::Fixed(200.0)))
            .into()
    }
}

/// The harness does not expose a progress bar's fill or a slider's thumb.
#[test]
fn progress_fills_and_slider_drags() {
    let mut ui = new_ui(Gauges {
        value: 50.0,
        ..Gauges::default()
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let values = |ui: &mut Ui<Gauges>| std::mem::take(&mut ui.component_mut().log);

    // Progress bars fill the clamped fraction of their width.
    let width =
        |ui: &Ui<Gauges>, index: usize| ui.root(MAIN).children[index].children[0].bounds.width();
    assert_eq!(width(&ui, 2), 50.0);
    assert_eq!(width(&ui, 3), 200.0);

    // The thumb center travels the track less the thumb, and drags snap to steps, reporting
    // only changes. A cancelled drag reports nothing.
    let bounds = ui.root(MAIN).children[1].bounds;
    let y = (bounds.top + bounds.bottom) / 2.0;
    let at = |x: f32| Vector2::new(bounds.left + x, y);
    let thumb = |ui: &Ui<Gauges>| ui.root(MAIN).children[1].children[1].bounds.left - bounds.left;
    assert_eq!(thumb(&ui), 100.0);
    send(&mut ui, down(at(76.0)));
    send(&mut ui, Event::PointerMove(at(95.0)));
    send(&mut ui, Event::PointerMove(at(97.0)));
    present(&mut ui);
    assert_eq!(thumb(&ui), 90.0);
    send(&mut ui, Event::PointerMove(at(400.0)));
    send(&mut ui, Event::PointerMove(at(-50.0)));
    send(&mut ui, Event::PointerUp(at(-50.0)));
    assert_eq!(values(&mut ui), [35.0, 45.0, 100.0, 0.0]);
    send(&mut ui, down(at(110.0)));
    send(&mut ui, Event::PointerCancel);
    assert_eq!(values(&mut ui), [50.0]);
}
/// The harness does not read whether the window animates.
#[test]
fn indeterminate_progress_sweeps_while_animation_is_on_and_holds_still_otherwise() {
    // A 200 wide bar at (50, 50) whose 80 wide segment starts off its left edge, crosses it
    // in two seconds, or stands in the middle, from 110 to 190.
    let view = |_| {
        column()
            .align(Align::Start)
            .padding(50.0)
            .child(
                progress_bar(0.5)
                    .indeterminate()
                    .width(Length::Fixed(200.0)),
            )
            .into()
    };
    let start = Instant::now();
    let at = |ui: &mut Ui<Static>, ms| {
        ui.tick(start + Duration::from_millis(ms));
        let [left, middle] = colors(ui, [(60, 52), (150, 52)]);
        middle != left
    };

    let mut ui = fixed(view);
    ui.set_animate(true);
    assert!(!at(&mut ui, 0));
    assert!(ui.animating());
    assert!(at(&mut ui, 1000));
    assert!(!at(&mut ui, 2000));

    let mut ui = fixed(view);
    ui.set_animate(false);
    assert!(at(&mut ui, 0));
    assert!(!ui.animating());
    assert!(at(&mut ui, 2000));
    ui.set_animate(true);
    assert!(ui.needs_frame(MAIN));
    assert!(!at(&mut ui, 2000));
    assert!(ui.animating());
}

/// The harness does not expose live regions.
#[test]
fn info_bars_announce_errors_assertively() {
    let mut ui = fixed(|_| {
        column()
            .child(info_bar(Severity::Error, "Failed", "Try again."))
            .child(info_bar(
                Severity::Success,
                "Saved",
                "All changes are saved.",
            ))
            .into()
    });
    let tree = ui.access(MAIN).unwrap();
    let live: Vec<_> = (tree.nodes.iter())
        .filter(|node| node.role == Some(Role::Status))
        .map(|node| (node.name.as_str(), node.live))
        .collect();
    assert_eq!(
        live,
        [
            ("Failed. Try again.", Some(Politeness::Assertive)),
            ("Saved. All changes are saved.", Some(Politeness::Polite)),
        ]
    );
}
