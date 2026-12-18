//! The single-threaded executor behind [`Context::spawn`] and [`Context::timer`].
//!
//! It runs on a clock the host passes in (`Ui::tick`, `Ui::advance`); the core never reads the
//! real clock, so tests use virtual instants. Before applying input, an accessibility action, or a
//! close request, the host moves the clock to the current time without running tasks, so a timer
//! or animation an update starts after idle measures from the input's time, not the last frame's.
//! A dropped task's result is discarded even if it is already queued, checked at delivery, since
//! an earlier message in the batch may drop it. Removed futures are dropped outside executor
//! borrows, since dropping one can run arbitrary code.

use super::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context as PollContext, Poll, Wake};

type LocalFuture = Pin<Box<dyn Future<Output = ()>>>;

/// Cleared when a task is dropped, so its result is not delivered.
pub(crate) type Live = Rc<Cell<bool>>;

/// Runs a window's futures on its UI thread against a clock the host advances.
///
/// Wakers may be called from any thread. They record the task as ready and call the host's
/// waker, which wakes the UI thread to call [`run`](Executor::run).
pub(crate) struct Executor(Rc<Shared>);

struct Shared {
    now: Cell<Instant>,
    next_id: Cell<u64>,
    tasks: RefCell<HashMap<u64, Slot>>,
    timers: RefCell<BTreeMap<(Instant, u64), Waker>>,
    ready: Arc<Ready>,
}

enum Slot {
    Waiting(LocalFuture),
    /// The future is being polled; `cancelled` is set if its task is dropped meanwhile.
    Running {
        cancelled: bool,
    },
}

struct Ready {
    ids: Mutex<Queue>,
    host: Waker,
}

/// Ready tasks in the order they were woken, each once however often it was woken.
#[derive(Default)]
struct Queue {
    order: Vec<u64>,
    queued: HashSet<u64>,
}

impl Queue {
    fn push(&mut self, id: u64) {
        if self.queued.insert(id) {
            self.order.push(id);
        }
    }
}

struct TaskWaker {
    id: u64,
    ready: Arc<Ready>,
}

impl Wake for TaskWaker {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        let mut ids = self.ready.ids.lock().unwrap();
        let first = ids.order.is_empty();
        ids.push(self.id);
        drop(ids);
        if first {
            self.ready.host.wake_by_ref();
        }
    }
}

impl Executor {
    pub fn new(now: Instant, host: Waker) -> Self {
        Self(Rc::new(Shared {
            now: Cell::new(now),
            next_id: Cell::new(0),
            tasks: RefCell::default(),
            timers: RefCell::default(),
            ready: Arc::new(Ready {
                ids: Mutex::default(),
                host,
            }),
        }))
    }

    pub fn now(&self) -> Instant {
        self.0.now.get()
    }

    fn next_id(&self) -> u64 {
        let id = self.0.next_id.get();
        self.0.next_id.set(id + 1);
        id
    }

    pub fn spawn(&self, future: impl Future<Output = ()> + 'static) -> Task {
        let id = self.next_id();
        self.0
            .tasks
            .borrow_mut()
            .insert(id, Slot::Waiting(Box::pin(future)));
        self.0.ready.ids.lock().unwrap().push(id);
        Task {
            id,
            shared: Rc::downgrade(&self.0),
            live: None,
        }
    }

    pub fn timer(&self, duration: Duration) -> Timer {
        Timer {
            deadline: self.now() + duration,
            id: self.next_id(),
            shared: Rc::downgrade(&self.0),
        }
    }

    /// The earliest pending timer.
    pub fn deadline(&self) -> Option<Instant> {
        self.0.timers.borrow().keys().next().map(|(at, _)| *at)
    }

    /// Moves the clock forward to `now`, without waking timers or polling tasks.
    pub fn advance(&self, now: Instant) {
        self.0.now.set(self.now().max(now));
    }

    /// Advances the clock, wakes expired timers, and polls each task that is ready once. Tasks
    /// spawned or woken meanwhile wait for the next call, so a task that keeps waking itself
    /// does not hold the thread; [`busy`](Self::busy) reports them.
    pub fn run(&self, now: Instant) {
        self.advance(now);
        let expired = {
            let mut timers = self.0.timers.borrow_mut();
            let later = timers.split_off(&(self.now(), u64::MAX));
            std::mem::replace(&mut *timers, later)
        };
        for waker in expired.into_values() {
            waker.wake();
        }
        let ready = std::mem::take(&mut *self.0.ready.ids.lock().unwrap());
        for id in ready.order {
            self.poll(id);
        }
    }

    /// Whether tasks are ready to be polled.
    pub fn busy(&self) -> bool {
        !self.0.ready.ids.lock().unwrap().order.is_empty()
    }

    fn poll(&self, id: u64) {
        let future = {
            let mut tasks = self.0.tasks.borrow_mut();
            let Some(slot) = tasks.get_mut(&id) else {
                return;
            };
            match std::mem::replace(slot, Slot::Running { cancelled: false }) {
                Slot::Waiting(future) => future,
                // Reached only if the task's own poll runs the executor again.
                running @ Slot::Running { .. } => {
                    *slot = running;
                    return;
                }
            }
        };
        let mut future = future;
        let waker = Waker::from(Arc::new(TaskWaker {
            id,
            ready: Arc::clone(&self.0.ready),
        }));
        let poll = future.as_mut().poll(&mut PollContext::from_waker(&waker));
        let mut tasks = self.0.tasks.borrow_mut();
        let cancelled = matches!(tasks.get(&id), Some(Slot::Running { cancelled: true }));
        if poll.is_ready() || cancelled {
            tasks.remove(&id);
            drop(tasks);
            // Dropped without the borrow: the future may own other tasks.
            drop(future);
        } else {
            tasks.insert(id, Slot::Waiting(future));
        }
    }
}

/// A running future. Dropping it cancels the future; [`detach`](Task::detach) lets it run to
/// completion instead.
#[must_use = "dropping a task cancels it"]
pub struct Task {
    id: u64,
    shared: std::rc::Weak<Shared>,
    live: Option<Live>,
}

impl Task {
    pub(crate) fn live(mut self, live: Live) -> Self {
        self.live = Some(live);
        self
    }

    /// Lets the future run until it completes or the window closes.
    pub fn detach(mut self) {
        // Dropped without these, the handle neither cancels the future nor discards its result.
        self.shared = std::rc::Weak::new();
        self.live = None;
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        if let Some(live) = &self.live {
            live.set(false);
        }
        let Some(shared) = self.shared.upgrade() else {
            return;
        };
        let mut tasks = shared.tasks.borrow_mut();
        let removed = match tasks.get_mut(&self.id) {
            Some(Slot::Running { cancelled }) => {
                *cancelled = true;
                None
            }
            Some(Slot::Waiting(_)) => tasks.remove(&self.id),
            None => None,
        };
        drop(tasks);
        drop(removed);
    }
}

/// Completes once the window's clock reaches a deadline.
pub struct Timer {
    deadline: Instant,
    id: u64,
    shared: std::rc::Weak<Shared>,
}

impl Future for Timer {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut PollContext) -> Poll<()> {
        let Some(shared) = self.shared.upgrade() else {
            return Poll::Pending;
        };
        if shared.now.get() >= self.deadline {
            return Poll::Ready(());
        }
        shared
            .timers
            .borrow_mut()
            .insert((self.deadline, self.id), cx.waker().clone());
        Poll::Pending
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        if let Some(shared) = self.shared.upgrade() {
            shared.timers.borrow_mut().remove(&(self.deadline, self.id));
        }
    }
}

/// The result of work started with [`background`].
pub struct Background<T> {
    state: Arc<Mutex<(Option<T>, Option<Waker>)>>,
}

/// Runs `work` on a background thread now and returns a future for its result. Dropping the
/// future discards the result; the work still runs to completion. Inside a
/// [task](Context::spawn), this starts work after what the task awaited first, such as a
/// [timer](Context::timer), so the task delivers one message for both.
pub fn background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Background<T> {
    let state = Arc::new(Mutex::new((None, None::<Waker>)));
    let shared = Arc::clone(&state);
    spawn_background(Box::new(move || {
        let value = work();
        let waker = {
            let mut state = shared.lock().unwrap();
            state.0 = Some(value);
            state.1.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }));
    Background { state }
}

impl<T> Future for Background<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, cx: &mut PollContext) -> Poll<T> {
        let mut state = self.state.lock().unwrap();
        if let Some(value) = state.0.take() {
            return Poll::Ready(value);
        }
        state.1 = Some(cx.waker().clone());
        Poll::Pending
    }
}
