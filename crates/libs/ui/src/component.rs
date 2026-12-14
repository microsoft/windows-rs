use super::*;

/// A piece of application state with the view that presents it.
///
/// The framework calls [`view`](Component::view) to describe the current interface and
/// [`update`](Component::update) for each message raised by that interface. A new view is built
/// after each batch of messages.
pub trait Component: 'static {
    /// The message type raised by this component's view.
    type Message: 'static;

    /// Applies a message raised by the view.
    fn update(&mut self, message: Self::Message);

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
