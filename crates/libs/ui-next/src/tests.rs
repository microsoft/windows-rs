use super::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::rc::Rc;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

struct CountingAllocator;

thread_local! {
    static REQUESTS: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

fn record(size: usize) {
    let _ = REQUESTS.try_with(|requests| {
        let (calls, bytes) = requests.get();
        requests.set((calls.wrapping_add(1), bytes.wrapping_add(size)));
    });
}

// SAFETY: All requests are forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record(size);
        unsafe { System.realloc(ptr, layout, size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[test]
fn list_scroll_matches_only_its_children_and_keeps_sibling_positions_current() {
    struct Page(Option<u64>);
    impl Component for Page {
        type Message = u64;
        fn update(&mut self, key: u64, _: &mut Context<Self>) {
            self.0 = Some(key);
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            super::column()
                .child(
                    cx.list(100, 40.0, |_, i, _| button(i.to_string()))
                        .height(Length::Fixed(80.0)),
                )
                .children(
                    (0..100_000u64)
                        .map(|key| button(key.to_string()).key(key).on_click(cx.message(key))),
                )
                .into()
        }
    }
    let mut ui = Driver::new(Page(None));
    ui.dispatch(Event::Resize(320, 240));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    let first = ui.layers.active().elements.id(2);
    let last = ui.layers.active().elements.id(100_001);
    let retired = ui.layers.active().elements.id(0);
    ui.dispatch(Event::Down(30, 120));
    for (delta, start) in [(40, 2), (10, 3), (1, 3), (29, 2)] {
        ui.layers.active_mut().elements.take_matches();
        ui.layers.active_mut().arranged = 0;
        let before = ui.layers.active().elements.indexed();
        REQUESTS.set((0, 0));
        ui.dispatch(Event::Wheel(30, 30, delta));
        let (calls, bytes) = REQUESTS.get();
        let indexed = ui.layers.active().elements.indexed() - before;
        let matches = ui.layers.active_mut().elements.take_matches();
        println!(
            "{delta}px: {matches} matches, {indexed} indexed, {} spans, {calls} allocations ({bytes} bytes)",
            ui.layers.active().arranged
        );
        if delta == 40 {
            assert_eq!(ui.layers.active().arranged, 0);
        }
        assert!(calls < 64 && bytes < 32 * 1024);
        if delta == 40 || delta == 1 {
            assert!(indexed <= start);
        }
        assert!(
            ui.rows()
                .any(|row| row.focused && row.pressed && row.text == "0")
        );
        assert_eq!(ui.layers.active().elements.index(first), Some(start));
        assert_eq!(
            ui.layers.active().elements.index(last),
            Some(start + 99_999)
        );
        assert_eq!(ui.layers.active().elements.id(start), first);
        assert_eq!(ui.layers.active().elements.index(retired), None);
        assert!(matches <= 2 * start, "{matches} matches");
    }
    ui.dispatch(Event::Up(30, 120));
    assert_eq!(ui.component().0, Some(0));
}

#[test]
fn process_list_churn_keeps_only_visible_instances_and_the_current_sample() {
    struct Monitor {
        order: Vec<u64>,
        sample: Rc<usize>,
        selected: Option<(u64, usize)>,
        built: Cell<usize>,
    }

    enum Change {
        Tick(usize),
        Select(u64, usize),
    }

    impl Component for Monitor {
        type Message = Change;

        fn update(&mut self, message: Change, _: &mut Context<Self>) {
            match message {
                Change::Tick(index) => {
                    self.sample = Rc::new(*self.sample + 1);
                    self.order.swap(index, index + 1);
                    if self.sample.is_multiple_of(3) {
                        self.order[index + 1] += 100_000;
                    }
                }
                Change::Select(key, tick) => self.selected = Some((key, tick)),
            }
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            cx.list(self.order.len(), 30.0, |app, i, cx| {
                app.built.set(app.built.get() + 1);
                let key = app.order[i];
                let pid = key % 100_000;
                let sample = app.sample.clone();
                button(format!("{pid}:{}", *sample))
                    .key(key)
                    .on_click(cx.callback(move |()| Change::Select(key, *sample)))
            })
            .height(Length::Fixed(600.0))
        }
    }

    for count in [100, 100_000] {
        let mut ui = Driver::new(Monitor {
            order: (0..count as u64).collect(),
            sample: Rc::default(),
            selected: None,
            built: Cell::new(0),
        });
        ui.dispatch(Event::Resize(480, 640));
        ui.render(|_| Ok::<_, ()>(true)).unwrap();
        let index = count / 2;
        ui.dispatch(Event::Wheel(30, 30, index as i32 * 30));
        let mut selected = None;
        for tick in 1..=120 {
            ui.render(|_| Ok::<_, ()>(true)).unwrap();
            ui.dispatch(Event::Down(30, 30));
            let old = Rc::downgrade(&ui.component().sample);
            let key = ui.component().order[index];
            ui.component().built.set(0);
            ui.layers.active_mut().elements.take_matches();
            ui.layers.active_mut().arranged = 0;
            REQUESTS.set((0, 0));
            ui.update(Change::Tick(index));
            let (calls, bytes) = REQUESTS.get();
            let matches = ui.layers.active_mut().elements.take_matches();
            if tick == 1 {
                println!(
                    "{count} processes: {calls} allocations ({bytes} bytes), {matches} matches"
                );
            }
            assert!(bytes < 32 * 1024, "{bytes} bytes requested");
            assert!(old.upgrade().is_none());
            assert_eq!(ui.component().built.get(), 20);
            assert!(matches <= 41);
            assert_eq!(ui.layers.active().arranged, 0);
            ui.dispatch(Event::Up(30, 30));
            if tick % 3 != 0 {
                selected = Some((key, tick));
            }
            assert_eq!(ui.component().selected, selected);
        }
    }
}

struct Sections {
    header: bool,
    order: Rc<Vec<u64>>,
    large: Rc<Vec<Rc<u64>>>,
    small: Rc<Vec<u64>>,
}

impl Component for Sections {
    type Message = u64;

    fn update(&mut self, message: u64, _: &mut Context<Self>) {
        match message {
            0 => self.header = !self.header,
            1 => Rc::make_mut(&mut self.small).reverse(),
            2 => Rc::make_mut(&mut self.order).reverse(),
            3 => self.large = Rc::new((0..100000).map(|i| Rc::new(i + 10)).collect()),
            4 => {
                Rc::make_mut(&mut self.small).reverse();
                Rc::make_mut(&mut self.order).reverse();
            }
            _ => {
                let items = Rc::make_mut(&mut self.large);
                assert_eq!(Rc::strong_count(&items[1]), 1);
                items[0] = Rc::new(message);
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut rows: Vec<_> = self
            .small
            .iter()
            .map(|&key| button(key.to_string()).key(key).on_click(cx.message(key)))
            .collect();
        if self.header {
            rows.push(label("status"));
        }
        rows.push(
            cx.list(self.order.len(), 52.0, |app, i, cx| {
                let key = app.order[i];
                let actions = app.large.clone();
                button(actions[key as usize - 3].to_string())
                    .key(key)
                    .on_click(cx.callback(move |()| *actions[key as usize - 3]))
            })
            .height(Length::Fixed(104.0))
            .key(0u64),
        );
        super::column().children(rows).into()
    }
}

fn sections() -> Driver<Sections> {
    let mut ui = Driver::new(Sections {
        header: false,
        small: Rc::new(vec![1, 2]),
        order: Rc::new((3..100003).collect()),
        large: Rc::new((3..100003).map(Rc::new).collect()),
    });
    ui.dispatch(Event::Resize(300, 250));
    ui
}

#[test]
fn projection_releases_the_vector_before_update() {
    let mut ui = sections();
    ui.layers.active_mut().elements.take_matches();
    let buffer = ui.component().large.as_ptr();
    ui.update(42);
    assert_eq!(buffer, ui.component().large.as_ptr());
    assert_eq!(ui.rows().nth(2).unwrap().text, "42");
    ui.update(3);
    assert_eq!(ui.rows().nth(2).unwrap().text, "10");
    ui.layers.active().elements.row(2).activate();
    assert_eq!(ui.messages.borrow_mut().pop_front(), Some(10));
    assert!(ui.layers.active_mut().elements.take_matches() <= 16);
}

#[test]
fn sibling_changes_preserve_identity_and_arrange_only_tracks() {
    let mut ui = sections();
    let last = ui.layers.active().elements.id(3);
    for (message, index) in [(0, 4), (1, 4), (0, 3)] {
        ui.layers.active_mut().elements.take_matches();
        ui.layers.active_mut().arranged = 0;
        ui.update(message);
        assert_eq!(ui.layers.active().elements.index(last), Some(index));
        assert_eq!(ui.layers.active().elements.id(index), last);
        assert!(ui.layers.active_mut().elements.take_matches() <= 9);
        assert!(
            ui.layers.active().arranged <= 9,
            "{}",
            ui.layers.active().arranged
        );
    }

    assert_eq!(ui.rows().next().unwrap().text, "2");
}

#[test]
fn reorder_reuses_storage_without_arranging_tracks() {
    let mut ui = sections();
    let first = ui.layers.active().elements.id(0);
    ui.layers.active_mut().arranged = 0;
    for i in 0..32 {
        ui.update(1);
        assert_eq!(ui.layers.active().elements.index(first), Some(1 - i % 2));
    }
    let order_buffer = ui.component().order.as_ptr();
    for _ in 0..8 {
        let process = ui.layers.active().elements.id(2);
        ui.update(2);
        assert_eq!(ui.component().order.as_ptr(), order_buffer);
        assert_eq!(ui.layers.active().elements.index(process), None);
        assert_eq!(
            ui.layers.active().elements.row(2).text(),
            ui.component().order[0].to_string()
        );
    }
    for _ in 0..8 {
        ui.update(4);
        assert_eq!(ui.component().order.as_ptr(), order_buffer);
    }
    assert_eq!(ui.layers.active().arranged, 0);
}

#[test]
fn flattened_positions_agree_with_key_order_across_empty_and_adjacent_columns() {
    let mut view = Declarations::default();
    let result = Rc::new(Cell::new(None));
    let action = Callback::new({
        let result = result.clone();
        move |key| result.set(Some(key))
    });
    let single = |key: u64| {
        let action = action.clone();
        button(key.to_string())
            .key(key)
            .on_click(Callback::new(move |()| action.call(key)))
    };
    for lengths in [[0, 0, 0], [2, 3, 0], [0, 2, 4], [1, 0, 1], [0, 0, 2]] {
        let mut rows = Vec::new();
        let mut key = 0;
        for (index, len) in lengths.into_iter().enumerate() {
            if index == 2 {
                rows.push(single(key));
                key += 1;
            }
            rows.push(
                super::column()
                    .children((key..key + len).map(single))
                    .into(),
            );
            key += len;
        }
        rows.push(single(key));
        view.update(
            Change::View(super::column().children(rows).into()),
            &(),
            (0, 0),
        );
        assert_eq!(view.len(), key as usize + 1);
        for i in 0..view.len() {
            assert_eq!(view.row(i).role, Role::Button);
            assert_eq!(view.row(i).text(), i.to_string());
            view.row(i).activate();
            assert_eq!(result.take(), Some(i as u64));
        }
    }
}

struct Column {
    declared: Cell<usize>,
    draft: Rc<String>,
    items: Rc<Vec<u64>>,
    formatted: Rc<Cell<usize>>,
    activated: Rc<Cell<usize>>,
}

#[derive(Clone)]
enum ColumnMessage {
    Edit(TextEdit),
    Select(u64),
}

impl Component for Column {
    type Message = ColumnMessage;

    fn update(&mut self, message: ColumnMessage, _: &mut Context<Self>) {
        match message {
            ColumnMessage::Edit(edit) => edit.apply(&mut self.draft),
            ColumnMessage::Select(key) => self.draft = Rc::new(key.to_string()),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let rows = vec![
            field(
                &self.draft,
                cx.callback(ColumnMessage::Edit),
                cx.message(ColumnMessage::Select(0)),
            ),
            cx.list(self.items.len(), 52.0, |app, i, cx| {
                app.formatted.set(app.formatted.get() + 1);
                let key = app.items[i];
                let activated = app.activated.clone();
                button(key.to_string())
                    .key(key)
                    .on_click(cx.callback(move |()| {
                        activated.set(activated.get() + 1);
                        ColumnMessage::Select(key)
                    }))
            })
            .height(Length::Fixed(52.0 * 11.0)),
        ];
        self.declared.set(self.declared.get() + rows.len());
        super::column().children(rows).into()
    }
}

fn column(count: usize) -> Driver<Column> {
    let mut ui = Driver::new(Column {
        items: Rc::new((1..count as u64).collect()),
        formatted: Rc::default(),
        activated: Rc::default(),
        draft: Rc::new(String::with_capacity(8192)),
        declared: Cell::new(0),
    });
    ui.dispatch(Event::Resize(480, 640));
    ui.dispatch(Event::Tab { reverse: false });
    ui.component().declared.set(0);
    ui.component().formatted.set(0);
    ui.layers.active_mut().arranged = 0;
    ui.layers.active_mut().elements.take_matches();
    ui
}

#[test]
fn typing_reuses_the_models_reserved_text_buffer() {
    let mut ui = column(1);
    let buffer = ui.component().draft.as_ptr();
    for _ in 0..8000 {
        ui.dispatch(Event::Text('x'));
        assert_eq!(ui.component().draft.as_ptr(), buffer);
    }
    let row = ui.rows().next().unwrap();
    assert_eq!(row.text.len(), 8000);
    assert_eq!(row.text.as_ptr(), buffer);
}

#[test]
fn redraw_after_every_edit_is_bounded_by_the_viewport() {
    for count in [100, 10_000, 100_000] {
        let mut ui = column(count);
        for _ in 0..32 {
            ui.dispatch(Event::Text('x'));
            ui.render(|frame| {
                assert_eq!(frame.rows().count(), 12);
                Ok::<_, ()>(true)
            })
            .unwrap();
        }
        let matches = ui.layers.active_mut().elements.take_matches();
        let model = ui.component();
        println!(
            "{count} rows, 32 edits with traversal: {} declarations, {} labels formatted, {} keys inspected, {} arranged",
            model.declared.get(),
            model.formatted.get(),
            matches,
            ui.layers.active().arranged
        );
        assert!(model.declared.get() <= 64);
        assert_eq!(model.formatted.get(), 32 * 11);
        assert_eq!(model.activated.get(), 0);
        assert!(matches <= 32 * 25);
        assert_eq!(ui.layers.active().arranged, 0);
    }
}

#[test]
fn work_per_edit_and_scroll() {
    let mut ui = column(10_000);
    for _ in 0..32 {
        ui.dispatch(Event::Text('x'));
    }
    assert_eq!(ui.component().draft.len(), 32);
    assert_eq!(ui.layers.active().arranged, 0);
    assert!(
        ui.component().declared.get() <= 64,
        "{} declarations",
        ui.component().declared.get()
    );
    assert_eq!(ui.component().formatted.get(), 32 * 11);
    let matches = ui.layers.active_mut().elements.take_matches();
    assert!(matches <= 32 * 25);
    println!(
        "32 edits: {} declarations, {} keys inspected, {} rows arranged",
        ui.component().declared.get(),
        matches,
        ui.layers.active().arranged
    );
    ui.component().declared.set(0);
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    for _ in 0..1000 {
        let before = ui.component().formatted.get();
        ui.dispatch(Event::Wheel(50, 90, 52));
        ui.render(|frame| {
            let visible = frame.rows().count();
            assert!(visible <= 14);
            assert!(frame.component().formatted.get() - before <= visible);
            Ok::<_, ()>(true)
        })
        .unwrap();
    }
    assert_eq!(ui.rows().nth(1).unwrap().text, "1001");
    assert_eq!(ui.component().declared.get(), 0);
    assert_eq!(ui.layers.active().arranged, 0);
    assert_eq!(ui.component().activated.get(), 0);
    assert_eq!(ui.layers.active_mut().elements.take_matches(), 1000 * 22);
    ui.dispatch(Event::Down(50, 90));
    ui.dispatch(Event::Up(50, 90));
    assert_eq!(ui.component().draft.as_str(), "1001");
    assert_eq!(ui.component().activated.get(), 1);
    assert!(ui.layers.active_mut().elements.take_matches() <= 25);
}
