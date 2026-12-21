use super::*;
use std::cell::RefCell;
use std::ops::Range;

const RED: Color = Color::Rgba(255, 0, 0, 255);
const BLUE: Color = Color::Rgba(0, 0, 255, 255);
const RED_PIXEL: [u8; 3] = [255, 0, 0];
const BLUE_PIXEL: [u8; 3] = [0, 0, 255];

/// A bare text input whose runs the test declares, recording each range it is asked for.
struct Coded {
    value: Rope,
    runs: Vec<TextRun>,
    asked: Rc<RefCell<Vec<Range<usize>>>>,
    password: bool,
    /// A multi-line input in a scroll view of this height instead of a single line.
    area: Option<f32>,
}

enum Code {
    Changed(Rope),
    Runs(Vec<TextRun>),
}

impl Component for Coded {
    type Message = Code;

    fn update(&mut self, message: Code, _: &mut Context<Self>) {
        match message {
            Code::Changed(value) => self.value = value,
            Code::Runs(runs) => self.runs = runs,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let asked = Rc::clone(&self.asked);
        let input = text_input(self.value.clone())
            .id("input")
            .on_change(cx.callback(Code::Changed))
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

fn coded(value: &str, runs: Vec<TextRun>, password: bool, area: Option<f32>) -> Harness<Coded> {
    Harness::new(Coded {
        value: value.into(),
        runs,
        asked: Rc::default(),
        password,
        area,
    })
    .size(300.0, 300.0)
}

fn asked(harness: &Harness<Coded>) -> Vec<Range<usize>> {
    harness.component().asked.borrow().clone()
}

/// The horizontal extent of the pixels close to `color` on the screen.
fn extent(harness: &Harness<Coded>, color: [u8; 3]) -> Option<(u32, u32)> {
    let screenshot = harness.screenshot();
    let mut extent: Option<(u32, u32)> = None;
    for y in 0..screenshot.height() {
        for x in 0..screenshot.width() {
            let pixel = screenshot.pixel(x, y);
            if pixel.iter().zip(color).all(|(&a, b)| a.abs_diff(b) < 60) {
                extent = Some(extent.map_or((x, x), |(left, right)| (left.min(x), right.max(x))));
            }
        }
    }
    extent
}

#[test]
fn runs_color_and_fill_their_ranges() {
    let mut harness = coded("MMMMMMMM", Vec::new(), false, None);
    assert_eq!(extent(&harness, RED_PIXEL), None);
    assert_eq!(extent(&harness, BLUE_PIXEL), None);

    harness.send(Code::Runs(vec![TextRun::new(0..4).color(RED)]));
    let (_, first) = extent(&harness, RED_PIXEL).unwrap();
    assert_eq!(extent(&harness, BLUE_PIXEL), None);

    harness.send(Code::Runs(vec![
        TextRun::new(4..8).color(RED).background(BLUE),
    ]));
    let (left, _) = extent(&harness, RED_PIXEL).unwrap();
    assert!(left > first, "{left} > {first}");
    let (fill, _) = extent(&harness, BLUE_PIXEL).unwrap();
    assert!(fill > first && fill <= left, "{first} < {fill} <= {left}");
}

#[test]
fn later_runs_win_and_invalid_runs_are_cut() {
    let mut harness = coded(
        "\u{e9}MMM",
        vec![
            TextRun::new(0..5).color(RED),
            TextRun::new(0..5).color(BLUE),
            TextRun::new(Range { start: 4, end: 2 }).color(RED),
            TextRun::new(9..12).color(RED),
            TextRun::new(1..1).background(RED),
        ],
        false,
        None,
    );
    assert_eq!(extent(&harness, RED_PIXEL), None);
    assert!(extent(&harness, BLUE_PIXEL).is_some());

    // Offsets inside the first character move to its start, and the end of the text cuts.
    harness.send(Code::Runs(vec![TextRun::new(1..100).color(RED)]));
    assert!(extent(&harness, RED_PIXEL).is_some());
}

#[test]
fn runs_are_asked_for_the_visible_paragraphs() {
    let value = "line\n".repeat(100);
    let mut harness = coded(&value, Vec::new(), false, Some(100.0));
    let first = asked(&harness).pop().unwrap();
    assert_eq!(first.start, 0);
    assert!(first.end > 0 && first.end < 100, "{first:?}");

    harness.focus(Query::id("input"));
    harness.component().asked.borrow_mut().clear();
    harness.key(Shortcut::new(VirtualKey::End).ctrl());
    let last = asked(&harness);
    assert_eq!(last.len(), 1);
    assert!(
        last[0].start > 400 && last[0].end == value.len(),
        "{last:?}"
    );
}

#[test]
fn a_password_field_ignores_runs() {
    let harness = coded(
        "secret",
        vec![TextRun::new(0..6).color(RED).background(BLUE)],
        true,
        None,
    );
    assert_eq!(extent(&harness, RED_PIXEL), None);
    assert_eq!(extent(&harness, BLUE_PIXEL), None);
    assert!(asked(&harness).is_empty());
}

#[test]
fn the_selection_draws_over_runs() {
    let mut harness = coded(
        "MMMM",
        vec![TextRun::new(0..4).color(RED).background(BLUE)],
        false,
        None,
    );
    assert!(extent(&harness, RED_PIXEL).is_some());
    harness.focus(Query::id("input"));
    harness.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    assert_eq!(extent(&harness, RED_PIXEL), None);
    assert_eq!(extent(&harness, BLUE_PIXEL), None);
}
