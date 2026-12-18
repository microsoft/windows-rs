use super::*;

pub(super) struct Rows {
    count: usize,
    selected: Option<usize>,
    built: Rc<Cell<usize>>,
    buttons: bool,
}

impl Component for Rows {
    type Message = usize;

    fn update(&mut self, index: usize, _: &mut Context<Self>) {
        self.selected = Some(index);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let built = Rc::clone(&self.built);
        cx.list(self.count, 30.0, move |this: &Self, index, _| {
            built.set(built.get() + 1);
            if this.buttons {
                button(format!("Row {index}"))
                    .width(Length::Fill(1.0))
                    .into()
            } else {
                label(format!("Row {index}")).into()
            }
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
        built: Rc::default(),
        buttons: false,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui
}

pub(super) fn list(ui: &Ui<Rows>) -> &ListState {
    match &ui.root(MAIN).kind {
        NodeKind::List(list) => list,
        _ => panic!(),
    }
}

pub(super) fn row_ids(ui: &Ui<Rows>) -> Vec<(Key, NodeId)> {
    ui.root(MAIN)
        .children
        .iter()
        .map(|node| (node.key.unwrap(), node.id))
        .collect()
}

pub(super) fn wheel(ui: &mut Ui<Rows>, amount: WheelAmount) {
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
fn list_builds_and_arranges_only_visible_rows() {
    for count in [10_000, 1_000_000] {
        let mut ui = rows(count);
        present(&mut ui);
        assert_eq!(ui.root(MAIN).children.len(), 10);
        assert_eq!(ui.component().built.get(), 10);

        key(&mut ui, VirtualKey::Tab, false);
        key(&mut ui, VirtualKey::End, false);
        present(&mut ui);
        assert_eq!(ui.component().selected, Some(count - 1));
        assert_eq!(list(&ui).offset, (count * 30 - 300) as f64);
        let last = ui.root(MAIN).children.last().unwrap();
        assert_eq!(last.key, Some(Key((count - 1) as u64)));
        assert_eq!(last.bounds.bottom, 300.0);
        // Selecting rebuilds the view, then the new range is built: one viewport each.
        assert!(ui.component().built.get() <= 30);
    }
}

#[test]
fn wheel_scrolls_by_lines_or_pages_and_clamps() {
    let mut ui = rows(100);
    present(&mut ui);

    wheel(&mut ui, WheelAmount::Lines(-3.0));
    assert_eq!(list(&ui).offset, 90.0);
    wheel(&mut ui, WheelAmount::Pages(-1.0));
    assert_eq!(list(&ui).offset, 390.0);
    wheel(&mut ui, WheelAmount::Lines(30.0));
    assert_eq!(list(&ui).offset, 0.0);
    wheel(&mut ui, WheelAmount::Pages(-100.0));
    assert_eq!(list(&ui).offset, 2700.0);
}

#[test]
fn keyboard_moves_selection_and_reveals_it() {
    let mut ui = rows(100);
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);

    key(&mut ui, VirtualKey::Down, false);
    assert_eq!(ui.component().selected, Some(0));
    key(&mut ui, VirtualKey::PageDown, false);
    assert_eq!(ui.component().selected, Some(10));
    ui.prepare();
    assert_eq!(list(&ui).offset, 30.0);

    key(&mut ui, VirtualKey::Up, false);
    key(&mut ui, VirtualKey::Up, false);
    assert_eq!(ui.component().selected, Some(8));
    assert_eq!(list(&ui).offset, 30.0);

    key(&mut ui, VirtualKey::PageUp, false);
    assert_eq!(ui.component().selected, Some(0));
    assert_eq!(list(&ui).offset, 0.0);
}

#[test]
fn row_click_resolves_against_submitted_offset() {
    let mut ui = rows(100);
    present(&mut ui);

    wheel(&mut ui, WheelAmount::Lines(-3.0));
    click_at(&mut ui, Vector2::new(100.0, 15.0));
    assert_eq!(ui.component().selected, Some(0));

    present(&mut ui);
    click_at(&mut ui, Vector2::new(100.0, 15.0));
    assert_eq!(ui.component().selected, Some(3));
}

#[test]
fn scrollbar_track_pages_and_thumb_drags() {
    for buttons in [false, true] {
        let mut ui = rows(100);
        ui.component_mut().buttons = buttons;
        present(&mut ui);
        scrollbar_track_pages_and_thumb_drags_over(ui);
    }
}

pub(super) fn scrollbar_track_pages_and_thumb_drags_over(mut ui: Ui<Rows>) {
    // The thumb is 30 high at the top of the track; pressing below it pages down.
    click_at(&mut ui, Vector2::new(294.0, 200.0));
    assert_eq!(list(&ui).offset, 300.0);
    assert_eq!(ui.component().selected, None);

    present(&mut ui);
    // Thumb top is 300 / 2700 * 270 = 30. Grab it 5 below its top and drag to the middle.
    send(&mut ui, down(Vector2::new(294.0, 35.0)));
    send(&mut ui, Event::PointerMove(Vector2::new(294.0, 140.0)));
    assert_eq!(list(&ui).offset, 1350.0);
    send(&mut ui, Event::PointerMove(Vector2::new(294.0, 1000.0)));
    assert_eq!(list(&ui).offset, 2700.0);
    send(&mut ui, Event::PointerUp(Vector2::new(294.0, 1000.0)));
    assert_eq!(ui.window(MAIN).input.pressed, None);
    assert_eq!(ui.component().selected, None);
}

#[test]
fn rows_keep_identity_across_small_scrolls() {
    let mut ui = rows(100);
    present(&mut ui);
    let before = row_ids(&ui);

    wheel(&mut ui, WheelAmount::Lines(-1.0));
    ui.prepare();
    let after = row_ids(&ui);
    assert_eq!(after.first().unwrap().0, Key(1));
    assert_eq!(before[1..], after[..9]);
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

#[test]
fn row_clicks_follow_rows_rounded_to_device_pixels() {
    for (scale, lines) in [1.0, 1.25, 1.5]
        .into_iter()
        .flat_map(|s| [(s, 0.153), (s, 0.27)])
    {
        let mut ui = rows(100);
        ui.set_scale(MAIN, scale);
        present(&mut ui);
        // Fractional offsets put row edges between device pixels, rounding up or down.
        wheel(&mut ui, WheelAmount::Lines(-lines));
        present(&mut ui);
        assert!(list(&ui).offset.fract() != 0.0);
        let drawn: Vec<_> = ui
            .root(MAIN)
            .children
            .iter()
            .map(|row| (row.key.unwrap().0 as usize, row.bounds))
            .collect();
        // Tenths of device pixels land between true and rounded edges.
        for tenth in 0..(3000.0 * scale) as u32 {
            let y = tenth as f32 / 10.0 / scale;
            let Some((index, _)) = drawn
                .iter()
                .find(|(_, bounds)| bounds.top <= y && y < bounds.bottom)
            else {
                continue;
            };
            click_at(&mut ui, Vector2::new(100.0, y));
            assert_eq!(ui.component().selected, Some(*index), "{scale} {y}");
        }
    }
}

/// Keyed rows of items, where a selection records the item at the selected index.
struct Items {
    items: Vec<u64>,
    picked: Vec<u64>,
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
            let item = this.items[index];
            label(format!("Item {item}")).key(item).into()
        })
        .height(Length::Fill(1.0))
        .on_select(cx.callback(ItemMessage::Pick))
        .into()
    }
}

#[test]
fn a_press_selects_the_row_drawn_even_after_the_rows_change() {
    let mut ui = new_ui(Items {
        items: vec![1, 2, 3],
        picked: Vec::new(),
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

/// A first row whose content is taller than the row height, over empty rows.
struct Tall;

impl Component for Tall {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        cx.list(3, 30.0, |_: &Self, index, _: &ViewContext<Self>| {
            let content = column().height(Length::Fixed(60.0));
            let content = if index == 0 {
                content.style(Style::new().fill(Color::rgb(255, 0, 0)))
            } else {
                content
            };
            column().child(content).into()
        })
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
        .into()
    }
}

#[test]
fn rows_taller_than_the_row_height_are_clipped_to_their_row() {
    let mut ui = new_ui(Tall);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let [first, second] = colors(&mut ui, [(150, 15), (150, 45)]);
    assert_eq!(first, [255, 0, 0]);
    assert_ne!(second, [255, 0, 0]);
}
