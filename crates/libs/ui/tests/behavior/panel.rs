use super::*;
use std::time::Instant;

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

const TAGS: [&str; 4] = ["t0", "t1", "t2", "t3"];

fn tags() -> Panel {
    panel(Wrap { spacing: 10.0 }).children([
        sized("t0", 60.0, 20.0),
        sized("t1", 60.0, 30.0),
        sized("t2", 60.0, 20.0),
        sized("t3", 20.0, 20.0),
    ])
}

#[test]
fn layouts_measure_for_the_offered_width_and_place_children() {
    let (wrap, desired) = probe(
        || tags().into(),
        190.0,
        Rect::from_xywh(10.0, 5.0, 190.0, 300.0),
        1.0,
    );
    // Two lines: 60 + 10 + 60 then 60 does not fit in 190; the second line is 30 below 0 plus
    // spacing, and the panel is as wide as its widest line.
    assert_eq!(desired, Vector2::new(130.0, 60.0));
    let placed: Vec<_> = TAGS.iter().map(|name| edges(&wrap, name)).collect();
    assert_eq!(
        placed,
        [
            (10.0, 5.0, 60.0, 20.0),
            (80.0, 5.0, 60.0, 30.0),
            (10.0, 45.0, 60.0, 20.0),
            (80.0, 45.0, 20.0, 20.0),
        ]
    );

    // Unbounded, everything is on one line.
    let (_, wide) = probe(
        || tags().into(),
        f32::INFINITY,
        Rect::from_xywh(0.0, 0.0, 400.0, 30.0),
        1.0,
    );
    assert_eq!(wide, Vector2::new(230.0, 30.0));

    // Arranged narrower than it was measured, the layout flows again. Three lines at 0, 30, and
    // 70; the last child fits beside the third.
    let (narrow, _) = probe(
        || tags().into(),
        400.0,
        Rect::from_xywh(0.0, 0.0, 100.0, 60.0),
        1.0,
    );
    assert_eq!(edges(&narrow, "t3"), (70.0, 70.0, 20.0, 20.0));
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

fn unplaced(rect: Rect) -> Element {
    panel(First(rect))
        .child(sized("placed", 40.0, 40.0))
        .child(modal(sized("modal", 10.0, 10.0)))
        .child(sized("unplaced", 40.0, 40.0))
        .into()
}

#[test]
fn unplaced_children_get_no_room_and_numbers_are_data() {
    let room = Rect::from_xywh(0.0, 0.0, 100.0, 100.0);
    let wrapped = Rc::new(Cell::new(true));
    let view = Rc::clone(&wrapped);
    let (mut harness, _) = probe(
        move || {
            if view.get() {
                tags().into()
            } else {
                unplaced(Rect::new(f32::NAN, 5.0, 20.0, f32::INFINITY))
            }
        },
        100.0,
        room,
        1.0,
    );
    // The last child is placed by this layout, and is not by the next one.
    assert_ne!(edges(&harness, "t2"), (0.0, 0.0, 0.0, 0.0));
    wrapped.set(false);
    harness.send(());
    assert!(harness.try_find(Query::name("t2")).is_none());
    assert_eq!(edges(&harness, "placed"), (0.0, 5.0, 20.0, 0.0));
    assert_eq!(edges(&harness, "unplaced"), (0.0, 0.0, 0.0, 0.0));

    let (_, desired) = probe(
        || unplaced(Rect::new(f32::NAN, 5.0, 20.0, f32::INFINITY)),
        100.0,
        room,
        1.0,
    );
    assert_eq!(desired, Vector2::zero());

    // An inverted rectangle has no room.
    let (inverted, _) = probe(
        || unplaced(Rect::new(30.0, 30.0, 10.0, 10.0)),
        100.0,
        room,
        1.0,
    );
    assert_eq!(edges(&inverted, "placed"), (30.0, 30.0, 0.0, 0.0));
}

#[test]
fn a_panel_need_not_measure_a_label_it_places() {
    let harness = flag(|_| {
        panel(First(Rect::from_xywh(0.0, 0.0, 100.0, 20.0)))
            .child(label("Placed"))
            .child(
                column()
                    .width(Length::Fixed(10.0))
                    .height(Length::Fixed(10.0)),
            )
            .into()
    });
    assert_eq!(edges(&harness, "Placed"), (0.0, 0.0, 100.0, 20.0));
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
    let mut harness = Harness::new(Tags {
        spacing: 10.0,
        clicked: Vec::new(),
    })
    .size(250.0, 200.0);
    let bounds = |harness: &Harness<Tags>, id| harness.find(Query::id(id)).bounds();
    let three = bounds(&harness, "three");
    assert_eq!((three.left, three.width()), (0.0, 100.0));
    assert!(three.top > bounds(&harness, "one").bottom);

    // Focus starts on the first child and moves in declaration order.
    assert!(harness.find(Query::id("one")).is_focused());
    for id in ["two", "three"] {
        harness.key(VirtualKey::Tab);
        assert!(harness.find(Query::id(id)).is_focused(), "{id}");
    }

    harness.click(Query::id("three"));
    assert_eq!(harness.component().clicked, ["three"]);

    // The layout is part of the declaration: a new spacing in the next view moves the children.
    harness.send(TagMessage::Spacing(30.0));
    assert_eq!(bounds(&harness, "two").left, 130.0);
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
    start: Option<Instant>,
    views: Rc<Cell<u32>>,
    /// What each update saw from `Context::animate`.
    animate: Vec<bool>,
}

impl Component for Slider {
    type Message = ();

    fn start(&mut self, cx: &mut Context<Self>) {
        self.start = Some(cx.now());
    }

    fn update(&mut self, (): (), cx: &mut Context<Self>) {
        self.animate.push(cx.animate());
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        self.views.set(self.views.get() + 1);
        panel(Slide {
            start: self.start.unwrap(),
            to: 100.0,
        })
        .child(sized("slid", 10.0, 10.0))
        .into()
    }
}

/// A slider in a 300 by 300 window with animation on, at the time it started.
fn slider() -> (Harness<Slider>, Rc<Cell<u32>>) {
    let views = Rc::new(Cell::new(0));
    let mut harness = Harness::new(Slider {
        start: None,
        views: Rc::clone(&views),
        animate: Vec::new(),
    })
    .size(300.0, 300.0);
    harness.set_animate(true);
    (harness, views)
}

fn slid(harness: &Harness<Slider>) -> f32 {
    edges(harness, "slid").0
}

#[test]
fn a_layout_that_requests_frames_is_arranged_again_on_the_clock_without_a_view() {
    let (mut harness, views) = slider();
    assert_eq!(slid(&harness), 0.0);
    let viewed = views.get();
    harness.advance(Duration::from_millis(40));
    assert_eq!(slid(&harness), 40.0);
    harness.advance(Duration::from_millis(60));
    assert_eq!(slid(&harness), 100.0);
    assert_eq!(views.get(), viewed);
}

#[test]
fn turning_animation_off_arranges_a_requesting_layout_again() {
    let (mut harness, _) = slider();
    harness.advance(Duration::from_millis(40));
    assert_eq!(slid(&harness), 40.0);
    harness.set_animate(false);
    assert_eq!(slid(&harness), 100.0);
}

#[test]
fn turning_animation_on_arranges_a_layout_that_reads_it_again() {
    let (mut harness, _) = slider();
    harness.set_animate(false);
    harness.advance(Duration::from_millis(40));
    assert_eq!(slid(&harness), 100.0);
    harness.set_animate(true);
    assert_eq!(slid(&harness), 40.0);
}

#[test]
fn updates_see_whether_animation_is_on() {
    let (mut harness, _) = slider();
    harness.send(());
    harness.set_animate(false);
    harness.send(());
    assert_eq!(harness.component().animate, [true, false]);
}
