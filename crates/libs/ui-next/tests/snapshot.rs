use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use windows_ui_next::{Event::*, *};

struct Processes {
    order: Rc<Vec<u64>>,
    sample: Rc<HashMap<u64, u32>>,
    formatted: Rc<Cell<usize>>,
    generation: usize,
    selected: Option<(u64, u32, usize)>,
    enabled: bool,
}

#[derive(Clone)]
enum Message {
    Order(Rc<Vec<u64>>),
    Sample(Rc<HashMap<u64, u32>>),
    Select(u64, u32, usize),
    Refresh,
    Enable(bool),
}

impl Component for Processes {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Sample(snapshot) => self.sample = snapshot,
            Message::Order(order) => self.order = order,
            Message::Select(key, pid, generation) => self.selected = Some((key, pid, generation)),
            Message::Refresh => self.generation += 1,
            Message::Enable(enabled) => self.enabled = enabled,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .children([
                heading("Processes").key(0u64),
                cx.list(self.order.len(), 52.0, |app, i, cx| {
                    let key = app.order[i];
                    let pid = app.sample[&key];
                    app.formatted.set(app.formatted.get() + 1);
                    button(format!("{pid}:{}", app.generation))
                        .key(key)
                        .on_click(cx.message(Message::Select(key, pid, app.generation)))
                })
                .height(Length::Fixed(156.0))
                .enabled(self.enabled),
                button("Refresh")
                    .key(1u64)
                    .on_click(cx.message(Message::Refresh)),
            ])
            .into()
    }
}

fn processes(size: u32) -> Driver<Processes> {
    let mut ui = Driver::new(Processes {
        order: Rc::new((2..u64::from(size) + 2).collect()),
        sample: Rc::new((0..size).map(|pid| (u64::from(pid) + 2, pid)).collect()),
        formatted: Rc::default(),
        generation: 0,
        selected: None,
        enabled: true,
    });
    ui.dispatch(Resize(480, 300));
    ui
}

#[test]
fn selection_tracks_instance_and_resolves_current_action_within_the_viewport() {
    let mut ui = processes(100_000);
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.component().formatted.set(0);
    ui.dispatch(Wheel(50, 90, 52 * 49999));
    ui.render(|frame| {
        let rows = frame.rows().collect::<Vec<_>>();
        assert_eq!(rows.iter().find(|r| r.top == 134).unwrap().text, "50000:0");
        assert_eq!(frame.component().formatted.get(), 3);
        Ok::<_, ()>(true)
    })
    .unwrap();
    ui.component().formatted.set(0);
    ui.dispatch(Down(50, 140));
    let mut next = ui.component().order.clone();
    Rc::make_mut(&mut next).remove(0);
    ui.update(Message::Order(next));
    ui.update(Message::Refresh);
    ui.render(|_| Ok::<_, ()>(false)).unwrap();
    ui.dispatch(Up(50, 140));
    assert_eq!(ui.component().selected, Some((50002, 50000, 1)));
    assert_eq!(ui.component().formatted.get(), 3 * 3);
    let row = ui.rows().find(|r| r.focused).unwrap();
    assert_eq!((row.top, row.text), (82, "50000:1"));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Down(50, 90));
    let mut sample = ui.component().sample.clone();
    Rc::make_mut(&mut sample).insert(300000, 50000);
    ui.update(Message::Sample(sample));
    let mut next = ui.component().order.clone();
    Rc::make_mut(&mut next)[49999] = 300000;
    ui.update(Message::Order(next));
    ui.update(Message::Refresh);
    ui.dispatch(Up(50, 90));
    assert_eq!(ui.component().selected, Some((50002, 50000, 1)));
    assert!(!ui.rows().any(|r| r.focused || r.pressed));
}

#[test]
fn new_values_with_unchanged_keys_replace_text_and_action() {
    let mut ui = processes(1);
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Down(50, 90));
    ui.update(Message::Sample(Rc::new(HashMap::from([(2, 900)]))));
    let row = ui.rows().nth(1).unwrap();
    assert_eq!(row.text, "900:0");
    assert!(row.pressed);
    ui.dispatch(Up(50, 90));
    assert_eq!(ui.component().selected, Some((2, 900, 0)));
}

#[test]
fn unchanged_snapshot_does_not_freeze_permissions_or_projections() {
    let mut ui = processes(2);
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Down(50, 90));
    ui.update(Message::Enable(false));
    ui.update(Message::Enable(true));
    ui.dispatch(Up(50, 90));
    assert_eq!(ui.component().selected, None);
    ui.dispatch(Tab { reverse: false });
    ui.update(Message::Refresh);
    ui.dispatch(Enter);
    assert_eq!(ui.component().selected, Some((2, 0, 1)));
    assert_eq!(ui.rows().nth(1).unwrap().text, "0:1");
    ui.update(Message::Order(Rc::default()));
    ui.dispatch(Tab { reverse: true });
    assert_eq!(ui.rows().find(|r| r.focused).unwrap().text, "Refresh");
}

#[test]
#[should_panic(expected = "duplicate sibling key")]
fn duplicate_instance_keys_are_rejected_when_they_enter_the_viewport() {
    let mut ui = processes(1000);
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    let mut next = ui.component().order.clone();
    Rc::make_mut(&mut next).push(1001);
    ui.update(Message::Order(next));
    ui.dispatch(Wheel(50, 90, i32::MAX));
}
