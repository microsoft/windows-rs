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
    fn start(&mut self, _context: &Context<Self>) {}

    /// Applies a message raised by the view or a task.
    fn update(&mut self, message: Self::Message, context: &Context<Self>);

    /// Describes the current interface.
    fn view(&self, context: &ViewContext<Self>) -> Element;

    /// The colors and sizes the interface's roles resolve to. Only the root component's theme is
    /// used. It is read with each view, so a message can change it.
    fn theme(&self) -> &Theme {
        &Theme::FLUENT
    }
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

pub(crate) type Queue<M> = Rc<RefCell<VecDeque<Queued<M>>>>;

/// A message waiting for [`update`](Component::update).
pub(crate) struct Queued<M> {
    message: M,
    /// For a task's result, whether its [`Task`] is still held.
    live: Option<Live>,
}

impl<M> Queued<M> {
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn new(message: M) -> Self {
        Self {
            message,
            live: None,
        }
    }

    /// The message, unless it is the result of a task that has since been dropped.
    pub(crate) fn wanted(self) -> Option<M> {
        match self.live {
            Some(live) if !live.get() => None,
            _ => Some(self.message),
        }
    }
}

/// Delivers a component's messages, mapped into its parent's when it is a child.
type Sink<M> = Rc<dyn Fn(M, Option<Live>)>;

/// Finds a component's state from the root component's.
type Lens = Rc<dyn for<'a> Fn(&'a dyn Any) -> &'a dyn Any>;

pub(crate) fn sink<M: 'static>(queue: &Queue<M>) -> Sink<M> {
    let queue = Rc::downgrade(queue);
    Rc::new(move |message, live| {
        if let Some(queue) = queue.upgrade() {
            queue.borrow_mut().push_back(Queued { message, live });
        }
    })
}

/// Creates callbacks that raise a component's messages.
///
/// Keeping a callback does not keep the application's message queue alive. Once the queue is
/// gone, invoking the callback still constructs the message but drops it immediately.
///
/// A parent owns its child components, builds their views with [`view`](Self::view), and passes
/// them messages in [`update`](Component::update) with a context from [`Context::child`].
/// Messages a child raises are mapped into the parent's, so the parent can also act on them.
pub struct ViewContext<C: Component + ?Sized> {
    sink: Sink<C::Message>,
    state: Lens,
    /// The [`List::tree`] row being built, if any.
    tree_row: Option<TreeRow>,
}

/// A row of a [`List::tree`] as it is built: its item, and a request to the list's
/// [`on_expand`](List::on_expand) for it.
#[derive(Clone)]
pub(crate) struct TreeRow {
    pub item: TreeItem,
    pub expand: Callback<bool>,
}

impl<C: Component + ?Sized> ViewContext<C> {
    pub(crate) fn new(queue: &Queue<C::Message>) -> Self {
        Self {
            sink: sink(queue),
            state: Rc::new(|root| root),
            tree_row: None,
        }
    }

    fn share(&self) -> Self {
        Self {
            sink: Rc::clone(&self.sink),
            state: Rc::clone(&self.state),
            tree_row: None,
        }
    }

    /// While a row of a [`List::tree`] is built, where that row sits in the tree, as the list's
    /// [`tree`](List::tree) function describes it, including through [`child`](Self::child)
    /// contexts made for that row. `None` elsewhere. The list computes the item for every row,
    /// built or not, so a row reads it here rather than being passed one that could differ.
    pub fn tree_item(&self) -> Option<TreeItem> {
        self.tree_row.as_ref().map(|row| row.item)
    }

    /// While a row of a [`List::tree`] is built, a callback that asks the list's
    /// [`on_expand`](List::on_expand) to expand the row, given `true`, or collapse it, as Right and
    /// Left do. `None` elsewhere.
    pub fn expand_row(&self) -> Option<Callback<bool>> {
        Some(self.tree_row.as_ref()?.expand.clone())
    }

    /// Returns a callback that raises `message` each time it is invoked.
    pub fn message(&self, message: C::Message) -> Callback<()>
    where
        C::Message: Clone,
    {
        let sink = Rc::clone(&self.sink);
        Callback::new(move |()| sink(message.clone(), None))
    }

    /// Returns a callback that maps its argument to a message.
    pub fn callback<T>(&self, map: impl Fn(T) -> C::Message + 'static) -> Callback<T> {
        let sink = Rc::clone(&self.sink);
        Callback::new(move |value| sink(map(value), None))
    }
}

impl<C: Component> ViewContext<C> {
    /// Calls a child's [`Component::view`], for example
    /// `cx.view(self, |app| &app.search, Message::Search)`.
    ///
    /// Pass the component this context belongs to as `parent`. The same `state` function finds
    /// the child now and when building deferred content. `map` turns the child's messages into
    /// the parent's. See [`child`](Self::child) for children that can move.
    pub fn view<D: Component>(
        &self,
        parent: &C,
        state: impl Fn(&C) -> &D + 'static,
        map: impl Fn(D::Message) -> C::Message + 'static,
    ) -> Element {
        state(parent).view(&self.child(state, map))
    }

    /// Returns a child context for calling methods other than [`Component::view`] or building
    /// several elements with the same context. `state` finds the child in this
    /// component, and `map` turns the child's messages into this component's.
    ///
    /// `state` is also called during layout, for example to build a child's list rows, so it
    /// must find the same child for as long as this view is current. An index works here,
    /// but if children can move, use the same stable id for the child's root key and `map`.
    pub fn child<D: Component>(
        &self,
        state: impl Fn(&C) -> &D + 'static,
        map: impl Fn(D::Message) -> C::Message + 'static,
    ) -> ViewContext<D> {
        let sink = Rc::clone(&self.sink);
        let parent = Rc::clone(&self.state);
        ViewContext {
            sink: Rc::new(move |message, live| sink(map(message), live)),
            state: Rc::new(move |root| state(parent(root).downcast_ref().unwrap())),
            tree_row: self.tree_row.clone(),
        }
    }

    pub(crate) fn with_tree_row(&self, tree_row: Option<TreeRow>) -> Self {
        Self {
            tree_row,
            ..self.share()
        }
    }

    /// Wraps `build` so that a [`Layout`] can call it during layout, or a text field as it paints
    /// its [`runs`](TextField::runs), when its argument is known, with this component and this
    /// context. It must find the same component for as long as this view is current, as
    /// [`child`](Self::child) does.
    pub fn builder<T: 'static, R: 'static, F>(&self, build: F) -> Builder<T, R>
    where
        F: Fn(&C, T, &Self) -> R + 'static,
    {
        let context = self.share();
        Builder::new(move |root, argument| {
            let component = (context.state)(root).downcast_ref().unwrap();
            build(component, argument, &context)
        })
    }

    /// Creates content that `build` declares for the size the panel is given, in
    /// device-independent pixels, such as a game board whose cards and text scale with the
    /// window.
    ///
    /// `build` is called during layout with the component, the size, and this context, as list
    /// rows are: once after each view, and again whenever the size changes. The content is an
    /// ordinary element, laid out within the same size, and reconciled by key, so focus and field
    /// state survive a resize. The content depends on the size, so the size cannot depend on the
    /// content. Width and height default to `Length::Fill(1.0)`. In a [`grid`](crate::grid),
    /// use a `Fill` or `Fixed` track since the panel has no size of its own.
    pub fn responsive<F>(&self, build: F) -> Panel<impl Layout>
    where
        F: Fn(&C, Vector2, &Self) -> Element + 'static,
    {
        fill_space(controls::responsive(self.builder(build)))
    }
}

/// A `Context::select_text` or `Context::replace_text` request for a field's id.
pub(crate) enum TextRequest {
    Select(FieldTarget, Range<usize>),
    Replace(FieldTarget, Vec<Range<usize>>, String),
}

/// Requests a [`Context`] makes for the [`Ui`](crate::Ui) to apply after the update returns: each
/// is a field here and a `Context` method.
#[derive(Default)]
pub(crate) struct Requests {
    /// The last [`Context::focus`] target, resolved once the view and layout are up to date.
    pub focus: RefCell<Option<Mark>>,
    /// The last [`Context::reveal`] target, resolved after `focus`.
    pub reveal: RefCell<Option<Mark>>,
    /// [`Context::select_text`] and [`Context::replace_text`] requests, in order.
    pub text: RefCell<Vec<TextRequest>>,
    /// Set by [`Context::exit`]. No messages, input, or tasks are handled afterward.
    pub exit: Cell<bool>,
    /// The last [`Context::activate`] key not yet taken.
    pub activate: Cell<Option<Key>>,
    /// File dialogs requested through [`Context::choose_file`] that the host has not yet taken.
    pub files: FileRequests,
}

/// Starts work whose results return to a component as messages.
///
/// Tasks run on the window's UI thread, so their futures need not be `Send`. Timers follow the
/// window's clock, which advances between frames.
pub struct Context<'a, C: Component + ?Sized> {
    executor: &'a Executor,
    sink: Sink<C::Message>,
    requests: &'a Requests,
    animate: bool,
}

impl<'a, C: Component + ?Sized> Context<'a, C> {
    pub(crate) fn new(
        executor: &'a Executor,
        queue: &Queue<C::Message>,
        requests: &'a Requests,
        animate: bool,
    ) -> Self {
        Self {
            executor,
            sink: sink(queue),
            requests,
            animate,
        }
    }

    /// Returns the context for a child component's [`start`](Component::start) or
    /// [`update`](Component::update). `map` turns the child's messages, including those its
    /// tasks deliver, into this component's.
    ///
    /// A task can deliver after the parent has added or removed other children, so `map` should
    /// identify a child in a collection by a stable id rather than its position, and the parent
    /// should drop a message whose child is gone.
    pub fn child<D: Component>(
        &self,
        map: impl Fn(D::Message) -> C::Message + 'static,
    ) -> Context<'a, D> {
        let sink = Rc::clone(&self.sink);
        Context {
            executor: self.executor,
            sink: Rc::new(move |message, live| sink(map(message), live)),
            requests: self.requests,
            animate: self.animate,
        }
    }

    /// Ends the application once this update returns. Messages not yet delivered, input, and
    /// tasks are dropped, and the window closes without another view or frame.
    pub fn exit(&self) {
        self.requests.exit.set(true);
    }

    /// Brings the window declared with [`key`](Window::key) to the foreground once the view is
    /// up to date, restoring its [owner](Window::owner) and then the window if minimized.
    /// The window may be one this update declares. A later request replaces an earlier one,
    /// and a request for a key the view does not declare is dropped. Windows lets an application
    /// take the foreground only while it has it, as when handling the user's input; otherwise
    /// the window's taskbar button flashes.
    pub fn activate(&self, key: impl Into<Key>) {
        self.requests.activate.set(Some(key.into()));
    }

    /// Moves keyboard focus to the element with this [id](Framed::id) or
    /// [handle](Framed::focus_handle) once the view and layout are up to date, so the element
    /// may be one this update declares. Focus goes to the first focusable element, in tree
    /// order, with the id or handle or inside one that has it. While a popup is open only its
    /// content is searched. A later request replaces an earlier one, and a request that finds
    /// nothing is dropped.
    pub fn focus(&self, target: impl Into<FocusTarget>) {
        *self.requests.focus.borrow_mut() = Some(target.into().0);
    }

    /// Scrolls the element with this [id](Framed::id) or [handle](Framed::focus_handle) into
    /// view once the view and layout are up to date, as moving focus to it would, without
    /// moving focus. The element is the first, in tree order, with the id or handle, and need
    /// not be focusable. The request applies after a [`focus`](Self::focus) request. A later
    /// request replaces an earlier one, and a request that finds nothing is dropped.
    pub fn reveal(&self, target: impl Into<FocusTarget>) {
        *self.requests.reveal.borrow_mut() = Some(target.into().0);
    }

    /// Selects `range` in a text field and scrolls the range into view, once the view and layout
    /// are up to date. Focus does not move. The target is the field showing a [`TextSession`],
    /// or the text field with an [id](Framed::id) or the first one inside an element with it;
    /// see [`TextTarget`]. Offsets are UTF-8 bytes in the field's text, rounded down to
    /// character boundaries and clamped to its end. In a text area that does not wrap, the
    /// view scrolls horizontally to the range too.
    ///
    /// Text requests apply in order after a [`focus`](Self::focus) request, and one that finds no
    /// field is dropped. A request discards an IME composition in the field it targets, since
    /// the field's text, which its ranges name, never held it.
    pub fn select_text(&self, target: impl Into<TextTarget>, range: Range<usize>) {
        let request = TextRequest::Select(target.into().0, range);
        self.requests.text.borrow_mut().push(request);
    }

    /// Replaces each of `ranges` with `text` in a text field, found as for
    /// [`select_text`](Self::select_text), as one undo step. The edit is the user's: the field
    /// reports the new text to its [`on_change`](TextField::on_change) handler and the next
    /// declaration decides the text. The caret follows the last replacement.
    ///
    /// Ranges are offsets in the field's text when the request applies, which follows any earlier
    /// request. They must be in order and not overlap; a range that overlaps the one before it
    /// is skipped, and a range that already holds `text` is left alone. A text area normalizes
    /// line breaks in `text`, and a single-line field takes its first line. The ranges are edited
    /// in one pass over the text, and undoing or redoing them is one pass too.
    pub fn replace_text(
        &self,
        target: impl Into<TextTarget>,
        ranges: impl IntoIterator<Item = Range<usize>>,
        text: impl Into<String>,
    ) {
        let request =
            TextRequest::Replace(target.into().0, ranges.into_iter().collect(), text.into());
        self.requests.text.borrow_mut().push(request);
    }

    /// Runs a future and delivers its output as a message. Dropping the returned task cancels
    /// the future and discards its output if that is still waiting to be delivered, so keep the
    /// task in the component for as long as the result is wanted. Every delivered message
    /// rebuilds, lays out, and paints the view, so a task should deliver one message per cycle,
    /// awaiting a timer and [`background`] work together rather than delivering each.
    pub fn spawn(&self, future: impl Future<Output = C::Message> + 'static) -> Task {
        let sink = Rc::clone(&self.sink);
        let live = Rc::new(Cell::new(true));
        let result = Rc::clone(&live);
        self.executor
            .spawn(async move { sink(future.await, Some(result)) })
            .live(live)
    }

    /// The window's clock: the time of the frame or input this update handles. It is the clock
    /// that timers and [`Arrange::now`] use, so an update can record when an animation starts.
    pub fn now(&self) -> Instant {
        self.executor.now()
    }

    /// Whether animation is on, following the system setting, as [`Arrange::animate`] reports
    /// to layouts. An update that records motions for a layout to draw keeps none while it is
    /// off, since the layout places at once.
    pub fn animate(&self) -> bool {
        self.animate
    }

    /// Returns a future that completes after `duration` has elapsed on the window's clock.
    pub fn timer(&self, duration: Duration) -> Timer {
        self.executor.timer(duration)
    }

    /// Shows a system file dialog once this update returns, and returns a future for the path the
    /// user chooses. Pass the future to [`spawn`](Self::spawn) to receive it as a message:
    ///
    /// ```ignore
    /// let choice = cx.choose_file(FileDialog::open().filter("Text", ["txt"]));
    /// self.choosing = Some(cx.spawn(async move { Message::Chosen(choice.await) }));
    /// ```
    ///
    /// The dialog is modal to its [owner](FileDialog::owner) window only: other windows, tasks,
    /// and timers keep running. A window shows one dialog at a time; a later request waits for
    /// the earlier one to close. Dropping the future, or the task awaiting it, closes the dialog.
    pub fn choose_file(&self, dialog: FileDialog) -> FileChoice {
        FileChoice::new(dialog, &self.requests.files)
    }
}
