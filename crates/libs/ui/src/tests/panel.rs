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
    fn measure(&self, width: f32, children: &mut Measure) -> Vector2 {
        let sizes: Vec<_> = (0..children.len())
            .map(|index| children.measure(index, width))
            .collect();
        self.flow(width, &sizes).1
    }

    fn arrange(&self, size: Vector2, children: &mut Arrange) {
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
    relaid(None, element, measured, arranged)
}

/// Lays out a declaration, reusing `old` as the next frame does.
fn relaid(old: Option<Node>, element: impl Into<Element>, measured: f32, arranged: Rect) -> Node {
    let text_system = TextSystem;
    let fit = crate::layout::Fit {
        text_system: &text_system,
        window: measured,
        scale: 1.0,
    };
    let mut ids = Ids::default();
    let mut node = reconcile(old, element.into(), &mut ids, Scope::DEFAULT);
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
    };
    crate::layout::arrange(&mut node, arranged, &mut realize);
    node
}

fn sized(width: f32, height: f32) -> Stack {
    column()
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
}

fn edges(node: &Node) -> (f32, f32, f32, f32) {
    let bounds = node.bounds;
    (bounds.left, bounds.top, bounds.width(), bounds.height())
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
fn layouts_measure_for_the_offered_width_and_place_children() {
    let wrap = laid_out(tags(), 190.0, Rect::from_xywh(10.0, 5.0, 190.0, 300.0));
    // Two lines: 60 + 10 + 60 then 60 does not fit in 190; the second line is 30 below 0 plus
    // spacing, and the panel is as wide as its widest line.
    assert_eq!(wrap.desired, Vector2::new(130.0, 60.0));
    let placed: Vec<_> = wrap.children.iter().map(edges).collect();
    assert_eq!(
        placed,
        [
            (10.0, 5.0, 60.0, 20.0),
            (80.0, 5.0, 60.0, 30.0),
            (10.0, 45.0, 60.0, 20.0),
            (80.0, 45.0, 20.0, 20.0),
        ]
    );
    assert!(wrap.children.iter().all(|child| child.clip.is_none()));

    // Unbounded, everything is on one line.
    let wide = laid_out(
        tags(),
        f32::INFINITY,
        Rect::from_xywh(0.0, 0.0, 400.0, 30.0),
    );
    assert_eq!(wide.desired, Vector2::new(230.0, 30.0));

    // Arranged narrower than it was measured, the layout flows again and a child that ends up
    // past the panel is clipped to it.
    let narrow = laid_out(tags(), 400.0, Rect::from_xywh(0.0, 0.0, 100.0, 60.0));
    // Three lines at 0, 30, and 70; the last child fits beside the third.
    assert_eq!(edges(&narrow.children[3]), (70.0, 70.0, 20.0, 20.0));
    assert_eq!(
        narrow.children[3].clip,
        Some(Rect::from_xywh(0.0, 0.0, 100.0, 60.0))
    );
}

/// Places only the first child, at a size given as data.
struct First(Rect);

impl Layout for First {
    fn measure(&self, _: f32, children: &mut Measure) -> Vector2 {
        assert_eq!(
            children.len(),
            2,
            "modal overlays are not laid out by the panel"
        );
        Vector2::new(f32::NAN, -5.0)
    }

    fn arrange(&self, _: Vector2, children: &mut Arrange) {
        children.place(0, self.0);
    }
}

#[test]
fn unplaced_children_get_no_room_and_numbers_are_data() {
    let element = |rect| {
        panel(First(rect))
            .child(sized(40.0, 40.0))
            .child(modal(sized(10.0, 10.0)))
            .child(sized(40.0, 40.0))
    };
    // The last child was placed by the previous layout, and is not by this one.
    let previous = laid_out(tags(), 100.0, Rect::from_xywh(0.0, 0.0, 100.0, 100.0));
    assert_ne!(edges(&previous.children[2]), (0.0, 0.0, 0.0, 0.0));
    let node = relaid(
        Some(previous),
        element(Rect::new(f32::NAN, 5.0, 20.0, f32::INFINITY)),
        100.0,
        Rect::from_xywh(0.0, 0.0, 100.0, 100.0),
    );
    assert_eq!(node.desired, Vector2::zero());
    assert_eq!(edges(&node.children[0]), (0.0, 5.0, 20.0, 0.0));
    assert_eq!(edges(&node.children[2]), (0.0, 0.0, 0.0, 0.0));

    // An inverted rectangle has no room.
    let node = laid_out(
        element(Rect::new(30.0, 30.0, 10.0, 10.0)),
        100.0,
        Rect::from_xywh(0.0, 0.0, 100.0, 100.0),
    );
    assert_eq!(edges(&node.children[0]), (30.0, 30.0, 0.0, 0.0));
}

#[test]
fn a_panel_need_not_measure_a_label_it_places() {
    let mut ui = fixed(|_| {
        panel(First(Rect::from_xywh(0.0, 0.0, 100.0, 20.0)))
            .child(label("Placed"))
            .child(sized(10.0, 10.0))
            .into()
    });
    present(&mut ui);
}

struct Tags {
    spacing: f32,
    clicked: Vec<&'static str>,
}

#[derive(Clone)]
enum TagMessage {
    Click(&'static str),
    Spacing(f32),
}

impl Component for Tags {
    type Message = TagMessage;

    fn update(&mut self, message: TagMessage, _: &mut Context<Self>) {
        match message {
            TagMessage::Click(name) => self.clicked.push(name),
            TagMessage::Spacing(spacing) => self.spacing = spacing,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        panel(Wrap {
            spacing: self.spacing,
        })
        .children(["one", "two", "three"].map(|name| {
            button(name)
                .width(Length::Fixed(100.0))
                .on_click(cx.message(TagMessage::Click(name)))
                .id(name)
        }))
        .into()
    }
}

#[test]
fn panel_children_take_focus_and_input_in_their_placed_bounds() {
    let mut ui = new_ui(Tags {
        spacing: 10.0,
        clicked: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(250.0, 200.0));
    present(&mut ui);
    let bounds = |ui: &Ui<Tags>, tag| {
        let mut found = None;
        ui.root(MAIN).visit(&mut |node| {
            if node.tag == Some(tag) {
                found = Some(node.bounds);
            }
        });
        found.unwrap()
    };
    let three = bounds(&ui, "three");
    assert_eq!((three.left, three.width()), (0.0, 100.0));
    assert!(three.top > bounds(&ui, "one").bottom);

    for _ in 0..3 {
        key(&mut ui, VirtualKey::Tab, false);
    }
    let focused = ui.window(MAIN).input.focused().unwrap();
    assert_eq!(ui.root(MAIN).find(focused).unwrap().tag, Some("three"));

    click_at(&mut ui, Vector2::new(three.left + 5.0, three.top + 5.0));
    assert_eq!(ui.component().clicked, ["three"]);

    // The layout is part of the declaration: a new spacing in the next view moves the children.
    ui.queue(TagMessage::Spacing(30.0));
    ui.update();
    present(&mut ui);
    assert_eq!(bounds(&ui, "two").left, 130.0);
}

/// Slides its child one DIP to the right per millisecond since `start` until it reaches `to`, as
/// an application's animated layout would, placing it there at once without animation.
struct Slide {
    start: Instant,
    to: f32,
}

impl Layout for Slide {
    fn measure(&self, _: f32, children: &mut Measure) -> Vector2 {
        children.measure(0, f32::INFINITY);
        Vector2::new(200.0, 20.0)
    }

    fn arrange(&self, _: Vector2, children: &mut Arrange) {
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

struct Slider {
    views: Rc<Cell<u32>>,
    /// What each update saw from `Context::animate`.
    animate: Vec<bool>,
}

impl Component for Slider {
    type Message = ();

    fn update(&mut self, (): (), cx: &mut Context<Self>) {
        self.animate.push(cx.animate());
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        self.views.set(self.views.get() + 1);
        panel(Slide {
            start: at(1000),
            to: 100.0,
        })
        .child(sized(10.0, 10.0))
        .into()
    }
}

fn slider() -> (Ui<Slider>, Rc<Cell<u32>>) {
    let views = Rc::new(Cell::new(0));
    let mut ui = new_ui(Slider {
        views: Rc::clone(&views),
        animate: Vec::new(),
    });
    ui.set_animate(true);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.tick(at(1000));
    (ui, views)
}

fn slid(ui: &Ui<Slider>) -> f32 {
    ui.root(MAIN).children[0].bounds.left
}

#[test]
fn a_layout_that_requests_frames_is_arranged_again_on_the_clock_without_a_view() {
    let (mut ui, views) = slider();
    assert_eq!(slid(&ui), 0.0);
    assert!(ui.animating());
    ui.tick(at(1040));
    assert_eq!(slid(&ui), 40.0);
    assert!(ui.animating());
    ui.tick(at(1100));
    assert_eq!(slid(&ui), 100.0);
    assert!(!ui.animating());
    assert_eq!(views.get(), 1);
}

#[test]
fn turning_animation_off_arranges_a_requesting_layout_again() {
    let (mut ui, _) = slider();
    ui.tick(at(1040));
    ui.set_animate(false);
    assert_eq!(slid(&ui), 100.0);
    assert!(!ui.animating());
}

#[test]
fn turning_animation_on_arranges_a_layout_that_reads_it_again() {
    let (mut ui, _) = slider();
    ui.set_animate(false);
    ui.tick(at(1040));
    assert_eq!(slid(&ui), 100.0);
    ui.set_animate(true);
    assert_eq!(slid(&ui), 40.0);
    assert!(ui.animating());
}

#[test]
fn updates_see_whether_animation_is_on() {
    let (mut ui, _) = slider();
    ui.queue(());
    ui.update();
    ui.set_animate(false);
    ui.queue(());
    ui.update();
    assert_eq!(ui.component().animate, [true, false]);
}

#[test]
fn a_window_without_area_does_not_request_frames_and_resumes_on_the_clock() {
    let (mut ui, _) = slider();
    ui.resize(MAIN, Vector2::new(0.0, 0.0));
    ui.tick(at(1040));
    assert!(!ui.animating());
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.tick(at(1060));
    assert_eq!(slid(&ui), 60.0);
    assert!(ui.animating());
}
