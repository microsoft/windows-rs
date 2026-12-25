//! Panel tests that need internal state: the clip a node records and whether the window is
//! animating. The rest are in `tests/behavior/panel.rs`.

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
        focused: None,
        wrap_widths: None,
        now: base(),
        frame: false,
        animate: false,
        requested: false,
        frames: Vec::new(),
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

fn tags() -> Panel<Wrap> {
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
pub(super) struct Slide {
    pub start: Instant,
    pub to: f32,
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
fn narrowing_a_text_area_on_a_frame_reveals_its_caret() {
    struct Narrow;

    impl Layout for Narrow {
        type Child = ();

        fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
            children.measure(0, width)
        }

        fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
            let now = children.now();
            if now < at(1000) {
                children.request_frame();
            }
            let x = if now >= at(500) { 1.0 / 1.5 } else { 0.0 };
            let width = if now < at(1000) { 451.0 / 1.5 } else { 120.0 };
            if now >= at(750) {
                children.measure(0, 200.0);
                children.place(0, Rect::from_xywh(x, 0.0, 200.0, 150.0));
            }
            children.measure(0, width);
            children.place(0, Rect::from_xywh(x, 0.0, width, 150.0));
        }
    }

    let mut ui = fixed(|_| {
        panel(Narrow)
            .child(scroll_view(text_area("word ".repeat(200))).height(Length::Fixed(150.0)))
            .into()
    });
    ui.set_animate(true);
    ui.set_scale(MAIN, 1.5);
    send(&mut ui, Event::FocusIn);
    present(&mut ui);
    click_at(&mut ui, Vector2::new(20.0, 20.0));
    ctrl(&mut ui, VirtualKey::End);
    present(&mut ui);
    assert!(ui.text_input(MAIN).unwrap().caret.bottom <= 150.0);
    let id = ui.root(MAIN).children[0].children[0].id;
    let action = Action::RevealText(0..1);
    send(&mut ui, Event::Action { id, action });
    present(&mut ui);
    // A one-pixel translation and a temporary placement both preserve the final width.
    for time in [500, 750] {
        ui.tick(at(time));
        present(&mut ui);
        assert!(ui.text_input(MAIN).unwrap().caret.top > 150.0, "{time}");
    }
    ui.tick(at(1000));
    present(&mut ui);
    assert_eq!(
        (ui.root(MAIN).children[0].bounds.width() * 1.5).round(),
        180.0
    );
    let caret = ui.text_input(MAIN).unwrap().caret;
    assert!(caret.top >= 0.0 && caret.bottom <= 150.0, "{caret:?}");
}

#[test]
fn scrolling_to_the_caret_or_a_text_range_does_not_request_another_reveal() {
    struct Responsive(usize);

    impl Layout for Responsive {
        type Child = ();

        fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
            children.measure(0, width);
            Vector2::new(width, 1000.0)
        }

        fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
            self.0 += 1;
            assert!(
                self.0 < 20,
                "caret reveal keeps changing the scroll position"
            );
            let width = if children.visible().top < 100.0 {
                60.0
            } else {
                300.0
            };
            children.measure(0, width);
            children.place(0, Rect::from_xywh(0.0, 0.0, width, 1000.0));
        }
    }

    let mut ui =
        fixed(|_| scroll_view(panel(Responsive(0)).child(text_area("word ".repeat(20)))).into());
    ui.resize(MAIN, Vector2::new(300.0, 150.0));
    send(&mut ui, Event::FocusIn);
    present(&mut ui);
    click_at(&mut ui, Vector2::new(20.0, 20.0));
    ctrl(&mut ui, VirtualKey::End);
    present(&mut ui);
    assert_eq!(ui.root(MAIN).children[0].children[0].bounds.width(), 300.0);

    let id = ui.root(MAIN).children[0].children[0].id;
    let action = Action::RevealText(0..1);
    send(&mut ui, Event::Action { id, action });
    present(&mut ui);
    let field = &ui.root(MAIN).children[0].children[0];
    assert_eq!(field.bounds.width(), 60.0);
    assert_eq!(field.bounds.top, 0.0);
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

/// Is 100 wide, placing its child 50 to the left so it is clipped on both sides, and counts its
/// arrangements.
struct Counted(Rc<Cell<usize>>);

impl Layout for Counted {
    type Child = ();

    fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
        Vector2::new(100.0, children.measure(0, width).y)
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        self.0.set(self.0.get() + 1);
        children.place(0, Rect::from_xywh(-50.0, 0.0, 200.0, size.y));
    }
}

#[test]
fn only_the_final_placement_arranges_and_clips_a_child() {
    struct Twice;

    impl Layout for Twice {
        type Child = ();

        fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
            children.measure(0, width)
        }

        fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
            children.place(0, Rect::from_xywh(0.0, 0.0, 150.0, 20.0));
            let slot = Rect::from_xywh(10.0, 0.0, 50.0, 20.0);
            children.place_in(0, slot, Align::Start, Align::Start);
        }
    }

    let count = Rc::new(Cell::new(0));
    let child = panel(Counted(count.clone()))
        .child(sized(100.0, 20.0))
        .width(Length::Fixed(100.0));
    let node = laid_out(
        panel(Twice).child(child),
        200.0,
        Rect::from_xywh(5.0, 5.0, 200.0, 20.0),
    );
    assert_eq!(
        node.children[0].clip,
        Some(Rect::from_xywh(15.0, 5.0, 50.0, 20.0))
    );
    assert_eq!(count.get(), 1);
}

/// A red square with an open popup below it, sliding in from outside a layout that counts its
/// arrangements and clips it.
struct Beside(Rc<Cell<usize>>);

impl Component for Beside {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let square = sized(10.0, 10.0).style(Style::new().fill(Color::rgb(255, 0, 0)));
        let below = sized(10.0, 10.0).style(Style::new().fill(Color::rgb(0, 0, 255)));
        let slide = panel(Slide {
            start: at(1000),
            to: 200.0,
        })
        .child(popup(square, below).open(true, Callback::new(|_| {})));
        column()
            .align(Align::Start)
            .child(panel(Counted(self.0.clone())).child(slide))
            .into()
    }
}

#[test]
fn a_frame_arranges_only_the_layout_that_requested_it_and_paints_where_it_moved() {
    let count = Rc::new(Cell::new(0));
    let mut ui = new_ui(Beside(count.clone()));
    ui.set_animate(true);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.tick(at(1000));
    present(&mut ui);
    let arranged = count.get();
    let gap = theme::POPUP_GAP as u32;
    let points = [(15, 5), (5, 5), (15, 15 + gap)];
    let (red, blue) = ([255, 0, 0], [0, 0, 255]);

    // The square starts out of view and moves into it.
    ui.tick(at(1060));
    assert_eq!(count.get(), arranged);
    let [square, left, below] = colors(&mut ui, points);
    assert_eq!((square, below), (red, blue));
    assert_ne!(left, red);

    // Past the right of the clip, the square is hidden.
    ui.tick(at(1190));
    assert_ne!(colors(&mut ui, [(145, 5)])[0], red);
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
