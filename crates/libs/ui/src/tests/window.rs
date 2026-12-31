//! Window checks the public testing harness cannot express: titles, size limits and frame, close
//! requests, exiting, and ending the UI. The rest are in `tests/behavior/window.rs`.

use super::*;

#[derive(Default)]
struct App {
    window: bool,
    title: String,
    exit_on_close: bool,
    closes: Vec<Placement>,
    log: Vec<&'static str>,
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
        let content = column().child(
            button("Note")
                .id("note")
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(40.0))
                .access_key('N')
                .on_click(cx.message(Step::Note("click"))),
        );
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

/// A window whose declaration the messages replace.
struct Styled(fn(Window) -> Window);

impl Component for Styled {
    type Message = fn(Window) -> Window;

    fn update(&mut self, style: Self::Message, _: &mut Context<Self>) {
        self.0 = style;
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        (self.0)(window(label("content"))).into()
    }
}

#[test]
fn windows_declare_their_size_limits_and_frame() {
    let mut ui = new_ui(Styled(|window| window));
    ui.prepare();
    assert_eq!(ui.window_style(MAIN), Some(WindowStyle::default()));

    ui.queue(|window| {
        window
            .min_width(440.0)
            .min_height(340.0)
            .max_height(340.0)
            .minimizable(false)
            .always_on_top(true)
    });
    ui.update();
    ui.prepare();
    let style = ui.window_style(MAIN).unwrap();
    assert_eq!(style.min, Vector2::new(440.0, 340.0));
    assert_eq!(style.max, Vector2::new(f32::INFINITY, 340.0));
    assert!(!style.minimizable && style.always_on_top);

    ui.queue(|window| window.maximizable(false));
    ui.update();
    ui.prepare();
    let style = ui.window_style(MAIN).unwrap();
    assert!(style.minimizable && !style.maximizable && style.resizable);

    ui.queue(|window| window.resizable(false).min_width(320.0));
    ui.update();
    ui.prepare();
    let style = ui.window_style(MAIN).unwrap();
    assert!(!style.resizable && style.maximizable && style.minimizable);
    assert_eq!(style.min.x, 320.0);
    assert_eq!(style.max.x, f32::INFINITY);

    // Invalid numbers are data: no minimum, and no limit for a NaN maximum.
    ui.queue(|window| {
        window
            .min_width(f32::NAN)
            .min_height(-5.0)
            .max_width(f32::NAN)
            .max_height(-5.0)
    });
    ui.update();
    ui.prepare();
    let style = ui.window_style(MAIN).unwrap();
    assert_eq!(style.min, Vector2::zero());
    assert_eq!(style.max, Vector2::new(f32::INFINITY, 0.0));
    assert!(style.minimizable && style.maximizable && style.resizable && !style.always_on_top);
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
fn exiting_skips_tasks_woken_and_spawned_by_the_closing_update() {
    #[derive(Default)]
    struct Closing {
        tasks: Vec<Task>,
        waker: Rc<Cell<Option<Waker>>>,
        polls: Rc<Cell<usize>>,
    }

    impl Component for Closing {
        type Message = ();

        fn start(&mut self, cx: &mut Context<Self>) {
            let waker = self.waker.clone();
            let polls = self.polls.clone();
            self.tasks.push(cx.spawn(std::future::poll_fn(move |cx| {
                polls.set(polls.get() + 1);
                waker.set(Some(cx.waker().clone()));
                std::task::Poll::Pending
            })));
        }

        fn update(&mut self, (): (), cx: &mut Context<Self>) {
            self.waker.take().unwrap().wake();
            let polls = self.polls.clone();
            self.tasks.push(cx.spawn(async move {
                polls.set(polls.get() + 1);
            }));
            cx.exit();
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            window(label("Closing"))
                .on_close(cx.callback(|_| ()))
                .into()
        }
    }

    let mut ui = new_ui(Closing::default());
    assert_eq!(ui.component().polls.get(), 1);
    ui.on_close(MAIN).unwrap().call(PLACEMENT);
    ui.update();
    assert!(ui.exiting());
    assert_eq!(ui.component().polls.get(), 1);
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
    // An ended UI keeps painting its last tree, key tips included.
    send(&mut ui, Event::FocusIn);
    send(&mut ui, Event::Alt(true));
    send(&mut ui, Event::Alt(false));
    assert!(ui.window_mut(MAIN).input.access_mode);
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
