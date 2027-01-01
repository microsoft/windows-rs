//! Multiple-window checks the public testing harness cannot express: titles, created size and
//! placement, window ids, close and session-end requests, input to a window that is not
//! active, caret blink, and pending activations. The rest are in `tests/behavior/windows.rs`.

use super::*;

#[test]
#[should_panic(expected = "declare the owner before its window")]
fn an_owner_must_precede_its_window() {
    fixed(|_| {
        windows([
            window(label("Inspector")).owner(1u32),
            window(label("Main")).key(1u32),
        ])
    });
}

#[test]
#[should_panic(expected = "an owned window cannot own another window")]
fn ownership_is_one_level_deep() {
    fixed(|_| {
        windows([
            window(label("Main")).key(1u32),
            window(label("Inspector")).key(2u32).owner(1u32),
            window(label("Nested")).owner(2u32),
        ])
    });
}

#[test]
#[should_panic(expected = "an owned window cannot set always_on_top")]
fn an_inspector_cannot_pin_its_owner() {
    fixed(|_| {
        windows([
            window(label("Main")).key(1u32),
            window(label("Inspector")).owner(1u32).always_on_top(true),
        ])
    });
}

#[test]
#[should_panic(expected = "cannot change a window's owner")]
fn a_retained_window_cannot_switch_owners() {
    let mut ui = fixed(|first| {
        windows([
            window(label("One")).key(1u32),
            window(label("Two")).key(2u32),
            window(label("Inspector"))
                .key(3u32)
                .owner(if first { 1u32 } else { 2u32 }),
        ])
    });
    ui.queue(false);
    ui.update();
    ui.prepare();
}

/// A main window and a set of document windows, each with a button and a text field.
#[derive(Default)]
struct App {
    documents: Vec<u64>,
    main: bool,
    log: Vec<(u64, &'static str)>,
    closes: Vec<u64>,
    exit_on_close: bool,
}

#[derive(Clone)]
enum Step {
    Open(u64),
    Close(u64),
    Click(u64),
    Focus(&'static str),
    Main(bool),
    Order(Vec<u64>),
    /// Opens a document, if any, then asks to activate each window in turn.
    Activate(Option<u64>, Vec<u64>),
}

impl Component for App {
    type Message = Step;

    fn update(&mut self, step: Step, cx: &mut Context<Self>) {
        match step {
            Step::Open(document) => self.documents.push(document),
            Step::Close(document) => {
                self.closes.push(document);
                self.documents.retain(|open| *open != document);
                if self.exit_on_close {
                    cx.exit();
                }
            }
            Step::Click(document) => self.log.push((document, "click")),
            Step::Focus(tag) => cx.focus(tag),
            Step::Main(main) => self.main = main,
            Step::Order(documents) => self.documents = documents,
            Step::Activate(open, keys) => {
                self.documents.extend(open);
                for key in keys {
                    cx.activate(key);
                }
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let main = self.main.then(|| {
            window(content(0, "main", cx))
                .key(0u64)
                .title("Main")
                .placement(PLACEMENT)
        });
        let documents = self.documents.iter().map(|&document| {
            let tag = if document == 1 { "one" } else { "other" };
            window(content(document, tag, cx))
                .key(document)
                .title(format!("Document {document}"))
                .size(200.0, 100.0)
                .on_close(cx.callback(move |_| Step::Close(document)))
        });
        windows(main.into_iter().chain(documents))
    }
}

fn content(document: u64, tag: &'static str, cx: &mut ViewContext<App>) -> Element {
    column()
        .child(
            button("Click")
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(40.0))
                .on_click(cx.message(Step::Click(document))),
        )
        .child(text_field("").id(tag).width(Length::Fixed(100.0)))
        .into()
}

const PLACEMENT: Placement = Placement {
    x: 10,
    y: 20,
    width: 640,
    height: 480,
    maximized: false,
};

fn app(documents: &[u64]) -> Ui<App> {
    let mut ui = new_ui(App {
        documents: documents.to_vec(),
        main: true,
        ..App::default()
    });
    for id in ui.windows().collect::<Vec<_>>() {
        ui.resize(id, Vector2::new(300.0, 300.0));
    }
    ui
}

/// Delivers a message as the host does, resolving a focus request it makes.
fn step(ui: &mut Ui<App>, step: Step) {
    ui.queue(step);
    ui.update();
    if let Some(effects) = ui.resolve_requests() {
        assert!(effects.calls.is_empty());
    }
    ui.prepare();
}

fn windows_of(ui: &Ui<App>) -> Vec<(WindowId, Option<&str>)> {
    ui.windows().map(|id| (id, ui.title(id))).collect()
}

fn present_in(ui: &mut Ui<App>, id: WindowId) {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    target
        .draw(|session| {
            Direct2D::draw(session, &device, &Images::default(), |surface| {
                ui.paint(id, surface);
            })
        })
        .unwrap();
    ui.submitted(id);
}

fn send_to(ui: &mut Ui<App>, id: WindowId, event: Event) {
    for call in ui.event(id, event).calls {
        call();
    }
    ui.update();
}

#[test]
fn windows_follow_the_declaration_by_key() {
    let mut ui = app(&[1]);
    let one = WindowId(1);
    assert_eq!(
        windows_of(&ui),
        [(MAIN, Some("Main")), (one, Some("Document 1"))]
    );
    assert_eq!(ui.window(MAIN).created, (None, Some(PLACEMENT)));
    assert_eq!(
        ui.window(one).created,
        (Some(Vector2::new(200.0, 100.0)), None)
    );

    // A new key creates a window; reordering keeps each window's identity.
    step(&mut ui, Step::Open(2));
    let two = WindowId(2);
    step(&mut ui, Step::Order(vec![2, 1]));
    assert_eq!(
        windows_of(&ui),
        [
            (MAIN, Some("Main")),
            (two, Some("Document 2")),
            (one, Some("Document 1"))
        ]
    );

    // A window declared again after it was removed is a new window.
    step(&mut ui, Step::Order(vec![2]));
    assert_eq!(windows_of(&ui)[1..], [(two, Some("Document 2"))]);
    step(&mut ui, Step::Open(1));
    assert_eq!(windows_of(&ui)[2], (WindowId(3), Some("Document 1")));
}

#[test]
fn input_and_close_requests_belong_to_their_window() {
    let mut ui = app(&[1, 2]);
    let (one, two) = (WindowId(1), WindowId(2));
    present_in(&mut ui, one);
    present_in(&mut ui, two);

    // A window hit-tests its own submitted frame.
    send_to(&mut ui, two, down(Vector2::new(50.0, 20.0)));
    send_to(&mut ui, two, Event::PointerUp(Vector2::new(50.0, 20.0)));
    assert_eq!(ui.component().log, [(2, "click")]);
    assert!(ui.window(two).input.focused().is_some());
    assert_eq!(ui.window(one).input.focused(), None);

    // Closing a window is a request handled by the component, which removes the window.
    ui.on_close(one).unwrap().call(PLACEMENT);
    ui.update();
    ui.prepare();
    assert_eq!(ui.component().closes, [1]);
    assert_eq!(ui.windows().collect::<Vec<_>>(), [MAIN, two]);
    assert!(ui.on_close(MAIN).is_none());
    assert!(!ui.exiting());
}

#[test]
fn input_before_the_next_frame_finds_its_window_after_the_view_changes() {
    let (one, two) = (WindowId(1), WindowId(2));

    // A removed window's remaining native events are ignored.
    let mut ui = app(&[1, 2]);
    ui.queue(Step::Order(vec![1]));
    ui.update();
    send_to(&mut ui, two, Event::FocusOut);
    assert_eq!(ui.windows().collect::<Vec<_>>(), [MAIN, one]);

    // Reordered windows keep their own input.
    let mut ui = app(&[1, 2]);
    ui.queue(Step::Order(vec![2, 1]));
    ui.update();
    send_to(&mut ui, one, Event::FocusIn);
    assert!(ui.window(one).input.window_focused);
    assert!(!ui.window(two).input.window_focused);
}

#[test]
fn close_requests_follow_the_view_before_the_next_frame() {
    let two = WindowId(2);

    // A close for a window the model has removed is not delivered.
    let mut ui = app(&[1, 2]);
    ui.queue(Step::Order(vec![1]));
    ui.update();
    assert!(ui.on_close(two).is_none());
    let mut ui = app(&[1, 2]);
    ui.queue(Step::Order(vec![1]));
    ui.update();
    assert!(!ui.declares(two));

    // Session end asks only the windows the view still declares.
    let mut ui = app(&[1, 2]);
    ui.queue(Step::Order(vec![2]));
    ui.update();
    assert_eq!(ui.end_session(|_| Some(PLACEMENT)).unwrap().closes, [2]);

    // A newly declared window's handler receives its close. Document 2 is window 1 here.
    let mut ui = app(&[2]);
    ui.queue(Step::Order(vec![2, 1]));
    ui.update();
    ui.on_close(two).unwrap().call(PLACEMENT);
    ui.update();
    assert_eq!(ui.component().closes, [1]);
}

#[test]
fn the_caret_blinks_only_in_the_focused_window() {
    let mut ui = app(&[1]);
    let one = WindowId(1);
    ui.set_caret_blink(Some(Duration::from_millis(500)), None);
    step(&mut ui, Step::Focus("main"));
    step(&mut ui, Step::Focus("one"));
    assert!(ui.window(one).input.focused().is_some());
    send_to(&mut ui, MAIN, Event::FocusIn);
    ui.tick(base());
    // Only the main window has system focus, and its field shows a caret.
    let deadline = ui.deadline().unwrap();
    assert_eq!(deadline, base() + Duration::from_millis(500));

    send_to(&mut ui, MAIN, Event::FocusOut);
    ui.tick(base() + Duration::from_millis(100));
    assert_eq!(ui.deadline(), None);

    // A window created later blinks at the same rate.
    step(&mut ui, Step::Open(2));
    let two = WindowId(2);
    ui.resize(two, Vector2::new(300.0, 300.0));
    step(&mut ui, Step::Focus("other"));
    send_to(&mut ui, two, Event::FocusIn);
    ui.tick(base() + Duration::from_millis(200));
    assert_eq!(ui.deadline(), Some(base() + Duration::from_millis(700)));
}

#[test]
fn declaring_no_windows_ends_the_app() {
    let mut ui = app(&[1]);
    step(&mut ui, Step::Main(false));
    assert!(!ui.exiting());
    ui.on_close(WindowId(1)).unwrap().call(PLACEMENT);
    ui.update();
    ui.prepare();
    assert_eq!(ui.windows().count(), 0);
    assert!(ui.exiting());
}

#[test]
fn session_end_delivers_every_request_after_one_exits() {
    let mut ui = app(&[1, 2]);
    ui.component_mut().exit_on_close = true;
    // Window 2 has no native window yet, so it has no placement and no request.
    let ended = ui
        .end_session(|id| (id != WindowId(2)).then_some(PLACEMENT))
        .unwrap();
    assert_eq!(ended.closes, [1]);
    assert!(ui.exiting());
    assert!(ui.end_session(|_| Some(PLACEMENT)).is_none());

    let mut ui = app(&[1, 2]);
    ui.component_mut().exit_on_close = true;
    assert_eq!(ui.end_session(|_| Some(PLACEMENT)).unwrap().closes, [1, 2]);
}

#[test]
fn activation_requests_find_the_declared_window_once() {
    let mut ui = app(&[1]);
    let one = ui.window_with_key(Key(1)).unwrap();
    step(&mut ui, Step::Activate(None, vec![1]));
    // A pending request keeps the host running frames until one applies it.
    assert!(ui.busy());
    assert_eq!(ui.take_activation(), Some(one));
    assert!(!ui.busy());
    assert_eq!(ui.take_activation(), None);

    // A key the view no longer declares is dropped.
    step(&mut ui, Step::Activate(Some(2), vec![2]));
    step(&mut ui, Step::Close(2));
    assert_eq!(ui.take_activation(), None);

    // Nothing is activated once the app exits.
    step(&mut ui, Step::Activate(None, vec![1]));
    ui.exit();
    assert_eq!(ui.take_activation(), None);
}
