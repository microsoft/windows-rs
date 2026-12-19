use super::*;

const RED: Color = Color::Rgba(255, 0, 0, 255);
const BLUE: Color = Color::Rgba(0, 0, 255, 255);

/// A bare text input whose runs the test declares, recording each range it is asked for.
struct Coded {
    value: Rope,
    runs: Vec<TextRun>,
    asked: Rc<RefCell<Vec<Range<usize>>>>,
    password: bool,
    /// A multi-line input in a scroll view of this height instead of a single line.
    area: Option<f32>,
}

impl Component for Coded {
    type Message = Rope;

    fn update(&mut self, value: Rope, _: &mut Context<Self>) {
        self.value = value;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let asked = Rc::clone(&self.asked);
        let input = text_input(self.value.clone())
            .on_change(cx.callback(|value| value))
            .runs(cx.builder(move |this: &Self, range, _| {
                asked.borrow_mut().push(range);
                this.runs.clone()
            }));
        let input = if self.password {
            input.password()
        } else {
            input
        };
        match self.area {
            Some(height) => scroll_view(input.multiline())
                .height(Length::Fixed(height))
                .into(),
            None => input.into(),
        }
    }
}

fn coded(value: &str, runs: Vec<TextRun>) -> Ui<Coded> {
    let mut ui = new_ui(Coded {
        value: value.into(),
        runs,
        asked: Rc::default(),
        password: false,
        area: None,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui
}

fn asked(ui: &Ui<Coded>) -> Vec<Range<usize>> {
    ui.component().asked.borrow().clone()
}

/// The horizontal extent of the pixels close to `color` in a presented frame.
fn extent(ui: &mut Ui<Coded>, color: [u8; 3]) -> Option<(usize, usize)> {
    let close = |a: u8, b: u8| a.abs_diff(b) < 60;
    let mut extent: Option<(usize, usize)> = None;
    for (index, pixel) in frame(ui).iter().enumerate() {
        if pixel.iter().zip(color).all(|(&a, b)| close(a, b)) {
            let x = index % 300;
            extent = Some(extent.map_or((x, x), |(left, right)| (left.min(x), right.max(x))));
        }
    }
    extent
}

const RED_PIXEL: [u8; 3] = [255, 0, 0];
const BLUE_PIXEL: [u8; 3] = [0, 0, 255];

#[test]
fn runs_color_and_fill_their_ranges() {
    let mut ui = coded("MMMMMMMM", Vec::new());
    assert_eq!(extent(&mut ui, RED_PIXEL), None);
    assert_eq!(extent(&mut ui, BLUE_PIXEL), None);

    ui.component_mut().runs = vec![TextRun::new(0..4).color(RED)];
    ui.update();
    let (_, first) = extent(&mut ui, RED_PIXEL).unwrap();
    assert_eq!(extent(&mut ui, BLUE_PIXEL), None);

    ui.component_mut().runs = vec![TextRun::new(4..8).color(RED).background(BLUE)];
    ui.update();
    let (left, _) = extent(&mut ui, RED_PIXEL).unwrap();
    assert!(left > first, "{left} > {first}");
    let (fill, _) = extent(&mut ui, BLUE_PIXEL).unwrap();
    assert!(fill > first && fill <= left, "{first} < {fill} <= {left}");
}

#[test]
fn later_runs_win_and_invalid_runs_are_cut() {
    let mut ui = coded(
        "\u{e9}MMM",
        vec![
            TextRun::new(0..5).color(RED),
            TextRun::new(0..5).color(BLUE),
            TextRun::new(Range { start: 4, end: 2 }).color(RED),
            TextRun::new(9..12).color(RED),
            TextRun::new(1..1).background(RED),
        ],
    );
    assert_eq!(extent(&mut ui, RED_PIXEL), None);
    assert!(extent(&mut ui, BLUE_PIXEL).is_some());

    // Offsets inside the first character move to its start, and the end of the text cuts.
    ui.component_mut().runs = vec![TextRun::new(1..100).color(RED)];
    ui.update();
    assert!(extent(&mut ui, RED_PIXEL).is_some());
}

#[test]
fn runs_are_asked_for_the_visible_paragraphs() {
    let value = "line\n".repeat(100);
    let mut ui = coded(&value, Vec::new());
    ui.component_mut().area = Some(100.0);
    ui.update();
    present(&mut ui);
    let first = asked(&ui).pop().unwrap();
    assert_eq!(first.start, 0);
    assert!(first.end > 0 && first.end < 100, "{first:?}");

    let bounds = ui.root(MAIN).bounds;
    click_at(&mut ui, Vector2::new(bounds.left + 2.0, bounds.top + 2.0));
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::End,
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
    ui.component().asked.borrow_mut().clear();
    present(&mut ui);
    let last = asked(&ui);
    assert_eq!(last.len(), 1);
    assert!(
        last[0].start > 400 && last[0].end == value.len(),
        "{last:?}"
    );
}

#[test]
fn runs_follow_their_text_around_a_composition() {
    let mut ui = coded("MMMM", vec![TextRun::new(2..4).color(RED)]);
    let (before, _) = extent(&mut ui, RED_PIXEL).unwrap();
    let bounds = ui.root(MAIN).bounds;
    click_at(&mut ui, Vector2::new(bounds.left + 1.0, bounds.top + 2.0));
    send(
        &mut ui,
        Event::Compose {
            text: "MM".to_string(),
            cursor: 2,
        },
    );
    ui.component().asked.borrow_mut().clear();
    let (after, _) = extent(&mut ui, RED_PIXEL).unwrap();
    assert!(after > before, "{after} > {before}");
    assert_eq!(asked(&ui), vec![Range { start: 0, end: 4 }]);

    // A run past the text does not shift past the end of the offsets.
    ui.component_mut().runs = vec![TextRun::new(0..usize::MAX).background(BLUE)];
    assert!(extent(&mut ui, BLUE_PIXEL).is_some());
}

/// The number of pixels close to `color` in a presented frame.
fn count(ui: &mut Ui<Coded>, color: [u8; 3]) -> usize {
    frame(ui)
        .iter()
        .filter(|pixel| pixel.iter().zip(color).all(|(&a, b)| a.abs_diff(b) < 60))
        .count()
}

#[test]
fn a_composition_keeps_the_text_color_inside_a_run() {
    let mut ui = coded("MMMM", vec![TextRun::new(0..4).color(RED)]);
    let before = count(&mut ui, RED_PIXEL);
    assert!(before > 0);
    let bounds = ui.root(MAIN).bounds;
    click_at(&mut ui, Vector2::new(bounds.left + 1.0, bounds.top + 2.0));
    key(&mut ui, VirtualKey::Right, false);
    key(&mut ui, VirtualKey::Right, false);
    send(
        &mut ui,
        Event::Compose {
            text: "MM".to_string(),
            cursor: 2,
        },
    );
    // The run colors the four committed characters on both sides, not the two composed ones.
    let after = count(&mut ui, RED_PIXEL);
    assert!(after.abs_diff(before) * 10 < before, "{after} != {before}");
}

#[test]
fn a_password_field_ignores_runs() {
    let mut ui = coded(
        "secret",
        vec![TextRun::new(0..6).color(RED).background(BLUE)],
    );
    ui.component_mut().password = true;
    ui.update();
    assert_eq!(extent(&mut ui, RED_PIXEL), None);
    assert_eq!(extent(&mut ui, BLUE_PIXEL), None);
    assert!(asked(&ui).is_empty());
}

#[test]
fn the_selection_draws_over_runs() {
    let mut ui = coded("MMMM", vec![TextRun::new(0..4).color(RED).background(BLUE)]);
    assert!(extent(&mut ui, RED_PIXEL).is_some());
    let bounds = ui.root(MAIN).bounds;
    send(&mut ui, Event::FocusIn);
    click_at(&mut ui, Vector2::new(bounds.left + 1.0, bounds.top + 2.0));
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Letter(b'A'),
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
    assert_eq!(extent(&mut ui, RED_PIXEL), None);
    assert_eq!(extent(&mut ui, BLUE_PIXEL), None);
}
