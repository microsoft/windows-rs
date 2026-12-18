use super::*;
use crate::driver::Input;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::task::Poll;

type Log = Rc<RefCell<Vec<String>>>;
type Hooks = Rc<RefCell<Vec<Box<dyn FnOnce()>>>>;
type Probes = Rc<Shell<Probe, Fake>>;

/// A platform that logs what it is asked to do, with input to deliver when given calls are made.
struct Fake {
    log: Log,
    calls: Vec<String>,
    /// Input delivered while making the first call with the given log line.
    reentry: VecDeque<(String, WindowId, Input)>,
    offscreen: Offscreen,
    surfaces: Vec<WindowId>,
    titles: Vec<(WindowId, String)>,
    active: Option<WindowId>,
    /// Owners with a file dialog open.
    open: Vec<WindowId>,
    /// The client size in device pixels and scale that `refresh` reads.
    pixels: Vector2,
    scale: f32,
    fail: bool,
}

impl Fake {
    fn queue(&mut self, call: String) {
        self.calls.push(call);
    }
}

impl Platform for Fake {
    type Call = String;

    fn perform<C: Component>(shell: &Rc<Shell<C, Self>>, call: String) -> Result<()> {
        // Calls are made with the driver free, so the input they cause is applied at once.
        assert!(!shell.busy());
        let reentry = {
            let mut driver = shell.driver.borrow_mut();
            let fake = &mut driver.platform;
            fake.log.borrow_mut().push(call.clone());
            let position = fake.reentry.iter().position(|(line, ..)| *line == call);
            position.map(|position| fake.reentry.remove(position).unwrap())
        };
        if let Some((_, id, input)) = reentry {
            shell.deliver(id, input);
        }
        Ok(())
    }

    fn take_calls(&mut self) -> Vec<String> {
        std::mem::take(&mut self.calls)
    }

    fn now(&self) -> Instant {
        base()
    }

    fn set_deadline(&mut self, _: Option<Instant>) {}

    fn appearance(&self) -> (bool, Option<theme::SystemColors>) {
        (false, None)
    }

    fn motion(&self) -> (Option<Duration>, bool) {
        (None, false)
    }

    fn create(&mut self, id: WindowId, _: WindowSpec) {
        self.queue(format!("create {}", id.0));
    }

    fn refresh(&mut self, _: WindowId) -> (Vector2, f32) {
        (self.pixels, self.scale)
    }

    fn show(&mut self, id: WindowId, _: bool) {
        self.queue(format!("show {}", id.0));
    }

    fn destroy(&mut self, id: WindowId) {
        self.queue(format!("destroy {}", id.0));
    }

    fn forget(&mut self, id: WindowId) {
        self.queue(format!("forget {}", id.0));
    }

    fn set_title(&mut self, id: WindowId, title: &str) {
        if self.titles.iter().any(|(w, t)| *w == id && t == title) {
            return;
        }
        self.titles.retain(|(w, _)| *w != id);
        self.titles.push((id, title.to_string()));
        self.queue(format!("title {} {title}", id.0));
    }

    fn set_style(&mut self, _: WindowId, _: WindowStyle) {}

    fn set_dark(&mut self, _: WindowId, _: bool) {}

    fn activate(&mut self, id: WindowId) {
        self.queue(format!("activate {}", id.0));
    }

    fn active(&self) -> Option<WindowId> {
        self.active
    }

    fn capture(&mut self, _: WindowId, _: Option<bool>, _: bool) {}

    fn text_input(&mut self, _: WindowId, _: Option<((NodeId, u64), Rect, f32)>, _: bool) {}

    fn cursor(&mut self, _: WindowId, _: Option<Cursor>) {}

    fn placement(&self, _: WindowId) -> Option<Placement> {
        Some(Placement::default())
    }

    fn dialog_open(&mut self, owner: WindowId) -> bool {
        self.open.contains(&owner)
    }

    fn show_dialog(&mut self, owner: WindowId, request: FileRequest) {
        self.open.push(owner);
        self.log.borrow_mut().push(format!("dialog {}", owner.0));
        FileState::complete(&request.state, Ok(None));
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
        paint: &mut dyn FnMut(&dyn Surface),
    ) -> Result<Drawn> {
        if !create && !self.surfaces.contains(&id) {
            return Ok(Drawn::Skipped);
        }
        if self.fail {
            return Err(windows_core::Error::from_hresult(windows_core::HRESULT(-1)));
        }
        if !self.surfaces.contains(&id) {
            self.surfaces.push(id);
        }
        self.offscreen.draw(size, scale, paint)?;
        self.log.borrow_mut().push(format!("draw {}", id.0));
        Ok(Drawn::Presented)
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
    Choose(Option<u64>),
    Chosen,
}

impl Component for Probe {
    type Message = ProbeMessage;

    fn update(&mut self, message: ProbeMessage, cx: &mut Context<Self>) {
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
            ProbeMessage::Exit => cx.exit(),
            ProbeMessage::Title => self.titles = true,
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
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        windows(self.windows.iter().map(|&key| {
            let title = if self.titles { "B" } else { "A" };
            let window = window(label("content"))
                .key(key)
                .title(title)
                .size(200.0, 100.0);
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
        log: Rc::clone(&log),
        hooks: Rc::clone(&hooks),
        tasks: Vec::new(),
    });
    let fake = Fake {
        log: Rc::clone(&log),
        calls: Vec::new(),
        reentry: VecDeque::new(),
        offscreen: Offscreen::new().unwrap(),
        surfaces: Vec::new(),
        titles: Vec::new(),
        active: None,
        open: Vec::new(),
        pixels: Vector2::new(200.0, 100.0),
        scale: 1.0,
        fail: false,
    };
    let shell = Rc::new(Shell::new(ui, fake, Application::new("app")));
    (shell, log, hooks)
}

/// Sends a message to the component and applies it, as a callback would.
fn post(shell: &Probes, message: ProbeMessage) {
    shell
        .step(|driver| {
            driver.ui.queue(message);
            driver.ui.update();
        })
        .unwrap();
}

/// Runs frames until one waits or exits, and returns that one.
fn run(shell: &Probes) -> Next {
    for _ in 0..20 {
        let next = shell.frame().unwrap();
        if next != Next::Frame {
            return next;
        }
    }
    panic!("frames did not settle");
}

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

/// Takes the log without the lines every frame adds.
fn outcomes(log: &Log) -> Vec<String> {
    let mut lines = take(log);
    lines.retain(|line| !["draw", "title", "raise"].contains(&line.split(' ').next().unwrap()));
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
        take(&log),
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
fn closing_every_window_ignores_input_caused_by_the_destruction() {
    let (shell, log, _) = probe(2);
    assert_eq!(run(&shell), Next::Wait);
    take(&log);
    // Destroying a window moves activation to another, whose input must not reach the
    // application once the loop has ended, even when it ended without exiting.
    reenter(&shell, "destroy 0", 1, Input::Close);
    shell.close_all().unwrap();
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
    assert_eq!(shell.frame().unwrap(), Next::Exit);
    assert!(log.borrow().iter().all(|line| !line.starts_with("draw")));
}

#[test]
fn exit_ends_the_loop_without_another_frame() {
    let (shell, log, _) = probe(1);
    run(&shell);
    take(&log);
    post(&shell, ProbeMessage::Exit);
    assert_eq!(shell.frame().unwrap(), Next::Exit);
    assert!(log.borrow().iter().all(|line| !line.starts_with("draw")));
}

#[test]
fn a_destroyed_window_exits_and_drops_its_queued_input() {
    let (shell, log, hooks) = probe(2);
    run(&shell);
    take(&log);
    let weak = weak(&shell);
    hook(&hooks, move || {
        let shell = weak.upgrade().unwrap();
        shell.deliver(WindowId(1), Input::Close);
        shell.deliver(MAIN, Input::Close);
        shell.destroyed(WindowId(1));
    });
    post(&shell, ProbeMessage::Hook);
    assert_eq!(shell.frame().unwrap(), Next::Exit);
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
fn a_failed_frame_while_resizing_is_returned_by_the_next_frame() {
    let (shell, log, _) = probe(1);
    run(&shell);
    take(&log);
    shell.driver.borrow_mut().platform.fail = true;
    let size = Vector2::new(120.0, 60.0);
    shell.deliver(MAIN, Input::Resize { size, scale: 1.0 });
    shell.driver.borrow_mut().platform.fail = false;
    assert!(shell.frame().is_err());
    assert_eq!(run(&shell), Next::Wait);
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
    assert_eq!(shell.frame().unwrap(), Next::Exit);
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
    assert_eq!(shell.frame().unwrap(), Next::Frame);
    assert_eq!(outcomes(&log), ["close 0"]);
    assert_eq!(shell.frame().unwrap(), Next::Wait);
    assert_eq!(outcomes(&log), ["chosen"]);
}
