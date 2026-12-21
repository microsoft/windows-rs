//! Child checks that read the next timer deadline, which the public testing harness does not
//! expose. The rest are in `tests/behavior/children.rs`.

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

/// The harness cannot read the next deadline, and a removed child's messages are dropped by the
/// parent anyway, so only the deadline shows that removing a child cancels its tasks.
#[test]
fn removing_a_child_cancels_its_tasks() {
    let mut ui = board();
    ui.tick(at(20));
    ui.queue(BoardMessage::Panel(1, PanelMessage::Start(30)));
    ui.update();
    assert_eq!(ui.deadline(), Some(at(50)));

    invoke(&mut ui, "Close A");
    assert_eq!(ui.component().removed, ["A"]);
    assert_eq!(ui.deadline(), None);
}
