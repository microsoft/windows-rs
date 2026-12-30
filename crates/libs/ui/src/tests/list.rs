//! List tests that resolve input against a frame that is laid out but not yet submitted, which
//! the harness never shows because it paints after each input. `Rows`, `rows`, `list`, and
//! `wheel` also serve the wheel glide tests in `time.rs`. The rest are in
//! `tests/behavior/list.rs`.

use super::*;

pub(super) struct Rows {
    count: usize,
    selected: Option<usize>,
}

impl Component for Rows {
    type Message = usize;

    fn update(&mut self, index: usize, _: &mut Context<Self>) {
        self.selected = Some(index);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        cx.list(self.count, 30.0, |_: &Self, index, _| {
            label(format!("Row {index}")).into()
        })
        .height(Length::Fill(1.0))
        .width(Length::Fill(1.0))
        .selected(self.selected)
        .on_select(cx.callback(|index| index))
        .into()
    }
}

pub(super) fn rows(count: usize) -> Ui<Rows> {
    let mut ui = new_ui(Rows {
        count,
        selected: None,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui
}

pub(super) fn list(ui: &Ui<Rows>) -> &ScrollState {
    ui.root(MAIN).scroll().unwrap().0
}

pub(super) fn wheel(ui: &mut Ui<impl Component>, amount: WheelAmount) {
    send(
        ui,
        Event::Wheel {
            point: Vector2::new(100.0, 100.0),
            amount,
            notches: 0.0,
            axis: Axis::Vertical,
            ctrl: false,
        },
    );
}

#[test]
fn scrolling_moves_the_row_grid_without_changing_its_pixel_sizes() {
    let mut ui = rows(24);
    for scale in [1.0, 1.25, 1.5, 1.75, 2.25] {
        ui.set_scale(MAIN, scale);
        ui.prepare();
        let id = ui.root(MAIN).id;
        let mut heights = [None; 24];
        for step in 0..=60 {
            send(
                &mut ui,
                Event::Action {
                    id,
                    action: Action::Scroll(Axis::Vertical, Scroll::To(step as f64 * 7.25)),
                },
            );
            ui.prepare();
            let node = ui.root(MAIN);
            let NodeKind::List(list) = &node.kind else {
                unreachable!()
            };
            let pixel = |y: f32| (y * scale).round() as i32;
            let viewport = list.scroll.viewport;
            let mut edge = pixel(viewport.top);
            for (index, row) in list.rows(&node.children) {
                let top = pixel(row.bounds.top);
                let bottom = pixel(row.bounds.bottom);
                assert!(bottom > pixel(viewport.top) && top < pixel(viewport.bottom));
                assert_eq!(top.max(pixel(viewport.top)), edge);
                let height = bottom - top;
                assert_eq!(
                    *heights[index].get_or_insert(height),
                    height,
                    "{scale} {step} {index}"
                );
                edge = bottom;
            }
            assert!(edge >= pixel(viewport.bottom));
        }
    }
}

#[test]
fn a_button_still_on_screen_receives_a_click_before_the_scrolled_frame() {
    struct Buttons(Vec<usize>);

    impl Component for Buttons {
        type Message = usize;

        fn update(&mut self, index: usize, _: &mut Context<Self>) {
            self.0.push(index);
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            cx.list(100, 40.0, |_, index, cx| {
                button(format!("Row {index}"))
                    .on_click(cx.message(index))
                    .into()
            })
            .height(Length::Fill(1.0))
            .into()
        }
    }

    let mut ui = new_ui(Buttons(Vec::new()));
    ui.resize(MAIN, Vector2::new(300.0, 200.0));
    present(&mut ui);
    let point = Vector2::new(15.0, 15.0);
    let button = ui.root(MAIN).children[0].id;
    ui.window_mut(MAIN).input.focus_stop((button, 0));
    wheel(&mut ui, WheelAmount::Lines(-8.0));
    ui.prepare();
    assert_eq!(ui.window(MAIN).input.focused(), Some(button));
    click_at(&mut ui, point);
    assert_eq!(ui.component().0, [0]);
    present(&mut ui);
    click_at(&mut ui, point);
    assert_eq!(ui.component().0, [0, 8]);
}

#[test]
fn row_click_resolves_against_submitted_offset() {
    let mut ui = rows(100);
    present(&mut ui);

    // Before the scrolled frame is submitted, a click hits the row drawn there.
    wheel(&mut ui, WheelAmount::Lines(-3.0));
    click_at(&mut ui, Vector2::new(100.0, 15.0));
    assert_eq!(ui.component().selected, Some(0));
}

#[test]
fn hovered_row_follows_submitted_offset_under_a_stationary_pointer() {
    let mut ui = rows(100);
    present(&mut ui);
    let id = ui.root(MAIN).id;
    send(&mut ui, Event::PointerMove(Vector2::new(100.0, 15.0)));
    assert_eq!(ui.window(MAIN).input.hovered_row, Some((id, 0)));

    wheel(&mut ui, WheelAmount::Lines(-1.0));
    ui.prepare();
    assert_eq!(ui.window(MAIN).input.hovered_row, Some((id, 0)));

    present(&mut ui);
    assert_eq!(ui.window(MAIN).input.hovered_row, Some((id, 1)));
}

/// Selection records the item at the selected index. Item 0 has no explicit key.
struct Items {
    items: Vec<u64>,
    picked: Vec<u64>,
    built: Cell<usize>,
}

enum ItemMessage {
    Pick(usize),
    Set(Vec<u64>),
}

impl Component for Items {
    type Message = ItemMessage;

    fn update(&mut self, message: ItemMessage, _: &mut Context<Self>) {
        match message {
            ItemMessage::Pick(index) => self.picked.push(self.items[index]),
            ItemMessage::Set(items) => self.items = items,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        cx.list(self.items.len(), 30.0, |this: &Self, index, _| {
            this.built.set(this.built.get() + 1);
            let item = this.items[index];
            let row = label(format!("Item {item}"));
            if item == 0 { row } else { row.key(item) }.into()
        })
        .height(Length::Fill(1.0))
        .on_select(cx.callback(ItemMessage::Pick))
        .into()
    }
}

#[test]
fn a_drawn_key_does_not_match_a_replacement_at_that_index() {
    let mut ui = new_ui(Items {
        items: vec![9, 1],
        picked: Vec::new(),
        built: Cell::default(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui.queue(ItemMessage::Set(vec![9, 0]));
    ui.update();
    click_at(&mut ui, Vector2::new(10.0, 45.0));
    assert!(ui.component().picked.is_empty());
}

#[test]
fn pressing_a_realized_row_does_not_build_it_again() {
    for items in [vec![1, 2], vec![2, 1]] {
        let mut ui = new_ui(Items {
            items: vec![1, 2],
            picked: Vec::new(),
            built: Cell::default(),
        });
        ui.resize(MAIN, Vector2::new(300.0, 300.0));
        present(&mut ui);
        ui.queue(ItemMessage::Set(items));
        ui.update();
        ui.prepare();
        ui.component().built.set(0);
        send(&mut ui, down(Vector2::new(10.0, 15.0)));
        assert_eq!(ui.component().picked, [1]);
        assert_eq!(ui.component().built.get(), 0);
    }
}

#[test]
fn a_press_selects_the_row_drawn_even_after_the_rows_change() {
    let mut ui = new_ui(Items {
        items: vec![1, 2, 3],
        picked: Vec::new(),
        built: Cell::default(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);

    // Item 1 is drawn in the first row; the model then inserts item 9 before it.
    ui.queue(ItemMessage::Set(vec![9, 1, 2, 3]));
    ui.update();
    click_at(&mut ui, Vector2::new(10.0, 15.0));
    assert_eq!(ui.component().picked, [1]);

    // A row removed since it was drawn selects nothing.
    present(&mut ui);
    ui.queue(ItemMessage::Set(vec![1, 2, 3]));
    ui.update();
    click_at(&mut ui, Vector2::new(10.0, 15.0));
    assert_eq!(ui.component().picked, [1]);
    click_at(&mut ui, Vector2::new(10.0, 45.0));
    assert_eq!(ui.component().picked, [1, 1]);
}
