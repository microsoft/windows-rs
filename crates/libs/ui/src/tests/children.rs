use super::*;
use time::at;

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
}

impl Component for Panel {
    type Message = PanelMessage;

    fn start(&mut self, cx: &mut Context<Self>) {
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

/// Maps a panel's messages into the board's: closing is the board's to handle.
fn map(id: u32) -> impl Fn(PanelMessage) -> BoardMessage {
    move |message| match message {
        PanelMessage::Close => BoardMessage::Remove(id),
        message => BoardMessage::Panel(id, message),
    }
}

impl Board {
    fn position(&self, id: u32) -> Option<usize> {
        self.panels.iter().position(|panel| panel.id == id)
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
            // A message from a removed panel is dropped.
            BoardMessage::Panel(id, message) => {
                if let Some(index) = self.position(id) {
                    self.panels[index].update(message, &mut cx.child(map(id)));
                }
            }
            BoardMessage::Remove(id) => {
                if let Some(index) = self.position(id) {
                    self.removed.push(self.panels.remove(index).name);
                }
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        // The state lookup only needs to hold while this view is current, so a position is
        // enough there.
        row()
            .children((0..self.panels.len()).map(|index| {
                let id = self.panels[index].id;
                let mut cx = cx.child(move |board: &Self| &board.panels[index], map(id));
                self.panels[index].view(&mut cx)
            }))
            .into()
    }
}

fn board() -> Ui<Board> {
    let panel = |id, name| Panel {
        id,
        name,
        clicks: 0,
        laps: Vec::new(),
        task: None,
    };
    let mut ui = new_ui(Board {
        panels: vec![panel(1, "A"), panel(2, "B")],
        removed: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.access(MAIN).unwrap();
    ui
}

fn names(ui: &mut Ui<Board>) -> Vec<String> {
    let (tree, _) = present(ui).unwrap();
    tree.nodes.iter().map(|node| node.name.clone()).collect()
}

fn invoke(ui: &mut Ui<Board>, name: &str) {
    let (tree, _) = present(ui).unwrap();
    let id = tree.nodes.iter().find(|node| node.name == name).unwrap().id;
    send(
        ui,
        Event::Action {
            id,
            action: Action::Click,
        },
    );
}

#[test]
fn children_deliver_mapped_messages_and_build_rows_from_their_own_state() {
    let mut ui = board();
    // Each child's task delivers to that child.
    ui.tick(at(10));
    ui.tick(at(20));
    let laps = |ui: &Ui<Board>| -> Vec<Vec<u64>> {
        ui.component()
            .panels
            .iter()
            .map(|p| p.laps.clone())
            .collect()
    };
    assert_eq!(laps(&ui), [vec![10], vec![20]]);

    // A list in a child builds its rows from that child.
    let shown = names(&mut ui);
    assert!(shown.iter().any(|name| name == "A lap 10"), "{shown:?}");
    assert!(shown.iter().any(|name| name == "B lap 20"), "{shown:?}");

    invoke(&mut ui, "Click B");
    let clicks: Vec<_> = ui.component().panels.iter().map(|p| p.clicks).collect();
    assert_eq!(clicks, [0, 1]);
}

#[test]
fn a_parent_acts_on_child_messages_and_removing_a_child_cancels_its_tasks() {
    let mut ui = board();
    ui.tick(at(20));
    ui.queue(BoardMessage::Panel(1, PanelMessage::Start(30)));
    ui.update();
    assert_eq!(ui.deadline(), Some(at(50)));

    invoke(&mut ui, "Close A");
    assert_eq!(ui.component().removed, ["A"]);
    // The remaining child has moved to index 0, and its messages still reach it.
    assert_eq!(ui.deadline(), None);
    invoke(&mut ui, "Click B");
    assert_eq!(ui.component().panels[0].clicks, 1);
    let shown = names(&mut ui);
    assert!(
        !shown.iter().any(|name| name.starts_with("A ")),
        "{shown:?}"
    );
    assert!(shown.iter().any(|name| name == "B lap 20"), "{shown:?}");
}

#[test]
fn a_task_pending_across_a_sibling_removal_reaches_its_child() {
    let mut ui = board();
    // Both panels' first tasks are pending when A is removed.
    invoke(&mut ui, "Close A");
    assert_eq!(ui.component().removed, ["A"]);
    ui.tick(at(20));
    let panels = &ui.component().panels;
    assert_eq!(panels.len(), 1);
    assert_eq!(panels[0].laps, [20]);
    // Messages for the removed panel, as a detached task or an earlier queued event could
    // deliver, are dropped.
    ui.queue(BoardMessage::Panel(1, PanelMessage::Click));
    ui.queue(BoardMessage::Remove(1));
    ui.update();
    let panels = &ui.component().panels;
    assert_eq!((panels.len(), panels[0].clicks), (1, 0));
    assert_eq!(ui.component().removed, ["A"]);
}
