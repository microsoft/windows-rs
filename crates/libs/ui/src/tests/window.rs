use super::*;

#[derive(Default)]
struct App {
    window: bool,
    title: String,
    exit_on_close: bool,
    closes: Vec<Placement>,
    log: Vec<&'static str>,
    nested: bool,
    task: Option<Task>,
    ran: Rc<Cell<bool>>,
    guard: Option<Dropped>,
}

#[derive(Clone)]
enum Step {
    Close(Placement),
    Note(&'static str),
    Title(String),
    Window(bool),
}

impl Component for App {
    type Message = Step;

    fn start(&mut self, cx: &mut Context<Self>) {
        let timer = cx.timer(Duration::from_secs(1));
        let ran = self.ran.clone();
        self.task = Some(cx.spawn(async move {
            timer.await;
            ran.set(true);
            Step::Note("timer")
        }));
    }

    fn update(&mut self, step: Step, cx: &mut Context<Self>) {
        match step {
            Step::Close(placement) => {
                self.closes.push(placement);
                if self.exit_on_close {
                    cx.focus("note");
                    cx.exit();
                }
            }
            Step::Note(note) => self.log.push(note),
            Step::Title(title) => self.title = title,
            Step::Window(window) => self.window = window,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut content = column().child(
            button("Note")
                .id("note")
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(40.0))
                .on_click(cx.message(Step::Note("click"))),
        );
        if self.nested {
            content = content.child(window(label("inner")));
        }
        if !self.window {
            return content.into();
        }
        let window = window(content).on_close(cx.callback(Step::Close));
        if self.title.is_empty() {
            window.into()
        } else {
            window.title(self.title.clone()).into()
        }
    }
}

fn app(app: App) -> Ui<App> {
    let mut ui = new_ui(app);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.prepare();
    ui
}

const PLACEMENT: Placement = Placement {
    x: 10,
    y: 20,
    width: 640,
    height: 480,
    maximized: true,
};

#[test]
fn windows_declare_their_title_and_close_requests() {
    let mut ui = app(App {
        window: true,
        title: "Notes".into(),
        ..App::default()
    });
    assert_eq!(ui.title(MAIN), Some("Notes"));
    ui.queue(Step::Title(String::new()));
    ui.update();
    ui.prepare();
    assert_eq!(ui.title(MAIN), None);
    ui.queue(Step::Title("Notes".into()));
    ui.queue(Step::Window(false));
    ui.update();
    ui.prepare();
    assert_eq!(ui.title(MAIN), None);
    assert!(ui.on_close(MAIN).is_none());
    ui.queue(Step::Window(true));
    ui.update();
    ui.prepare();

    // A close request is a message; the window stays and keeps handling input and tasks.
    ui.on_close(MAIN).unwrap().call(PLACEMENT);
    ui.update();
    assert_eq!(ui.component().closes, [PLACEMENT]);
    assert!(!ui.exiting());
    present(&mut ui);
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    ui.tick(base() + Duration::from_secs(2));
    assert_eq!(ui.component().log, ["click", "timer"]);

    // A view whose root is not a window has neither.
    let mut ui = app(App::default());
    assert_eq!(ui.title(MAIN), None);
    assert!(ui.on_close(MAIN).is_none());
}

#[test]
fn exiting_drops_later_messages_input_and_tasks() {
    let mut ui = app(App {
        window: true,
        exit_on_close: true,
        ..App::default()
    });
    ui.on_close(MAIN).unwrap().call(PLACEMENT);
    ui.queue(Step::Note("queued"));
    ui.update();
    assert!(ui.exiting());
    assert_eq!(ui.component().closes, [PLACEMENT]);

    present(&mut ui);
    assert!(
        ui.event(MAIN, down(Vector2::new(50.0, 20.0)))
            .capture
            .is_none()
    );
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    ui.tick(base() + Duration::from_secs(2));
    assert!(!ui.component().ran.get());
    assert!(ui.component().log.is_empty(), "{:?}", ui.component().log);
    assert!(ui.on_close(MAIN).is_none());
    assert!(ui.resolve_requests().is_none());
}

#[test]
#[should_panic(expected = "a window must be the root of a view")]
fn windows_inside_a_view_are_rejected() {
    app(App {
        nested: true,
        ..App::default()
    });
}

struct Dropped(Rc<Cell<bool>>);

impl Drop for Dropped {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

#[test]
fn ending_returns_the_component_and_stops_the_ui() {
    let dropped = Rc::new(Cell::new(false));
    let mut ui = app(App {
        window: true,
        ..App::default()
    });
    ui.component_mut().guard = Some(Dropped(dropped.clone()));
    let component = ui.end();
    assert!(ui.exiting());
    assert!(!dropped.get());
    drop(component);
    assert!(dropped.get());
    assert!(ui.end().is_none());

    // The ended UI does nothing further, rather than reaching for the component.
    ui.queue(Step::Note("late"));
    ui.update();
    ui.resize(MAIN, Vector2::new(200.0, 200.0));
    present(&mut ui);
    send(&mut ui, down(Vector2::new(50.0, 20.0)));
    ui.tick(base() + Duration::from_secs(2));
}
