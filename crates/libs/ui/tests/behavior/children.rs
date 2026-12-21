use super::*;

/// Two instances of one child component, each with a task and a list built from its own state.
struct Board {
    panels: Vec<Panel>,
    removed: Vec<&'static str>,
}

struct Panel {
    /// Routes the panel's messages, since its position changes when a sibling is removed.
    id: u32,
    name: &'static str,
    clicks: u32,
    laps: Vec<u64>,
    task: Option<Task>,
}

#[derive(Clone)]
enum PanelMessage {
    Click,
    /// Starts a task that delivers a lap after the given milliseconds.
    Start(u64),
    Lap(u64),
    /// Asks the parent to remove the panel.
    Close,
}

enum BoardMessage {
    Panel(u32, PanelMessage),
    Remove(u32),
    Add(Panel),
}

impl Component for Panel {
    type Message = PanelMessage;

    fn start(&mut self, cx: &mut Context<Self>) {
        assert!(self.task.is_none(), "child already started");
        let first = if self.name == "A" { 10 } else { 20 };
        self.update(PanelMessage::Start(first), cx);
    }

    fn update(&mut self, message: PanelMessage, cx: &mut Context<Self>) {
        match message {
            PanelMessage::Click => self.clicks += 1,
            PanelMessage::Start(ms) => {
                let timer = cx.timer(Duration::from_millis(ms));
                self.task = Some(cx.spawn(async move {
                    timer.await;
                    PanelMessage::Lap(ms)
                }));
            }
            PanelMessage::Lap(ms) => self.laps.push(ms),
            // Only the parent acts on this message.
            PanelMessage::Close => unreachable!(),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let name = self.name;
        column()
            .key(self.id)
            .width(Length::Fixed(140.0))
            .child(button(format!("Click {name}")).on_click(cx.message(PanelMessage::Click)))
            .child(button(format!("Close {name}")).on_click(cx.message(PanelMessage::Close)))
            .child(
                cx.list(self.laps.len(), 20.0, |panel: &Self, index, _| {
                    label(format!("{} lap {}", panel.name, panel.laps[index])).into()
                })
                .height(Length::Fixed(60.0)),
            )
            .into()
    }
}

fn map(id: u32) -> impl Fn(PanelMessage) -> BoardMessage {
    move |message| match message {
        PanelMessage::Close => BoardMessage::Remove(id),
        message => BoardMessage::Panel(id, message),
    }
}

impl Component for Board {
    type Message = BoardMessage;

    fn start(&mut self, cx: &mut Context<Self>) {
        for panel in &mut self.panels {
            panel.start(&mut cx.child(map(panel.id)));
        }
    }

    fn update(&mut self, message: BoardMessage, cx: &mut Context<Self>) {
        match message {
            BoardMessage::Add(mut panel) => {
                panel.start(&mut cx.child(map(panel.id)));
                self.panels.push(panel);
            }
            BoardMessage::Panel(id, message) => {
                if let Some(panel) = self.panels.iter_mut().find(|panel| panel.id == id) {
                    panel.update(message, &mut cx.child(map(id)));
                }
            }
            BoardMessage::Remove(id) => {
                if let Some(index) = self.panels.iter().position(|panel| panel.id == id) {
                    self.removed.push(self.panels.remove(index).name);
                }
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        row()
            .children(self.panels.iter().enumerate().map(|(index, panel)| {
                let mut cx = cx.child(move |board| &board.panels[index], map(panel.id));
                panel.view(&mut cx)
            }))
            .into()
    }
}

fn board() -> Harness<Board> {
    let panel = |id, name| Panel {
        id,
        name,
        clicks: 0,
        laps: Vec::new(),
        task: None,
    };
    Harness::new(Board {
        panels: vec![panel(1, "A"), panel(2, "B")],
        removed: Vec::new(),
    })
    .size(300.0, 300.0)
}

fn laps(harness: &Harness<Board>) -> Vec<Vec<u64>> {
    let board = harness.component();
    board.panels.iter().map(|p| p.laps.clone()).collect()
}

#[test]
fn a_child_added_after_startup_starts_once_and_keeps_its_route() {
    let mut ui = board();
    ui.advance(Duration::from_millis(5));
    ui.send(BoardMessage::Add(Panel {
        id: 3,
        name: "C",
        clicks: 0,
        laps: Vec::new(),
        task: None,
    }));
    ui.send(BoardMessage::Remove(1));
    ui.advance(Duration::from_millis(15));
    assert_eq!(laps(&ui), [vec![20], vec![]]);
    ui.advance(Duration::from_millis(5));
    assert_eq!(laps(&ui), [vec![20], vec![20]]);
}

#[test]
fn children_deliver_mapped_messages_and_build_rows_from_their_own_state() {
    let mut harness = board();
    // Each child's task delivers to that child.
    harness.advance(Duration::from_millis(10));
    assert_eq!(laps(&harness), [vec![10], vec![]]);
    harness.advance(Duration::from_millis(10));
    assert_eq!(laps(&harness), [vec![10], vec![20]]);

    // A list in a child builds its rows from that child.
    harness.find(Query::name("A lap 10"));
    harness.find(Query::name("B lap 20"));

    harness.invoke(Query::name("Click B"));
    let clicks: Vec<_> = (harness.component().panels.iter())
        .map(|p| p.clicks)
        .collect();
    assert_eq!(clicks, [0, 1]);
}

#[test]
fn removing_a_pressed_child_does_not_click_its_successor() {
    let mut ui = board();
    let a = ui.find(Query::name("Click A"));
    let b = ui.find(Query::name("Click B"));
    let point = Vector2::new(a.bounds().left + 10.0, a.bounds().top + 10.0);
    ui.pointer(Pointer::Down(point, 1));
    ui.send(BoardMessage::Remove(1));
    ui.pointer(Pointer::Up(point));
    assert_eq!(ui.component().panels[0].clicks, 0);
    assert!(ui.try_find(&a).is_none());
    ui.click(&b);
    assert_eq!(ui.component().panels[0].clicks, 1);
}

#[test]
fn a_parent_acts_on_child_messages() {
    let mut harness = board();
    harness.advance(Duration::from_millis(20));
    harness.send(BoardMessage::Panel(1, PanelMessage::Start(30)));
    harness.advance(Duration::from_millis(29));
    assert_eq!(laps(&harness), [vec![10], vec![20]]);
    harness.advance(Duration::from_millis(1));
    assert_eq!(laps(&harness), [vec![10, 30], vec![20]]);

    harness.invoke(Query::name("Close A"));
    assert_eq!(harness.component().removed, ["A"]);
    // The remaining child has moved to index 0, and its messages still reach it.
    harness.invoke(Query::name("Click B"));
    assert_eq!(harness.component().panels[0].clicks, 1);
    let any = Query::matching("any element", |_| true);
    let names: Vec<_> = (harness.find_all(&any).iter())
        .map(|element| element.name().to_string())
        .collect();
    assert!(
        !names.iter().any(|name| name.starts_with("A ")),
        "{names:?}"
    );
    harness.find(Query::name("B lap 20"));
}

#[test]
fn a_task_pending_across_a_sibling_removal_reaches_its_child() {
    let mut harness = board();
    // Both panels' first tasks are pending when A is removed.
    harness.invoke(Query::name("Close A"));
    assert_eq!(harness.component().removed, ["A"]);
    harness.advance(Duration::from_millis(20));
    assert_eq!(laps(&harness), [vec![20]]);
    // Messages for the removed panel, as a detached task or an earlier queued event could
    // deliver, are dropped.
    harness.send(BoardMessage::Panel(1, PanelMessage::Click));
    harness.send(BoardMessage::Remove(1));
    let board = harness.component();
    assert_eq!((board.panels.len(), board.panels[0].clicks), (1, 0));
    assert_eq!(board.removed, ["A"]);
}
