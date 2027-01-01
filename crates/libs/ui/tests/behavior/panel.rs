use super::*;
use std::cell::RefCell;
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

const TAGS: [&str; 4] = ["t0", "t1", "t2", "t3"];

fn tags() -> Panel<Wrap> {
    panel(Wrap { spacing: 10.0 }).children([
        sized("t0", 60.0, 20.0),
        sized("t1", 60.0, 30.0),
        sized("t2", 60.0, 20.0),
        sized("t3", 20.0, 20.0),
    ])
}

#[test]
fn changing_the_declared_layout_reflows_existing_children() {
    let (wrap, _) = probe(
        || {
            let mut panel = tags();
            panel.layout_mut().spacing = 0.0;
            panel.into()
        },
        190.0,
        Rect::from_xywh(0.0, 0.0, 190.0, 300.0),
        1.0,
    );
    assert_eq!(edges(&wrap, "t2"), (120.0, 0.0, 60.0, 20.0));
    assert_eq!(edges(&wrap, "t3"), (0.0, 30.0, 20.0, 20.0));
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
    type Child = ();

    fn measure(&mut self, _: f32, children: &mut Measure) -> Vector2 {
        assert_eq!(
            children.len(),
            2,
            "modal overlays are not laid out by the panel"
        );
        Vector2::new(f32::NAN, -5.0)
    }

    fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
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

    fn update(&mut self, message: TagMessage, _: &Context<Self>) {
        match message {
            TagMessage::Click(name) => self.clicked.push(name),
            TagMessage::Spacing(spacing) => self.spacing = spacing,
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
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

struct Slider {
    start: Option<Instant>,
    views: Rc<Cell<u32>>,
    /// What each update saw from `Context::animate`.
    animate: Vec<bool>,
}

impl Component for Slider {
    type Message = ();

    fn start(&mut self, cx: &Context<Self>) {
        self.start = Some(cx.now());
    }

    fn update(&mut self, (): (), cx: &Context<Self>) {
        self.animate.push(cx.animate());
    }

    fn view(&self, _: &ViewContext<Self>) -> Element {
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
fn a_layout_with_declared_children_can_call_its_builder() {
    struct Probe(Builder<()>);
    impl Layout for Probe {
        type Child = ();
        fn measure(&mut self, _: f32, _: &mut Measure) -> Vector2 {
            Vector2::new(100.0, 40.0)
        }
        fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
            let _ = children.build(&self.0, ());
            children.place(0, Rect::from_xywh(0.0, 0.0, 40.0, 40.0));
        }
    }
    let ui = app(|cx| {
        let build = cx.builder(|_: &App, (), _| label("Probe").into());
        panel(Probe(build)).child(button("Child")).into()
    });
    assert!(ui.find(Query::name("Child")).is_visible());
}

#[test]
fn an_animated_popup_sees_the_window_not_its_anchors_scroll_view() {
    struct Animated;
    impl Layout for Animated {
        type Child = ();

        fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
            children.measure(0, width);
            Vector2::new(100.0, 40.0)
        }

        fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
            children.request_frame();
            children.place(0, children.visible());
        }
    }

    let mut ui = app(|cx| {
        let content = panel(Animated).child(sized("item", 100.0, 40.0));
        let menu = popup(button("Open"), content).open(true, cx.callback(|_| 0));
        column()
            .child(scroll_view(panel(Animated).child(menu)).height(Length::Fixed(40.0)))
            .into()
    });
    let initial = ui.find(Query::name("item")).bounds();
    assert!(
        initial.top >= 40.0 && initial.height() == 40.0,
        "{initial:?}"
    );
    ui.advance(Duration::from_millis(16));
    assert_eq!(ui.find(Query::name("item")).bounds(), initial);
}

/// Grows from 40 to 80 DIPs over 40 ms, then stops requesting frames.
struct Grow(Option<Instant>);
impl Layout for Grow {
    type Child = ();

    fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
        children.measure(0, width);
        Vector2::new(100.0, 80.0)
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        let start = *self.0.get_or_insert(children.now());
        let grown = (children.now() - start).as_millis().min(40) as f32;
        if grown < 40.0 {
            children.request_frame();
        }
        children.place(0, Rect::from_xywh(0.0, 0.0, size.x, 40.0 + grown));
    }
}

/// A scroll view whose content fills the part in view and requests frames until it is as
/// tall as `enough`.
fn fill_visible(enough: f32) -> Element {
    struct FillVisible(f32);
    impl Layout for FillVisible {
        type Child = ();

        fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
            children.measure(0, width);
            Vector2::new(100.0, 200.0)
        }

        fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
            if children.visible().height() < self.0 {
                children.request_frame();
            }
            children.place(0, children.visible());
        }
    }
    scroll_view(panel(FillVisible(enough)).child(button("item")))
        .height(Length::Fill(1.0))
        .into()
}

#[test]
fn correcting_the_height_above_a_row_preserves_its_position_and_hit_target() {
    struct Measured(bool);
    impl Layout for Measured {
        type Child = ();

        fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
            children.measure(0, width);
            Vector2::new(width, if self.0 { 860.0 } else { 800.0 })
        }

        fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
            if !self.0 && children.visible().top > 0.0 {
                self.0 = true;
                children.revise_height(860.0, 60.0);
            }
            let top = if self.0 { 260.0 } else { 200.0 };
            children.place(0, Rect::from_xywh(0.0, top, size.x, 40.0));
        }
    }
    let mut ui = app(|cx| {
        scroll_view(panel(Measured(false)).child(button("Read").on_click(cx.message(1))))
            .height(Length::Fill(1.0))
            .into()
    });
    ui.set_animate(true);
    ui.wheel(Query::name("Read"), -2.0);
    ui.advance(Duration::from_secs(1));
    assert_eq!(ui.find(Query::name("Read")).bounds().top, 104.0);
    ui.click(Query::name("Read"));
    assert_eq!(ui.component().clicks, [1]);
}

#[test]
fn a_low_estimate_does_not_reattach_a_reader_to_the_end() {
    struct Estimate;
    impl Layout for Estimate {
        type Child = ();

        fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
            children.measure(0, width);
            Vector2::new(width, 700.0)
        }

        fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
            children.revise_height(1000.0, 0.0);
            children.place(0, Rect::from_xywh(0.0, 800.0, size.x, 40.0));
        }
    }
    let mut ui = app(|cx| {
        scroll_view(panel(Estimate).child(button("Read").on_click(cx.message(1))))
            .follow_end(true)
            .height(Length::Fill(1.0))
            .into()
    });
    ui.wheel(Query::name("Read"), 2.0);
    let before = ui.find(Query::name("Read")).bounds();
    assert_eq!(before.top, 196.0);
    ui.click(Query::name("Read"));
    assert_eq!(ui.component().clicks, [1]);
    assert_eq!(ui.find(Query::name("Read")).bounds(), before);
    // Aim exactly at the estimated bottom, not the measured one.
    ui.set_animate(true);
    ui.wheel(Query::name("Read"), 4.25);
    ui.advance(Duration::from_secs(1));
    assert_eq!(ui.find(Query::name("Read")).bounds().top, 400.0);
}

#[test]
fn a_panel_can_refine_its_height_on_its_own_frame_down_to_its_minimum() {
    struct Shrink(Option<Instant>);
    impl Layout for Shrink {
        type Child = ();

        fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
            children.measure(0, width);
            Vector2::new(width, 900.0)
        }

        fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
            let now = children.now();
            if *self.0.get_or_insert(now) == now {
                children.request_frame();
            } else {
                children.revise_height(650.0, 0.0);
            }
            children.place(0, Rect::from_xywh(0.0, 660.0, size.x, 40.0));
        }
    }
    let mut ui = app(|_| {
        scroll_view(panel(Shrink(None)).min_height(700.0).child(label("Last")))
            .follow_end(true)
            .height(Length::Fill(1.0))
            .into()
    });
    ui.set_animate(true);
    let bottom = |ui: &Harness<App>| ui.find(Query::name("Last")).bounds().bottom;
    let end = ui.find(Query::role(Role::ScrollView)).bounds().bottom;
    assert_eq!(bottom(&ui), end - 200.0);
    ui.advance(Duration::from_millis(20));
    assert_eq!(bottom(&ui), end);
}

#[test]
fn a_requesting_layout_keeps_the_viewport_its_animated_parent_gave_it() {
    // The second stops requesting frames when its parent gives it 60 DIPs.
    let views: [fn(&ViewContext<App>) -> Element; 2] = [
        |_| panel(Grow(None)).child(fill_visible(f32::INFINITY)).into(),
        |_| panel(Grow(None)).child(fill_visible(60.0)).into(),
    ];
    for view in views {
        let mut ui = app(view);
        ui.set_animate(true);
        let height = |ui: &Harness<App>| ui.find(Query::name("item")).bounds().height();
        assert_eq!(height(&ui), 40.0);
        for expected in [60.0, 80.0, 80.0, 80.0] {
            ui.advance(Duration::from_millis(20));
            assert_eq!(height(&ui), expected);
        }
    }
}

#[test]
fn a_requesting_layout_in_a_popup_keeps_its_viewport_after_the_anchor_stops() {
    let mut ui = app(|cx| {
        let content = column()
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(60.0))
            .child(fill_visible(f32::INFINITY));
        let menu = popup(button("Open").height(Length::Fill(1.0)), content);
        panel(Grow(None))
            .child(menu.open(true, cx.callback(|_| 0)))
            .into()
    });
    ui.set_animate(true);
    let bounds = |ui: &Harness<App>| ui.find(Query::name("item")).bounds();
    let start = bounds(&ui);
    for moved in [20.0, 40.0, 40.0, 40.0] {
        ui.advance(Duration::from_millis(20));
        let now = bounds(&ui);
        assert_eq!((now.top - start.top, now.height()), (moved, start.height()));
    }
}

#[test]
fn a_building_layout_can_request_consecutive_frames() {
    struct Animated(Option<Instant>);
    impl Layout for Animated {
        type Child = ();
        const BUILDS: bool = true;

        fn measure(&mut self, _: f32, _: &mut Measure) -> Vector2 {
            Vector2::new(200.0, 20.0)
        }

        fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
            if self.0.is_none() {
                children.rebuild([sized("slid", 10.0, 10.0).into()]);
            }
            children.measure(0, size.x);
            Slide {
                start: *self.0.get_or_insert(children.now()),
                to: 100.0,
            }
            .arrange(size, children);
        }
    }
    let mut ui = app(|_| panel(Animated(None)).into());
    ui.set_animate(true);
    assert_eq!(edges(&ui, "slid").0, 0.0);
    ui.advance(Duration::from_millis(40));
    assert_eq!(edges(&ui, "slid").0, 40.0);
    ui.advance(Duration::from_millis(60));
    assert_eq!(edges(&ui, "slid").0, 100.0);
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

/// Places each child at the left edge its data gives, on its own line.
struct Indent;

impl Layout for Indent {
    type Child = f32;

    fn measure(&mut self, width: f32, children: &mut Measure<f32>) -> Vector2 {
        let mut right = 0.0f32;
        for index in 0..children.len() {
            children.measure(index, width);
            right = right.max(children.data(index) + 10.0);
        }
        Vector2::new(right, children.len() as f32 * 20.0)
    }

    fn arrange(&mut self, _: Vector2, children: &mut Arrange<f32>) {
        for index in 0..children.len() {
            let left = *children.data(index);
            let top = index as f32 * 20.0;
            children.place(index, Rect::from_xywh(left, top, 10.0, 10.0));
        }
    }
}

fn indented() -> Element {
    panel(Indent)
        .child_with(50.0f32, sized("a", 10.0, 10.0))
        .child(modal(sized("modal", 10.0, 10.0)))
        .child(sized("b", 10.0, 10.0))
        .child_with(100.0f32, sized("c", 10.0, 10.0))
        .into()
}

#[test]
fn child_data_reaches_the_layout_past_modal_overlays() {
    let (harness, desired) = probe(
        indented,
        300.0,
        Rect::from_xywh(0.0, 0.0, 300.0, 300.0),
        1.0,
    );
    assert_eq!(desired, Vector2::new(110.0, 60.0));
    assert_eq!(edges(&harness, "a"), (50.0, 0.0, 10.0, 10.0));
    // A child added without data has the default.
    assert_eq!(edges(&harness, "b"), (0.0, 20.0, 10.0, 10.0));
    assert_eq!(edges(&harness, "c"), (100.0, 40.0, 10.0, 10.0));
}

#[test]
fn a_panel_takes_the_child_data_of_each_view() {
    let mut harness = flag(|flag| {
        let left: f32 = if flag { 10.0 } else { 40.0 };
        panel(Indent)
            .child_with(left, sized("a", 10.0, 10.0))
            .into()
    });
    assert_eq!(edges(&harness, "a").0, 10.0);
    harness.send(false);
    assert_eq!(edges(&harness, "a").0, 40.0);
}

/// Is as tall as the tallest height any view has declared, keeping it across views as a layout
/// keeps what it measured.
struct Tallest {
    height: f32,
}

impl Layout for Tallest {
    type Child = ();

    fn update(&mut self, new: Self) {
        self.height = self.height.max(new.height);
    }

    fn measure(&mut self, _: f32, _: &mut Measure) -> Vector2 {
        Vector2::new(10.0, self.height)
    }

    fn arrange(&mut self, _: Vector2, _: &mut Arrange) {}
}

/// Is as tall as the view declares, taking each new declaration.
struct Declared {
    height: f32,
}

impl Layout for Declared {
    type Child = ();

    fn measure(&mut self, _: f32, _: &mut Measure) -> Vector2 {
        Vector2::new(10.0, self.height)
    }

    fn arrange(&mut self, _: Vector2, _: &mut Arrange) {}
}

/// The height of the panel `view` declares, from the top of the child after it, with the flag
/// set, cleared, and set again.
fn declared_height(view: fn(bool) -> Element) -> [f32; 3] {
    let mut harness = flag(view);
    let height = |harness: &Harness<Flag>| edges(harness, "after").1;
    let mut heights = [height(&harness); 3];
    for (flag, height_of) in [false, true].into_iter().zip(&mut heights[1..]) {
        harness.send(flag);
        *height_of = height(&harness);
    }
    heights
}

#[test]
fn a_layout_updates_from_each_view_and_by_default_takes_the_new_one() {
    let kept = declared_height(|tall| {
        column()
            .child(panel(Tallest {
                height: if tall { 50.0 } else { 20.0 },
            }))
            .child(sized("after", 10.0, 10.0))
            .into()
    });
    assert_eq!(kept, [50.0; 3]);
    let replaced = declared_height(|tall| {
        column()
            .child(panel(Declared {
                height: if tall { 50.0 } else { 20.0 },
            }))
            .child(sized("after", 10.0, 10.0))
            .into()
    });
    assert_eq!(replaced, [50.0, 20.0, 50.0]);
}

/// A column of two 40 by 40 children placed at `at`, in a 100 by 100 panel 50 DIPs from the
/// window's top left corner.
fn overflowing(at: Rect) -> Element {
    column()
        .padding(50.0)
        .child(
            panel(At(vec![at]))
                .child(
                    column()
                        .child(sized("first", 40.0, 40.0))
                        .child(sized("second", 40.0, 40.0)),
                )
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(100.0)),
        )
        .into()
}

/// Places each child at its rect.
struct At(Vec<Rect>);

impl Layout for At {
    type Child = ();

    fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
        for index in 0..children.len() {
            children.measure(index, width);
        }
        Vector2::zero()
    }

    fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
        for (index, rect) in self.0.iter().enumerate() {
            children.place(index, *rect);
        }
    }
}

#[test]
fn a_child_placed_smaller_than_it_asked_is_clipped_to_where_it_is_placed() {
    // The column asks for 80 DIPs and is placed in 40; a stack does not clip along its own
    // direction, so the panel clips the second child away.
    let harness = built(|| overflowing(Rect::from_xywh(0.0, 0.0, 40.0, 40.0)));
    assert!(harness.find(Query::name("first")).is_visible());
    assert!(!harness.find(Query::name("second")).is_visible());

    let roomy = built(|| overflowing(Rect::from_xywh(0.0, 0.0, 40.0, 80.0)));
    assert!(roomy.find(Query::name("second")).is_visible());
}

#[test]
fn a_child_placed_past_the_panel_is_clipped_to_the_panel() {
    for at in [
        Rect::from_xywh(-40.0, 0.0, 40.0, 80.0),
        Rect::from_xywh(0.0, -80.0, 40.0, 80.0),
        Rect::from_xywh(100.0, 0.0, 40.0, 80.0),
        Rect::from_xywh(0.0, 100.0, 40.0, 80.0),
    ] {
        let harness = built(move || overflowing(at));
        assert!(!harness.find(Query::name("first")).is_visible(), "{at:?}");
    }
}

/// Places one child in a 40 by 40 slot at the panel's corner, aligned as given.
struct Slot(Align);

impl Layout for Slot {
    type Child = ();

    fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
        children.measure(0, width);
        Vector2::new(200.0, 200.0)
    }

    fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
        let slot = Rect::from_xywh(0.0, 0.0, 40.0, 40.0);
        children.place_in(0, slot, self.0, self.0);
    }
}

#[test]
fn a_child_placed_in_a_slot_is_aligned_and_clipped_to_it() {
    let small = |align| built(move || panel(Slot(align)).child(sized("small", 10.0, 10.0)).into());
    assert_eq!(edges(&small(Align::End), "small"), (30.0, 30.0, 10.0, 10.0));
    assert_eq!(
        edges(&small(Align::Center), "small"),
        (15.0, 15.0, 10.0, 10.0)
    );

    // A fixed child keeps its size in a smaller slot and shows only within the slot.
    let harness = built(|| {
        panel(Slot(Align::Start))
            .child(
                row()
                    .width(Length::Fixed(80.0))
                    .child(sized("inside", 40.0, 30.0))
                    .child(sized("outside", 30.0, 30.0)),
            )
            .into()
    });
    assert_eq!(edges(&harness, "outside").0, 40.0);
    assert!(harness.find(Query::name("inside")).is_visible());
    assert!(!harness.find(Query::name("outside")).is_visible());
}
/// A virtualized grid of square tiles, as an application would write it: it builds only the
/// tiles that can be seen, each keyed by its index, so a tile that stays in view keeps its
/// state while others come and go.
struct Photos {
    count: usize,
    tile: f32,
    build: Builder<usize>,
    /// The tiles built and the columns they were placed in.
    built: Option<(std::ops::Range<usize>, usize)>,
}

impl Photos {
    fn columns(&self, width: f32) -> usize {
        ((width / self.tile) as usize).max(1)
    }
}

impl Layout for Photos {
    type Child = ();
    const BUILDS: bool = true;

    fn measure(&mut self, width: f32, _: &mut Measure) -> Vector2 {
        let columns = self.columns(width);
        let rows = self.count.div_ceil(columns);
        Vector2::new(columns as f32 * self.tile, rows as f32 * self.tile)
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        let columns = self.columns(size.x);
        let visible = children.visible();
        let first = (visible.top / self.tile) as usize * columns;
        let last = (visible.bottom / self.tile).ceil() as usize * columns;
        let range = first.min(self.count)..last.min(self.count);
        if visible.height() <= 0.0 {
            children.rebuild([]);
            self.built = Some((0..0, columns));
        } else if self.built != Some((range.clone(), columns)) {
            let tiles: Vec<_> = range
                .clone()
                .map(|index| children.build(&self.build, index))
                .collect();
            children.rebuild(tiles);
            self.built = Some((range, columns));
        }
        let start = self.built.as_ref().unwrap().0.start;
        for child in 0..children.len() {
            let index = start + child;
            let (row, column) = (index / columns, index % columns);
            children.measure(child, self.tile);
            let at = Vector2::new(column as f32 * self.tile, row as f32 * self.tile);
            children.place(child, Rect::from_xywh(at.x, at.y, self.tile, self.tile));
        }
    }
}

struct Gallery;

impl Component for Gallery {
    type Message = ();

    fn update(&mut self, _: (), _: &Context<Self>) {}

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let build = cx.builder(|_: &Self, index: usize, _| {
            button(format!("photo {index}")).key(index).into()
        });
        let photos = panel(Photos {
            count: 200,
            tile: 50.0,
            build,
            built: None,
        });
        column()
            .child(
                scroll_view(photos)
                    .height(Length::Fixed(200.0))
                    .name("photos"),
            )
            .into()
    }
}

fn photos(harness: &Harness<Gallery>) -> Vec<usize> {
    (0..200)
        .filter(|index| {
            harness
                .try_find(Query::name(&format!("photo {index}")))
                .is_some()
        })
        .collect()
}

#[test]
fn a_layout_builds_only_the_children_that_can_be_seen() {
    let mut harness = Harness::new(Gallery).size(300.0, 300.0);
    let shown = photos(&harness);
    // Four rows of up to six tiles fit in 200 DIPs.
    assert!(shown.len() <= 24 && shown.contains(&0), "{shown:?}");
    let columns = shown.len() / 4;

    // A tile that stays in view keeps its focus as the rows above it leave.
    let kept = 3 * columns;
    harness.focus(Query::name(&format!("photo {kept}")));
    // A new view keeps the tiles built until the layout builds again.
    harness.send(());
    assert_eq!(focused(&harness), format!("photo {kept}"));
    harness.wheel(Query::name("photos"), -2.0);
    let scrolled = photos(&harness);
    assert!(!scrolled.contains(&0), "{scrolled:?}");
    assert!(scrolled.len() <= 5 * columns, "{scrolled:?}");
    assert_eq!(focused(&harness), format!("photo {kept}"));

    // At the end, the last tile is built.
    for _ in 0..40 {
        harness.wheel(Query::name("photos"), -5.0);
    }
    assert!(photos(&harness).contains(&199));
}

/// Puts a handle between two panes and gives the first pane the width its data gives, as an
/// application's splitter would.
struct Split(f32);

const HANDLE: f32 = 8.0;

impl Layout for Split {
    type Child = ();

    fn measure(&mut self, _: f32, children: &mut Measure) -> Vector2 {
        for index in 0..children.len() {
            children.measure(index, f32::INFINITY);
        }
        Vector2::zero()
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        let left = self.0.clamp(0.0, (size.x - HANDLE).max(0.0));
        let right = left + HANDLE;
        children.place(0, Rect::from_xywh(0.0, 0.0, left, size.y));
        children.place(1, Rect::from_xywh(left, 0.0, HANDLE, size.y));
        children.place(2, Rect::from_xywh(right, 0.0, size.x - right, size.y));
    }
}

struct Panes {
    left: f32,
    /// The width when the drag started.
    from: f32,
}

impl Component for Panes {
    type Message = Drag;

    fn update(&mut self, drag: Drag, _: &Context<Self>) {
        match drag.phase {
            DragPhase::Start => self.from = self.left,
            DragPhase::Move | DragPhase::End => self.left = self.from + drag.dx,
            DragPhase::Cancel => self.left = self.from,
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let handle = column()
            .name("handle")
            .cursor(Cursor::ResizeHorizontal)
            .focusable(false)
            .on_drag(cx.callback(|drag| drag));
        panel(Split(self.left))
            .child(column().name("left"))
            .child(handle)
            .child(column().name("right"))
            .into()
    }
}

#[test]
fn a_splitter_is_a_layout_and_a_handle() {
    let mut harness = Harness::new(Panes {
        left: 100.0,
        from: 0.0,
    })
    .size(400.0, 200.0);
    assert_eq!(edges(&harness, "left"), (0.0, 0.0, 100.0, 200.0));
    assert_eq!(edges(&harness, "right"), (108.0, 0.0, 292.0, 200.0));

    // Dragging the handle's center (104) to the right pane's center (254) moves it by 150.
    harness.drag(Query::name("handle"), Query::name("right"));
    assert_eq!(edges(&harness, "left"), (0.0, 0.0, 250.0, 200.0));
    assert_eq!(edges(&harness, "handle").0, 250.0);
}

/// Builds no children, or rebuilds them without saying it builds them.
struct Builds;
struct Rebuilds;

impl Layout for Builds {
    type Child = ();
    const BUILDS: bool = true;

    fn measure(&mut self, _: f32, _: &mut Measure) -> Vector2 {
        Vector2::zero()
    }

    fn arrange(&mut self, _: Vector2, _: &mut Arrange) {}
}

impl Layout for Rebuilds {
    type Child = ();

    fn measure(&mut self, _: f32, _: &mut Measure) -> Vector2 {
        Vector2::zero()
    }

    fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
        children.rebuild([]);
    }
}

/// Builds its child once per view. With keep, it keeps what it built across views instead,
/// as a layout caching its children in the application's state would.
struct Once {
    built: Rc<Cell<bool>>,
    keep: bool,
    build: Builder<()>,
}

impl Layout for Once {
    type Child = ();
    const BUILDS: bool = true;

    fn update(&mut self, new: Self) {
        if !self.keep {
            *self = new;
        }
    }

    fn measure(&mut self, _: f32, _: &mut Measure) -> Vector2 {
        Vector2::new(200.0, 40.0)
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        if !self.built.replace(true) {
            let child = children.build(&self.build, ());
            children.rebuild([child]);
        }
        let height = children.measure(0, size.x).y;
        children.place(0, Rect::from_xywh(0.0, 0.0, size.x, height));
    }
}

struct Kept {
    keep: bool,
    session: TextSession,
    text: Rope,
}

impl Component for Kept {
    type Message = Option<Rope>;

    fn update(&mut self, text: Option<Rope>, _: &Context<Self>) {
        if let Some(text) = text {
            self.text = text;
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let build = cx.builder(|this: &Self, _: (), cx| {
            text_area(this.text.clone())
                .session(&this.session)
                .on_change(cx.callback(Some))
                .id("field")
                .into()
        });
        panel(Once {
            built: Rc::default(),
            keep: self.keep,
            build,
        })
        .into()
    }
}

fn kept(keep: bool) -> Harness<Kept> {
    Harness::new(Kept {
        keep,
        session: TextSession::new(),
        text: Rope::from("1\n2\n3\n4\n5\n6".to_string()),
    })
    .size(300.0, 300.0)
}

#[test]
fn a_field_a_layout_builds_again_keeps_its_state() {
    let mut harness = kept(false);
    let height = harness.find(Query::id("field")).bounds().height();
    harness.click(Query::id("field"));
    harness.key(Shortcut::new(VirtualKey::Home).ctrl());
    // The field keeps its text, so its height, while the view runs and layout measures it.
    harness.send(None);
    assert_eq!(harness.find(Query::id("field")).bounds().height(), height);
    harness.type_text("x");
    assert_eq!(harness.component().text, "x1\n2\n3\n4\n5\n6");
}

#[test]
#[should_panic(expected = "must build them again after each view")]
fn a_layout_that_builds_must_build_again_after_each_view() {
    // Its children could show the state the view was built from.
    let mut harness = kept(true);
    harness.send(None);
}

/// Builds its child again on every arrange.
struct Always(Builder<()>);

impl Layout for Always {
    type Child = ();
    const BUILDS: bool = true;

    fn measure(&mut self, _: f32, _: &mut Measure) -> Vector2 {
        Vector2::new(100.0, 40.0)
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        let child = children.build(&self.0, ());
        children.rebuild([child]);
        children.measure(0, size.x);
        children.place(0, Rect::from_xywh(0.0, 0.0, size.x, size.y));
    }
}

struct Flyout;

impl Component for Flyout {
    type Message = ();

    fn update(&mut self, _: (), _: &Context<Self>) {}

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let build = cx.builder(|_: &Self, _: (), _| button("Inside").into());
        let flyout = popup(popup::anchor(), panel(Always(build)));
        column()
            .child(flyout.open(true, cx.callback(|_| ())))
            .into()
    }
}

#[test]
fn a_layout_that_builds_on_every_arrange_in_a_popup_is_laid_out_once() {
    let harness = Harness::new(Flyout).size(300.0, 300.0);
    assert!(harness.find(Query::name("Inside")).is_visible());
}

/// Records the height of itself that can be seen, by row.
struct Seen(usize, Rc<RefCell<Vec<(usize, f32)>>>);

impl Layout for Seen {
    type Child = ();

    fn measure(&mut self, _: f32, _: &mut Measure) -> Vector2 {
        Vector2::zero()
    }

    fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
        self.1
            .borrow_mut()
            .push((self.0, children.visible().height()));
    }
}

struct Listed(Rc<RefCell<Vec<(usize, f32)>>>);

impl Component for Listed {
    type Message = ();

    fn update(&mut self, _: (), _: &Context<Self>) {}

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let list = cx.list(10, 40.0, |this: &Self, index: usize, _| {
            panel(Seen(index, this.0.clone())).into()
        });
        let after = panel(Seen(10, self.0.clone())).height(Length::Fixed(40.0));
        column()
            .child(list.height(Length::Fixed(100.0)))
            .child(after)
            .into()
    }
}

#[test]
fn a_layout_in_a_list_row_sees_only_what_the_list_shows() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let _harness = Harness::new(Listed(seen.clone())).size(300.0, 300.0);
    let last = |row| {
        let seen = seen.borrow();
        seen.iter()
            .rev()
            .find(|(index, _)| *index == row)
            .unwrap()
            .1
    };
    assert_eq!((last(0), last(2)), (40.0, 20.0));
    // What follows the list sees the window again.
    assert_eq!(last(10), 40.0);
}

#[test]
#[should_panic(expected = "takes none from the view")]
fn a_layout_that_builds_its_children_takes_none_from_the_view() {
    let _ = panel(Builds).child(label("declared"));
}

#[test]
#[should_panic(expected = "only a layout that builds its children can rebuild them")]
fn only_a_layout_that_builds_its_children_rebuilds_them() {
    flag(|_| panel(Rebuilds).child(label("declared")).into());
}
