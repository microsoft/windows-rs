use super::*;

/// A piece of application state with the view that presents it.
///
/// The framework calls [`view`](Component::view) to describe the current interface and
/// [`update`](Component::update) for each message raised by that interface or by its tasks. A
/// new view is built after each batch of messages.
pub trait Component: 'static {
    /// The message type raised by this component's view and tasks.
    type Message: 'static;

    /// Called once before the first view, for example to start tasks.
    fn start(&mut self, _context: &mut Context<Self>) {}

    /// Applies a message raised by the view or a task.
    fn update(&mut self, message: Self::Message, context: &mut Context<Self>);

    /// Describes the current interface.
    fn view(&self, context: &mut ViewContext<Self>) -> Element;
}

/// A cheaply cloneable event handler.
pub struct Callback<T>(Rc<dyn Fn(T)>);

impl<T> Callback<T> {
    /// Creates a callback from a function.
    pub fn new(f: impl Fn(T) + 'static) -> Self {
        Self(Rc::new(f))
    }

    /// Invokes the callback.
    pub fn call(&self, value: T) {
        (self.0)(value);
    }
}

impl<T> Clone for Callback<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

pub(crate) type Queue<M> = Rc<RefCell<VecDeque<M>>>;

/// Creates callbacks that raise a component's messages.
pub struct ViewContext<C: Component + ?Sized> {
    queue: Queue<C::Message>,
}

impl<C: Component + ?Sized> ViewContext<C> {
    pub(crate) fn new(queue: Queue<C::Message>) -> Self {
        Self { queue }
    }

    pub(crate) fn queue(&self) -> Queue<C::Message> {
        Rc::clone(&self.queue)
    }

    /// Returns a callback that raises `message` each time it is invoked.
    pub fn message(&self, message: C::Message) -> Callback<()>
    where
        C::Message: Clone,
    {
        let queue = Rc::clone(&self.queue);
        Callback::new(move |()| queue.borrow_mut().push_back(message.clone()))
    }

    /// Returns a callback that maps its argument to a message.
    pub fn callback<T>(&self, map: impl Fn(T) -> C::Message + 'static) -> Callback<T> {
        let queue = Rc::clone(&self.queue);
        Callback::new(move |value| queue.borrow_mut().push_back(map(value)))
    }
}

/// Starts work whose results return to a component as messages.
///
/// Tasks run on the window's UI thread, so their futures need not be `Send`. Timers follow the
/// window's clock, which advances between frames.
pub struct Context<'a, C: Component + ?Sized> {
    executor: &'a Executor,
    queue: &'a Queue<C::Message>,
    focus: &'a Cell<Option<&'static str>>,
    exit: &'a Cell<bool>,
}

impl<'a, C: Component + ?Sized> Context<'a, C> {
    pub(crate) fn new(
        executor: &'a Executor,
        queue: &'a Queue<C::Message>,
        focus: &'a Cell<Option<&'static str>>,
        exit: &'a Cell<bool>,
    ) -> Self {
        Self {
            executor,
            queue,
            focus,
            exit,
        }
    }

    /// Ends the application once this update returns. Messages not yet delivered, input, and
    /// tasks are dropped, and the window closes without another frame.
    pub fn exit(&self) {
        self.exit.set(true);
    }

    /// Moves keyboard focus to the element with this [id](Framed::id) once the view and layout
    /// are up to date, so the element may be one this update declares. Focus goes to the first
    /// focusable element, in tree order, with the id or inside one that has it. While a popup is
    /// open only its content is searched. A later request replaces an earlier one, and a request
    /// that finds nothing is dropped.
    pub fn focus(&self, id: &'static str) {
        self.focus.set(Some(id));
    }

    /// Runs a future and delivers its output as a message. Dropping the returned task cancels
    /// the future, so keep it in the component for as long as the result is wanted.
    pub fn spawn(&self, future: impl Future<Output = C::Message> + 'static) -> Task {
        let queue = Rc::clone(self.queue);
        self.executor.spawn(async move {
            let message = future.await;
            queue.borrow_mut().push_back(message);
        })
    }

    /// Returns a future that completes after `duration` has elapsed on the window's clock.
    pub fn timer(&self, duration: Duration) -> Timer {
        self.executor.timer(duration)
    }

    /// Runs `work` on a background thread and returns a future for its result. Dropping the
    /// future discards the result; the work still runs to completion.
    pub fn background<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Background<T> {
        Background::new(work)
    }
}
