use super::*;

/// Flows children left to right, starting a new line when the next child does not fit, as an
/// application would write it.
struct Wrap {
    spacing: f32,
}

impl Wrap {
    /// Each child's position for a width, and the size of the whole.
    fn flow(&self, width: f32, sizes: &[Vector2]) -> (Vec<Vector2>, Vector2) {
        let (mut x, mut y, mut line, mut widest) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut at = Vec::new();
        for size in sizes {
            if x > 0.0 && x + size.x > width {
                (x, y) = (0.0, y + line + self.spacing);
                line = 0.0;
            }
            at.push(Vector2::new(x, y));
            widest = widest.max(x + size.x);
            line = line.max(size.y);
            x += size.x + self.spacing;
        }
        (at, Vector2::new(widest, y + line))
    }
}

impl Layout for Wrap {
    type Child = ();

    fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
        let sizes: Vec<_> = (0..children.len())
            .map(|index| children.measure(index, width))
            .collect();
        self.flow(width, &sizes).1
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        let sizes: Vec<_> = (0..children.len())
            .map(|index| children.desired(index))
            .collect();
        for (index, at) in self.flow(size.x, &sizes).0.into_iter().enumerate() {
            let size = sizes[index];
            children.place(index, Rect::from_xywh(at.x, at.y, size.x, size.y));
        }
    }
}

fn laid_out(element: impl Into<Element>, measured: f32, arranged: Rect) -> Node {
    let text_system = TextSystem;
    let fit = crate::layout::Fit {
        text_system: &text_system,
        window: measured,
        scale: 1.0,
    };
    let mut ids = Ids::default();
    let mut node = reconcile(None, element.into(), &mut ids, Scope::DEFAULT);
    crate::layout::measure(&mut node, measured, &fit);
    let mut realize = crate::layout::Realize {
        component: &(),
        ids: &mut ids,
        metrics: &Metrics::STANDARD,
        fit,
        built: false,
        now: base(),
        animate: false,
        relayout: false,
        visible: Rect::from_xywh(0.0, 0.0, 10000.0, 10000.0),
    };
    crate::layout::arrange(&mut node, arranged, &mut realize);
    node
}

fn sized(width: f32, height: f32) -> Stack {
    column()
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
}

fn tags() -> Panel {
    panel(Wrap { spacing: 10.0 }).children([
        sized(60.0, 20.0),
        sized(60.0, 30.0),
        sized(60.0, 20.0),
        sized(20.0, 20.0),
    ])
}

#[test]
fn children_placed_past_the_panel_are_clipped_to_it() {
    let wrap = laid_out(tags(), 190.0, Rect::from_xywh(10.0, 5.0, 190.0, 300.0));
    assert!(wrap.children.iter().all(|child| child.clip.is_none()));

    let narrow = laid_out(tags(), 400.0, Rect::from_xywh(0.0, 0.0, 100.0, 60.0));
    assert_eq!(
        narrow.children[3].clip,
        Some(Rect::from_xywh(0.0, 0.0, 100.0, 60.0))
    );
}

/// Slides its child one DIP to the right per millisecond since `start` until it reaches `to`, as
/// an application's animated layout would, placing it there at once without animation.
struct Slide {
    start: Instant,
    to: f32,
}

impl Layout for Slide {
    type Child = ();

    fn measure(&mut self, _: f32, children: &mut Measure) -> Vector2 {
        children.measure(0, f32::INFINITY);
        Vector2::new(200.0, 20.0)
    }

    fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
        let elapsed = children.now().saturating_duration_since(self.start);
        let x = if children.animate() {
            (elapsed.as_millis() as f32).min(self.to)
        } else {
            self.to
        };
        if x < self.to {
            children.request_frame();
        }
        children.place(0, Rect::from_xywh(x, 0.0, 10.0, 10.0));
    }
}

struct Slider;

impl Component for Slider {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        panel(Slide {
            start: at(1000),
            to: 100.0,
        })
        .child(sized(10.0, 10.0))
        .into()
    }
}

fn slider() -> Ui<Slider> {
    let mut ui = new_ui(Slider);
    ui.set_animate(true);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.tick(at(1000));
    ui
}

fn slid(ui: &Ui<Slider>) -> f32 {
    ui.root(MAIN).children[0].bounds.left
}

#[test]
fn a_layout_that_requests_frames_animates_until_it_stops_requesting() {
    let mut ui = slider();
    assert!(ui.animating());
    ui.tick(at(1040));
    assert!(ui.animating());
    ui.tick(at(1100));
    assert!(!ui.animating());

    // Turning animation off stops it, and turning it on again resumes it.
    let mut ui = slider();
    ui.tick(at(1040));
    ui.set_animate(false);
    assert!(!ui.animating());
    ui.set_animate(true);
    assert!(ui.animating());
}

#[test]
fn a_window_without_area_does_not_request_frames_and_resumes_on_the_clock() {
    let mut ui = slider();
    ui.resize(MAIN, Vector2::new(0.0, 0.0));
    ui.tick(at(1040));
    assert!(!ui.animating());
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.tick(at(1060));
    assert_eq!(slid(&ui), 60.0);
    assert!(ui.animating());
}
