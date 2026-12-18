use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Container {
    Column,
    Scroll,
    List,
    /// A list with a header wider than it.
    Header,
    /// A column narrower than its items.
    Overflow,
    /// A grid of one column narrower than its items, an item to a row.
    Grid,
}

struct Mover {
    items: Vec<u64>,
    width: f32,
    container: Container,
    clicks: Vec<u64>,
    selected: Option<u64>,
    /// Items declared without `animate_moves`.
    still: bool,
}

#[derive(Clone)]
enum MoverMessage {
    Set(Vec<u64>),
    Width(f32),
    Click(u64),
    Select(usize),
    Still(bool),
}

impl Component for Mover {
    type Message = MoverMessage;

    fn update(&mut self, message: MoverMessage, _: &mut Context<Self>) {
        match message {
            MoverMessage::Set(items) => self.items = items,
            MoverMessage::Width(width) => self.width = width,
            MoverMessage::Click(item) => self.clicks.push(item),
            MoverMessage::Select(index) => self.selected = Some(self.items[index]),
            MoverMessage::Still(still) => self.still = still,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let item = |item: u64, cx: &mut ViewContext<Self>| {
            let item = button(format!("Item {item}"))
                .key(item)
                .height(Length::Fixed(40.0))
                .on_click(cx.message(MoverMessage::Click(item)));
            if self.still {
                item
            } else {
                item.animate_moves()
            }
        };
        let items = |cx: &mut ViewContext<Self>| {
            column()
                .align(Align::Stretch)
                .children(self.items.iter().map(|&key| item(key, cx)))
        };
        let width = Length::Fixed(self.width);
        match self.container {
            Container::Column => column().child(items(cx).width(width)).into(),
            Container::Overflow => column()
                .child(
                    column().width(Length::Fixed(100.0)).children(
                        self.items
                            .iter()
                            .map(|&key| item(key, cx).width(Length::Fixed(150.0))),
                    ),
                )
                .into(),
            Container::Grid => {
                let mut grid = grid()
                    .columns([Length::Fixed(100.0)])
                    .rows(self.items.iter().map(|_| Length::Fixed(40.0)));
                for (row, &key) in self.items.iter().enumerate() {
                    grid = grid.cell(row, 0, item(key, cx).width(Length::Fixed(150.0)));
                }
                grid.into()
            }
            // The content animates too, so scrolling must not move it within the view.
            Container::Scroll => scroll_view(items(cx).animate_moves())
                .width(width)
                .height(Length::Fixed(200.0))
                .into(),
            Container::List | Container::Header => {
                let list = cx
                    .list(self.items.len(), 40.0, |this: &Self, index, _| {
                        let key = this.items[index];
                        row()
                            .key(key)
                            .animate_moves()
                            .child(label(format!("Item {key}")))
                            .into()
                    })
                    .width(width)
                    .height(Length::Fixed(200.0))
                    .on_select(cx.callback(MoverMessage::Select));
                if self.container == Container::Header {
                    let header = row()
                        .key(100u64)
                        .width(Length::Fixed(400.0))
                        .height(Length::Fixed(20.0))
                        .animate_moves();
                    list.header(header).into()
                } else {
                    list.into()
                }
            }
        }
    }
}

fn mover(container: Container, count: u64) -> Ui<Mover> {
    let mut ui = new_ui(Mover {
        items: (1..=count).collect(),
        width: 200.0,
        container,
        clicks: Vec::new(),
        selected: None,
        still: false,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui.set_animate(true);
    ui
}

/// Where the element keyed `key` is drawn.
fn top(ui: &Ui<Mover>, key: u64) -> f32 {
    let mut top = None;
    ui.root(MAIN).visit(&mut |node| {
        if node.key == Some(Key(key)) && top.is_none() {
            top = Some(node.bounds.top);
        }
    });
    top.unwrap()
}

fn set(ui: &mut Ui<Mover>, items: &[u64]) {
    ui.queue(MoverMessage::Set(items.to_vec()));
    ui.update();
    present(ui);
}

#[test]
fn a_keyed_move_animates_from_where_the_element_was_drawn() {
    let mut ui = mover(Container::Column, 3);
    set(&mut ui, &[3, 1, 2]);
    // The first frame after the change draws the old places.
    assert_eq!((top(&ui, 3), top(&ui, 1)), (80.0, 0.0));
    assert!(ui.animating());

    // The move starts at the next tick, one frame in, and eases out.
    ui.tick(at(1000));
    assert!(top(&ui, 3) > 0.0 && top(&ui, 3) < 80.0);
    ui.tick(at(1109));
    assert_eq!((top(&ui, 3), top(&ui, 1), top(&ui, 2)), (10.0, 35.0, 75.0));

    // Input follows the drawn places: item 3 is under 20 and item 1 is not yet there.
    present(&mut ui);
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    assert_eq!(ui.component().clicks, [3]);

    ui.tick(at(1234));
    assert_eq!((top(&ui, 3), top(&ui, 1), top(&ui, 2)), (0.0, 40.0, 80.0));
    assert!(!ui.animating());
}

#[test]
fn a_move_interrupted_by_another_continues_from_where_it_is_drawn() {
    let mut ui = mover(Container::Column, 3);
    set(&mut ui, &[3, 1, 2]);
    ui.tick(at(2000));
    ui.tick(at(2109));
    assert_eq!(top(&ui, 3), 10.0);

    set(&mut ui, &[1, 2, 3]);
    assert_eq!(top(&ui, 3), 10.0);
    ui.tick(at(2200));
    assert!(top(&ui, 3) > 10.0 && top(&ui, 3) < 80.0);
    ui.tick(at(2434));
    assert_eq!(top(&ui, 3), 80.0);
    assert!(!ui.animating());
}

#[test]
fn new_elements_appear_in_place_and_others_make_room() {
    let mut ui = mover(Container::Column, 2);
    set(&mut ui, &[4, 1, 2]);
    assert_eq!((top(&ui, 4), top(&ui, 1)), (0.0, 0.0));
    ui.tick(at(3000));
    ui.tick(at(3234));
    assert_eq!((top(&ui, 4), top(&ui, 1)), (0.0, 40.0));
}

#[test]
fn an_element_that_changes_size_is_placed_at_once() {
    let mut ui = mover(Container::Column, 3);
    ui.queue(MoverMessage::Set(vec![3, 1, 2]));
    ui.queue(MoverMessage::Width(150.0));
    ui.update();
    present(&mut ui);
    assert_eq!((top(&ui, 3), top(&ui, 1)), (0.0, 40.0));
    assert!(!ui.animating());
}

#[test]
fn moves_are_immediate_without_animation() {
    let mut ui = mover(Container::Column, 3);
    ui.set_animate(false);
    set(&mut ui, &[3, 1, 2]);
    assert_eq!(top(&ui, 3), 0.0);
    assert!(!ui.animating());

    // Turning animation off finishes a move.
    ui.set_animate(true);
    set(&mut ui, &[1, 2, 3]);
    ui.tick(at(4000));
    ui.set_animate(false);
    assert_eq!(top(&ui, 3), 80.0);
    assert!(!ui.animating());
}

#[test]
fn a_press_on_a_moving_list_row_selects_the_row_drawn_there() {
    let mut ui = mover(Container::List, 5);
    set(&mut ui, &[5, 4, 3, 2, 1]);
    assert_eq!(top(&ui, 1), 0.0);
    click_at(&mut ui, Vector2::new(50.0, 10.0));
    assert_eq!(ui.component().selected, Some(1));

    // Items 4, 3, and 2 are drawn under y = 90 (item 1 starts below it); item 2 is drawn last.
    ui.tick(at(8000));
    ui.tick(at(8050));
    present(&mut ui);
    assert_eq!((top(&ui, 2), top(&ui, 3)), (88.0, 80.0));
    click_at(&mut ui, Vector2::new(50.0, 90.0));
    assert_eq!(ui.component().selected, Some(2));

    ui.tick(at(8300));
    present(&mut ui);
    click_at(&mut ui, Vector2::new(50.0, 10.0));
    assert_eq!(ui.component().selected, Some(5));
}

#[test]
fn an_overflowing_element_is_clipped_where_it_is_drawn() {
    for container in [Container::Overflow, Container::Grid] {
        let mut ui = mover(container, 3);
        set(&mut ui, &[3, 1, 2]);
        let mut clip = None;
        ui.root(MAIN).visit(&mut |node| {
            if node.key == Some(Key(3)) {
                clip = node.clip;
            }
        });
        let clip = clip.unwrap();
        assert_eq!((clip.top, clip.bottom, clip.right), (80.0, 120.0, 100.0));

        // Item 3 is drawn and pressed at its old place, item 1's new one.
        click_at(&mut ui, Vector2::new(50.0, 100.0));
        assert_eq!(ui.component().clicks, [3]);
    }
}

/// Whether any element is moving.
fn moving(ui: &Ui<Mover>) -> bool {
    let mut moving = false;
    ui.root(MAIN).visit(&mut |node| {
        moving |= node.moves.moving;
    });
    moving
}

/// The height of the list header in the container, if any.
fn header(container: Container) -> f32 {
    if container == Container::Header {
        20.0
    } else {
        0.0
    }
}

/// The vertical offset of the scroll view or list.
fn scrolled(ui: &Ui<Mover>) -> f32 {
    let mut offset = 0.0;
    ui.root(MAIN).visit(&mut |node| match &node.kind {
        NodeKind::Scroll(scroll) => offset = scroll.offset as f32,
        NodeKind::List(list) => offset = list.offset as f32,
        _ => {}
    });
    offset
}

#[test]
fn scrolling_does_not_move_elements_within_their_content() {
    for container in [Container::Scroll, Container::List, Container::Header] {
        let mut ui = mover(container, 20);
        // Rows placed from an origin that is not a whole DIP differ from their place by rounding.
        ui.set_scale(MAIN, 1.5);
        present(&mut ui);
        wheel_at(&mut ui, Vector2::new(50.0, 50.0), -7.0);
        // Every frame of the glide places the rows again from a new origin.
        for ms in (5000..=5200).step_by(16) {
            ui.tick(at(ms));
            assert!(!moving(&ui));
        }
        assert!(!ui.animating());
        let offset = scrolled(&ui);
        assert!(offset > 0.0);
        assert_eq!(top(&ui, 9), 320.0 - offset + header(container));

        // A reordered row in scrolled content still animates.
        let mut items: Vec<u64> = (1..=20).collect();
        items.swap(8, 9);
        set(&mut ui, &items);
        assert_eq!(top(&ui, 9), 320.0 - offset + header(container));
        assert!(ui.animating());
    }
}

#[test]
fn scrolling_a_header_does_not_move_it_within_its_content() {
    let mut ui = mover(Container::Header, 20);
    send(
        &mut ui,
        Event::Wheel {
            point: Vector2::new(50.0, 50.0),
            amount: WheelAmount::Lines(-3.0),
            notches: 0.0,
            axis: Axis::Horizontal,
            ctrl: false,
        },
    );
    ui.tick(at(6000));
    ui.tick(at(6500));
    assert!(!ui.animating());
    let mut left = None;
    ui.root(MAIN).visit(&mut |node| {
        if node.key == Some(Key(100)) {
            left = Some(node.bounds.left);
        }
    });
    let NodeKind::List(list) = &ui.root(MAIN).kind else {
        panic!()
    };
    assert!(list.offset_x > 0.0);
    assert_eq!(left, Some(-list.offset_x as f32));
}
#[test]
fn an_element_declared_without_animation_moves_at_once_and_later_animates_from_there() {
    let mut ui = mover(Container::Column, 3);
    set(&mut ui, &[3, 1, 2]);
    ui.tick(at(8000));
    ui.tick(at(8109));
    assert_eq!(top(&ui, 3), 10.0);

    // An element following the pointer is declared without animation: it stops where it is
    // placed, and so do its later moves.
    ui.queue(MoverMessage::Still(true));
    ui.update();
    present(&mut ui);
    assert_eq!(top(&ui, 3), 0.0);
    assert!(!ui.animating());
    set(&mut ui, &[1, 2, 3]);
    assert_eq!(top(&ui, 3), 80.0);

    // Declaring animation with the next move slides it from where it was drawn.
    ui.queue(MoverMessage::Still(false));
    ui.queue(MoverMessage::Set(vec![3, 1, 2]));
    ui.update();
    present(&mut ui);
    assert_eq!(top(&ui, 3), 80.0);
    ui.tick(at(8500));
    ui.tick(at(8609));
    assert_eq!(top(&ui, 3), 10.0);
    ui.tick(at(8734));
    assert_eq!(top(&ui, 3), 0.0);
    assert!(!ui.animating());
}

#[test]
fn a_move_in_a_window_without_area_finishes_on_the_clock() {
    let mut ui = mover(Container::Column, 3);
    set(&mut ui, &[3, 1, 2]);
    ui.resize(MAIN, Vector2::new(0.0, 0.0));
    ui.tick(at(7000));
    assert!(ui.animating());
    ui.tick(at(7300));
    assert!(!ui.animating());
}

#[test]
fn a_size_that_differs_by_rounding_is_the_same_size() {
    // A card placed lower on Solitaire's board reads back 82.000015 tall from its bounds.
    let mut moves = Move::default();
    moves.place(
        Vector2::new(58.0, 82.0),
        Vector2::new(91.66052, 20.369003),
        true,
    );
    let offset = moves.place(
        Vector2::new(58.0, 82.000015),
        Vector2::new(234.24353, 154.80443),
        true,
    );
    assert!(moves.moving);
    assert_eq!(
        offset,
        Vector2::new(91.66052, 20.369003) - Vector2::new(234.24353, 154.80443)
    );
}
