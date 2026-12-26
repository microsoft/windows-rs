use super::{Key, Role, Span};
use std::any::Any;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

pub trait Component: 'static {
    type Message: 'static;
    fn update(&mut self, message: Self::Message, context: &mut Context<Self>);
    fn view(&self, context: &mut ViewContext<Self>) -> Element;
}

pub struct Context<C: Component + ?Sized>(pub(crate) std::marker::PhantomData<C>);

pub struct Callback<T>(Rc<dyn Fn(T)>);

impl<T> Callback<T> {
    pub fn new(f: impl Fn(T) + 'static) -> Self {
        Self(Rc::new(f))
    }

    pub fn call(&self, value: T) {
        (self.0)(value);
    }
}

impl<T> Clone for Callback<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

pub struct ViewContext<C: Component + ?Sized> {
    pub(crate) queue: Weak<RefCell<VecDeque<C::Message>>>,
}

impl<C: Component + ?Sized> ViewContext<C> {
    pub fn callback<T>(&self, map: impl Fn(T) -> C::Message + 'static) -> Callback<T> {
        let queue = self.queue.clone();
        Callback::new(move |value| {
            if let Some(queue) = queue.upgrade() {
                let message = map(value);
                queue.borrow_mut().push_back(message);
            }
        })
    }

    pub fn message(&self, message: C::Message) -> Callback<()>
    where
        C::Message: Clone,
    {
        self.callback(move |()| message.clone())
    }
}

impl<C: Component> ViewContext<C> {
    /// Builds visible items and items containing focus or an open popup anchor.
    pub fn list(
        &self,
        count: usize,
        row_height: f32,
        row: impl Fn(&C, usize, &Self) -> Element + 'static,
    ) -> List<C> {
        let cx = Self {
            queue: self.queue.clone(),
        };
        List {
            rows: Rows {
                count,
                stride: pixels(row_height),
                build: Box::new(move |root, index| row(root.downcast_ref().unwrap(), index, &cx)),
                find: None,
            },
            component: std::marker::PhantomData,
        }
    }

    pub fn responsive(
        &self,
        build: impl Fn(&C, Vector2, &Self) -> Element + 'static,
    ) -> Responsive {
        let cx = Self {
            queue: self.queue.clone(),
        };
        Responsive(Box::new(move |root, size| {
            build(root.downcast_ref().unwrap(), size, &cx)
        }))
    }
}

#[derive(Clone, Copy)]
pub struct Vector2 {
    pub x: f32,
    pub y: f32,
}

pub enum Length {
    Fixed(f32),
    /// Take the space left by the other children of the column.
    Fill,
}

impl Length {
    fn fixed(self) -> Option<i32> {
        match self {
            Self::Fixed(value) => Some(pixels(value)),
            Self::Fill => None,
        }
    }
}

pub(crate) type Build = Box<dyn Fn(&dyn Any, Vector2) -> Element>;

pub struct Responsive(Build);

fn pixels(height: f32) -> i32 {
    assert!((1.0..i32::MAX as f32).contains(&height));
    height.round() as i32
}

type BuildRow = Box<dyn Fn(&dyn Any, usize) -> Element>;

type FindRow = Box<dyn Fn(&dyn Any, u64) -> Option<usize>>;

pub(crate) struct Rows {
    pub(crate) count: usize,
    pub(crate) stride: i32,
    pub(crate) build: BuildRow,
    pub(crate) find: Option<FindRow>,
}

pub struct List<C> {
    rows: Rows,
    component: std::marker::PhantomData<fn(&C)>,
}

impl<C: Component> List<C> {
    /// Locate an explicit item key in the current model without building intervening rows.
    /// Return `None` for a removed item. Changing the list's own key resets its position.
    pub fn find(mut self, find: impl Fn(&C, u64) -> Option<usize> + 'static) -> Self {
        self.rows.find = Some(Box::new(move |model, key| {
            find(model.downcast_ref().unwrap(), key)
        }));
        self
    }

    pub fn height(self, height: Length) -> Element {
        Element::new(Content::List(height.fixed(), self.rows))
    }
}

impl Responsive {
    pub fn height(self, height: Length) -> Element {
        Element::new(Content::Panel(height.fixed(), self.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEdit {
    Append(char),
    Backspace,
}

impl TextEdit {
    pub fn apply(self, text: &mut Rc<String>) {
        let text = Rc::make_mut(text);
        match self {
            Self::Append(c) => text.push(c),
            Self::Backspace => {
                text.pop();
            }
        }
    }
}

pub struct Element {
    pub(crate) size: (i32, i32),
    pub(crate) key: Option<Key>,
    pub(crate) enabled: bool,
    pub(crate) content: Content,
    pub(crate) overlay: Option<Box<Overlay>>,
}

pub(crate) struct Overlay {
    pub content: Option<Element>,
    pub request: Callback<bool>,
}

/// Anchors one controlled popup to a button. Only one anchor per layer may be open.
pub fn popup(anchor: Element, content: impl Into<Element>) -> Popup {
    Popup(anchor, content.into())
}

pub struct Popup(Element, Element);

impl Popup {
    /// The application owns visibility. Invoking the anchor requests opening; Escape and
    /// a press outside request dismissal. Invoking content does not close it automatically.
    pub fn open(self, open: bool, request: Callback<bool>) -> Element {
        let Self(mut anchor, content) = self;
        assert!(
            matches!(anchor.content, Content::Text(Role::Button, _, None)),
            "popup requires a button without a click handler"
        );
        if open {
            anchor.overlay = Some(Box::new(Overlay {
                content: Some(content),
                request: request.clone(),
            }));
        }
        anchor.on_click(Callback::new(move |()| request.call(!open)))
    }
}

pub(crate) enum Content {
    Column(Vec<Element>),
    Split(i32, Option<Box<[Element; 2]>>),
    Pane(bool),
    Panel(Option<i32>, Build),
    List(Option<i32>, Rows),
    Item(usize, Span),
    Text(Role, String, Option<Callback<()>>),
    Field(Rc<String>, Callback<TextEdit>, Callback<()>),
}

impl Element {
    pub(crate) fn new(content: Content) -> Self {
        Self {
            size: (0, 0),
            key: None,
            enabled: true,
            content,
            overlay: None,
        }
    }

    pub(crate) fn row(&self, role: Role) -> Declaration<'_> {
        Declaration {
            role,
            enabled: self.enabled,
            content: &self.content,
        }
    }

    pub fn key(mut self, key: impl Into<u64>) -> Self {
        self.key = Some(Key::Explicit(key.into()));
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_click(mut self, action: Callback<()>) -> Self {
        let Content::Text(Role::Button, _, slot) = &mut self.content else {
            panic!("on_click requires a button")
        };
        *slot = Some(action);
        self
    }
}

pub struct Column(Vec<Element>);

/// Fill the remaining height with two columns. The left column has a fixed width.
pub fn split(width: f32, left: impl Into<Element>, right: impl Into<Element>) -> Element {
    Element::new(Content::Split(
        pixels(width),
        Some(Box::new([left.into(), right.into()])),
    ))
}

pub fn column() -> Column {
    Column(Vec::new())
}

impl Column {
    pub fn child(mut self, child: impl Into<Element>) -> Self {
        self.0.push(child.into());
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = impl Into<Element>>) -> Self {
        self.0.extend(children.into_iter().map(Into::into));
        self
    }

    pub fn key(self, key: impl Into<u64>) -> Element {
        Element::from(self).key(key)
    }
}

impl From<Column> for Element {
    fn from(column: Column) -> Self {
        Self::new(Content::Column(column.0))
    }
}

pub fn label(text: impl Into<String>) -> Element {
    Element::new(Content::Text(Role::Label, text.into(), None))
}

pub fn heading(text: impl Into<String>) -> Element {
    Element::new(Content::Text(Role::Heading, text.into(), None))
}

pub fn button(text: impl Into<String>) -> Element {
    Element::new(Content::Text(Role::Button, text.into(), None))
}

pub fn field(text: &Rc<String>, edit: Callback<TextEdit>, submit: Callback<()>) -> Element {
    Element::new(Content::Field(text.clone(), edit, submit))
}

pub(crate) struct Declaration<'a> {
    pub role: Role,
    pub enabled: bool,
    content: &'a Content,
}

impl<'a> Declaration<'a> {
    pub(crate) fn interactive(&self) -> bool {
        self.enabled && matches!(self.role, Role::Button | Role::Field)
    }

    pub(crate) fn text(&self) -> &'a str {
        match self.content {
            Content::Text(_, text, _) => text,
            Content::Field(text, ..) => text,
            Content::Column(_)
            | Content::Split(..)
            | Content::Pane(..)
            | Content::Panel(..)
            | Content::List(..)
            | Content::Item(..) => {
                unreachable!()
            }
        }
    }

    pub(crate) fn activate(&self) {
        match self.content {
            Content::Text(_, _, Some(action)) | Content::Field(_, _, action) => action.call(()),
            _ => (),
        }
    }

    pub(crate) fn editor(&self) -> Option<(&'a str, &'a Callback<TextEdit>)> {
        match self.content {
            Content::Field(text, edit, _) => Some((text, edit)),
            _ => None,
        }
    }
}
