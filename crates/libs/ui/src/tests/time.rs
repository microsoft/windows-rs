use super::*;

pub(super) struct Clock {
    start: Vec<u64>,
    tasks: Vec<Task>,
    log: Vec<u64>,
}

pub(super) enum ClockMessage {
    Fired(u64),
    /// Starts a task that fires after the given milliseconds.
    After(u64),
    Detach(u64),
    Cancel,
    /// Starts a detached task that raises `Cancel` after the given milliseconds.
    CancelAfter(u64),
    /// Doubles the value on another thread once the receiver gets a message.
    Background(u64, std::sync::mpsc::Receiver<()>),
    /// Starts a task that wakes itself twice on every poll and never finishes, counting its
    /// polls.
    Spin(Rc<Cell<u32>>),
    /// Logs the value, then starts a task that returns the next lower value until zero.
    Chain(u64),
}

impl Clock {
    fn after(context: &Context<Self>, ms: u64) -> Task {
        let timer = context.timer(Duration::from_millis(ms));
        context.spawn(async move {
            timer.await;
            ClockMessage::Fired(ms)
        })
    }
}

impl Component for Clock {
    type Message = ClockMessage;

    fn start(&mut self, context: &mut Context<Self>) {
        for ms in self.start.clone() {
            self.tasks.push(Self::after(context, ms));
        }
    }

    fn update(&mut self, message: ClockMessage, context: &mut Context<Self>) {
        match message {
            ClockMessage::Fired(ms) => self.log.push(ms),
            ClockMessage::After(ms) => self.tasks.push(Self::after(context, ms)),
            ClockMessage::Detach(ms) => Self::after(context, ms).detach(),
            ClockMessage::Cancel => self.tasks.clear(),
            ClockMessage::CancelAfter(ms) => {
                let timer = context.timer(Duration::from_millis(ms));
                context
                    .spawn(async move {
                        timer.await;
                        ClockMessage::Cancel
                    })
                    .detach();
            }
            ClockMessage::Background(value, gate) => {
                let work = background(move || {
                    gate.recv().unwrap();
                    value * 2
                });
                self.tasks
                    .push(context.spawn(async move { ClockMessage::Fired(work.await) }));
            }
            ClockMessage::Spin(polls) => {
                self.tasks
                    .push(context.spawn(std::future::poll_fn(move |cx| {
                        polls.set(polls.get() + 1);
                        cx.waker().wake_by_ref();
                        cx.waker().wake_by_ref();
                        std::task::Poll::Pending
                    })));
            }
            ClockMessage::Chain(value) => {
                self.log.push(value);
                if value > 0 {
                    self.tasks
                        .push(context.spawn(async move { ClockMessage::Chain(value - 1) }));
                }
            }
        }
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        label("clock").into()
    }
}

pub(super) fn clock(start: &[u64]) -> Ui<Clock> {
    new_ui(Clock {
        start: start.to_vec(),
        tasks: Vec::new(),
        log: Vec::new(),
    })
}

pub(super) fn at(ms: u64) -> Instant {
    base() + Duration::from_millis(ms)
}

#[test]
fn timers_follow_the_window_clock_in_deadline_order() {
    let mut ui = clock(&[30, 10]);
    ui.tick(base());
    assert_eq!(ui.deadline(), Some(at(10)));
    ui.tick(at(9));
    assert!(ui.component().log.is_empty());
    ui.tick(at(10));
    assert_eq!(ui.component().log, [10]);
    assert_eq!(ui.deadline(), Some(at(30)));
    // Both deadlines have passed by the time a later tick runs, and they fire in order.
    ui.queue(ClockMessage::After(5));
    ui.update();
    assert_eq!(ui.deadline(), Some(at(15)));
    ui.tick(at(40));
    assert_eq!(ui.component().log, [10, 5, 30]);
    assert_eq!(ui.deadline(), None);
    // The clock never moves backward, so a timer started now is relative to 40 ms.
    ui.tick(at(20));
    ui.queue(ClockMessage::After(1));
    ui.update();
    assert_eq!(ui.deadline(), Some(at(41)));
}

#[test]
fn input_after_idle_measures_from_the_clock_the_host_advances_to() {
    let mut ui = clock(&[]);
    ui.tick(base());
    // The host advances the clock to the time of the input before applying it, so a timer the
    // input starts waits its whole duration.
    ui.advance(at(1000));
    ui.queue(ClockMessage::After(5));
    ui.update();
    assert_eq!(ui.deadline(), Some(at(1005)));
    ui.tick(at(1004));
    assert!(ui.component().log.is_empty());
    ui.tick(at(1005));
    assert_eq!(ui.component().log, [5]);
    // The clock never moves backward.
    ui.advance(at(500));
    ui.queue(ClockMessage::After(1));
    ui.update();
    assert_eq!(ui.deadline(), Some(at(1006)));
}

#[test]
fn dropping_a_task_cancels_it_and_detaching_lets_it_finish() {
    let mut ui = clock(&[10]);
    ui.queue(ClockMessage::Detach(20));
    ui.update();
    ui.queue(ClockMessage::Cancel);
    ui.update();
    assert_eq!(ui.deadline(), Some(at(20)));
    ui.tick(at(50));
    assert_eq!(ui.component().log, [20]);
    assert_eq!(ui.deadline(), None);
}

#[test]
fn detaching_a_task_releases_its_handle() {
    let executor = Executor::new(base(), Waker::noop().clone());
    let live = Rc::new(Cell::new(true));
    let polls = Rc::new(Cell::new(0));
    let counted = Rc::clone(&polls);
    executor
        .spawn(std::future::poll_fn(move |_| {
            counted.set(counted.get() + 1);
            std::task::Poll::<()>::Pending
        }))
        .live(Rc::clone(&live))
        .detach();
    assert_eq!(Rc::strong_count(&live), 1);
    // The future keeps running and its result is still wanted.
    executor.run(base());
    assert_eq!(polls.get(), 1);
    assert!(live.get());
}

#[test]
fn dropping_a_task_discards_its_result_waiting_in_the_queue() {
    let mut ui = clock(&[10]);
    ui.queue(ClockMessage::CancelAfter(5));
    ui.update();
    // Both timers expire in one turn, so Cancel and the held task's result are queued together
    // and Cancel drops the task before its result is delivered.
    ui.tick(at(10));
    assert!(ui.component().log.is_empty());
    assert!(!ui.busy());
    // A detached task's result is still delivered.
    ui.queue(ClockMessage::Detach(10));
    ui.queue(ClockMessage::CancelAfter(5));
    ui.update();
    ui.tick(at(20));
    assert_eq!(ui.component().log, [10]);
}

#[test]
fn background_results_wake_the_host_and_arrive_as_messages() {
    struct Channel(std::sync::Mutex<std::sync::mpsc::Sender<()>>);
    impl std::task::Wake for Channel {
        fn wake(self: Arc<Self>) {
            _ = self.0.lock().unwrap().send(());
        }
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    let waker = Arc::new(Channel(std::sync::Mutex::new(sender))).into();
    let component = Clock {
        start: Vec::new(),
        tasks: Vec::new(),
        log: Vec::new(),
    };
    let mut ui = Ui::new(TextSystem, component, base(), waker);
    let (open, gate) = std::sync::mpsc::channel();
    ui.queue(ClockMessage::Background(21, gate));
    ui.update();
    // The task is waiting for the result, so finishing the work must wake the host.
    assert!(ui.component().log.is_empty());
    open.send(()).unwrap();
    // Bounds a failure; the result normally arrives at once.
    receiver.recv_timeout(Duration::from_secs(10)).unwrap();
    ui.tick(base());
    assert_eq!(ui.component().log, [42]);
}
#[test]
fn a_task_that_keeps_waking_is_polled_once_per_turn() {
    let mut ui = clock(&[]);
    let polls = Rc::new(Cell::new(0));
    ui.queue(ClockMessage::Spin(polls.clone()));
    // Returns even though the task is always ready, so the host can handle input and draw.
    ui.update();
    assert_eq!(polls.get(), 1);
    assert!(ui.busy());
    ui.tick(base());
    assert_eq!(polls.get(), 2);
    ui.tick(base());
    assert_eq!(polls.get(), 3);
    assert!(ui.busy());
    ui.queue(ClockMessage::Cancel);
    ui.update();
    assert!(!ui.busy());
}

#[test]
fn a_chain_of_messages_advances_one_step_per_turn() {
    let mut ui = clock(&[]);
    ui.queue(ClockMessage::Chain(3));
    ui.update();
    // The message, its task, and the task's message.
    assert_eq!(ui.component().log, [3, 2]);
    assert!(ui.busy());
    ui.update();
    assert_eq!(ui.component().log, [3, 2, 1]);
    ui.update();
    assert_eq!(ui.component().log, [3, 2, 1, 0]);
    assert!(!ui.busy());
}

#[test]
fn a_task_dropped_during_its_own_poll_is_not_polled_again() {
    let executor = Executor::new(base(), Waker::noop().clone());
    let handle: Rc<RefCell<Option<Task>>> = Rc::default();
    let polls = Rc::new(Cell::new(0));
    let timer = executor.timer(Duration::from_millis(10));
    let (inner, counted) = (Rc::clone(&handle), Rc::clone(&polls));
    let task = executor.spawn(async move {
        counted.set(counted.get() + 1);
        let own = inner.borrow_mut().take();
        drop(own);
        timer.await;
        counted.set(counted.get() + 1);
    });
    *handle.borrow_mut() = Some(task);
    executor.run(base());
    assert_eq!(polls.get(), 1);
    // The cancelled future, and with it the timer, is gone.
    assert_eq!(executor.deadline(), None);
    executor.run(at(20));
    assert_eq!(polls.get(), 1);
}

#[test]
fn dropping_a_task_drops_the_tasks_its_future_owns() {
    let executor = Executor::new(base(), Waker::noop().clone());
    let timer = executor.timer(Duration::from_millis(10));
    let inner = executor.spawn(timer);
    let outer = executor.spawn(async move {
        let _inner = inner;
        std::future::pending::<()>().await;
    });
    executor.run(base());
    assert_eq!(executor.deadline(), Some(at(10)));
    drop(outer);
    assert_eq!(executor.deadline(), None);
}

/// A focused, empty form field in a focused window whose caret blinks every 500 ms.
pub(super) fn blinking() -> Ui<Form> {
    let mut ui = form(Policy::Accept);
    send(&mut ui, Event::FocusIn);
    ui.set_caret_blink(Some(Duration::from_millis(500)));
    ui.tick(base());
    ui
}

/// Whether a frame draws the caret at the start of the empty field.
pub(super) fn caret_drawn(ui: &mut Ui<Form>) -> bool {
    let bounds = ui.root(MAIN).children[0].bounds;
    let x = (bounds.left + Metrics::STANDARD.field_padding_x) as u32;
    let y = ((bounds.top + bounds.bottom) / 2.0) as u32;
    let [a, b, c, d, fill] = colors(
        ui,
        [(x - 1, y), (x, y), (x + 1, y), (x + 2, y), (x + 30, y)],
    );
    [a, b, c, d].iter().any(|pixel| pixel != &fill)
}

#[test]
fn caret_blinks_on_the_window_clock() {
    let mut ui = blinking();
    assert!(caret_drawn(&mut ui));
    assert_eq!(ui.deadline(), Some(at(500)));
    ui.tick(at(499));
    assert!(!ui.needs_frame(MAIN));
    ui.tick(at(500));
    assert!(ui.needs_frame(MAIN));
    assert!(!caret_drawn(&mut ui));
    assert_eq!(ui.deadline(), Some(at(1000)));
    // A late tick lands in whichever half the clock is in.
    ui.tick(at(2250));
    assert!(caret_drawn(&mut ui));
    assert_eq!(ui.deadline(), Some(at(2500)));
}

#[test]
fn typing_or_moving_the_caret_restarts_the_blink_shown() {
    let mut ui = blinking();
    ui.tick(at(500));
    assert!(!caret_drawn(&mut ui));
    // Delete at the end of the text neither moves the caret nor changes the text.
    key(&mut ui, VirtualKey::Delete, false);
    assert!(caret_drawn(&mut ui));
    ui.tick(at(600));
    assert_eq!(ui.deadline(), Some(at(1100)));

    type_text(&mut ui, "abc");
    ui.tick(at(700));
    assert_eq!(ui.deadline(), Some(at(1200)));
    ui.tick(at(1200));
    // A shorter value set from outside moves the caret without any input event.
    set_value(&mut ui, "a");
    assert_eq!(field(&mut ui).caret, 1);
    ui.tick(at(1300));
    assert_eq!(ui.deadline(), Some(at(1800)));
}

#[test]
fn the_caret_does_not_blink_without_a_focused_window_or_with_a_selection() {
    let mut ui = blinking();
    send(&mut ui, Event::FocusOut);
    ui.tick(at(100));
    assert_eq!(ui.deadline(), None);
    send(&mut ui, Event::FocusIn);
    ui.tick(at(200));
    assert_eq!(ui.deadline(), Some(at(700)));

    type_text(&mut ui, "ab");
    ctrl(&mut ui, VirtualKey::Letter(b'A'));
    ui.tick(at(300));
    assert_eq!(ui.deadline(), None);
    key(&mut ui, VirtualKey::End, false);
    ui.tick(at(400));
    assert_eq!(ui.deadline(), Some(at(900)));

    ui.set_caret_blink(None);
    ui.tick(at(2000));
    assert_eq!(ui.deadline(), None);
}

#[test]
fn wheel_glides_with_ease_out_and_accumulates() {
    let mut ui = rows(100);
    present(&mut ui);
    ui.set_animate(true);

    wheel(&mut ui, WheelAmount::Lines(-3.0));
    assert_eq!(list(&ui).offset, 0.0);
    assert!(ui.animating());

    // The glide starts at the next tick, so an idle gap before the wheel is not skipped, and its
    // first step is one frame in, so that frame already moves.
    ui.tick(at(1000));
    let first = list(&ui).offset;
    assert!(first > 0.0 && first < 90.0);
    assert_eq!(ui.deadline(), Some(at(1016)));
    ui.tick(at(1059));
    assert_eq!(list(&ui).offset, 78.75);
    assert!(ui.needs_frame(MAIN));

    // Another notch extends the target from where the content is.
    wheel(&mut ui, WheelAmount::Lines(-3.0));
    ui.tick(at(1059));
    ui.tick(at(1133));
    assert!(list(&ui).offset > 160.0 && list(&ui).offset < 180.0);
    ui.tick(at(1209));
    assert_eq!(list(&ui).offset, 180.0);
    assert!(!ui.animating());
    assert_eq!(ui.deadline(), None);

    // Turning animation off finishes a glide at once.
    wheel(&mut ui, WheelAmount::Lines(-3.0));
    ui.tick(at(1300));
    ui.set_animate(false);
    assert_eq!(list(&ui).offset, 270.0);
    assert!(!ui.animating());
}

#[test]
fn keyboard_scrolling_cancels_a_glide() {
    let mut ui = rows(100);
    present(&mut ui);
    ui.set_animate(true);
    key(&mut ui, VirtualKey::Tab, false);

    wheel(&mut ui, WheelAmount::Lines(-3.0));
    ui.tick(at(2000));
    ui.tick(at(2075));
    key(&mut ui, VirtualKey::Home, false);
    ui.tick(at(2300));
    assert_eq!(list(&ui).offset, 0.0);
    assert!(!ui.animating());
}

#[test]
fn wheel_chains_from_the_inner_target_during_a_glide() {
    let mut ui = scroller(true);
    wheel_at(&mut ui, Vector2::new(50.0, 150.0), -25.0);
    assert_eq!(offsets(&ui), [400.0, 0.0]);
    ui.set_animate(true);

    // The inner view is still at its start, but heading for its end, so the next notch goes
    // to the outer view.
    wheel_at(&mut ui, Vector2::new(50.0, 50.0), -10.0);
    wheel_at(&mut ui, Vector2::new(50.0, 50.0), -1.0);
    ui.tick(at(3000));
    ui.tick(at(3200));
    assert_eq!(offsets(&ui), [416.0, 100.0]);
}

pub(super) fn fading_button(_: bool) -> Element {
    column()
        .align(Align::Start)
        .child(
            row()
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(40.0))
                .padding(5.0)
                .align(Align::Start)
                .style(Style::new().fill(Color::rgb(255, 0, 0)))
                .hover(Style::new().fill(Color::rgb(0, 0, 255)))
                .on_click(Callback::new(|()| {}))
                .child(
                    row()
                        .width(Length::Fixed(20.0))
                        .height(Length::Fixed(20.0))
                        .hover(Style::new().fill(Color::rgb(0, 255, 0))),
                ),
        )
        .into()
}

#[test]
fn state_styles_fade_between_states() {
    let mut ui = fixed(fading_button);
    ui.set_animate(true);
    let points = [(90, 30), (15, 15)];
    let (red, blue, green) = ([255, 0, 0], [0, 0, 255], [0, 255, 0]);

    ui.tick(at(5000));
    assert_eq!(colors(&mut ui, points), [red, red]);
    assert!(!ui.animating());

    send(&mut ui, Event::PointerMove(Vector2::new(90.0, 30.0)));
    ui.tick(at(5000));
    assert_eq!(colors(&mut ui, points), [red, red]);
    assert!(ui.animating());
    assert_eq!(ui.deadline(), Some(at(5016)));

    // Halfway, the outer fill is between red and blue, and the inner stack, which has no resting
    // fill, fades in over it with its parent.
    ui.tick(at(5041));
    assert!(ui.needs_frame(MAIN));
    let [outer, inner] = colors(&mut ui, points);
    assert!((110..150).contains(&outer[0]) && (110..150).contains(&outer[2]));
    assert_eq!(outer[1], 0);
    assert!(inner[1] > 100 && inner[1] < 255 && inner[0] < outer[0]);

    ui.tick(at(5083));
    assert_eq!(colors(&mut ui, points), [blue, green]);
    assert!(!ui.animating());
    assert_eq!(ui.deadline(), None);

    // Without animation, changes are immediate.
    ui.set_animate(false);
    send(&mut ui, Event::PointerMove(Vector2::new(200.0, 200.0)));
    ui.tick(at(5100));
    assert_eq!(colors(&mut ui, points), [red, red]);
    assert!(!ui.animating());
}

#[test]
fn a_window_without_area_does_not_animate_a_fade() {
    // The host draws nothing in a minimized window, so a fade there needs no frames.
    let mut ui = fixed(fading_button);
    ui.set_animate(true);
    ui.tick(at(7000));
    colors(&mut ui, [(90, 30)]);
    send(&mut ui, Event::PointerMove(Vector2::new(90.0, 30.0)));
    ui.tick(at(7040));
    colors(&mut ui, [(90, 30)]);
    assert!(ui.animating());
    ui.resize(MAIN, Vector2::zero());
    assert!(!ui.animating());
}

#[test]
fn turning_animation_off_finishes_a_fade() {
    let mut ui = fixed(fading_button);
    ui.set_animate(true);
    let points = [(90, 30)];
    ui.tick(at(6000));
    colors(&mut ui, points);
    send(&mut ui, Event::PointerMove(Vector2::new(90.0, 30.0)));
    ui.tick(at(6040));
    colors(&mut ui, points);
    ui.set_animate(false);
    assert!(ui.needs_frame(MAIN));
    assert_eq!(colors(&mut ui, points), [[0, 0, 255]]);
    assert!(!ui.animating());
}
