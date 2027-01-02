//! The internal driver: ordering of input, calls, frames, IME, pointer capture, and file dialogs
//! against a fake platform that logs each request.

use super::*;
use crate::driver::Input;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak};
use std::task::Poll;

type Log = Rc<RefCell<Vec<String>>>;
type Hooks = Rc<RefCell<Vec<Box<dyn FnOnce()>>>>;
type Probes = Rc<Shell<Probe, Fake>>;

enum Call {
    Log(String),
    AssociateIme(WindowId),
}

/// A platform that logs what it is asked to do, with input to deliver when given calls are made.
struct Fake {
    log: Log,
    calls: Vec<Call>,
    /// Input delivered while making the first call with the given log line.
    reentry: VecDeque<(String, WindowId, Input)>,
    destroyed: Rc<Cell<Option<WindowId>>>,
    offscreen: Offscreen,
    surfaces: Vec<WindowId>,
    titles: Vec<(WindowId, String)>,
    dark: bool,
    active: Option<WindowId>,
    /// Owners with a file dialog open.
    open: Vec<WindowId>,
    /// The client size in device pixels and scale that `refresh` reads.
    pixels: Vector2,
    scale: f32,
    /// How many frames to lose to device loss before presenting.
    lose: usize,
    blocked: Option<WindowId>,
    /// The caret blink interval and whether animation is on, which `motion` reports.
    blink: Option<Duration>,
    animate: bool,
    /// How far the clock is past `base()`.
    elapsed: Duration,
    /// What the IME and pointer were last given, per window, and the last deadline, so the log
    /// records changes rather than every sync.
    ime: HashMap<WindowId, TextInput>,
    cursors: Vec<(WindowId, Option<Cursor>)>,
    deadline: Option<Instant>,
    /// The windows that have the native frame for title bar content.
    framed: Vec<WindowId>,
    caption_top: f32,
}

impl Fake {
    fn new(log: &Log) -> Self {
        Self {
            log: Rc::clone(log),
            calls: Vec::new(),
            reentry: VecDeque::new(),
            destroyed: Rc::default(),
            offscreen: Offscreen::new().unwrap(),
            surfaces: Vec::new(),
            titles: Vec::new(),
            dark: false,
            active: None,
            open: Vec::new(),
            pixels: Vector2::new(200.0, 100.0),
            scale: 1.0,
            lose: 0,
            blocked: None,
            blink: None,
            animate: false,
            elapsed: Duration::ZERO,
            ime: HashMap::new(),
            cursors: Vec::new(),
            deadline: None,
            framed: Vec::new(),
            caption_top: 8.0,
        }
    }

    fn queue(&mut self, call: String) {
        self.calls.push(Call::Log(call));
    }
}

impl Platform for Fake {
    type Call = Call;

    fn perform<C: Component>(shell: &Rc<Shell<C, Self>>, call: Call) {
        // Calls are made with the driver free, even during an update.
        assert!(!shell.busy());
        let call = match call {
            Call::Log(line) => line,
            Call::AssociateIme(id) => return shell.discard_composition(id),
        };
        let reentry = {
            let mut driver = shell.driver.borrow_mut();
            let fake = &mut driver.platform;
            fake.log.borrow_mut().push(call.clone());
            let position = fake.reentry.iter().position(|(line, ..)| *line == call);
            position.map(|position| fake.reentry.remove(position).unwrap())
        };
        if let Some((_, id, input)) = reentry {
            if matches!(input, Input::Destroyed) {
                shell.driver.borrow().platform.destroyed.set(Some(id));
                shell.destroyed(id);
            } else {
                shell.deliver(id, input);
            }
        }
    }

    fn take_calls(&mut self) -> Vec<Call> {
        std::mem::take(&mut self.calls)
    }

    fn now(&self) -> Instant {
        base() + self.elapsed
    }

    fn set_deadline(&mut self, deadline: Option<Instant>) {
        if self.deadline != deadline {
            self.deadline = deadline;
            let line = deadline.map_or("deadline none".to_string(), |deadline| {
                format!("deadline {}", (deadline - base()).as_millis())
            });
            self.log.borrow_mut().push(line);
        }
    }

    fn appearance(&self) -> (bool, Option<theme::SystemColors>) {
        (false, None)
    }

    fn motion(&self) -> (Option<Duration>, Option<Duration>, bool) {
        (self.blink, None, self.animate)
    }

    fn create(&mut self, id: WindowId, spec: WindowSpec) {
        self.set_style(id, spec.style);
        self.queue(format!("create {}", id.0));
    }

    fn refresh(&mut self, id: WindowId) -> (Vector2, f32) {
        assert!(self.live(id));
        (self.pixels, self.scale)
    }

    fn show(&mut self, id: WindowId, _: bool) {
        self.queue(format!("show {}", id.0));
    }

    fn live(&self, id: WindowId) -> bool {
        self.destroyed.get() != Some(id)
    }

    fn destroy(&mut self, id: WindowId) {
        let action = if self.live(id) { "destroy" } else { "forget" };
        self.queue(format!("{action} {}", id.0));
    }

    fn caption(&self, id: WindowId) -> Caption {
        assert!(self.framed.contains(&id));
        let shown = self.log.borrow().contains(&format!("show {}", id.0));
        Caption {
            top: self.caption_top,
            bottom: 30.0,
            width: if shown { 100.0 } else { 80.0 },
        }
    }

    fn set_title(&mut self, id: WindowId, title: &str) {
        if self.titles.iter().any(|(w, t)| *w == id && t == title) {
            return;
        }
        self.titles.retain(|(w, _)| *w != id);
        self.titles.push((id, title.to_string()));
        self.queue(format!("title {} {title}", id.0));
    }

    fn set_style(&mut self, id: WindowId, style: WindowStyle) -> bool {
        let changed = self.framed.contains(&id) != style.title_bar;
        self.framed.retain(|window| *window != id);
        if style.title_bar {
            self.framed.push(id);
        }
        if changed {
            self.queue(format!("style {}", id.0));
        }
        changed
    }

    fn set_theme(&mut self, _: WindowId, dark: bool, _: Option<Rgba>) {
        self.dark = dark;
    }

    fn activate(&mut self, id: WindowId, _: Option<WindowId>) {
        self.queue(format!("activate {}", id.0));
    }

    fn active(&self) -> Option<WindowId> {
        self.active
    }

    fn capture(&mut self, id: WindowId, capture: Option<bool>, _: bool) {
        if let Some(capture) = capture {
            let state = if capture { "on" } else { "off" };
            self.log
                .borrow_mut()
                .push(format!("capture {} {state}", id.0));
        }
    }

    fn text_input(&mut self, id: WindowId, input: Option<TextInput>, cancel: bool) {
        let previous = self.ime.get(&id).map(|i| i.editor);
        let changed = previous != input.map(|i| i.editor);
        if changed {
            self.calls.push(Call::AssociateIme(id));
        }
        let mut log = self.log.borrow_mut();
        if cancel || previous.is_some() && changed {
            log.push(format!("ime {} cancel", id.0));
        }
        if let Some(input) = input {
            if self.ime.insert(id, input) != Some(input) {
                let TextInput { caret, scale, .. } = input;
                log.push(format!(
                    "ime {} at {},{} x{scale}",
                    id.0, caret.left, caret.top
                ));
            }
        } else if self.ime.remove(&id).is_some() {
            log.push(format!("ime {} off", id.0));
        }
    }

    fn cursor(&mut self, id: WindowId, cursor: Option<Cursor>) {
        if !self.cursors.contains(&(id, cursor)) {
            self.cursors.retain(|(window, _)| *window != id);
            self.cursors.push((id, cursor));
            self.log
                .borrow_mut()
                .push(format!("cursor {} {cursor:?}", id.0));
        }
    }

    fn placement(&self, _: WindowId) -> Option<Placement> {
        Some(Placement::default())
    }

    fn dialog_open(&mut self, owner: WindowId) -> bool {
        self.open.contains(&owner)
    }

    fn show_dialog(&mut self, owner: WindowId, _: FileRequest) {
        self.open.push(owner);
        self.log.borrow_mut().push(format!("dialog {}", owner.0));
    }

    fn has_surface(&self, id: WindowId) -> bool {
        self.surfaces.contains(&id)
    }

    fn draw(
        &mut self,
        id: WindowId,
        size: Vector2,
        scale: f32,
        create: bool,
        paint: &mut dyn FnMut(&Surface, bool) -> Damage,
    ) -> Drawn {
        if !create && !self.surfaces.contains(&id) {
            return Drawn::Skipped;
        }
        if !self.surfaces.contains(&id) {
            self.surfaces.push(id);
        }
        if self.blocked == Some(id) {
            return Drawn::Pending;
        }
        let frame = self
            .offscreen
            .draw(size, scale, |surface| {
                paint(surface, false);
            })
            .unwrap();
        // Only a window with native title-bar content leaves the upper right transparent.
        let alpha = frame.read_pixels().unwrap()[frame.width() as usize * 4 - 1];
        assert_eq!(alpha == 0, self.framed.contains(&id));
        if self.lose > 0 {
            self.lose -= 1;
            self.surfaces.clear();
            self.log.borrow_mut().push(format!("lost {}", id.0));
            return Drawn::Lost;
        }
        self.log.borrow_mut().push(format!("draw {}", id.0));
        Drawn::Presented
    }

    fn publish(&mut self, _: WindowId, _: Option<(Arc<AccessTree>, Vec<AccessEvent>)>, _: f32) {}

    fn raise(&mut self, id: WindowId) {
        self.queue(format!("raise {}", id.0));
    }

    fn action(&mut self, _: WindowId) -> Option<(NodeId, Action)> {
        None
    }
}

/// Windows keyed 0, 1, ...; closing one logs it, and hooks run while the driver is borrowed.
struct Probe {
    windows: Vec<u64>,
    /// Whether windows handle close requests.
    handles: bool,
    /// Whether a close request removes its window.
    removes: bool,
    /// Whether a close request starts a task that yields once.
    spawns: bool,
    titles: bool,
    title_bar: bool,
    log: Log,
    hooks: Hooks,
    tasks: Vec<Task>,
}

enum ProbeMessage {
    Close(u64),
    Removes,
    Spawns,
    Unhandled,
    Hook,
    Exit,
    Title,
    Activate,
    TitleBar(bool),
    Choose(Option<u64>),
    SaveChoice(Rc<Cell<Option<FileChoice>>>),
    Chosen,
}

impl Component for Probe {
    type Message = ProbeMessage;

    fn update(&mut self, message: ProbeMessage, cx: &Context<Self>) {
        match message {
            ProbeMessage::Close(key) => {
                self.log.borrow_mut().push(format!("close {key}"));
                if self.removes {
                    self.windows.retain(|k| *k != key);
                }
                if self.spawns {
                    let mut yielded = false;
                    self.tasks.push(cx.spawn(std::future::poll_fn(move |cx| {
                        if yielded {
                            return Poll::Ready(ProbeMessage::Chosen);
                        }
                        yielded = true;
                        cx.waker().wake_by_ref();
                        Poll::Pending
                    })));
                }
            }
            ProbeMessage::Removes => self.removes = true,
            ProbeMessage::Spawns => self.spawns = true,
            ProbeMessage::Unhandled => self.handles = false,
            ProbeMessage::Hook => {
                for hook in std::mem::take(&mut *self.hooks.borrow_mut()) {
                    hook();
                }
            }
            ProbeMessage::Exit => {
                self.windows.clear();
                cx.exit();
            }
            ProbeMessage::Title => self.titles = true,
            ProbeMessage::Activate => cx.activate(0u64),
            ProbeMessage::TitleBar(shown) => self.title_bar = shown,
            ProbeMessage::Choose(owner) => {
                let mut dialog = FileDialog::open();
                if let Some(owner) = owner {
                    dialog = dialog.owner(owner);
                }
                let choice = cx.choose_file(dialog);
                let task = cx.spawn(async move {
                    choice.await.unwrap();
                    ProbeMessage::Chosen
                });
                self.tasks.push(task);
            }
            ProbeMessage::Chosen => self.log.borrow_mut().push("chosen".to_string()),
            ProbeMessage::SaveChoice(saved) => saved.set(Some(cx.choose_file(FileDialog::open()))),
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        assert!(!self.windows.is_empty(), "view after releasing the model");
        windows(self.windows.iter().map(|&key| {
            let title = if self.titles { "B" } else { "A" };
            let window = window(label("content"))
                .key(key)
                .title(title)
                .size(200.0, 100.0);
            let window = if self.title_bar {
                window.title_bar(label("bar"))
            } else {
                window
            };
            if self.handles {
                window.on_close(cx.callback(move |_| ProbeMessage::Close(key)))
            } else {
                window
            }
        }))
    }
}

/// A shell driving `count` declared windows with the fake platform, before its first frame.
fn probe(count: u64) -> (Probes, Log, Hooks) {
    let log = Log::default();
    let hooks = Hooks::default();
    let ui = new_ui(Probe {
        windows: (0..count).collect(),
        handles: true,
        removes: false,
        spawns: false,
        titles: false,
        title_bar: false,
        log: Rc::clone(&log),
        hooks: Rc::clone(&hooks),
        tasks: Vec::new(),
    });
    let shell = Rc::new(Shell::new(ui, Fake::new(&log), Application::new("app")));
    (shell, log, hooks)
}

/// Sends a message to the component and applies it, as a callback would.
fn post(shell: &Probes, message: ProbeMessage) {
    shell.step(|driver| {
        driver.ui.queue(message);
        driver.ui.update();
    });
}

/// Runs frames until one waits or exits, and returns that one.
fn run(shell: &Probes) -> Next {
    for _ in 0..20 {
        let next = shell.frame();
        if next != Next::Frame {
            return next;
        }
    }
    panic!("frames did not settle");
}

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

/// Takes the log without what the IME, pointer, and timer were given.
fn calls(log: &Log) -> Vec<String> {
    let mut lines = take(log);
    let state = ["capture", "ime", "cursor", "deadline"];
    lines.retain(|line| !state.contains(&line.split(' ').next().unwrap()));
    lines
}

/// Takes the log without the lines every frame adds.
fn outcomes(log: &Log) -> Vec<String> {
    let mut lines = take(log);
    let every_frame = [
        "draw", "title", "raise", "capture", "ime", "cursor", "deadline",
    ];
    lines.retain(|line| !every_frame.contains(&line.split(' ').next().unwrap()));
    lines
}

fn reenter(shell: &Probes, call: &str, id: u32, input: Input) {
    let mut driver = shell.driver.borrow_mut();
    let reentry = &mut driver.platform.reentry;
    reentry.push_back((call.to_string(), WindowId(id), input));
}

fn hook(hooks: &Hooks, hook: impl FnOnce() + 'static) {
    hooks.borrow_mut().push(Box::new(hook));
}

fn weak(shell: &Probes) -> Weak<Shell<Probe, Fake>> {
    Rc::downgrade(shell)
}

#[test]
fn input_received_while_busy_applies_in_order_before_newer_input() {
    let (shell, log, hooks) = probe(2);
    assert_eq!(run(&shell), Next::Wait);
    take(&log);
    let weak = weak(&shell);
    let applied = Rc::new(Cell::new(false));
    let seen = Rc::clone(&applied);
    let inner = Rc::clone(&log);
    hook(&hooks, move || {
        let shell = weak.upgrade().unwrap();
        shell.deliver(WindowId(1), Input::Close);
        shell.deliver(WindowId(0), Input::Close);
        // Application code holds the driver, so nothing is applied yet.
        seen.set(inner.borrow().is_empty());
    });
    post(&shell, ProbeMessage::Hook);
    assert!(applied.get());
    assert!(log.borrow().is_empty());
    shell.deliver(WindowId(1), Input::Close);
    assert_eq!(take(&log), ["close 1", "close 0", "close 1"]);
}

#[test]
fn a_frame_applies_input_received_while_busy_before_running_tasks() {
    let (shell, log, hooks) = probe(1);
    assert_eq!(run(&shell), Next::Wait);
    take(&log);
    let weak = weak(&shell);
    hook(&hooks, move || {
        weak.upgrade().unwrap().deliver(MAIN, Input::Close);
    });
    post(&shell, ProbeMessage::Hook);
    assert_eq!(shell.inbox.borrow().len(), 1);
    assert_eq!(run(&shell), Next::Wait);
    assert_eq!(outcomes(&log), ["close 0"]);
}

#[test]
fn calls_are_made_after_their_step_and_their_input_applies_before_the_next_step() {
    let (shell, log, _) = probe(1);
    reenter(&shell, "create 0", 0, Input::Close);
    assert_eq!(run(&shell), Next::Wait);
    // The close request is applied while creating, before the first frame is drawn.
    assert_eq!(
        calls(&log),
        [
            "create 0",
            "close 0",
            "draw 0",
            "title 0 A",
            "raise 0",
            "show 0",
            "raise 0"
        ]
    );
}

#[test]
fn initial_focus_settles_after_placement_and_before_show() {
    struct Page(Log, bool);

    impl Component for Page {
        type Message = bool;

        fn start(&mut self, cx: &Context<Self>) {
            cx.focus("target");
        }

        fn update(&mut self, inside: bool, _: &Context<Self>) {
            self.0.borrow_mut().push(format!("fallback {inside}"));
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            let first = column()
                .child(
                    column()
                        .child(button("Fallback"))
                        .on_focus(cx.callback(|v| v)),
                )
                .child(
                    cx.responsive(|_, size, _| {
                        if size.x >= 150.0 {
                            button("Target").id("target").into()
                        } else {
                            label("Narrow").into()
                        }
                    })
                    .width(Length::Fill(1.0))
                    .height(Length::Fixed(40.0)),
                );
            let mut pages = vec![window(first)];
            if self.1 {
                pages.push(window(button("Other").id("target")));
            }
            windows(pages)
        }
    }

    for second in [false, true] {
        let log = Log::default();
        let mut fake = Fake::new(&log);
        // Placement can send a resize before the driver reads the final client size.
        fake.reentry.push_back((
            "create 0".into(),
            MAIN,
            Input::Resize {
                size: Vector2::new(100.0, 100.0),
                scale: 1.0,
            },
        ));
        fake.reentry
            .push_back(("show 0".into(), MAIN, Input::Event(Event::FocusIn)));
        let shell = Rc::new(Shell::new(
            new_ui(Page(log.clone(), second)),
            fake,
            Application::new("app"),
        ));
        shell.frame();
        let driver = shell.driver.borrow();
        let id = driver.ui.window(MAIN).input.focused().unwrap();
        assert_eq!(label_of(driver.ui.root(MAIN).find(id).unwrap()), "Target");
        assert!(lines(&log, "fallback").is_empty());
    }
}

#[test]
fn initial_focus_and_selection_reserve_the_caption_buttons() {
    struct Page(String);

    impl Component for Page {
        type Message = String;

        fn start(&mut self, cx: &Context<Self>) {
            cx.focus("editor");
            cx.select_text("editor", 1..3);
        }

        fn update(&mut self, text: String, _: &Context<Self>) {
            self.0 = text;
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            let strip = cx.responsive(|this, size, cx| {
                if size.x < 150.0 {
                    row()
                        .child(button("Back").width(Length::Fixed(40.0)))
                        .child(
                            text_field(this.0.clone())
                                .id("editor")
                                .on_change(cx.callback(|text| text)),
                        )
                        .into()
                } else {
                    label("Wide").into()
                }
            });
            window(label("Body"))
                .title_bar(strip.width(Length::Fill(1.0)).height(Length::Fixed(40.0)))
                .into()
        }
    }

    // The buttons reserve 80 DIPs before show and 100 after. At 240 the editor appears
    // only after show, too late for the initial requests.
    for (width, expected) in [(200.0, "Axce"), (240.0, "Alice")] {
        let mut fake = Fake::new(&Log::default());
        fake.pixels.x = width;
        fake.reentry
            .push_back(("show 0".into(), MAIN, Input::Event(Event::FocusIn)));
        let shell = Rc::new(Shell::new(
            new_ui(Page("Alice".into())),
            fake,
            Application::new("app"),
        ));
        shell.frame();
        {
            let driver = shell.driver.borrow();
            let editor = driver
                .ui
                .root(MAIN)
                .find_marked(&Mark::Id("editor"))
                .unwrap();
            assert_eq!(
                driver.ui.window(MAIN).input.focused() == Some(editor),
                width == 200.0
            );
        }
        if width == 200.0 {
            // Maximizing changes the caption inset when the resize frame is drawn.
            shell.driver.borrow_mut().platform.caption_top = 0.0;
            shell.deliver(
                MAIN,
                Input::Resize {
                    size: Vector2::new(210.0, 120.0),
                    scale: 1.0,
                },
            );
            let mut driver = shell.driver.borrow_mut();
            let caret = driver.ui.text_input(MAIN).unwrap().caret;
            assert_eq!(driver.platform.ime[&MAIN].caret.top, caret.top);
        }
        shell.deliver(MAIN, Input::Event(Event::Char('x')));
        assert_eq!(shell.driver.borrow().ui.component().0, expected);
    }
}

#[test]
fn opening_another_window_does_not_delay_focus_past_the_next_key() {
    struct Page(Option<String>);

    impl Component for Page {
        type Message = String;

        fn update(&mut self, name: String, cx: &Context<Self>) {
            if self.0.replace(name).is_none() {
                cx.focus("name");
            }
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            let main = column()
                .child(button("Open").on_click(cx.message(String::new())))
                .child(
                    text_field(self.0.clone().unwrap_or_default())
                        .id("name")
                        .on_change(cx.callback(|s| s)),
                );
            let mut pages = vec![window(main)];
            if self.0.is_some() {
                pages.push(window(label("Other")));
            }
            windows(pages)
        }
    }

    for queued in [false, true] {
        let mut fake = Fake::new(&Log::default());
        if queued {
            fake.reentry.push_back((
                "create 1".into(),
                WindowId(1),
                Input::Resize {
                    size: Vector2::new(150.0, 100.0),
                    scale: 1.0,
                },
            ));
        }
        let shell = Rc::new(Shell::new(
            new_ui(Page(None)),
            fake,
            Application::new("app"),
        ));
        shell.frame();
        shell.deliver(MAIN, Input::Event(Event::FocusIn));
        let type_name = || {
            shell.deliver(
                MAIN,
                Input::Event(Event::KeyDown {
                    key: VirtualKey::Enter,
                    ctrl: false,
                    alt: false,
                    shift: false,
                }),
            );
            shell.deliver(MAIN, Input::Event(Event::Char('x')));
        };
        if queued {
            shell.step(|_| type_name());
            shell.frame();
        } else {
            type_name();
        }
        assert_eq!(shell.driver.borrow().ui.component().0.as_deref(), Some("x"));
    }
}

#[test]
fn the_first_frame_is_drawn_before_show_and_a_removed_window_is_not_shown() {
    let (shell, log, _) = probe(2);
    post(&shell, ProbeMessage::Removes);
    // Window 1's close request removes it while it is created.
    reenter(&shell, "create 1", 1, Input::Close);
    assert_eq!(run(&shell), Next::Wait);
    let log = take(&log);
    let at = |line: &str| log.iter().position(|l| l == line);
    assert!(at("draw 0").unwrap() < at("show 0").unwrap());
    assert!(at("close 1").unwrap() < at("destroy 1").unwrap());
    assert_eq!(at("draw 1"), None);
    assert_eq!(at("show 1"), None);
}

#[test]
fn the_first_visible_frame_uses_the_buttons_reported_after_show() {
    let (shell, ..) = probe(1);
    post(&shell, ProbeMessage::TitleBar(true));
    run(&shell);
    assert_eq!(shell.driver.borrow().ui.window(MAIN).caption.width, 100.0);
}

/// Popups in a maximized window without title-bar content would otherwise be placed below its top.
#[test]
fn a_window_without_a_title_bar_reserves_nothing_for_the_system() {
    let (shell, ..) = probe(1);
    run(&shell);
    let mut driver = shell.driver.borrow_mut();
    assert!(driver.ui.window_mut(MAIN).caption == Caption::default());
}

#[test]
fn a_hidden_window_retries_with_the_current_title_bar_before_show() {
    for framed in [true, false] {
        let (shell, log, _) = probe(1);
        post(&shell, ProbeMessage::TitleBar(framed));
        // Lose both the initial draw and the regular drawing pass in the same turn.
        shell.driver.borrow_mut().platform.lose = 2;
        assert_eq!(shell.frame(), Next::Frame);
        assert!(!take(&log).iter().any(|line| line == "show 0"));

        post(&shell, ProbeMessage::TitleBar(!framed));
        assert_eq!(run(&shell), Next::Wait);
        let log = calls(&log);
        let at = |line: &str| log.iter().position(|l| l == line).unwrap();
        assert!(at("style 0") < at("draw 0"));
        assert!(at("draw 0") < at("show 0"));
    }
}

#[test]
fn a_busy_chain_keeps_its_frame_without_spinning_or_holding_back_another_window() {
    let (shell, log, _) = probe(2);
    let other = WindowId(1);
    shell.driver.borrow_mut().platform.blocked = Some(other);
    post(&shell, ProbeMessage::Activate);
    assert_eq!(shell.frame(), Next::Wait);
    let first = take(&log);
    assert!(first.iter().any(|s| s == "show 0"));
    assert!(!first.iter().any(|s| s == "show 1"));
    assert!(!first.iter().any(|s| s == "activate 0"));
    shell.deliver(MAIN, Input::Paint);
    assert_eq!(shell.frame(), Next::Wait);
    assert_eq!(lines(&log, "draw"), ["draw 0"]);
    take(&log);
    shell.driver.borrow_mut().platform.blocked = None;
    assert_eq!(run(&shell), Next::Wait);
    let log = take(&log);
    let at = |line: &str| log.iter().position(|s| s == line).unwrap();
    assert!(at("draw 1") < at("show 1"));
    assert!(at("show 1") < at("activate 0"));
}

#[test]
fn showing_after_a_hidden_surface_woke_retries_even_if_its_turn_has_passed() {
    let (shell, log, _) = probe(2);
    assert_eq!(shell.frame(), Next::Wait);
    take(&log);
    shell.driver.borrow_mut().platform.blocked = Some(MAIN);
    shell.deliver(MAIN, Input::Paint);
    assert_eq!(shell.frame(), Next::Wait);
    shell.driver.borrow_mut().platform.pixels = Vector2::zero();
    shell.deliver(MAIN, Input::Visibility);
    shell.driver.borrow_mut().platform.blocked = None;
    assert_eq!(shell.frame(), Next::Wait);
    assert!(lines(&log, "draw").is_empty());

    shell.driver.borrow_mut().platform.pixels = Vector2::new(200.0, 100.0);
    reenter(&shell, "raise 1", 0, Input::Visibility);
    shell.deliver(WindowId(1), Input::Paint);
    assert_eq!(shell.frame(), Next::Frame);
    assert_eq!(lines(&log, "draw"), ["draw 1"]);
    assert_eq!(shell.frame(), Next::Wait);
    assert_eq!(lines(&log, "draw"), ["draw 0"]);
}

#[test]
fn device_loss_on_a_secondary_window_repaints_the_idle_window_too() {
    let (shell, log, _) = probe(2);
    run(&shell);
    take(&log);
    shell.driver.borrow_mut().platform.lose = 1;
    shell.deliver(WindowId(1), Input::Paint);
    assert_eq!(run(&shell), Next::Wait);
    assert_eq!(lines(&log, "draw"), ["draw 0", "draw 1"]);
}

#[test]
fn device_loss_cancels_a_siblings_wait_before_its_first_show() {
    let (shell, log, _) = probe(2);
    shell.driver.borrow_mut().platform.blocked = Some(MAIN);
    assert_eq!(shell.frame(), Next::Wait);
    take(&log);
    shell.driver.borrow_mut().platform.lose = 1;
    shell.deliver(WindowId(1), Input::Paint);
    assert_eq!(shell.frame(), Next::Frame);
    shell.driver.borrow_mut().platform.blocked = None;
    assert_eq!(run(&shell), Next::Wait);
    let log = take(&log);
    let at = |line: &str| log.iter().position(|s| s == line).unwrap();
    assert!(at("lost 1") < at("draw 0"));
    assert!(at("draw 0") < at("show 0"));
}

#[test]
fn a_window_whose_first_frame_is_lost_is_shown_after_a_frame_is_presented() {
    let (shell, log, _) = probe(1);
    shell.driver.borrow_mut().platform.lose = 2;
    assert_eq!(run(&shell), Next::Wait);
    let log = calls(&log);
    let at = |line: &str| log.iter().position(|l| l == line);
    assert_eq!(log.iter().filter(|line| *line == "show 0").count(), 1);
    assert!(log.iter().rposition(|line| line == "lost 0").unwrap() < at("draw 0").unwrap());
    assert!(at("draw 0").unwrap() < at("show 0").unwrap());
}

#[test]
fn an_inspector_waits_for_its_owners_first_frame() {
    for pending in [true, false] {
        let log = Log::default();
        let ui = fixed(|_| {
            windows([
                window(label("Owner")).key(0u32),
                window(label("Inspector")).owner(0u32),
            ])
        });
        let mut platform = Fake::new(&log);
        if pending {
            platform.blocked = Some(MAIN);
        } else {
            // Lose both attempts to present the owner in the first turn.
            platform.lose = 2;
        }
        let shell = Rc::new(Shell::new(ui, platform, Application::new("app")));
        let next = shell.frame();
        assert!(lines(&log, "show").is_empty());
        assert_eq!(next, if pending { Next::Wait } else { Next::Frame });
        shell.driver.borrow_mut().platform.blocked = None;
        assert_eq!(shell.frame(), Next::Wait);
        assert_eq!(lines(&log, "show"), ["show 0", "show 1"]);
    }
}

#[test]
fn inspectors_close_before_their_owner_on_removal_and_exit() {
    for exit in [false, true] {
        let log = Log::default();
        let ui = fixed(|open| {
            let mut list = vec![window(label("Other")).key(0u32)];
            if open {
                list.push(window(label("Owner")).key(1u32));
                list.push(window(label("Inspector")).owner(1u32));
            }
            windows(list)
        });
        let shell = Rc::new(Shell::new(ui, Fake::new(&log), Application::new("app")));
        assert_eq!(shell.frame(), Next::Wait);
        take(&log);
        if exit {
            shell.close_all();
        } else {
            shell.driver.borrow_mut().ui.queue(false);
            assert_eq!(shell.frame(), Next::Wait);
        }
        let closed = lines(&log, "destroy");
        assert_eq!(closed.len(), if exit { 3 } else { 2 });
        assert!(
            closed.iter().position(|s| s == "destroy 2").unwrap()
                < closed.iter().position(|s| s == "destroy 1").unwrap()
        );
    }
}

#[test]
fn closing_every_window_ignores_input_caused_by_the_destruction() {
    let (shell, log, _) = probe(2);
    assert_eq!(run(&shell), Next::Wait);
    take(&log);
    // Destroying a window moves activation to another, whose input must not reach the
    // application once the loop has ended, even when it ended without exiting.
    reenter(&shell, "destroy 0", 1, Input::Close);
    shell.close_all();
    assert_eq!(take(&log), ["destroy 0", "destroy 1"]);
}

#[test]
fn a_title_is_set_before_accessibility_changes_are_raised() {
    let (shell, log, _) = probe(1);
    run(&shell);
    take(&log);
    post(&shell, ProbeMessage::Title);
    assert_eq!(run(&shell), Next::Wait);
    assert_eq!(take(&log), ["draw 0", "title 0 B", "raise 0"]);
}

#[test]
fn a_resize_sent_by_the_title_cannot_overtake_the_frames_accessibility_events() {
    let (shell, log, _) = probe(1);
    run(&shell);
    take(&log);
    post(&shell, ProbeMessage::Title);
    reenter(
        &shell,
        "title 0 B",
        0,
        Input::Resize {
            size: Vector2::new(240.0, 120.0),
            scale: 1.0,
        },
    );
    assert_eq!(run(&shell), Next::Wait);
    assert_eq!(
        calls(&log),
        ["draw 0", "title 0 B", "raise 0", "draw 0", "raise 0"]
    );
}

#[test]
fn a_handled_close_request_is_delivered_with_the_placement() {
    let (shell, log, _) = probe(1);
    run(&shell);
    take(&log);
    shell.deliver(MAIN, Input::Close);
    assert_eq!(take(&log), ["close 0"]);
    assert_eq!(run(&shell), Next::Wait);
}

#[test]
fn an_unhandled_close_request_exits() {
    let (shell, log, _) = probe(1);
    post(&shell, ProbeMessage::Unhandled);
    run(&shell);
    take(&log);
    shell.deliver(MAIN, Input::Close);
    assert_eq!(shell.frame(), Next::Exit);
    assert!(log.borrow().iter().all(|line| !line.starts_with("draw")));
}

#[test]
fn settling_requests_yields_to_drawing_before_a_message_chain_finishes() {
    struct Chain {
        callback: std::cell::OnceCell<Callback<u32>>,
        task: bool,
        left: u32,
    }

    impl Component for Chain {
        type Message = u32;

        fn update(&mut self, left: u32, cx: &Context<Self>) {
            self.left = left;
            cx.focus("missing");
            if left > 0 {
                if self.task {
                    cx.spawn(async move { left - 1 }).detach();
                } else {
                    self.callback.get().unwrap().call(left - 1);
                }
            }
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            self.callback.get_or_init(|| cx.callback(|left| left));
            let mut pages = vec![window(label(self.left.to_string())).key(0u32)];
            if (1..=6).contains(&self.left) {
                pages.push(window(label("Other")).key(self.left));
            }
            windows(pages)
        }
    }

    for task in [true, false] {
        let log = Log::default();
        let ui = new_ui(Chain {
            callback: Default::default(),
            task,
            left: 0,
        });
        let shell = Rc::new(Shell::new(ui, Fake::new(&log), Application::new("app")));
        assert_eq!(shell.frame(), Next::Wait);
        take(&log);
        shell.step(|driver| {
            for id in 1..=3 {
                driver.platform.reentry.push_back((
                    format!("show {id}"),
                    WindowId(id),
                    Input::Event(Event::FocusIn),
                ));
            }
            driver.ui.queue(7);
        });
        assert_eq!(shell.frame(), Next::Frame, "task: {task}");
        assert!(log.borrow().iter().any(|line| line == "draw 0"), "{log:?}");
        assert!(shell.driver.borrow().ui.component().left > 0);
        assert!((0..8).any(|_| shell.frame() == Next::Wait));
        let created = lines(&log, "create");
        assert!(!created.is_empty());
        assert!(
            created
                .iter()
                .enumerate()
                .all(|(i, call)| !created[..i].contains(call))
        );
        assert_eq!(shell.driver.borrow().ui.component().left, 0);
    }
}

#[test]
fn removing_a_destroyed_window_while_requests_are_pending_still_exits() {
    struct Pending(bool);

    impl Component for Pending {
        type Message = bool;

        fn update(&mut self, select: bool, cx: &Context<Self>) {
            self.0 = true;
            if select {
                cx.select_text("field", 0..1);
            } else {
                cx.focus("field");
            }
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            let field = text_field("A")
                .id("field")
                .on_select(cx.callback(|_| false));
            let mut pages = vec![window(field).key(0u32)];
            if !self.0 {
                pages.push(window(label("Other")).key(1u32));
            }
            windows(pages)
        }
    }

    let log = Log::default();
    let ui = new_ui(Pending(false));
    let shell = Rc::new(Shell::new(ui, Fake::new(&log), Application::new("app")));
    assert_eq!(shell.frame(), Next::Wait);
    shell.step(|driver| {
        driver.platform.destroyed.set(Some(WindowId(1)));
        shell.destroyed(WindowId(1));
        driver.ui.queue(true);
        driver.ui.update();
    });
    assert_eq!(shell.frame(), Next::Frame);
    assert_eq!(shell.frame(), Next::Exit);
    assert_eq!(lines(&log, "forget"), ["forget 1"]);
}

#[test]
fn a_key_waits_for_focus_requested_by_a_replacements_change_handler() {
    struct Fields(String, String);

    enum Message {
        Select,
        Replace(TextSelection),
        Changed(String),
        Typed(String),
    }

    impl Component for Fields {
        type Message = Message;

        fn update(&mut self, message: Message, cx: &Context<Self>) {
            match message {
                Message::Select => cx.select_text("first", 0..1),
                Message::Replace(selection) => {
                    if selection.range() == (0..1) {
                        cx.replace_text("first", [selection.range()], "B");
                    }
                }
                Message::Changed(value) => {
                    self.0 = value;
                    cx.focus("second");
                }
                Message::Typed(value) => self.1 = value,
            }
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            column()
                .child(
                    text_field(self.0.clone())
                        .id("first")
                        .on_select(cx.callback(Message::Replace))
                        .on_change(cx.callback(Message::Changed)),
                )
                .child(
                    text_field(self.1.clone())
                        .id("second")
                        .on_change(cx.callback(Message::Typed)),
                )
                .into()
        }
    }

    let ui = new_ui(Fields("A".into(), String::new()));
    let shell = Rc::new(Shell::new(
        ui,
        Fake::new(&Log::default()),
        Application::new("app"),
    ));
    shell.frame();
    shell.deliver(MAIN, Input::Event(Event::FocusIn));
    shell.step(|driver| driver.ui.queue(Message::Select));
    shell.frame();
    shell.deliver(MAIN, Input::Event(Event::Char('x')));
    for _ in 0..4 {
        if shell.frame() == Next::Wait {
            break;
        }
    }
    let driver = shell.driver.borrow();
    assert_eq!(driver.ui.component().0, "B");
    assert_eq!(driver.ui.component().1, "x");
}

#[test]
fn exit_ends_the_loop_without_another_frame() {
    let (shell, log, _) = probe(1);
    run(&shell);
    take(&log);
    post(&shell, ProbeMessage::Exit);
    assert_eq!(shell.frame(), Next::Exit);
    assert!(log.borrow().iter().all(|line| !line.starts_with("draw")));
}

#[test]
fn destruction_during_resize_stops_presentation_before_the_next_input() {
    let (shell, log, hooks) = probe(1);
    run(&shell);
    take(&log);
    let weak = weak(&shell);
    let destroyed = shell.driver.borrow().platform.destroyed.clone();
    hook(&hooks, move || {
        destroyed.set(Some(MAIN));
        weak.upgrade().unwrap().destroyed(MAIN);
    });
    shell.step(|driver| {
        driver.ui.queue(ProbeMessage::Hook);
        driver.ui.queue(ProbeMessage::TitleBar(true));
    });
    shell.deliver(
        MAIN,
        Input::Resize {
            size: Vector2::new(210.0, 100.0),
            scale: 1.0,
        },
    );
    assert_eq!(shell.frame(), Next::Exit);
    assert_eq!(calls(&log), ["forget 0"]);
}

#[test]
fn destruction_between_steps_preserves_earlier_input_for_another_window() {
    let (shell, log, hooks) = probe(2);
    run(&shell);
    take(&log);
    let weak = weak(&shell);
    hook(&hooks, move || {
        weak.upgrade().unwrap().deliver(WindowId(1), Input::Close);
    });
    reenter(&shell, "style 0", 0, Input::Destroyed);
    shell.step(|driver| {
        driver.ui.queue(ProbeMessage::Hook);
        driver.ui.queue(ProbeMessage::TitleBar(true));
    });
    shell.deliver(
        MAIN,
        Input::Resize {
            size: Vector2::new(210.0, 100.0),
            scale: 1.0,
        },
    );
    assert_eq!(outcomes(&log), ["style 0", "close 1", "forget 0"]);
}

#[test]
fn destruction_during_a_native_call_prevents_reading_the_client_size() {
    for call in ["create 0", "style 0"] {
        let (shell, log, _) = probe(1);
        reenter(&shell, call, 0, Input::Destroyed);
        if call == "style 0" {
            run(&shell);
            post(&shell, ProbeMessage::TitleBar(true));
            shell.deliver(
                MAIN,
                Input::Resize {
                    size: Vector2::new(240.0, 120.0),
                    scale: 1.0,
                },
            );
        }
        assert_eq!(shell.frame(), Next::Exit);
        assert_eq!(lines(&log, "forget"), ["forget 0"]);
    }
}

#[test]
fn a_destroyed_window_exits_and_drops_its_queued_input() {
    let (shell, log, hooks) = probe(2);
    run(&shell);
    take(&log);
    let weak = weak(&shell);
    let destroyed = shell.driver.borrow().platform.destroyed.clone();
    hook(&hooks, move || {
        let shell = weak.upgrade().unwrap();
        shell.deliver(WindowId(1), Input::Close);
        shell.deliver(MAIN, Input::Close);
        destroyed.set(Some(WindowId(1)));
        shell.destroyed(WindowId(1));
    });
    post(&shell, ProbeMessage::Hook);
    assert_eq!(shell.frame(), Next::Exit);
    assert_eq!(outcomes(&log), ["close 0", "forget 1"]);
}

#[test]
fn file_dialogs_are_owned_by_the_keyed_active_or_first_window() {
    let (shell, log, _) = probe(2);
    run(&shell);
    take(&log);
    let reset = |active: Option<u32>| {
        let mut driver = shell.driver.borrow_mut();
        driver.platform.open.clear();
        driver.platform.active = active.map(WindowId);
    };
    post(&shell, ProbeMessage::Choose(Some(1)));
    assert_eq!(run(&shell), Next::Wait);
    assert_eq!(outcomes(&log), ["dialog 1", "chosen"]);
    reset(Some(1));
    post(&shell, ProbeMessage::Choose(None));
    run(&shell);
    assert_eq!(outcomes(&log), ["dialog 1", "chosen"]);
    reset(None);
    post(&shell, ProbeMessage::Choose(None));
    run(&shell);
    assert_eq!(outcomes(&log), ["dialog 0", "chosen"]);
}

#[test]
fn a_dialog_for_a_deferred_window_cannot_move_to_another_owner() {
    #[derive(Default)]
    struct Pages {
        other: bool,
        activate: u64,
        activate_on_start: bool,
        choice: Option<FileChoice>,
    }

    impl Component for Pages {
        type Message = bool;

        fn start(&mut self, cx: &Context<Self>) {
            if self.activate_on_start {
                cx.activate(0u64);
            }
        }

        fn update(&mut self, open: bool, cx: &Context<Self>) {
            self.other = open;
            if open {
                cx.activate(self.activate);
                self.choice = Some(cx.choose_file(FileDialog::open().owner(1u64)));
            }
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            let mut pages = vec![
                window(label("Main"))
                    .key(0u64)
                    .on_close(cx.callback(|_| true)),
            ];
            if self.other {
                pages.push(window(label("Other")).key(1u64));
            }
            windows(pages)
        }
    }

    for (call, remove, lose, activate) in [
        ("raise 0", false, 0, 1),
        ("activate 0", false, 0, 1),
        ("show 0", false, 0, 1),
        ("show 0", false, 1, 1),
        ("show 0", true, 0, 1),
        ("show 0", false, 0, 0),
    ] {
        let log = Log::default();
        let shell = Rc::new(Shell::new(
            new_ui(Pages {
                activate,
                activate_on_start: call == "activate 0",
                ..Default::default()
            }),
            Fake::new(&log),
            Application::new("app"),
        ));
        if call == "raise 0" {
            // Reenter during the last call of the regular pass, not the first hidden draw.
            assert_eq!(shell.frame(), Next::Wait);
            shell.deliver(MAIN, Input::Paint);
        }
        shell
            .driver
            .borrow_mut()
            .platform
            .reentry
            .push_back((call.into(), MAIN, Input::Close));
        assert_eq!(shell.frame(), Next::Frame);
        assert!(!log.borrow().iter().any(|line| line.starts_with("dialog")));
        if remove {
            shell.step(|driver| driver.ui.queue(false));
        }
        shell.driver.borrow_mut().platform.lose = lose;
        assert_eq!(shell.frame(), Next::Wait);
        let calls = calls(&log);
        if remove {
            assert!(!calls.iter().any(|call| call.starts_with("dialog")));
        } else {
            let at = |name: &str| calls.iter().position(|call| call == name).unwrap();
            assert!(at("show 1") < at(&format!("activate {activate}")));
            assert!(at("show 1") < at("dialog 1"));
        }
        let mut driver = shell.driver.borrow_mut();
        let mut choice = driver.ui.component_mut().choice.take().unwrap();
        let mut cx = std::task::Context::from_waker(Waker::noop());
        assert!(matches!(
            std::pin::Pin::new(&mut choice).poll(&mut cx),
            Poll::Ready(Ok(None))
        ));
    }
}

#[test]
fn a_resize_during_activation_publishes_the_title_from_its_tick() {
    struct Restore(bool);

    impl Component for Restore {
        type Message = bool;

        fn update(&mut self, ready: bool, cx: &Context<Self>) {
            self.0 = ready;
            if !ready {
                cx.activate(0u64);
                let mut yielded = false;
                cx.spawn(std::future::poll_fn(move |cx| {
                    if std::mem::replace(&mut yielded, true) {
                        return Poll::Ready(true);
                    }
                    cx.waker().wake_by_ref();
                    Poll::Pending
                }))
                .detach();
            }
        }

        fn view(&self, _: &ViewContext<Self>) -> Element {
            let title = if self.0 { "Ready" } else { "Initial" };
            windows([
                window(label("Main")).key(0u64).title(title),
                window(label("Other")).key(1u64).title(title),
            ])
        }
    }

    let log = Log::default();
    let shell = Rc::new(Shell::new(
        new_ui(Restore(false)),
        Fake::new(&log),
        Application::new("app"),
    ));
    assert_eq!(shell.frame(), Next::Wait);
    for id in [MAIN, WindowId(1)] {
        shell.deliver(
            id,
            Input::Resize {
                size: Vector2::default(),
                scale: 1.0,
            },
        );
    }
    shell.step(|driver| {
        driver.platform.reentry.push_back((
            "activate 0".into(),
            MAIN,
            Input::Resize {
                size: Vector2::new(240.0, 120.0),
                scale: 1.0,
            },
        ));
        driver.ui.queue(false);
    });
    assert!((0..4).any(|_| shell.frame() == Next::Wait));
    assert!(shell.driver.borrow().ui.component().0);
    assert_eq!(
        lines(&log, "title"),
        [
            "title 0 Initial",
            "title 1 Initial",
            "title 0 Ready",
            "title 1 Ready"
        ]
    );
}

#[test]
fn file_dialogs_wait_for_their_owner_and_are_cancelled_with_it() {
    let (shell, log, _) = probe(2);
    run(&shell);
    take(&log);
    post(&shell, ProbeMessage::Choose(Some(0)));
    post(&shell, ProbeMessage::Choose(Some(0)));
    run(&shell);
    // The second request waits for the first dialog to close.
    assert_eq!(outcomes(&log), ["dialog 0", "chosen"]);
    shell.driver.borrow_mut().platform.open.clear();
    run(&shell);
    assert_eq!(outcomes(&log), ["dialog 0", "chosen"]);
    // A request waiting for window 1 is cancelled when the window is removed.
    shell.driver.borrow_mut().platform.open = vec![WindowId(1)];
    post(&shell, ProbeMessage::Choose(Some(1)));
    run(&shell);
    assert!(outcomes(&log).is_empty());
    post(&shell, ProbeMessage::Removes);
    shell.deliver(WindowId(1), Input::Close);
    run(&shell);
    assert_eq!(outcomes(&log), ["close 1", "destroy 1", "chosen"]);
}

#[test]
fn exit_cancels_a_choice_waiting_behind_another_dialog() {
    let (shell, log, _) = probe(1);
    run(&shell);
    shell.driver.borrow_mut().platform.open.push(MAIN);
    let saved = Rc::default();
    post(&shell, ProbeMessage::SaveChoice(Rc::clone(&saved)));
    run(&shell);
    let mut choice = saved.take().unwrap();
    let mut cx = std::task::Context::from_waker(Waker::noop());
    assert!(std::pin::Pin::new(&mut choice).poll(&mut cx).is_pending());
    shell.driver.borrow_mut().platform.open.clear();
    post(&shell, ProbeMessage::Exit);
    assert_eq!(shell.frame(), Next::Exit);
    assert!(lines(&log, "dialog").is_empty());
    assert!(matches!(
        std::pin::Pin::new(&mut choice).poll(&mut cx),
        Poll::Ready(Ok(None))
    ));
}

#[test]
fn a_resize_uses_the_size_it_carries_and_draws() {
    let (shell, log, _) = probe(1);
    run(&shell);
    take(&log);
    shell.driver.borrow_mut().platform.pixels = Vector2::new(500.0, 500.0);
    let size = Vector2::new(150.0, 90.0);
    shell.deliver(MAIN, Input::Resize { size, scale: 2.0 });
    assert_eq!(shell.driver.borrow().ui.metrics(MAIN), Some((size, 2.0)));
    assert_eq!(take(&log), ["draw 0", "raise 0"]);
}

#[test]
fn a_resize_after_the_title_bar_changes_draws_with_the_new_frame() {
    let (shell, _, _) = probe(1);
    run(&shell);
    for (shown, width) in [(true, 300.0), (false, 250.0)] {
        post(&shell, ProbeMessage::TitleBar(shown));
        let size = Vector2::new(width, 150.0);
        // The frame change resizes the client area synchronously. The host ignores the nested
        // WM_SIZE while handling the outer one.
        let client = Vector2::new(width, if shown { 180.0 } else { 120.0 });
        shell.driver.borrow_mut().platform.pixels = client;
        shell.deliver(MAIN, Input::Resize { size, scale: 1.0 });
        run(&shell);
        assert_eq!(shell.driver.borrow().ui.metrics(MAIN).unwrap().0, client);
    }
}

#[test]
fn a_resize_lost_after_painting_recovers_without_another_message() {
    let (shell, log, _) = probe(1);
    run(&shell);
    take(&log);
    shell.driver.borrow_mut().platform.lose = 1;
    let size = Vector2::new(220.0, 100.0);
    shell.driver.borrow_mut().platform.pixels = size;
    shell.deliver(MAIN, Input::Resize { size, scale: 1.0 });
    assert_eq!(calls(&log), ["lost 0", "raise 0"]);
    assert!(shell.driver.borrow().ui.needs_frame(MAIN));
    assert_eq!(run(&shell), Next::Wait);
    assert_eq!(lines(&log, "draw"), ["draw 0"]);
}

#[test]
fn waiting_leaves_no_redraw_or_window_removal_after_reentry() {
    for call in ["title 0 B", "title 1 B", "raise 0", "raise 1"] {
        for target in [0, 1] {
            for remove in [false, true] {
                for lose in [0, 1, 2] {
                    let (shell, log, _) = probe(2);
                    assert_eq!(run(&shell), Next::Wait);
                    take(&log);
                    let input = if remove {
                        post(&shell, ProbeMessage::Removes);
                        Input::Close
                    } else {
                        Input::Paint
                    };
                    post(&shell, ProbeMessage::Title);
                    shell.driver.borrow_mut().platform.lose = lose;
                    reenter(&shell, call, target, input);
                    assert_eq!(run(&shell), Next::Wait);
                    let driver = shell.driver.borrow();
                    assert!(driver.platform.reentry.is_empty());
                    let trace = calls(&log);
                    if remove {
                        assert!(trace.contains(&format!("destroy {target}")), "{trace:?}");
                    } else {
                        let at = trace.iter().position(|line| line == call).unwrap();
                        assert!(
                            trace[at + 1..].contains(&format!("draw {target}")),
                            "{trace:?}"
                        );
                    }
                    assert!(
                        !driver.ui.windows().any(|id| driver.ui.needs_frame(id)),
                        "{trace:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_title_bar_follows_system_mode_even_when_content_colors_match() {
    struct Page(Theme);

    impl Component for Page {
        type Message = ();

        fn theme(&self) -> &Theme {
            &self.0
        }

        fn update(&mut self, (): (), _: &Context<Self>) {}

        fn view(&self, _: &ViewContext<Self>) -> Element {
            label("Main").into()
        }
    }

    let mut theme = Theme::FLUENT;
    theme.dark = theme.light.clone();
    let mut ui = new_ui(Page(theme));
    ui.set_appearance(true, None);
    let shell = Rc::new(Shell::new(
        ui,
        Fake::new(&Log::default()),
        Application::new("app"),
    ));
    assert_eq!(shell.frame(), Next::Wait);
    shell.step(|driver| {
        assert!(driver.platform.dark);
        // The fake reports light mode after the title bar has been updated.
        driver
            .platform
            .reentry
            .push_back(("raise 0".into(), MAIN, Input::Settings));
    });
    assert!((0..4).any(|_| shell.frame() == Next::Wait));
    let driver = shell.driver.borrow();
    assert!(driver.platform.reentry.is_empty());
    assert!(!driver.platform.dark);
}

#[test]
fn focus_received_on_show_updates_the_title_even_after_a_lost_frame() {
    struct Page(bool);

    impl Component for Page {
        type Message = bool;

        fn update(&mut self, focused: bool, _: &Context<Self>) {
            self.0 = focused;
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            let content = column().child(button("First")).on_focus(cx.callback(|v| v));
            window(content)
                .title(if self.0 { "Focused" } else { "Initial" })
                .into()
        }
    }

    for lose in [0, 1, 2] {
        let log = Log::default();
        let mut fake = Fake::new(&log);
        fake.lose = lose;
        fake.reentry
            .push_back(("show 0".into(), MAIN, Input::Event(Event::FocusIn)));
        let shell = Rc::new(Shell::new(
            new_ui(Page(false)),
            fake,
            Application::new("app"),
        ));
        assert!((0..4).any(|_| shell.frame() == Next::Wait));
        assert!(shell.driver.borrow().ui.component().0);
        assert_eq!(lines(&log, "title"), ["title 0 Initial", "title 0 Focused"]);
    }
}

#[test]
fn the_next_turn_follows_input_applied_during_calls() {
    let (shell, log, _) = probe(1);
    post(&shell, ProbeMessage::Unhandled);
    run(&shell);
    take(&log);
    post(&shell, ProbeMessage::Title);
    // The close request arrives while the frame's accessibility changes are raised.
    reenter(&shell, "raise 0", 0, Input::Close);
    assert_eq!(shell.frame(), Next::Exit);
}

#[test]
fn the_next_turn_follows_work_left_by_calls() {
    let (shell, log, _) = probe(1);
    post(&shell, ProbeMessage::Spawns);
    run(&shell);
    take(&log);
    post(&shell, ProbeMessage::Title);
    // The task started by the close request finishes in the next turn.
    reenter(&shell, "raise 0", 0, Input::Close);
    assert_eq!(shell.frame(), Next::Frame);
    assert_eq!(outcomes(&log), ["close 0"]);
    assert_eq!(shell.frame(), Next::Wait);
    assert_eq!(outcomes(&log), ["chosen"]);
}

/// A text field above a button, in the main window.
struct Form {
    value: String,
}

enum FormMessage {
    Changed(String),
    Focus(&'static str),
}

impl Component for Form {
    type Message = FormMessage;

    fn update(&mut self, message: FormMessage, cx: &Context<Self>) {
        match message {
            FormMessage::Changed(value) => self.value = value,
            FormMessage::Focus(id) => cx.focus(id),
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        column()
            .child(
                text_field(self.value.clone())
                    .on_change(cx.callback(FormMessage::Changed))
                    .id("name"),
            )
            .child(button("Go").id("go"))
            .into()
    }
}

type Forms = Rc<Shell<Form, Fake>>;

/// A shell showing the form with the fake platform, with its first frame drawn.
fn form() -> (Forms, Log) {
    let log = Log::default();
    let ui = new_ui(Form {
        value: String::new(),
    });
    let shell = Rc::new(Shell::new(ui, Fake::new(&log), Application::new("app")));
    assert_eq!(run_form(&shell), Next::Wait);
    shell.deliver(MAIN, Input::Event(Event::FocusIn));
    take(&log);
    (shell, log)
}

fn run_form(shell: &Forms) -> Next {
    for _ in 0..20 {
        let next = shell.frame();
        if next != Next::Frame {
            return next;
        }
    }
    panic!("frames did not settle");
}

/// The center of the form's child at `index`, as last arranged.
fn center(shell: &Forms, index: usize) -> Vector2 {
    let bounds = shell.driver.borrow().ui.root(MAIN).children[index].bounds;
    Vector2::new(
        (bounds.left + bounds.right) / 2.0,
        (bounds.top + bounds.bottom) / 2.0,
    )
}

fn focus(shell: &Forms, id: &'static str) {
    shell.step(|driver| {
        driver.ui.queue(FormMessage::Focus(id));
        driver.ui.update();
    });
    assert_eq!(run_form(shell), Next::Wait);
}

/// Takes the lines for one kind of call.
fn lines(log: &Log, kind: &str) -> Vec<String> {
    let mut lines = take(log);
    lines.retain(|line| line.split(' ').next() == Some(kind));
    lines
}

fn compose(shell: &Rc<Shell<impl Component, Fake>>, text: &str) {
    let text = text.to_string();
    shell.deliver(MAIN, Input::Event(Event::Compose { text, cursor: 1 }));
}

fn tab(shell: &Rc<Shell<impl Component, Fake>>) {
    let key = VirtualKey::Tab;
    let (shift, ctrl, alt) = (false, false, false);
    let event = Event::KeyDown {
        key,
        shift,
        ctrl,
        alt,
    };
    shell.deliver(MAIN, Input::Event(event));
}

#[derive(Default)]
struct Search {
    name: String,
    changes: Vec<&'static str>,
}

enum SearchMessage {
    Name(String),
    Query,
    SelectName,
}

impl Component for Search {
    type Message = SearchMessage;

    fn update(&mut self, message: Self::Message, cx: &Context<Self>) {
        match message {
            SearchMessage::Name(value) => {
                self.name = value;
                self.changes.push("name");
            }
            SearchMessage::Query => self.changes.push("query"),
            SearchMessage::SelectName => cx.select_text("name", 0..0),
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        column()
            .child(
                text_field(self.name.clone())
                    .id("name")
                    .on_change(cx.callback(SearchMessage::Name)),
            )
            .child(button("Next"))
            .child(
                cx.responsive(|_, size, cx| {
                    if size.x < 300.0 {
                        return label("Small").into();
                    }
                    popup(
                        label("Search"),
                        text_field("")
                            .id("query")
                            .on_change(cx.callback(|_: String| SearchMessage::Query)),
                    )
                    .open(true, Callback::new(|_| {}))
                    .into()
                })
                .width(Length::Fill(1.0))
                .height(Length::Fixed(40.0)),
            )
            .into()
    }
}

fn search() -> Rc<Shell<Search, Fake>> {
    let shell = Rc::new(Shell::new(
        new_ui(Search::default()),
        Fake::new(&Log::default()),
        Application::new("app"),
    ));
    shell.frame();
    shell
}

fn resize_search(shell: &Rc<Shell<Search, Fake>>, width: f32) {
    shell.deliver(
        MAIN,
        Input::Resize {
            size: Vector2::new(width, 200.0),
            scale: 1.0,
        },
    );
}

#[test]
fn resize_commits_once_on_focus_loss_like_win32_edit() {
    let shell = search();
    shell.deliver(MAIN, Input::Event(Event::FocusIn));
    let owner = || shell.driver.borrow().platform.ime[&MAIN].editor;
    let original = owner();
    compose(&shell, "x");
    resize_search(&shell, 400.0);
    assert_ne!(original, owner());
    assert_eq!(shell.driver.borrow().ui.component().name, "x");
    resize_search(&shell, 200.0);
    assert_eq!(original, owner());
    tab(&shell);
    assert_eq!(shell.driver.borrow().ui.component().changes, ["name"]);
}

#[test]
fn pending_layout_commits_before_typing_reaches_the_new_editor() {
    let shell = search();
    shell.deliver(MAIN, Input::Event(Event::FocusIn));
    compose(&shell, "x");
    shell.step(|driver| driver.ui.resize(MAIN, Vector2::new(400.0, 200.0)));
    shell.deliver(MAIN, Input::Event(Event::Char('y')));
    let driver = shell.driver.borrow();
    assert_eq!(driver.ui.component().changes, ["name", "query"]);
    assert_eq!(driver.ui.component().name, "x");
}

#[test]
fn settling_an_edit_does_not_cancel_the_newly_attached_ime() {
    let shell = search();
    shell.deliver(MAIN, Input::Event(Event::FocusIn));
    compose(&shell, "x");
    let log = shell.driver.borrow().platform.log.clone();
    take(&log);
    shell.step(|driver| driver.ui.resize(MAIN, Vector2::new(400.0, 200.0)));
    // Asking for the caret attaches the popup's IME before the old edit settles.
    shell.deliver(MAIN, Input::Ime);
    assert_eq!(shell.driver.borrow().ui.component().name, "x");
    let calls = lines(&log, "ime");
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(calls[0], "ime 0 cancel");
    assert!(calls[1].starts_with("ime 0 at "), "{calls:?}");
}

#[test]
fn pending_layout_retires_only_the_previous_editors_ime_messages() {
    for width in [250.0, 400.0] {
        let shell = search();
        shell.deliver(MAIN, Input::Event(Event::FocusIn));
        shell.step(|driver| {
            driver.ui.resize(MAIN, Vector2::new(width, 200.0));
            // A result without a prior preedit, followed by ordinary typing.
            shell.composition(MAIN, vec![Event::Commit("x".into())]);
        });
        shell.deliver(MAIN, Input::Event(Event::Char('y')));
        let driver = shell.driver.borrow();
        let page = driver.ui.component();
        if width < 300.0 {
            assert_eq!(page.changes, ["name", "name"]);
            assert_eq!(page.name, "xy");
        } else {
            assert_eq!(page.changes, ["query"]);
            assert!(page.name.is_empty());
        }
    }
}

#[test]
fn text_requests_still_name_the_model_when_layout_moves_focus() {
    let shell = search();
    shell.deliver(MAIN, Input::Event(Event::FocusIn));
    compose(&shell, "x");
    shell.step(|driver| driver.ui.queue(SearchMessage::SelectName));
    resize_search(&shell, 400.0);
    resize_search(&shell, 200.0);
    shell.deliver(MAIN, Input::Event(Event::Char('y')));
    let driver = shell.driver.borrow();
    assert_eq!(driver.ui.component().changes, ["name"]);
    assert_eq!(driver.ui.component().name, "y");
}

#[test]
fn a_popup_that_takes_focus_during_resize_attaches_the_ime() {
    let shell = search();
    assert_eq!(shell.driver.borrow().ui.window(MAIN).input.focused(), None);
    resize_search(&shell, 400.0);
    let driver = shell.driver.borrow();
    let query = driver
        .ui
        .root(MAIN)
        .find_marked(&Mark::Id("query"))
        .unwrap();
    assert_eq!(driver.ui.window(MAIN).input.focused(), Some(query));
    assert_eq!(
        driver.platform.ime.get(&MAIN).map(|i| i.editor.0),
        Some(query)
    );
}

#[test]
fn a_replacement_session_reaches_the_ime_before_the_next_input() {
    struct Editor(TextSession);

    impl Component for Editor {
        type Message = ();

        fn start(&mut self, cx: &Context<Self>) {
            cx.focus("editor");
        }

        fn update(&mut self, (): (), _: &Context<Self>) {
            self.0 = TextSession::new();
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            windows([
                window(
                    text_field("")
                        .id("editor")
                        .session(&self.0)
                        .on_change(cx.callback(|_: String| ())),
                ),
                window(button("Other").on_click(cx.message(()))).on_close(cx.callback(|_| ())),
            ])
        }
    }

    let log = Log::default();
    let shell = Rc::new(Shell::new(
        new_ui(Editor(TextSession::new())),
        Fake::new(&log),
        Application::new("app"),
    ));
    shell.frame();
    let owner = || shell.driver.borrow().platform.ime[&MAIN].editor;
    let initial = owner();
    shell.step(|driver| driver.ui.queue(()));
    shell.frame();
    let tick = owner();
    assert_eq!(initial.0, tick.0);
    assert_ne!(initial.1, tick.1);

    let other = WindowId(1);
    shell.deliver(other, Input::Close);
    let close = owner();
    assert_ne!(tick.1, close.1);
    let point = Vector2::new(10.0, 10.0);
    shell.deliver(other, Input::Event(down(point)));
    shell.deliver(other, Input::Event(Event::PointerUp(point)));
    assert_ne!(close.1, owner().1);
}

#[test]
fn the_ime_follows_the_focused_field_and_its_caret_across_a_scale_change() {
    let (shell, log) = form();
    focus(&shell, "go");
    assert_eq!(lines(&log, "ime"), ["ime 0 cancel", "ime 0 off"]);
    focus(&shell, "name");
    let field = lines(&log, "ime");
    assert_eq!(field.len(), 1);
    assert!(field[0].ends_with(" x1"), "{field:?}");

    // A DPI change reads the client size again and gives the IME the caret at the new scale.
    shell.driver.borrow_mut().platform.pixels = Vector2::new(400.0, 200.0);
    shell.deliver(MAIN, Input::Rescale(2.0));
    let rescaled = lines(&log, "ime");
    assert_eq!(rescaled.len(), 1);
    assert!(rescaled[0].ends_with(" x2"), "{rescaled:?}");
    let metrics = shell.driver.borrow().ui.metrics(MAIN);
    assert_eq!(metrics, Some((Vector2::new(200.0, 100.0), 2.0)));

    // WM_SIZE can supply a new scale without a view update or a focus request.
    shell.deliver(
        MAIN,
        Input::Resize {
            size: Vector2::new(240.0, 120.0),
            scale: 1.5,
        },
    );
    let resized = lines(&log, "ime");
    assert_eq!(resized.len(), 1);
    assert!(resized[0].ends_with(" x1.5"), "{resized:?}");

    focus(&shell, "go");
    assert_eq!(lines(&log, "ime"), ["ime 0 cancel", "ime 0 off"]);
}

#[test]
fn a_key_that_commits_a_composition_cancels_it_in_the_ime() {
    let (shell, log) = form();
    focus(&shell, "name");
    compose(&shell, "x");
    take(&log);
    tab(&shell);
    assert_eq!(lines(&log, "ime"), ["ime 0 cancel", "ime 0 off"]);
    assert_eq!(shell.driver.borrow().ui.component().value, "x");
}

#[test]
fn a_focus_request_that_commits_a_composition_cancels_it_in_the_ime() {
    let (shell, log) = form();
    focus(&shell, "name");
    compose(&shell, "x");
    take(&log);
    focus(&shell, "go");
    assert_eq!(lines(&log, "ime"), ["ime 0 cancel", "ime 0 off"]);
    assert_eq!(shell.driver.borrow().ui.component().value, "x");
}

#[test]
fn a_press_captures_the_pointer_until_its_release_or_capture_is_lost() {
    let (shell, log) = form();
    let go = center(&shell, 1);
    shell.deliver(MAIN, Input::Event(down(go)));
    assert_eq!(lines(&log, "capture"), ["capture 0 on"]);
    shell.deliver(MAIN, Input::Event(Event::PointerUp(go)));
    assert_eq!(lines(&log, "capture"), ["capture 0 off"]);
    // Losing the capture ends the press without releasing it again, and the next press captures.
    shell.deliver(MAIN, Input::Event(down(go)));
    shell.deliver(MAIN, Input::Event(Event::PointerCancel));
    shell.deliver(MAIN, Input::Event(down(go)));
    assert_eq!(lines(&log, "capture"), ["capture 0 on", "capture 0 on"]);
}

#[test]
fn the_pointer_shape_follows_what_it_moves_over() {
    let (shell, log) = form();
    shell.deliver(MAIN, Input::Event(Event::PointerMove(center(&shell, 0))));
    assert_eq!(lines(&log, "cursor"), ["cursor 0 Some(IBeam)"]);
    shell.deliver(MAIN, Input::Event(Event::PointerMove(center(&shell, 1))));
    assert_eq!(lines(&log, "cursor"), ["cursor 0 Some(Arrow)"]);
}

#[test]
fn a_settings_change_draws_the_window_again() {
    let (shell, log) = form();
    run_form(&shell);
    take(&log);
    shell.deliver(MAIN, Input::Settings);
    run_form(&shell);
    assert_eq!(lines(&log, "draw"), ["draw 0"]);
}

#[test]
fn a_caret_focused_by_request_wakes_the_loop_to_blink() {
    let (shell, log) = form();
    shell.driver.borrow_mut().platform.blink = Some(Duration::from_millis(500));
    // The field has focus from the window's, so it blinks once the interval is known.
    shell.deliver(MAIN, Input::Settings);
    assert_eq!(run_form(&shell), Next::Wait);
    assert_eq!(lines(&log, "deadline"), ["deadline 500"]);
    focus(&shell, "go");
    assert_eq!(lines(&log, "deadline"), ["deadline none"]);
    // A request settled after the frame's tick moves the caret with no input to follow.
    focus(&shell, "name");
    assert_eq!(lines(&log, "deadline"), ["deadline 500"]);
}

/// Rows taller than the window, in a scroll view.
struct Rows;

impl Component for Rows {
    type Message = ();

    fn update(&mut self, _: (), _: &Context<Self>) {}

    fn view(&self, _: &ViewContext<Self>) -> Element {
        let rows = (0..10).map(|row| button(format!("Row {row}")).height(Length::Fixed(40.0)));
        scroll_view(column().children(rows)).into()
    }
}

#[test]
fn the_root_can_wait_without_windows_and_reopen_after_close() {
    struct App(bool);

    impl Component for App {
        type Message = bool;

        fn start(&mut self, cx: &Context<Self>) {
            let timer = cx.timer(Duration::from_secs(1));
            cx.spawn(async move {
                timer.await;
                true
            })
            .detach();
        }

        fn update(&mut self, open: bool, cx: &Context<Self>) {
            self.0 = open;
            if !open {
                self.start(cx);
            }
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            windows(
                self.0
                    .then(|| window(label("Open")).on_close(cx.callback(|_| false))),
            )
        }
    }

    assert!(new_ui(App(false)).exiting());
    let log = Log::default();
    let app = Application::new("app").keep_alive(true);
    let ui = Ui::new(
        TextSystem,
        App(false),
        app.keep_alive,
        base(),
        Waker::noop().clone(),
        Default::default(),
    );
    let shell = Rc::new(Shell::new(ui, Fake::new(&log), app));
    for second in 1..=2 {
        assert_eq!(shell.frame(), Next::Wait);
        shell.step(|driver| {
            assert_eq!(driver.ui.windows().count(), 0);
            assert_eq!(driver.platform.deadline, Some(at(second * 1000)));
            driver.platform.elapsed = Duration::from_millis(second * 1000);
        });
        assert_eq!(shell.frame(), Next::Wait);
        let id = shell.step(|driver| driver.ui.windows().next().unwrap());
        shell.deliver(id, Input::Close);
    }
    assert_eq!(shell.frame(), Next::Wait);
    let mut events = take(&log);
    events.retain(|line| line.starts_with("show ") || line.starts_with("destroy "));
    assert_eq!(events, ["show 0", "destroy 0", "show 1", "destroy 1"]);
    shell.step(|driver| driver.ui.exit());
    assert_eq!(shell.frame(), Next::Exit);
}

#[test]
fn six_determinate_progress_bars_draw_only_on_their_one_second_ticks() {
    struct Progress(u32);

    impl Component for Progress {
        type Message = ();

        fn start(&mut self, cx: &Context<Self>) {
            cx.spawn(cx.timer(Duration::from_secs(1))).detach();
        }

        fn update(&mut self, (): (), cx: &Context<Self>) {
            self.0 += 1;
            self.start(cx);
        }

        fn view(&self, _: &ViewContext<Self>) -> Element {
            column()
                .children((0..6).map(|_| progress_bar(self.0 as f32 / 600.0)))
                .into()
        }
    }

    let log = Log::default();
    let mut fake = Fake::new(&log);
    fake.animate = true;
    fake.pixels = Vector2::new(600.0, 100.0);
    let shell = Rc::new(Shell::new(
        new_ui(Progress(0)),
        fake,
        Application::new("app"),
    ));
    shell.step(|driver| driver.motion());
    assert_eq!(shell.frame(), Next::Wait);
    assert_eq!(lines(&log, "draw"), ["draw 0"]);
    for second in 1..=10 {
        let due = second * 1000;
        assert_eq!(shell.driver.borrow().platform.deadline, Some(at(due)));
        shell.driver.borrow_mut().platform.elapsed = Duration::from_millis(due - 1);
        assert_eq!(shell.frame(), Next::Wait);
        assert!(lines(&log, "draw").is_empty());

        shell.driver.borrow_mut().platform.elapsed = Duration::from_millis(due);
        let mut next = shell.frame();
        assert_eq!(shell.driver.borrow().ui.component().0, second as u32);
        assert_eq!(lines(&log, "draw"), ["draw 0"]);
        // The update starts the next timer. Polling it must not draw a second frame.
        if next == Next::Frame {
            next = shell.frame();
            assert!(lines(&log, "draw").is_empty());
        }
        assert_eq!(next, Next::Wait);
    }
}

#[test]
fn a_drawing_wakes_the_idle_window_at_its_earliest_request() {
    let log = Log::default();
    let ui = fixed(|_| {
        let plot = |ms| {
            drawing(move |draw| {
                if draw.now() < at(ms) {
                    draw.request_frame_at(at(ms));
                }
            })
            .width(Length::Fixed(50.0))
            .height(Length::Fixed(50.0))
        };
        row().child(plot(30)).child(plot(80)).into()
    });
    let shell = Rc::new(Shell::new(ui, Fake::new(&log), Application::new("app")));
    for (ms, due, count) in [
        (0, Some(30), 1),
        (29, Some(30), 0),
        (30, Some(80), 1),
        (95, None, 1),
        (120, None, 0),
    ] {
        shell.driver.borrow_mut().platform.elapsed = Duration::from_millis(ms);
        assert_eq!(shell.frame(), Next::Wait);
        assert_eq!(shell.driver.borrow().platform.deadline, due.map(at));
        assert_eq!(lines(&log, "draw").len(), count);
    }
}

#[test]
fn hiding_pauses_frame_requests_without_blocking_another_window_or_losing_damage() {
    let log = Log::default();
    let ui = fixed(|_| {
        windows([
            window(drawing(|draw| draw.request_frame_at(at(30)))),
            window(label("Other")),
        ])
    });
    let shell = Rc::new(Shell::new(ui, Fake::new(&log), Application::new("app")));
    assert_eq!(shell.frame(), Next::Wait);
    assert_eq!(shell.driver.borrow().platform.deadline, Some(at(30)));
    take(&log);

    let visible = |show| {
        shell.driver.borrow_mut().platform.pixels = if show {
            Vector2::new(200.0, 100.0)
        } else {
            Vector2::zero()
        };
        shell.deliver(MAIN, Input::Visibility);
    };
    visible(false);
    assert_eq!(shell.frame(), Next::Wait);
    assert_eq!(shell.driver.borrow().platform.deadline, None);
    shell.driver.borrow_mut().platform.elapsed = Duration::from_millis(40);
    shell.deliver(MAIN, Input::Paint);
    shell.deliver(WindowId(1), Input::Paint);
    assert_eq!(shell.frame(), Next::Wait);
    assert_eq!(lines(&log, "draw"), ["draw 1"]);

    visible(true);
    assert_eq!(shell.frame(), Next::Frame);
    assert_eq!(lines(&log, "draw"), ["draw 0"]);
    visible(false);
    assert_eq!(shell.frame(), Next::Wait);
    assert_eq!(shell.driver.borrow().platform.deadline, None);
    assert!(lines(&log, "draw").is_empty());
}

#[test]
fn a_wheel_glide_draws_a_frame_per_display_refresh_until_it_ends() {
    let log = Log::default();
    let mut fake = Fake::new(&log);
    fake.animate = true;
    let shell = Rc::new(Shell::new(new_ui(Rows), fake, Application::new("app")));
    assert_eq!(shell.frame(), Next::Wait);
    shell.deliver(MAIN, Input::Settings);
    let top = |shell: &Rc<Shell<Rows, Fake>>| {
        let driver = shell.driver.borrow();
        driver.ui.root(MAIN).children[0].children[0].bounds.top
    };
    let wheel = Event::Wheel {
        point: Vector2::new(100.0, 50.0),
        amount: WheelAmount::Lines(-3.0),
        notches: -1.0,
        axis: Axis::Vertical,
        ctrl: false,
    };
    shell.deliver(MAIN, Input::Event(wheel));

    // The fake surface is always ready. Advance one refresh per frame until the glide reaches
    // the target, three lines down, and the scroll bar fades.
    let mut moved = 0;
    let mut last = top(&shell);
    for frame in 0.. {
        assert!(frame < 60);
        shell.driver.borrow_mut().platform.elapsed += Duration::from_millis(16);
        let next = shell.frame();
        let now = top(&shell);
        assert!(now <= last);
        moved += usize::from(now < last);
        last = now;
        if next == Next::Wait {
            break;
        }
        assert_eq!(next, Next::Frame);
    }
    assert!(moved > 2);
    assert_eq!(last, -48.0);
}
