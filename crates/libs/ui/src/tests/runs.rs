//! Text run tests during an IME composition, which the harness does not send. The rest are in
//! `tests/behavior/runs.rs`.

use super::*;

const RED: Color = Color::Rgba(255, 0, 0, 255);
const BLUE: Color = Color::Rgba(0, 0, 255, 255);

/// A bare text input whose runs the test declares, recording each range it is asked for.
struct Coded {
    value: Rope,
    runs: Vec<TextRun>,
    asked: Rc<RefCell<Vec<Range<usize>>>>,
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
        input.into()
    }
}

fn coded(value: &str, runs: Vec<TextRun>) -> Ui<Coded> {
    let mut ui = new_ui(Coded {
        value: value.into(),
        runs,
        asked: Rc::default(),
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
