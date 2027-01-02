use super::*;

/// The size of an element along one axis.
///
/// Builder numbers are treated as data: wherever this crate takes a size, weight, spacing, or
/// radius, a negative, NaN, or infinite value is treated as zero rather than panicking.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    /// Sized to content.
    Auto,
    /// A fixed size in device-independent pixels, kept when the parent has less room. Across the
    /// parent's direction, drawing and input are clipped to the room the parent gives.
    Fixed(f32),
    /// A share of the remaining space in the parent's direction, weighted by the value. Across the
    /// parent's direction, any `Fill` stretches to the available space.
    Fill(f32),
}

impl Length {
    fn checked(self) -> Self {
        match self {
            Self::Auto => Self::Auto,
            Self::Fixed(size) => Self::Fixed(extent(size)),
            Self::Fill(weight) => Self::Fill(extent(weight)),
        }
    }
}

/// A builder number as a size: negative, NaN, and infinite values become zero.
pub(crate) fn extent(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// How the arrow keys move between the focusable elements inside a stack, set with
/// [`Stack::roving`] or [`Stack::roving_axis`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Roving {
    /// The arrow keys move focus.
    Focus,
    /// The arrow keys move focus and click the element they move to, so that selection follows
    /// focus, as in a set of radio buttons or tabs.
    Select,
}

#[derive(Clone, Copy)]
pub(crate) struct RovingGroup {
    pub mode: Roving,
    pub axis: Option<Axis>,
}

/// Placement of children in a stack, set with [`Stack::align`] across its direction and with
/// [`Stack::justify`] along it, or in the cells of a [`Grid`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    /// Across the stack, `Auto`-sized children fill its cross size; `Fill` sizes always fill it
    /// and `Fixed` sizes are kept. This is the default. Along the stack, the same as `Start`.
    Stretch,
}

/// Identifies an element among its siblings, so its state follows it when siblings are inserted,
/// removed, or reordered. Use a stable id, not a position or display text. Reconciling siblings
/// with duplicate keys panics. A key does not route messages; include the id in messages that
/// can outlive this view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ElementKey {
    Explicit(Key),
    Index(usize),
    Group(Key),
}

impl From<u64> for Key {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<usize> for Key {
    fn from(value: usize) -> Self {
        Self(value as u64)
    }
}

impl From<u32> for Key {
    fn from(value: u32) -> Self {
        Self(value.into())
    }
}

/// What a node does beyond its kind, declared with a builder method of the same name: any element
/// can declare key, wheel, and pointer move listeners ([`Framed`]), and a stack also declares the
/// rest. A stack keeps the last of each of its own kinds; listeners accumulate.
#[derive(Clone)]
pub(crate) enum Behavior {
    Key(Listener<KeyPress>),
    KeyDefault(Listener<KeyPress>),
    Wheel(Listener<Wheel>),
    Move(Listener<PointerMove>),
    Click(Callback<()>),
    Drag(Callback<Drag>),
    Hover(Callback<Hover>),
    Focus(Callback<bool>),
    FitGroup(usize),
    Focusable(bool),
    DeferModalFocus,
    Cursor(Cursor),
    Roving(RovingGroup),
}

/// A node's behaviors in declaration order. Most interactive nodes declare one, which is held
/// without allocating, since every view declares them again.
#[derive(Clone)]
pub(crate) enum Behaviors {
    One(Behavior),
    Many(Vec<Behavior>),
}

impl Default for Behaviors {
    fn default() -> Self {
        Self::Many(Vec::new())
    }
}

impl Behaviors {
    pub fn iter(&self) -> std::slice::Iter<'_, Behavior> {
        match self {
            Self::One(behavior) => std::slice::from_ref(behavior).iter(),
            Self::Many(behaviors) => behaviors.iter(),
        }
    }

    pub fn push(&mut self, behavior: Behavior) {
        match self {
            Self::Many(behaviors) if !behaviors.is_empty() => behaviors.push(behavior),
            Self::Many(_) => *self = Self::One(behavior),
            Self::One(_) => {
                if let Self::One(first) = std::mem::take(self) {
                    *self = Self::Many(vec![first, behavior]);
                }
            }
        }
    }

    /// Adds `other`'s behaviors after these.
    pub fn append(&mut self, other: Self) {
        match other {
            Self::One(behavior) => self.push(behavior),
            Self::Many(behaviors) => behaviors
                .into_iter()
                .for_each(|behavior| self.push(behavior)),
        }
    }

    pub fn retain(&mut self, keep: impl Fn(&Behavior) -> bool) {
        match self {
            Self::One(behavior) if !keep(behavior) => *self = Self::default(),
            Self::One(_) => {}
            Self::Many(behaviors) => behaviors.retain(keep),
        }
    }
}

/// A description of part of the interface, returned from [`Component::view`].
pub struct Element {
    pub(crate) key: Option<ElementKey>,
    pub(crate) tag: Option<&'static str>,
    pub(crate) handle: Option<FocusHandle>,
    pub(crate) enabled: bool,
    pub(crate) behaviors: Behaviors,
    pub(crate) tooltip: Option<String>,
    pub(crate) access_key: Option<char>,
    pub(crate) key_tip: KeyTipPlacement,
    pub(crate) role: Option<Role>,
    pub(crate) access: Option<Box<Access>>,
    pub(crate) width: Length,
    pub(crate) height: Length,
    pub(crate) min_width: Metric,
    pub(crate) min_height: Metric,
    pub(crate) max_width: f32,
    pub(crate) kind: Kind,
}

pub(crate) enum Kind {
    Stack(StackData),
    Panel(PanelData),
    Label(LabelData),
    List(ListData),
    TextField(TextFieldData),
    /// The content, whether it scrolls horizontally too, and whether it follows the end.
    Scroll(Box<Element>, bool, bool),
    Popup(Box<PopupData>),
    Image(ImageSource, Stretch),
    Drawing(DrawingContent),
    Window(Box<WindowData>),
    Windows(Vec<WindowData>),
}

pub(crate) struct WindowData {
    pub content: Element,
    pub title_bar: Option<Element>,
    pub key: Option<Key>,
    pub owner: Option<Key>,
    pub title: Option<String>,
    pub on_close: Option<Callback<Placement>>,
    pub size: Option<Vector2>,
    pub placement: Option<Placement>,
    pub style: WindowStyle,
}

/// The size limits and frame of a window, which follow the declaration while it is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WindowStyle {
    /// The smallest client size in device-independent pixels.
    pub min: Vector2,
    /// The largest client size, infinite where there is no limit. A minimum wins over it.
    pub max: Vector2,
    pub minimizable: bool,
    pub maximizable: bool,
    pub resizable: bool,
    pub always_on_top: bool,
    /// Whether the window has content in its title bar.
    pub title_bar: bool,
}

impl Default for WindowStyle {
    fn default() -> Self {
        Self {
            min: Vector2::zero(),
            max: Vector2::new(f32::INFINITY, f32::INFINITY),
            minimizable: true,
            maximizable: true,
            resizable: true,
            always_on_top: false,
            title_bar: false,
        }
    }
}

/// A maximum size, where NaN is no limit.
fn limit(value: f32) -> f32 {
    if value.is_nan() {
        f32::INFINITY
    } else {
        value.max(0.0)
    }
}

pub(crate) struct PopupData {
    pub anchor: Element,
    /// Called only while the popup is open.
    pub content: Box<dyn FnOnce() -> Element>,
    pub modal: bool,
    /// Whether a context request in the anchor opens the popup, rather than invoking it.
    pub context: bool,
    /// Whether the content is placed beside the anchor rather than below it.
    pub side: bool,
    pub on_dismiss: Option<Callback<()>>,
    /// Whether the application declares the popup open, and its handler for requests to change
    /// that, if the application decides.
    pub open: Option<(bool, Callback<bool>)>,
}

pub(crate) struct TextFieldData {
    pub value: Rope,
    pub placeholder: String,
    pub on_change: Option<Callback<Rope>>,
    pub on_select: Option<Callback<TextSelection>>,
    pub multiline: bool,
    /// Whether the field shows a mask character for each character of its text.
    pub password: bool,
    /// Whether a multi-line field wraps its lines to its width.
    pub wrap: bool,
    pub session: Option<TextSession>,
    /// Boxed, since most declarations are stacks and labels that do not need the space.
    pub chrome: Option<Box<FieldChrome>>,
    pub runs: Option<RunBuilder>,
}

/// Returns the runs for a range of a field's text.
pub(crate) type RunBuilder = Builder<Range<usize>, Vec<TextRun>>;

/// A color for a range of a text field's text, a fill behind it, or both, as a code view colors
/// its syntax or marks search matches. Declared through [`TextField::runs`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextRun {
    /// UTF-8 byte offsets into the field's value.
    pub range: Range<usize>,
    pub color: Option<Color>,
    pub background: Option<Color>,
}

impl TextRun {
    /// A run over `range` that changes nothing until given a color or background.
    pub fn new(range: Range<usize>) -> Self {
        Self {
            range,
            color: None,
            background: None,
        }
    }

    /// Sets the color of the run's text.
    pub fn color(mut self, color: impl Into<Color>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// Sets the fill behind the run's text.
    pub fn background(mut self, color: impl Into<Color>) -> Self {
        self.background = Some(color.into());
        self
    }
}

/// A text field's declared appearance and the space between its edges and its text.
#[derive(Clone, Copy)]
pub(crate) struct FieldChrome {
    pub rest: Style,
    pub hover: Style,
    pub focused: Style,
    pub disabled: Style,
    pub corner_radius: Metric,
    pub padding: (Metric, Metric),
    pub font: Option<&'static str>,
}

impl Default for FieldChrome {
    fn default() -> Self {
        Self {
            rest: Style::new(),
            hover: Style::new(),
            focused: Style::new(),
            disabled: Style::new(),
            corner_radius: Metric::Fixed(0.0),
            padding: (Metric::Fixed(0.0), Metric::Fixed(0.0)),
            font: None,
        }
    }
}

/// Builds content, or another result `R`, from the component that declared it and an argument
/// known only later, such as a size or a row index during layout or the range of text being
/// painted. Created with [`ViewContext::builder`]; a building [`Layout`] calls it through
/// [`Arrange::build`], and a text field calls its [`runs`](TextField::runs) as it paints.
pub struct Builder<T, R = Element>(Rc<dyn Fn(&dyn Any, T) -> R>);

impl<T, R> Clone for Builder<T, R> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T, R> Builder<T, R> {
    pub(crate) fn new(build: impl Fn(&dyn Any, T) -> R + 'static) -> Self {
        Self(Rc::new(build))
    }

    /// Builds the result from the root component.
    pub(crate) fn build(&self, root: &dyn Any, argument: T) -> R {
        (self.0)(root, argument)
    }
}

#[derive(Clone)]
pub(crate) struct ListRows {
    pub builder: Builder<(usize, Option<TreeRow>)>,
    pub find: Option<Builder<Key, Option<usize>>>,
    pub styles: RowStyles,
    pub groups: Option<Rc<ListGroups>>,
}

pub(crate) struct ListGroups {
    pub starts: Box<[usize]>,
    pub height: f32,
    pub build: Box<dyn Fn(usize) -> (Key, String)>,
}

pub(crate) struct ListData {
    pub count: usize,
    pub row_height: Metric,
    pub rows: Box<ListRows>,
    pub selected: Option<usize>,
    pub on_select: Option<Callback<usize>>,
    pub on_invoke: Option<Callback<usize>>,
    pub tree: Option<TreeBuilder>,
    pub on_expand: Option<Callback<(usize, bool)>>,
    pub header: Option<Box<Element>>,
}

/// Describes the item at a row index of a list shown as a tree.
pub(crate) type TreeBuilder = Rc<dyn Fn(usize) -> TreeItem>;

/// Where a row of a list shown as a tree sits in the tree. Returned by the function given to
/// [List::tree].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreeItem {
    /// The number of ancestors the item has: zero for a top-level item.
    pub depth: usize,
    /// Whether the item's children are shown, or None for an item without children.
    pub expanded: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Insets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// Everything a stack declares except its children, retained as-is by its node.
pub(crate) struct StackProps {
    pub axis: Axis,
    pub inner_fill: bool,
    pub spacing: f32,
    pub padding: Insets,
    pub align: Align,
    pub justify: Align,
    pub styles: Styles,
    pub elevation: f32,
}

impl StackProps {
    pub fn new(axis: Axis) -> Self {
        Self {
            axis,
            inner_fill: false,
            spacing: 0.0,
            padding: Insets::default(),
            align: Align::Stretch,
            justify: Align::Start,
            styles: Styles::default(),
            elevation: 0.0,
        }
    }
}

pub(crate) struct StackData {
    pub props: StackProps,
    /// The sizes reconciling resolves into `props`.
    pub spacing: Metric,
    pub padding: (Metric, Metric),
    pub corner_radius: Metric,
    pub children: Vec<Element>,
}

pub(crate) struct LabelData {
    pub text: String,
    /// The theme's font size unless set.
    pub size: Option<Metric>,
    pub color: Option<Color>,
    pub font: Option<String>,
    pub flow: Flow,
    pub runs: Vec<Run>,
    pub links: Vec<Link>,
}

/// A range of a label's text that is clicked like a button.
#[derive(Clone)]
pub(crate) struct Link {
    pub range: Range<usize>,
    pub on_click: Callback<()>,
    /// Whether the span sets its own color, which then does not change with its state.
    pub colored: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Weight {
    #[default]
    Normal,
    Semibold,
    Bold,
}

/// The style of a range of a label's text. Fonts and decorations are set when the text is
/// shaped; the color is resolved when it is painted.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Run {
    pub range: Range<usize>,
    pub font: Option<String>,
    pub weight: Weight,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub color: Option<Color>,
}

impl Run {
    /// Whether two runs shape text the same way, whatever their colors.
    pub fn same_shape(&self, other: &Self) -> bool {
        self.range == other.range
            && self.font == other.font
            && self.weight == other.weight
            && self.italic == other.italic
            && self.underline == other.underline
            && self.strikethrough == other.strikethrough
    }
}

/// The size and identity of an element.
///
/// Every element builder holds a `Frame` and implements [`Framed`] for its `width`, `height`,
/// and `key` methods. A control built from other elements does the same and calls
/// [`apply`](Self::apply) on the element it builds.
#[derive(Clone, Default)]
pub struct Frame {
    key: Option<Key>,
    tag: Option<&'static str>,
    handle: Option<FocusHandle>,
    enabled: Option<bool>,
    behaviors: Behaviors,
    tooltip: Option<String>,
    access_key: Option<char>,
    key_tip: Option<KeyTipPlacement>,
    role: Option<Role>,
    access: Option<Box<Access>>,
    width: Option<Length>,
    height: Option<Length>,
    min_width: Option<Metric>,
    min_height: Option<Metric>,
    max_width: Option<f32>,
}

impl Frame {
    /// Applies the properties set on this frame to `element`, keeping the element's own values
    /// for the rest.
    pub fn apply(self, element: impl Into<Element>) -> Element {
        let mut element = element.into();
        element.key = self.key.map(ElementKey::Explicit).or(element.key);
        element.tag = self.tag.or(element.tag);
        element.handle = self.handle.or(element.handle);
        element.enabled &= self.enabled.unwrap_or(true);
        element.behaviors.append(self.behaviors);
        element.tooltip = self.tooltip.or(element.tooltip);
        element.access_key = self.access_key.or(element.access_key);
        element.key_tip = self.key_tip.unwrap_or(element.key_tip);
        element.role = self.role.or(element.role);
        element.access = Access::merge(element.access, self.access);
        element.width = self.width.unwrap_or(element.width);
        element.height = self.height.unwrap_or(element.height);
        element.min_width = self.min_width.unwrap_or(element.min_width);
        element.min_height = self.min_height.unwrap_or(element.min_height);
        element.max_width = self.max_width.unwrap_or(element.max_width);
        element
    }

    /// Takes the key, for a control whose outermost element is not the one it applies the frame
    /// to. A menu item with a submenu applies its frame to the item and keys the popup around it.
    pub fn take_key(&mut self) -> Option<Key> {
        self.key.take()
    }

    /// Takes the access key and its tip placement as a frame of their own, for a control whose
    /// pressable part is not its outermost element. An expander applies them to its header.
    pub fn take_access_key(&mut self) -> Self {
        Self {
            access_key: self.access_key.take(),
            key_tip: self.key_tip.take(),
            ..Self::default()
        }
    }

    pub(crate) fn build(self, kind: Kind) -> Element {
        self.apply(Element {
            key: None,
            tag: None,
            handle: None,
            enabled: true,
            behaviors: Behaviors::default(),
            tooltip: None,
            access_key: None,
            key_tip: KeyTipPlacement::Bottom,
            role: None,
            access: None,
            width: Length::Auto,
            height: Length::Auto,
            min_width: Metric::Fixed(0.0),
            min_height: Metric::Fixed(0.0),
            max_width: f32::INFINITY,
            kind,
        })
    }
}

/// The default for elements that need a viewport before they can produce their content.
pub(crate) fn fill_space<T: Framed>(element: T) -> T {
    element.width(Length::Fill(1.0)).height(Length::Fill(1.0))
}

/// Size and identity methods shared by element builders.
pub trait Framed: Sized {
    /// The builder's frame.
    fn frame(&mut self) -> &mut Frame;

    /// Sets the width.
    fn width(mut self, width: Length) -> Self {
        self.frame().width = Some(width.checked());
        self
    }

    /// Sets the height.
    fn height(mut self, height: Length) -> Self {
        self.frame().height = Some(height.checked());
        self
    }

    /// Sets the smallest width the element is given by its content size. Like a fixed size, it is
    /// kept and clipped when the parent has less room across its direction.
    fn min_width(mut self, width: impl Into<Metric>) -> Self {
        self.frame().min_width = Some(width.into());
        self
    }

    /// Sets the smallest height the element is given by its content size.
    fn min_height(mut self, height: impl Into<Metric>) -> Self {
        self.frame().min_height = Some(height.into());
        self
    }

    /// Sets the largest width the element measures its content with and is arranged at, so text
    /// inside it wraps at that width. A minimum width wins over it. Space beyond it in the slot
    /// the parent gives is left empty at the end. NaN is treated as no limit.
    fn max_width(mut self, width: f32) -> Self {
        self.frame().max_width = Some(if width.is_nan() {
            f32::INFINITY
        } else {
            width.max(0.0)
        });
        self
    }

    /// Sets the key that identifies this element among its siblings. Changing the key replaces
    /// the element and its retained state, even when it is the only child or the window's root.
    /// Without a key, state follows position among unkeyed siblings. Key the editor of a selected
    /// item as well as the row: two items can have identical text but different undo histories.
    fn key(mut self, key: impl Into<Key>) -> Self {
        self.frame().key = Some(key.into());
        self
    }

    /// Sets whether the element and everything inside it respond to input. Disabled elements show
    /// their disabled style and are skipped by pointer and keyboard input; if one has focus, focus
    /// moves to the next focusable element.
    fn enabled(mut self, enabled: bool) -> Self {
        self.frame().enabled = Some(enabled);
        self
    }

    /// Invokes `callback` when `shortcut` is pressed while this element or something inside it
    /// has focus, or for the outermost element, while nothing has focus. The innermost binding
    /// for a key wins, and on one element the last. A focused text field keeps the keys it uses
    /// for editing; Escape closes an open popup first. Held keys repeat. A key that runs a
    /// binding does not also type text, such as the space of Ctrl+Space.
    fn on_key(self, shortcut: impl Into<Shortcut>, callback: Callback<()>) -> Self {
        let shortcut = shortcut.into();
        self.on_key_press(move |press| {
            let KeyPress {
                key,
                shift,
                ctrl,
                alt,
            } = *press.event();
            !alt && shortcut.matches(key, shift, ctrl) && {
                press.call(&callback, ());
                true
            }
        })
    }

    /// Offers keys to `handler` while this element or something inside it has focus, as
    /// [`on_key`](Self::on_key) does, after the elements inside it and before the library's
    /// focus movement and activation keys. The handler returns `true` if it used the key, which
    /// then goes no further, and `false` to pass it on to the elements around this one. It runs
    /// as the key is handled, so it reads the element's current state through [`Routed`] and
    /// makes its requests there; application handlers it calls run afterwards. On one element,
    /// handlers and bindings are tried last first.
    fn on_key_press(mut self, handler: impl Fn(&mut Routed<KeyPress>) -> bool + 'static) -> Self {
        self.frame().behaviors.push(Behavior::Key(Rc::new(handler)));
        self
    }

    /// Offers keys to `handler` as the element's default behavior, as a control's own keys are.
    /// Defaults are tried after every [binding](Self::on_key) and [handler](Self::on_key_press)
    /// around the focused element, from focus outward, so an application can take a key from a
    /// control by binding it anywhere around it. An element's own keys, such as a button's Enter
    /// and Space, a list's navigation, a stack's [roving focus](Stack::roving), and an open
    /// popup's arrows, are its defaults, after any declared here, so a default around the
    /// element does not take them. Tab comes last. The handler returns `true` if it used the
    /// key, as a key handler does.
    fn on_key_default(mut self, handler: impl Fn(&mut Routed<KeyPress>) -> bool + 'static) -> Self {
        self.frame()
            .behaviors
            .push(Behavior::KeyDefault(Rc::new(handler)));
        self
    }

    /// Offers wheel rotation and tilt over the element to `handler`, after the handlers inside
    /// it and before those around it. Every handler on the way out from the element under the
    /// pointer comes before any list or scroll view scrolls. The handler returns `true` if it
    /// used the wheel, which then goes no further, and `false` to pass it on, so a chart that
    /// zooms with Ctrl+wheel inside a scroll view leaves the plain wheel to scroll. Like a
    /// [key handler](Self::on_key_press), it runs as the wheel is handled and makes its requests
    /// through [`Routed`]. On one element, the handler declared last is tried first.
    fn on_wheel(mut self, handler: impl Fn(&mut Routed<Wheel>) -> bool + 'static) -> Self {
        self.frame()
            .behaviors
            .push(Behavior::Wheel(Rc::new(handler)));
        self
    }

    /// Offers pointer moves to `handler` from the element the move targets outward: the element
    /// under the pointer or, during a press, the element pressed. While a popup is open, moves
    /// beneath it are offered only to the elements holding it, so a menu bar can open another
    /// menu as the pointer moves over its title. The handler returns `true` if it used the move,
    /// which then goes no further. Like a [key handler](Self::on_key_press), it reads the
    /// element's state and makes its requests through [`Routed`]. On one element, the handler
    /// declared last is tried first.
    fn on_pointer_move(
        mut self,
        handler: impl Fn(&mut Routed<PointerMove>) -> bool + 'static,
    ) -> Self {
        self.frame()
            .behaviors
            .push(Behavior::Move(Rc::new(handler)));
        self
    }

    /// Shows `text` in a tooltip after the pointer rests over the element. Pressing, typing, or
    /// scrolling hides it until the pointer leaves. Disabled elements show no tooltip.
    fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.frame().tooltip = Some(text.into());
        self
    }

    /// Gives the element an access key: a letter or digit that invokes it while Alt is held, or
    /// after Alt or F10 is pressed and released, which shows each access key in a key tip.
    /// Invoking an element moves focus to it, or to the first focusable element inside it, and
    /// clicks it if it is pressable, as Tab and Enter would. Only enabled elements that are at
    /// least partly visible in the topmost popup, or in the window when none is open, take their
    /// keys; the first in tree order takes a key that several share. Letters are matched without
    /// regard to case. Other characters are ignored.
    ///
    /// The keys work as WinUI's KeyTips. In access key mode, letters and digits are not typed, an
    /// unmatched key is ignored, and a key held down acts once. A popup's key clicks its anchor,
    /// and a key on another container only moves focus, so a composite puts its key on its
    /// pressable part. If invoking opens a popup, the mode continues in it, so Alt, F, N picks
    /// File > New; otherwise it ends. Escape closes the top popup and keeps the mode, then ends
    /// it; a press, losing focus, or any other key that is not a modifier ends it. Releasing
    /// another key, the wheel, or a press while Alt is down cancels the tap. Keys typed before a
    /// frame is drawn act on the layout the earlier keys produced. Keys match virtual keys, not
    /// characters. An application's F10 binding wins over the mode, while Alt+key never reaches
    /// bindings. AltGr arrives as Ctrl+Alt and is not an access key. Assistive technology reads
    /// the key as `Alt+F` on elements with a role. Tapping Alt or F10 does not open the system
    /// menu, while Alt+Space and Alt+F4 keep their system behavior.
    fn access_key(mut self, key: char) -> Self {
        self.frame().access_key = (key.is_ascii_alphanumeric()).then(|| key.to_ascii_uppercase());
        self
    }

    /// Sets where the element's [access key](Framed::access_key) tip is shown. The default is
    /// below the element; menu items show theirs to the left. A tip is drawn at the caption size,
    /// or the body size if the theme's caption size is invalid.
    fn key_tip(mut self, placement: KeyTipPlacement) -> Self {
        self.frame().key_tip = Some(placement);
        self
    }

    /// Names this element so [Context::focus] can find it. Unlike a key, an id need not be
    /// unique; requests use the first match in tree order. Assistive technology and UI tests
    /// also find elements by this id.
    ///
    /// Ids are shared by every window and component, so a component declared more than once
    /// should find its own elements with a [`FocusHandle`] instead.
    fn id(mut self, id: &'static str) -> Self {
        self.frame().tag = Some(id);
        self
    }

    /// Attaches `handle` so [Context::focus] and text requests made with it find this element.
    /// Declare each handle on one element at a time; requests use the first in tree order.
    fn focus_handle(mut self, handle: &FocusHandle) -> Self {
        self.frame().handle = Some(handle.clone());
        self
    }

    /// Skips this stop when a [modal] opens unless every stop is deferred. Does not change
    /// Tab order or defer the element's children.
    fn defer_modal_focus(mut self) -> Self {
        self.frame().behaviors.push(Behavior::DeferModalFocus);
        self
    }

    /// Sets what the element is to assistive technology, replacing the role its kind or control
    /// gives it.
    fn role(mut self, role: Role) -> Self {
        self.frame().role = Some(role);
        self
    }

    /// Sets the name assistive technology reads for the element, replacing the name it takes
    /// from its text or tooltip.
    fn name(mut self, name: impl Into<String>) -> Self {
        self.frame().access.get_or_insert_default().name = Some(name.into());
        self
    }

    /// Makes the element a live region: assistive technology reads it when it appears and when its
    /// name changes, without focus moving to it, as for a status message or an error. Only exposed
    /// elements, those with a role, are read; a label's name is its text. A region in a window's
    /// first snapshot is not announced, and there is no way to announce text without declaring it.
    fn live(mut self, live: Politeness) -> Self {
        self.frame().access.get_or_insert_default().live = Some(live);
        self
    }

    /// Tells assistive technology that the element shows or hides other content, such as the
    /// header of an expander, and whether that content is shown. Assistive technology expands or
    /// collapses it by clicking it. Elements in the anchor of a [`popup`] follow the popup.
    fn expanded(mut self, expanded: bool) -> Self {
        self.frame().access.get_or_insert_default().expanded = Some(expanded);
        self
    }

    /// Tells assistive technology whether the element is checked, such as a check box, and lets
    /// it toggle the element by clicking it.
    fn toggled(mut self, toggle: impl Into<Toggle>) -> Self {
        self.frame().access.get_or_insert_default().toggle = Some(toggle.into());
        self
    }

    /// Marks the element as an item of a set, such as a tab or radio button, and whether it is
    /// the selected one. Assistive technology selects it by clicking it. Tab enters a stack with
    /// [roving](Stack::roving) focus at its selected item, unless something inside already has
    /// focus. The rows of a [`List`] are selected as the list declares.
    fn selected(mut self, selected: bool) -> Self {
        self.frame().access.get_or_insert_default().selected = Some(selected);
        self
    }

    /// Tells assistive technology the element's position in its set, from zero, and the set's
    /// size, for items an application lays out itself, such as the tiles of a virtualized grid that
    /// builds only those in view. It reads the position from one. The rows of a [`List`] are
    /// positioned by the list.
    fn position_in_set(mut self, index: usize, count: usize) -> Self {
        self.frame().access.get_or_insert_default().position = Some((index, count));
        self
    }

    /// Tells assistive technology the element's value in a range, such as a slider's. Set it
    /// with [`on_set_value`](Self::on_set_value).
    fn range(mut self, range: RangeValue) -> Self {
        self.frame().access.get_or_insert_default().range = Some(range);
        self
    }

    /// Tells assistive technology the element's value as text, such as the chosen item of a combo
    /// box. Assistive technology cannot change it.
    fn value(mut self, value: impl Into<String>) -> Self {
        self.frame().access.get_or_insert_default().value = Some(value.into());
        self
    }

    /// Invokes `callback` when assistive technology sets the element's value in its
    /// [`range`](Self::range).
    fn on_set_value(mut self, callback: Callback<f64>) -> Self {
        self.frame().access.get_or_insert_default().on_set_value = Some(callback);
        self
    }

    /// Makes the element resizable, as a column header is: `callback` is invoked with the width,
    /// in DIPs, that the user or assistive technology asks it to take. The application stores
    /// the width and declares it. While the element has focus, Ctrl+Left and Ctrl+Right ask for
    /// 20 DIPs less or more than its laid-out width, and with Shift held 5; these are its
    /// [defaults](Self::on_key_default), so a binding around it comes first. Assistive technology
    /// resizes it through the Transform pattern. The width is not limited; the application
    /// applies its own minimum. Ctrl with the arrows needs no resize mode and leaves plain Left
    /// and Right to the lists that scroll with them.
    fn on_set_width(mut self, callback: Callback<f32>) -> Self {
        self.frame().access.get_or_insert_default().on_set_width = Some(callback);
        self
    }
}

macro_rules! framed {
    ($builder:ty) => {
        impl Framed for $builder {
            fn frame(&mut self) -> &mut Frame {
                &mut self.frame
            }
        }
    };
}

/// Arranges children in a row or column. Created with [`row`] or [`column()`].
///
/// A stack can also draw a background and outline, and respond to clicks. Controls such as
/// [`button`] are stacks with styles for each interaction state.
pub struct Stack {
    frame: Frame,
    data: StackData,
    /// Kept apart from the public frame, so replacing the frame keeps them.
    behaviors: Behaviors,
}

framed!(Stack);

/// Creates a stack that arranges children left to right.
pub fn row() -> Stack {
    stack(Axis::Horizontal)
}

/// Creates a stack that arranges children top to bottom.
pub fn column() -> Stack {
    stack(Axis::Vertical)
}

fn stack(axis: Axis) -> Stack {
    Stack {
        frame: Frame::default(),
        data: StackData {
            props: StackProps::new(axis),
            spacing: Metric::Fixed(0.0),
            padding: (Metric::Fixed(0.0), Metric::Fixed(0.0)),
            corner_radius: Metric::Fixed(0.0),
            children: Vec::new(),
        },
        behaviors: Behaviors::default(),
    }
}

impl Stack {
    /// Declares `behavior`, replacing an earlier one of its kind.
    fn behave(mut self, behavior: Behavior) -> Self {
        self.forget(&behavior);
        self.behaviors.push(behavior);
        self
    }

    fn forget(&mut self, behavior: &Behavior) {
        let kind = std::mem::discriminant(behavior);
        self.behaviors
            .retain(|other| std::mem::discriminant(other) != kind);
    }

    /// Sets the gap between adjacent children.
    pub fn spacing(mut self, spacing: impl Into<Metric>) -> Self {
        self.data.spacing = spacing.into();
        self
    }

    /// Sets the space between each of the stack's edges and its children.
    pub fn padding(self, padding: impl Into<Metric>) -> Self {
        let padding = padding.into();
        self.padding_xy(padding, padding)
    }

    /// Sets the space between the stack's left and right edges and its children, and between
    /// its top and bottom edges and its children.
    pub fn padding_xy(mut self, x: impl Into<Metric>, y: impl Into<Metric>) -> Self {
        self.data.padding = (x.into(), y.into());
        self
    }

    /// Sets how children are placed across the stack's direction.
    pub fn align(mut self, align: Align) -> Self {
        self.data.props.align = align;
        self
    }

    /// Sets where children are placed along the stack's direction when they do not fill it.
    /// `Stretch` places them at the start; use `Fill` lengths to fill the stack.
    pub fn justify(mut self, justify: Align) -> Self {
        self.data.props.justify = justify;
        self
    }

    /// Sets the radius of the corners of the background and outline.
    pub fn corner_radius(mut self, radius: impl Into<Metric>) -> Self {
        self.data.corner_radius = radius.into();
        self
    }

    /// Insets the background by one DIP so it does not show through a translucent outline,
    /// as with WinUI's `BackgroundSizing::InnerBorderEdge`. Does not affect layout.
    pub fn inner_fill(mut self) -> Self {
        self.data.props.inner_fill = true;
        self
    }

    /// Raises the stack `elevation` DIPs above what is behind it, casting a shadow in the theme's
    /// shadow colors, as Fluent's elevation ramp does: menus and tooltips are 16, dialogs 64.
    /// The shadow is painted beneath the stack and shows through a translucent fill. It does not
    /// change layout or input and is clipped like the stack, except that a popup's shadow falls
    /// outside the popup.
    ///
    /// The shadow follows Fluent 2: a key shadow offset down by half the elevation and blurred
    /// by half of it, and an ambient shadow blurred by 1, or 4 from elevation 28. Both are
    /// transparent in high contrast.
    pub fn elevation(mut self, elevation: f32) -> Self {
        self.data.props.elevation = extent(elevation);
        self
    }

    /// Sets the resting style.
    pub fn style(mut self, style: Style) -> Self {
        self.data.props.styles.rest = style;
        self
    }

    /// Sets the style while the pointer is over the stack, applied over the resting style.
    pub fn hover(mut self, style: Style) -> Self {
        self.data.props.styles.hover = style;
        self
    }

    /// Sets the style while the stack is pressed, applied over the resting style.
    pub fn pressed(mut self, style: Style) -> Self {
        self.data.props.styles.pressed = style;
        self
    }

    /// Sets the style while the stack is disabled, applied over the resting style.
    pub fn disabled(mut self, style: Style) -> Self {
        self.data.props.styles.disabled = style;
        self
    }

    /// Sets the handler invoked when the stack is clicked, or activated with Space or Enter.
    ///
    /// A stack with a click handler takes keyboard focus in tree order and has its own
    /// interaction state; stacks within it use that state to choose their styles.
    pub fn on_click(self, callback: Callback<()>) -> Self {
        self.behave(Behavior::Click(callback))
    }

    /// Sets the handler invoked as the pointer drags from a press on the stack. While dragging,
    /// the stack shows its pressed state and receives the pointer wherever it goes.
    ///
    /// On a stack without a [click handler](Self::on_click), as for a slider or a divider, the
    /// drag starts at the press. On a stack with one, as for an item that moves by dragging, the
    /// press is a click until the pointer moves beyond the system's drag distance, and then
    /// starts the drag, which does not click. Space and Enter click either way, and Escape
    /// cancels a drag. Once a view removes or disables the stack, removes its drag handler,
    /// or covers it with a modal, the drag reports nothing more:
    /// no `End` or `Cancel` follows a change the application made, so state it keeps for
    /// the drag should end with that change.
    ///
    /// Like [`on_click`](Self::on_click), a drag handler makes the stack take keyboard focus,
    /// unless it is not [`focusable`](Self::focusable).
    ///
    /// Drops are the application's: it turns the release position into a target from its own
    /// model. The library has no drop targets, and drags stay within a window.
    pub fn on_drag(self, callback: Callback<Drag>) -> Self {
        self.behave(Behavior::Drag(callback))
    }

    /// Sets the handler told where the pointer is while it is over the stack, and when it
    /// leaves. Every enabled stack with a hover handler under the pointer is told, whatever is
    /// drawn over it in the same window or popup, so a chart can follow the pointer across the
    /// labels it shows. Positions are relative to the stack as last presented, so a stack that
    /// moves under a still pointer is told its new position. A hover handler does not make the
    /// stack take presses or focus.
    pub fn on_hover(self, callback: Callback<Hover>) -> Self {
        self.behave(Behavior::Hover(callback))
    }

    /// Sets the handler told `true` when keyboard focus moves to the stack or an element inside
    /// it, and `false` when focus leaves them, as when a number box commits its text once focus
    /// moves elsewhere. Focus leaves when it moves to another element, including into a popup
    /// declared inside the stack's anchor content, or when the focused element is removed or
    /// disabled. A stack that is removed while it holds focus is told with its last handler.
    /// Focus that stays while the window is deactivated has not left.
    pub fn on_focus(self, callback: Callback<bool>) -> Self {
        self.behave(Behavior::Focus(callback))
    }

    /// Puts the stack in a group whose widest natural width is measured when a drag starts on
    /// one of its stacks, and reported as [`Drag::fit`]. Groups are identified by number within
    /// the nearest enclosing list, or the window: a table puts the cells of each column in a
    /// group, so a double press on a column's divider can size it to its widest visible cell.
    pub fn fit_group(self, group: usize) -> Self {
        self.behave(Behavior::FitGroup(group))
    }

    /// Sets whether the stack takes keyboard focus. By default a stack with a click or drag
    /// handler does and others do not. With `false`, an interactive stack is pointer-only, such
    /// as a handle for resizing what the keyboard reaches another way: pressing it leaves focus
    /// where it is, and it has no accessibility role unless it declares one with
    /// [`role`](Framed::role), as a spin button declares a button. With `true`, any stack is a
    /// Tab stop, so its [`on_key`](Framed::on_key) bindings serve a control drawn with a canvas
    /// or drawing, such as a chart that zooms with the keyboard.
    pub fn focusable(self, focusable: bool) -> Self {
        self.behave(Behavior::Focusable(focusable))
    }

    /// Sets the pointer's shape over the stack where it takes the pointer, and while it is
    /// dragged.
    pub fn cursor(self, cursor: Cursor) -> Self {
        self.behave(Behavior::Cursor(cursor))
    }

    /// Makes the focusable elements inside the stack a single Tab stop: the
    /// [selected](Self::selected) one, else the one focused last, else the first. The arrow keys
    /// move focus to the previous or next of them, wrapping, and Home and End to the first and
    /// last. For movement along the stack without wrapping, use [`roving_axis`](Self::roving_axis).
    /// A text field inside keeps the keys it uses, and a list keeps its navigation keys and
    /// keeps Left and Right while it can scroll that way.
    /// Roving is the stack's [default](Framed::on_key_default), so bindings anywhere around the
    /// focused element come first.
    pub fn roving(self, mode: Roving) -> Self {
        self.behave(Behavior::Roving(RovingGroup { mode, axis: None }))
    }

    /// Like [`roving`](Self::roving), but Left and Right move through a row, Up and Down
    /// through a column, and movement stops at the ends. The other arrows can move through
    /// an enclosing group. Home and End move to the first and last item.
    ///
    /// With [`Roving::Select`], hold Ctrl to move focus without selecting. With
    /// [`Roving::Focus`], moving focus never selects. Space and Enter still activate a
    /// focused button in either mode.
    ///
    /// ```
    /// use windows_ui::*;
    ///
    /// fn sizes(selected: usize, select: Callback<usize>) -> Stack {
    ///     column().roving_axis(Roving::Select).children(
    ///         ["Small", "Medium", "Large"].into_iter().enumerate().map(|(index, name)| {
    ///             let select = select.clone();
    ///             radio_button(index == selected, name)
    ///                 .on_select(Callback::new(move |()| select.call(index)))
    ///         }),
    ///     )
    /// }
    /// ```
    pub fn roving_axis(self, mode: Roving) -> Self {
        let axis = Some(self.data.props.axis);
        self.behave(Behavior::Roving(RovingGroup { mode, axis }))
    }

    /// Appends a child.
    pub fn child(mut self, child: impl Into<Element>) -> Self {
        self.data.children.push(child.into());
        self
    }

    /// Appends children.
    pub fn children<I>(mut self, children: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<Element>,
    {
        self.data
            .children
            .extend(children.into_iter().map(Into::into));
        self
    }
}

impl From<Stack> for Element {
    fn from(value: Stack) -> Self {
        let mut element = value.frame.build(Kind::Stack(value.data));
        element.behaviors.append(value.behaviors);
        element
    }
}

/// Displays text. Created with [`label`] or [`icon`].
///
/// By default the text is one line, clipped to the label. [`wrap`](Label::wrap) breaks it into
/// lines to fit the width it is given, and the label is as tall as those lines.
/// [`span`](Label::span) appends text with its own style:
///
/// ```no_run
/// # use windows_ui::*;
/// let saved = label("Saved to ").span(span("notes.txt").bold()).span(" just now");
/// ```
pub struct Label {
    frame: Frame,
    data: LabelData,
}

framed!(Label);

/// Creates a label.
pub fn label(text: impl Into<String>) -> Label {
    Label {
        frame: Frame::default(),
        data: LabelData {
            text: text.into(),
            size: None,
            color: None,
            font: None,
            flow: Flow::Line,
            runs: Vec::new(),
            links: Vec::new(),
        },
    }
}

/// Creates a label showing a glyph from the system icon font, Segoe Fluent Icons.
pub fn icon(glyph: char) -> Label {
    label(glyph).font(theme::ICON_FONT_FAMILY)
}

impl Label {
    /// Sets the font size, a fixed size in device-independent pixels or a font size role, instead
    /// of the theme's body size. A fixed size that is not positive and finite is ignored, as is a
    /// role the theme resolves to zero.
    pub fn size(mut self, size: impl Into<Metric>) -> Self {
        let size = size.into();
        if !matches!(size, Metric::Fixed(size) if !(size > 0.0 && size.is_finite())) {
            self.data.size = Some(size);
        }
        self
    }

    /// Sets the text color. By default, text uses the foreground of the nearest stack that sets
    /// one.
    pub fn color(mut self, color: Color) -> Self {
        self.data.color = Some(color);
        self
    }

    /// Sets the font family.
    pub fn font(mut self, family: impl Into<String>) -> Self {
        self.data.font = Some(family.into());
        self
    }

    /// Wraps the text at word boundaries to fit the label's width.
    pub fn wrap(mut self) -> Self {
        self.data.flow = Flow::Wrap { max_lines: 0 };
        self
    }

    /// Wraps the text and shows at most `lines` lines, ending the last with an ellipsis if text
    /// is cut off. Zero shows one line.
    pub fn max_lines(mut self, lines: usize) -> Self {
        self.data.flow = Flow::Wrap {
            max_lines: lines.max(1),
        };
        self
    }

    /// Keeps the text on one line and ends it with an ellipsis if it does not fit.
    pub fn ellipsis(mut self) -> Self {
        self.data.flow = Flow::Ellipsis;
        self
    }

    /// Appends text with its own style. Unstyled parts of the span use the label's style. Fonts
    /// and decorations are applied when the text is shaped; colors resolve when it is painted, so
    /// a change of color alone, or of theme, does not shape the label again.
    pub fn span(mut self, span: impl Into<Span>) -> Self {
        let mut span = span.into();
        let start = self.data.text.len();
        self.data.text.push_str(&span.text);
        let range = start..self.data.text.len();
        // An empty link has nothing to click or show focus on.
        if let Some(on_click) = span.on_click
            && !range.is_empty()
        {
            self.data.links.push(Link {
                range: range.clone(),
                on_click,
                colored: span.run.color.is_some(),
            });
        }
        if span.run != Run::default() {
            span.run.range = range;
            self.data.runs.push(span.run);
        }
        self
    }
}

/// Text with its own style within a label. Created with [`span`] and appended with
/// [`Label::span`].
pub struct Span {
    text: String,
    run: Run,
    on_click: Option<Callback<()>>,
}

/// Creates a span of text.
pub fn span(text: impl Into<String>) -> Span {
    Span {
        text: text.into(),
        run: Run::default(),
        on_click: None,
    }
}

impl Span {
    /// Makes the span a link: underlined, in the accent text color unless it sets its own, and
    /// a Tab stop that Enter or a click invokes. Only the link's own lines of text take the
    /// pointer, not the rest of the label, and a press invokes it only when released over the
    /// same link.
    pub fn on_click(mut self, callback: Callback<()>) -> Self {
        self.on_click = Some(callback);
        self.run.underline = true;
        self
    }

    /// Sets the font weight to semibold (600).
    pub fn semibold(mut self) -> Self {
        self.run.weight = Weight::Semibold;
        self
    }

    /// Sets the font weight to bold (700).
    pub fn bold(mut self) -> Self {
        self.run.weight = Weight::Bold;
        self
    }

    pub fn italic(mut self) -> Self {
        self.run.italic = true;
        self
    }

    pub fn underline(mut self) -> Self {
        self.run.underline = true;
        self
    }

    pub fn strikethrough(mut self) -> Self {
        self.run.strikethrough = true;
        self
    }

    /// Sets the text color.
    pub fn color(mut self, color: Color) -> Self {
        self.run.color = Some(color);
        self
    }

    /// Sets the font family.
    pub fn font(mut self, family: impl Into<String>) -> Self {
        self.run.font = Some(family.into());
        self
    }
}

impl From<&str> for Span {
    fn from(value: &str) -> Self {
        span(value)
    }
}

impl From<String> for Span {
    fn from(value: String) -> Self {
        span(value)
    }
}

impl From<Label> for Element {
    fn from(value: Label) -> Self {
        value.frame.build(Kind::Label(value.data))
    }
}

impl From<&str> for Element {
    fn from(value: &str) -> Self {
        label(value).into()
    }
}

impl From<&String> for Element {
    fn from(value: &String) -> Self {
        value.as_str().into()
    }
}

impl From<String> for Element {
    fn from(value: String) -> Self {
        label(value).into()
    }
}

/// Shows an image. Created with [`image`].
///
/// By default the image is its own size in device-independent pixels, scaled down to fit the
/// width it is given, never up. Setting only the width or the height keeps its aspect ratio.
/// Within its bounds, it is placed as [`stretch`](Self::stretch) says, on device pixels, and
/// clipped where it overflows them.
///
/// An image is decorative to assistive technology unless it has a [name](Framed::name) or a
/// [tooltip](Framed::tooltip).
pub struct Image {
    frame: Frame,
    source: ImageSource,
    stretch: Stretch,
}

framed!(Image);

/// Creates an image showing `source`.
pub fn image(source: &ImageSource) -> Image {
    Image {
        frame: Frame::default(),
        source: source.clone(),
        stretch: Stretch::Uniform,
    }
}

impl Image {
    /// Sets how the image fills its bounds. The default is [`Stretch::Uniform`].
    pub fn stretch(mut self, stretch: Stretch) -> Self {
        self.stretch = stretch;
        self
    }
}

impl From<Image> for Element {
    fn from(value: Image) -> Self {
        value.frame.build(Kind::Image(value.source, value.stretch))
    }
}

/// Draws custom content, such as a chart. Created with [`drawing`].
///
/// A drawing has no size of its own. Its [width](Framed::width) and [height](Framed::height)
/// default to `Length::Fill(1.0)`. Its callback draws with a
/// [`Draw`] in device-independent pixels from the drawing's top-left corner, clipped to its
/// bounds. The callback runs each time the window paints, and each view replaces it, so a drawing
/// of the component's state is redrawn after a message changes that state. Colors are theme
/// roles, resolved when painting, so a drawing follows theme and high contrast changes.
///
/// A drawing takes no input or focus; put it in a stack with [`Stack::on_drag`] or
/// [`Framed::on_key`] to respond to the pointer or keyboard. It is decorative to assistive
/// technology unless it has a [name](Framed::name) or a [tooltip](Framed::tooltip); then it is an
/// image, and [`Framed::value`] can describe what it shows.
pub struct Drawing {
    frame: Frame,
    content: DrawingContent,
}

pub(crate) type Place = dyn Fn(&mut Viewport);

pub(crate) struct DrawingContent {
    pub paint: Box<dyn Fn(&Draw, Option<&Place>)>,
    pub place: Option<Box<Place>>,
}

framed!(Drawing);

/// Creates a drawing painted by `draw`.
pub fn drawing(draw: impl Fn(&Draw) + 'static) -> Drawing {
    Drawing::new(move |frame, place| {
        if let Some(place) = place {
            frame.target.retained(frame, place, &draw);
        } else {
            draw(frame);
        }
    })
}

impl Drawing {
    pub(crate) fn new(paint: impl Fn(&Draw, Option<&Place>) + 'static) -> Self {
        fill_space(Self {
            frame: Frame::default(),
            content: DrawingContent {
                paint: Box::new(paint),
                place: None,
            },
        })
    }

    /// Retains the drawing as an image and moves it without redrawing its contents.
    ///
    /// Each call to `place` starts with an image the size of the element at its top left.
    /// Use [`Viewport::set_offset`] to move it and [`Viewport::set_size`] to draw a larger
    /// or smaller image. Both callbacks see the element's size. The element clips the image.
    ///
    /// Request a frame from `place` to move the image or from the drawing to change its pixels.
    /// Earlier window paints reuse both. Declaration, viewport size, motion preference, theme
    /// and device changes run both callbacks. An empty or oversized image skips drawing but
    /// keeps the next placement request. Each retained image costs storage for its pixel area.
    pub fn viewport(mut self, place: impl Fn(&mut Viewport) + 'static) -> Self {
        self.content.place = Some(Box::new(place));
        self
    }
}

impl From<Drawing> for Element {
    fn from(value: Drawing) -> Self {
        value.frame.build(Kind::Drawing(value.content))
    }
}

/// Scrolls its content vertically, and horizontally if asked. Created with [`scroll_view`].
///
/// The content is as tall as it asks to be and as wide as the view. Moving keyboard focus to an
/// element that is out of view scrolls it into view. The wheel scrolls the innermost view under
/// the pointer, and an outer one once the inner one has reached its end.
pub struct ScrollView {
    frame: Frame,
    child: Element,
    horizontal: bool,
    follow_end: bool,
}

framed!(ScrollView);

/// Creates a scroll view. Give it a `Fill` or `Fixed` height so it is shorter than its content.
pub fn scroll_view(child: impl Into<Element>) -> ScrollView {
    ScrollView {
        frame: Frame::default(),
        child: child.into(),
        horizontal: false,
        follow_end: false,
    }
}

impl ScrollView {
    /// Opens at the bottom and keeps the bottom in view as the content or viewport changes
    /// size. Scrolling away pauses following until the reader scrolls back to the bottom.
    /// A wheel glide uses its destination, so new output does not interrupt a scroll back
    /// through history. Off by default.
    pub fn follow_end(mut self, follow: bool) -> Self {
        self.follow_end = follow;
        self
    }

    /// Whether the content can be wider than the view and scroll horizontally. The content is
    /// then measured without a width limit and is at least as wide as the view. While it is
    /// wider, a horizontal scrollbar takes space under it, and Shift+wheel and horizontal wheels
    /// scroll it. A text area that does not [wrap](TextField::wrap) belongs in such a view.
    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }
}

impl From<ScrollView> for Element {
    fn from(value: ScrollView) -> Self {
        value.frame.build(Kind::Scroll(
            Box::new(value.child),
            value.horizontal,
            value.follow_end,
        ))
    }
}

/// Shows content over the window next to an anchor. Created with [`popup`].
///
/// Invoking a clickable stack in the anchor, such as a button, opens or closes the popup.
/// Invoking one in the content closes it, along with any popups containing it. Escape, a press
/// outside it, or the window losing focus also close it. The popup keeps its own open state, like
/// a scroll view keeps its offset.
///
/// While open, the content is drawn over the window and input outside it does not reach the
/// elements beneath; a press outside only closes it. Focus moves to the
/// [selected](Stack::selected) focusable element in the content, else the first, which is
/// scrolled into view. Tab and the arrow keys move within it, and focus returns when it closes.
/// If the topmost popup has no tab stops, Tab and Shift+Tab ask to close it and continue
/// in the next layer with tab stops, without leaving a modal overlay.
///
/// The content is placed below the anchor, or above it when there is more room there, within the
/// window. Content with a `Fill` width is at least as wide as the anchor.
///
/// With [`context`](Self::context), a context request opens the popup instead, as for a
/// [`context_menu`](crate::context_menu). With [`open`](Self::open), the application decides
/// whether it is open.
pub struct Popup {
    frame: Frame,
    data: PopupData,
}

framed!(Popup);

/// Creates a popup. Its size and position in the layout are the anchor's: unless set on the
/// popup, its width, height, and limits are the anchor's, so an anchor with a `Fill` height fills
/// the popup's slot.
pub fn popup(anchor: impl Into<Element>, content: impl Into<Element>) -> Popup {
    let content = content.into();
    popup_with(anchor, move || content)
}

/// Creates a popup whose content is built only while it is open, for content that is costly to
/// declare, such as a long list of items.
pub fn popup_with(
    anchor: impl Into<Element>,
    content: impl FnOnce() -> Element + 'static,
) -> Popup {
    Popup {
        frame: Frame::default(),
        data: PopupData {
            anchor: anchor.into(),
            content: Box::new(content),
            modal: false,
            context: false,
            side: false,
            on_dismiss: None,
            open: None,
        },
    }
}

impl Popup {
    /// Opens the popup on a context request anywhere in the anchor: a secondary click, Shift+F10,
    /// or the Menu key, rather than when something in the anchor is invoked. The content is
    /// placed at the pointer, or at the focused element for a key.
    ///
    /// A pointer request opens the innermost enabled context region under the pointer; over a
    /// list row it first focuses the list and selects the row, as Explorer does. A request
    /// outside an open popup only closes it, as a press does. A key request opens the innermost
    /// region holding focus, unless focus is in a popup's content. The anchor does not report
    /// expanding and collapsing to assistive technology.
    pub fn context(mut self) -> Self {
        self.data.context = true;
        self
    }

    /// Places the content beside the anchor, as for a submenu: to its right, or to its left when
    /// there is more room there, with the tops aligned within the window. It changes placement
    /// only: a submenu's Right and Left keys come from [`MenuItem::submenu`]. Only the innermost
    /// popup around an anchor responds to it, so invoking a submenu's item in a menu toggles only
    /// the submenu, and a press on the menu closes only the submenu.
    pub fn beside(mut self) -> Self {
        self.data.side = true;
        self
    }

    /// Lets the application decide whether the popup is open, as for a flyout whose content
    /// stays open while it is used: it is open while `open` is declared, and input that would
    /// open or close it calls `on_open` with what it asks for instead. Invoking the anchor asks
    /// for the opposite of `open`; Escape, a press outside, and the window losing focus ask to
    /// close it. Invoking an element in its content does not ask to close it or the popups
    /// around it, so a calendar can change months and close once a day is chosen. Declaring it
    /// open moves focus into its content, and declaring it closed returns focus from there, as
    /// when input opens and closes it. A [focus request](Context::focus) made in the update that
    /// opens it wins over focusing its first item. While a modal overlay is shown, only popups
    /// inside it open.
    pub fn open(mut self, open: bool, on_open: Callback<bool>) -> Self {
        self.data.open = Some((open, on_open));
        self
    }
}

impl From<Popup> for Element {
    fn from(value: Popup) -> Self {
        // The popup takes the anchor's place, so a parent sizes it as it would the anchor.
        let Popup { mut frame, data } = value;
        let anchor = &data.anchor;
        frame.width = frame.width.or(Some(anchor.width));
        frame.height = frame.height.or(Some(anchor.height));
        frame.min_width = frame.min_width.or(Some(anchor.min_width));
        frame.min_height = frame.min_height.or(Some(anchor.min_height));
        frame.max_width = frame.max_width.or(Some(anchor.max_width));
        frame.build(Kind::Popup(Box::new(data)))
    }
}

/// Shows content centered over the whole window, above a dimming scrim, for as long as it is
/// declared. Created with [`modal`].
///
/// A modal overlay takes no space where it is declared, and it closes only when the view stops
/// declaring it. While it is shown, input and assistive technology requests outside it do nothing
/// and key bindings outside it do not apply. Focus moves to the first focusable element that
/// does not [defer focus](Framed::defer_modal_focus), or the first if all defer. Tab stays
/// inside it, and focus returns to where it was when it is removed. Unlike a
/// popup's, its arrow keys move focus only where its content declares them, such as a
/// [roving](Stack::roving) group. Escape invokes [`on_dismiss`](Self::on_dismiss). Modal overlays
/// declared later are drawn over earlier ones, and opening one closes the popups outside it. The
/// scrim is transparent in high contrast.
///
/// The content is measured against the window width and centered at its desired size, limited to
/// the window; a `Fill` length fills the window. The key identifies the overlay; other frame
/// properties, such as size, name, and role, apply to the content. See [`dialog`](crate::dialog)
/// for a styled dialog.
pub struct Modal {
    frame: Frame,
    data: PopupData,
}

framed!(Modal);

/// Creates a modal overlay.
pub fn modal(content: impl Into<Element>) -> Modal {
    Modal {
        frame: Frame::default(),
        data: PopupData {
            anchor: column().into(),
            content: {
                let content = content.into();
                Box::new(move || content)
            },
            modal: true,
            context: false,
            side: false,
            on_dismiss: None,
            open: None,
        },
    }
}

impl Modal {
    /// Sets the handler invoked when Escape is pressed. The overlay stays until the view removes
    /// it, so the handler usually raises a message that does.
    pub fn on_dismiss(mut self, callback: Callback<()>) -> Self {
        self.data.on_dismiss = Some(callback);
        self
    }
}

impl From<Modal> for Element {
    fn from(value: Modal) -> Self {
        // The overlay node keeps only the key; size, name, role, and bindings describe the
        // content, since the overlay itself takes no space.
        let Modal {
            mut frame,
            mut data,
        } = value;
        let key = frame.key.take();
        let content = data.content;
        data.content = Box::new(move || frame.apply(content()));
        Frame {
            key,
            ..Frame::default()
        }
        .build(Kind::Popup(Box::new(data)))
    }
}

/// A window around the content of a view. Only the root of a view can be a window or a set of
/// [`windows`]. Without one, the view has one window with the [`Application`] title, and closing
/// it ends the application.
///
/// Windows uses the executable's first embedded icon for Alt+Tab and the standard title bar.
/// Include several sizes in the icon so Windows can choose an image for each display scale.
/// A custom [`Window::title_bar`] draws its own content.
///
/// Every window shares the component, its tasks, and the theme, and has its own focus, popups,
/// and modal overlays. A [focus request](Context::focus) moves focus in the window holding the
/// element without activating it. Removing a window's declaration drops its content at once, so
/// input the native window receives before it is destroyed does nothing. A window destroyed by
/// other code ends the application. The size limits, buttons, title, and `always_on_top` follow
/// each declaration, while the size and placement apply only when the window is created.
pub struct Window {
    data: WindowData,
}

/// Declares a window around `content`.
pub fn window(content: impl Into<Element>) -> Window {
    Window {
        data: WindowData {
            content: content.into(),
            title_bar: None,
            key: None,
            owner: None,
            title: None,
            on_close: None,
            size: None,
            placement: None,
            style: WindowStyle::default(),
        },
    }
}

/// Declares the application's windows. A window is created when it is first declared and
/// destroyed, with its content, when a view no longer declares it. Windows are matched by
/// [key](Window::key), or by position among the windows without one. The application ends when
/// a view declares no windows.
pub fn windows(windows: impl IntoIterator<Item = Window>) -> Element {
    let windows = windows.into_iter().map(|window| window.data).collect();
    Frame::default().build(Kind::Windows(windows))
}

impl Window {
    /// Keeps this window above its owner without blocking input to the owner. Minimizing the
    /// owner hides its open windows until it is restored. A window opened after the owner is
    /// minimized is shown without restoring the owner. [`Context::activate`] restores both.
    ///
    /// Declare the owner first, with the given [key](Self::key). Remove its owned windows
    /// from the view when removing the owner. Use [`on_close`](Self::on_close) to close
    /// an owned window without exiting the application.
    ///
    /// Panics if the owner is missing, follows this window, is itself owned, or changes
    /// while this window is open. Enabling [`always_on_top`](Self::always_on_top) on an
    /// owned window also panics. Set it on the owner instead.
    pub fn owner(mut self, key: impl Into<Key>) -> Self {
        self.data.owner = Some(key.into());
        self
    }

    /// Identifies the window across views, so it keeps its state when the windows before it
    /// change. Declaring two windows with the same key panics.
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.data.key = Some(key.into());
        self
    }

    /// Sets the client size in device-independent pixels that the window is created with.
    /// Without one, the window has the [`Application`] size. Later changes have no effect.
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.data.size = Some(Vector2::new(extent(width), extent(height)));
        self
    }

    /// Places the window where a [`Placement`] says it was when it is created, instead of at its
    /// [size](Self::size). The [`Application`] placement applies to the first window when it
    /// declares none. Later changes have no effect.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.data.placement = Some(placement);
        self
    }

    /// Sets the smallest client width in device-independent pixels the user can size the window
    /// to. Unlike the [size](Self::size), changes apply to the open window, which grows if it is
    /// smaller. Negative, NaN, and infinite values are treated as zero.
    pub fn min_width(mut self, width: f32) -> Self {
        self.data.style.min.x = extent(width);
        self
    }

    /// Sets the smallest client height, as [`min_width`](Self::min_width) does.
    pub fn min_height(mut self, height: f32) -> Self {
        self.data.style.min.y = extent(height);
        self
    }

    /// Sets the largest client width in device-independent pixels the user can size or maximize
    /// the window to. Changes apply to the open window, which shrinks if it is larger. A minimum
    /// width wins over it. NaN is treated as no limit. A maximized or minimized window fits new
    /// limits when it is restored. Maximizing keeps a maximum in its dimension and fills the
    /// other, as the system clamps to the maximum track size.
    pub fn max_width(mut self, width: f32) -> Self {
        self.data.style.max.x = limit(width);
        self
    }

    /// Sets the largest client height, as [`max_width`](Self::max_width) does. Equal minimum and
    /// maximum heights fix the height.
    pub fn max_height(mut self, height: f32) -> Self {
        self.data.style.max.y = limit(height);
        self
    }

    /// Sets whether the title bar has a minimize button. It has one by default.
    pub fn minimizable(mut self, minimizable: bool) -> Self {
        self.data.style.minimizable = minimizable;
        self
    }

    /// Sets whether the user can maximize the window from the title bar or system menu.
    /// Defaults to `true`. Disabling it does not prevent resizing or change the window's
    /// current or saved placement.
    pub fn maximizable(mut self, maximizable: bool) -> Self {
        self.data.style.maximizable = maximizable;
        self
    }

    /// Sets whether the user can resize the window by dragging its borders or choosing Size
    /// from the system menu. Defaults to `true`. Disabling resizing does not change the size
    /// limits or prevent [maximizing](Self::maximizable).
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.data.style.resizable = resizable;
        self
    }

    /// Keeps the window above windows that are not always on top, even while another window is
    /// active. Changing it does not activate the window.
    pub fn always_on_top(mut self, always_on_top: bool) -> Self {
        self.data.style.always_on_top = always_on_top;
        self
    }

    /// Sets the title shown in the title bar and taskbar. Without one, the window shows the
    /// [`Application`] title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.data.title = Some(title.into());
        self
    }

    /// Puts `content` in the title bar, in place of the title and icon, such as a search box, tabs
    /// or a back button. The [title](Self::title) still names the window in the taskbar and to
    /// assistive technology.
    ///
    /// The title bar spans the top of the window and is as tall as its content, but no shorter
    /// than the system's. `content` fills it up to the minimize, maximize, and close buttons,
    /// which the system draws over the theme's background. The window's own content fills the rest
    /// of the window, and the window's [size](Self::size) and limits include the title bar.
    ///
    /// Pressing the title bar where no control is, such as on a label or an empty part, moves the
    /// window, a double click maximizes it when [allowed](Self::maximizable), and a secondary
    /// click opens the system menu. A disabled control does none of these. The system takes the
    /// pointer there, so a tooltip or [`on_hover`](Stack::on_hover) works only on a control.
    pub fn title_bar(mut self, content: impl Into<Element>) -> Self {
        self.data.title_bar = Some(content.into());
        self
    }

    /// Makes closing the window a request. When the user closes the window, `callback` receives
    /// its placement and the window stays open; stop declaring the window to close it, or call
    /// [`Context::exit`] to end the application. Without a handler, closing the window ends
    /// the application.
    ///
    /// Session end cannot be prevented. The application processes close requests for windows
    /// with a placement before returning to Windows when possible. If the notification arrives
    /// while `update` is running a message box, for example, the application cannot run another
    /// update and Windows may end the process immediately. Save important changes as you go.
    pub fn on_close(mut self, callback: Callback<Placement>) -> Self {
        self.data.on_close = Some(callback);
        self
    }
}

impl From<Window> for Element {
    fn from(value: Window) -> Self {
        Frame::default().build(Kind::Window(Box::new(value.data)))
    }
}

/// A vertically scrolling list of uniform-height rows. Created with [`ViewContext::list`].
///
/// The list builds the visible rows and can keep rows with keyboard focus or open popups.
/// Its width and height default to `Length::Fill(1.0)`. The rows do not size the list.
/// A list with a [`header`](Self::header) also scrolls horizontally when the header is wider
/// than the list.
pub struct List {
    frame: Frame,
    data: ListData,
}

framed!(List);

impl List {
    /// Inserts a scrolling text header before each row in `starts`. `group` takes the first
    /// row index and returns a stable group key and title. The list builds a group when its
    /// header or any of its rows are built, so assistive technology can name the group even
    /// when the header is out of view. Group keys are separate from row keys.
    ///
    /// Headers take space but not selection, keyboard stops or item positions.
    ///
    /// # Panics
    ///
    /// The indices must be in range and strictly increasing. Built group keys must be unique.
    pub fn group_headers<K: Into<Key>>(
        mut self,
        starts: impl IntoIterator<Item = usize>,
        height: f32,
        group: impl Fn(usize) -> (K, String) + 'static,
    ) -> Self {
        let starts: Box<[_]> = starts.into_iter().collect();
        assert!(
            starts.last().is_none_or(|&i| i < self.data.count)
                && starts.windows(2).all(|pair| pair[0] < pair[1]),
            "group starts must be strictly increasing row indices within the list"
        );
        let height = extent(height);
        self.data.rows.groups = (!starts.is_empty() && height > 0.0).then(|| {
            Rc::new(ListGroups {
                starts,
                height,
                build: Box::new(move |index| {
                    let (key, title) = group(index);
                    (key.into(), title)
                }),
            })
        });
        self
    }

    /// Finds the current index of a row by its explicit key, or `None` if it was removed.
    /// Use [`ViewContext::builder`] to look up the key in the component's current data.
    ///
    /// This lets focus and open popups follow an item that moves outside the viewport.
    /// Without a lookup the list checks the visible rows and the old index. Rows without
    /// an explicit key always follow their index.
    ///
    /// # Panics
    ///
    /// A returned index must be in range and the row at that index must have the given key.
    pub fn find(mut self, find: Builder<Key, Option<usize>>) -> Self {
        self.data.rows.find = Some(find);
        self
    }

    /// Sets the selected row, which is highlighted and is the starting point for keyboard
    /// navigation. An index outside the list means no selection.
    pub fn selected(mut self, index: Option<usize>) -> Self {
        self.data.selected = index.filter(|&index| index < self.data.count);
        self
    }

    /// Sets the handler invoked when the user selects a row with the pointer or keyboard.
    ///
    /// A press selects the row it hit in the frame on screen. If the rows changed after that
    /// frame was drawn, the handler gets the current index of the row with the same key. The
    /// list checks the rows in view and the original index. Key rows that can move or be removed.
    ///
    /// Keyboard navigation can select a row before the list builds it. Map the index through
    /// the data for this view, not through the built elements. If an earlier message can reorder
    /// or remove items, map the index to an item id in the callback, not in [`Component::update`].
    pub fn on_select(mut self, callback: Callback<usize>) -> Self {
        self.data.on_select = Some(callback);
        self
    }

    /// Sets the handler invoked when the user opens a row: a double press on it, Enter on the
    /// selected row, or assistive technology invoking it. A double press selects the row first;
    /// it opens only if both presses hit the same row, by key.
    ///
    /// Both callbacks receive indices from the same view, before either message is handled.
    /// If selection can reorder the list, send the item id as in [`on_select`](Self::on_select).
    pub fn on_invoke(mut self, callback: Callback<usize>) -> Self {
        self.data.on_invoke = Some(callback);
        self
    }

    /// Shows the rows as a tree that the application flattens: `item` describes the row at an
    /// index, and the rows of an item's children follow it when it is expanded. The application
    /// decides what is expanded, receiving requests through [`on_expand`](Self::on_expand).
    ///
    /// Right expands the selected row, or selects its first child if it is expanded. Left
    /// collapses it, or selects its parent: the nearest row before it with a smaller depth.
    /// Neither scrolls the list horizontally. These keys are the list's
    /// [defaults](Framed::on_key_default), so bindings around it come first. Assistive technology
    /// sees each row's level and expanded state.
    pub fn tree(mut self, item: impl Fn(usize) -> TreeItem + 'static) -> Self {
        self.data.tree = Some(Rc::new(item));
        self
    }

    /// Sets the handler invoked with a row index and whether to expand it when the user expands
    /// or collapses a row of a [`tree`](Self::tree): with the keyboard, through assistive
    /// technology, or with an element in the row that calls
    /// [`expand_row`](ViewContext::expand_row), such as the chevron of a
    /// [`TableColumns::tree_row`](crate::TableColumns::tree_row). As WinUI's `TreeView` raises one
    /// `Expanding` event for each, this is the only handler. The index belongs to this view,
    /// as in [`on_select`](Self::on_select).
    pub fn on_expand(mut self, callback: Callback<(usize, bool)>) -> Self {
        self.data.on_expand = Some(callback);
        self
    }

    /// Sets an element shown above the rows that stays in place as they scroll vertically. The
    /// header is measured at the list's width, and the header and rows are laid out at the
    /// greater of the two widths; when the header is wider, the list scrolls horizontally and
    /// the header scrolls with the rows.
    pub fn header(mut self, header: impl Into<Element>) -> Self {
        self.data.header = Some(Box::new(header.into()));
        self
    }

    /// Sets the style of an unselected row under the pointer, as WinUI's
    /// `PointerOverBackground`. By default it is filled with [`Color::SubtleFillHover`].
    ///
    /// Row styles paint behind the row, inset by 2 pixels with the theme's corner radius, and
    /// their foreground colors the row's text that does not set its own.
    pub fn row_hover(mut self, style: Style) -> Self {
        self.data.rows.styles.row.hover = style;
        self
    }

    /// Sets the style of the selected row, as WinUI's `SelectedBackground`. By default it is
    /// filled with [`Color::SubtleFillSelected`].
    pub fn selected_row(mut self, style: Style) -> Self {
        self.data.rows.styles.selected.rest = style;
        self
    }

    /// Sets the style of the selected row under the pointer, as WinUI's
    /// `SelectedPointerOverBackground`. Unset properties are taken from the
    /// [`selected_row`](Self::selected_row) style. By default it is filled with
    /// [`Color::SubtleFillSelectedHover`].
    pub fn selected_row_hover(mut self, style: Style) -> Self {
        self.data.rows.styles.selected.hover = style;
        self
    }

    /// Sets the color of the pill at the leading edge of the selected row, or `None` for no pill,
    /// as WinUI's `SelectionIndicatorBrush`. By default it is [`Color::Accent`].
    pub fn selection_indicator(mut self, color: Option<Color>) -> Self {
        self.data.rows.styles.indicator = color;
        self
    }
}

impl From<List> for Element {
    fn from(mut value: List) -> Self {
        // Defaults declared on the list are tried before the tree's keys.
        if value.data.tree.is_some() {
            let on_expand = value.data.on_expand.clone();
            let handler = move |press: &mut Routed<KeyPress>| tree_keys(press, on_expand.as_ref());
            let declared = std::mem::take(&mut value.frame.behaviors);
            value
                .frame
                .behaviors
                .push(Behavior::KeyDefault(Rc::new(handler)));
            value.frame.behaviors.append(declared);
        }
        value.frame.build(Kind::List(value.data))
    }
}

impl<C: Component> ViewContext<C> {
    /// Creates a list of `count` rows, each `row_height` tall: a fixed size in device-independent
    /// pixels or a role such as [`Metric::ControlHeight`]. A list whose rows have no height shows
    /// none. A row's content is clipped to its row, as in a grid cell, so content taller than
    /// `row_height`, such as text enlarged by the system text size, is cut off rather than
    /// overlapping the next row.
    ///
    /// Rows use the full width. Leave room for the [selection indicator](List::selection_indicator)
    /// at the left edge, for example with `row().padding_xy(12.0, 0.0).child(label(text))`,
    /// or turn it off with `selection_indicator(None)`.
    ///
    /// Layout calls `row` for visible rows and can keep rows with focus or open popups outside
    /// the viewport. A new declaration can call `row` at the old index to check the key and
    /// refresh handlers. Use [`List::find`] to locate a moved key offscreen. Between declarations
    /// it can reuse built rows, so do not rely on a call per scroll.
    /// Rows without a key are identified by index, separate from explicit keys. Give rows stable,
    /// unique keys if items can move. Duplicate keys panic when the rows are realized together,
    /// which can happen during scrolling. In a [`List::tree`], the context passed to `row` has
    /// the row's [`tree_item`](Self::tree_item) and [`expand_row`](Self::expand_row).
    pub fn list<F>(&self, count: usize, row_height: impl Into<Metric>, row: F) -> List
    where
        F: Fn(&C, usize, &Self) -> Element + 'static,
    {
        let rows = self.builder(move |component, (index, tree_row), cx: &Self| {
            row(component, index, &cx.with_tree_row(tree_row))
        });
        fill_space(List {
            frame: Frame::default(),
            data: ListData {
                count,
                row_height: row_height.into(),
                selected: None,
                on_select: None,
                on_invoke: None,
                tree: None,
                on_expand: None,
                header: None,
                rows: Box::new(ListRows {
                    builder: rows,
                    find: None,
                    groups: None,
                    styles: RowStyles {
                        row: Styles {
                            hover: Style::new().fill(Color::SubtleFillHover),
                            ..Styles::default()
                        },
                        selected: Styles {
                            rest: Style::new().fill(Color::SubtleFillSelected),
                            hover: Style::new().fill(Color::SubtleFillSelectedHover),
                            ..Styles::default()
                        },
                        indicator: Some(Color::Accent),
                    },
                }),
            },
        })
    }
}

/// Editable text. [`text_input`] creates it bare: no background, outline, or padding, so an
/// application can place it in its own chrome or draw a code view around it. [`text_field`] and
/// [`text_area`] are the stock text fields, styled by [`text_control`]. The builders below set the
/// field's styles for each state, as a stack's do; the field fades between them.
///
/// The field displays the declared value. Each edit is reported to the
/// [`on_change`](Self::on_change) handler, and the next declaration replaces the field's text if
/// it differs, so the application can accept, normalize, or reject an edit by what it declares.
/// The caret, selection, undo history, and IME composition belong to the field, or to a
/// [`TextSession`] declared with [`session`](Self::session).
///
/// A rejected edit restores the text and caret and drops its undo step. A value the application
/// changes after an edit, undo, or redo joins the last undo step and the next redo step, so the
/// history stays consistent with the text. Undo steps record the replacements and the selection
/// to restore, not copies of the text, and consecutive typing extends the last step.
///
/// A double press selects a word (a run of whitespace or of other characters, as Ctrl+Left and
/// Ctrl+Right move, never crossing a newline) and a triple press the line without its newline;
/// dragging or Shift+pressing then extends by that unit. A field without focus still shows a
/// selection, in the inactive selection colors, so a find bar's match stays visible. Offsets are
/// UTF-8 byte offsets, and the IME composes inline.
pub struct TextField {
    frame: Frame,
    data: TextFieldData,
}

framed!(TextField);

/// Creates a bare single-line text field displaying `value`, with no background, outline, or
/// padding. Its text is the theme's text color, dimmed while disabled, unless a style sets the
/// foreground.
pub fn text_input(value: impl Into<Rope>) -> TextField {
    TextField {
        frame: Frame::default(),
        data: TextFieldData {
            value: value.into(),
            placeholder: String::new(),
            on_change: None,
            on_select: None,
            multiline: false,
            password: false,
            wrap: true,
            session: None,
            chrome: None,
            runs: None,
        },
    }
}

impl TextField {
    /// Makes the field hold several lines. Its text wraps to its width unless
    /// [`wrap`](Self::wrap) turns that off, Enter inserts a newline, and it grows with its lines,
    /// showing at least three; place it in a [`scroll_view`] to limit its height. A
    /// [`password`](Self::password) field stays on one line.
    ///
    /// Paste and assistive technology's SetValue turn CRLF and CR into `\n`; a single-line field
    /// takes only the first line. Up and Down keep the caret's column, Home and End go to the ends
    /// of the visual line, and Page Up and Page Down move the caret by the visible height of the
    /// enclosing scroll view and scroll it by as much. Edits scroll the caret into view through
    /// the enclosing scroll views. Trailing spaces hang past the wrap width, as DirectWrite lays
    /// them out.
    pub fn multiline(mut self) -> Self {
        self.data.multiline = !self.data.password;
        self
    }

    fn chrome(&mut self) -> &mut FieldChrome {
        self.data.chrome.get_or_insert_default()
    }

    /// Sets the field's style at rest. Its foreground is the color of the text.
    pub fn style(mut self, style: Style) -> Self {
        self.chrome().rest = style;
        self
    }

    /// Sets the style while the pointer is over the field, applied over the resting style.
    pub fn hover(mut self, style: Style) -> Self {
        self.chrome().hover = style;
        self
    }

    /// Sets the style while the field has keyboard focus, applied over the resting style. It
    /// takes precedence over hover. A focused field's bottom stroke is two pixels thick.
    pub fn focused(mut self, style: Style) -> Self {
        self.chrome().focused = style;
        self
    }

    /// Sets the style while the field is disabled, applied over the resting style.
    pub fn disabled(mut self, style: Style) -> Self {
        self.chrome().disabled = style;
        self
    }

    /// Rounds the corners of the field's background and outline.
    pub fn corner_radius(mut self, radius: impl Into<Metric>) -> Self {
        self.chrome().corner_radius = radius.into();
        self
    }

    /// Sets the space between the field's left and right edges and its text, and between its top
    /// and bottom edges and its text. A single line is centered vertically and has at least that
    /// space above and below it.
    pub fn padding_xy(mut self, x: impl Into<Metric>, y: impl Into<Metric>) -> Self {
        self.chrome().padding = (x.into(), y.into());
        self
    }

    /// Sets the font family of the text and placeholder, in place of the theme's, as a code view
    /// uses a monospaced font.
    pub fn font(mut self, family: &'static str) -> Self {
        self.chrome().font = Some(family);
        self
    }

    /// Sets the text shown while the field is empty.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.data.placeholder = text.into();
        self
    }

    /// Sets the handler that receives the edited text, as a [`String`] or a [`Rope`].
    ///
    /// A `String` copies the whole text for each edit, which suits short fields. A large document
    /// should keep the `Rope` in its model and pass it back to the field: an edit then copies
    /// only the pieces it touches, and the field recognizes the pieces it already has. A closure
    /// that does not name the type needs an annotation, as in `|text: String|`.
    pub fn on_change<T: From<Rope> + 'static>(mut self, callback: Callback<T>) -> Self {
        self.data.on_change = Some(Callback::new(move |text: Rope| {
            callback.call(T::from(text));
        }));
        self
    }

    /// Sets the handler that receives the selection when input or a [`Context::select_text`] or
    /// [`Context::replace_text`] request changes it, including its direction: the caret of a
    /// selection made backward comes before its anchor. A declaration that changes the text,
    /// such as one that rejects an edit or shortens the text, does not report the selection it
    /// moves. The selection is reported at most once per batch of input, and only if it changed.
    pub fn on_select(mut self, callback: Callback<TextSelection>) -> Self {
        self.data.on_select = Some(callback);
        self
    }

    /// Whether a [`multiline`](Self::multiline) field wraps its lines to its width, which it does
    /// by default. Without wrapping it is as wide as its longest line, and at least as wide as it
    /// is arranged; place it in a [`scroll_view`] that scrolls
    /// [horizontally](ScrollView::horizontal) to keep its caret in view. A single-line field does
    /// not wrap either way. The width covers only the measured text, so it can grow as a large
    /// document finishes measuring.
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.data.wrap = wrap;
        self
    }

    /// Makes the field a single-line password box, as WinUI's `PasswordBox`: it shows a bullet
    /// for each character, word moves go to the start or end, copy and cut do nothing, the IME
    /// is off, and assistive technology reads the masks and is told the field holds a password.
    /// Paste and typing still edit it as usual. It shares every editing path with other fields,
    /// and assistive technology's text ranges are in mask offsets, as browsers expose password
    /// inputs.
    pub fn password(mut self) -> Self {
        self.data.password = true;
        self.data.multiline = false;
        self
    }

    /// Keeps the field's editing state in `session` rather than in the field, so it lasts while
    /// the field shows another session or is not declared. Declaring a different session switches
    /// the field to that session's state; see [`TextSession`]. Showing the same session in
    /// two fields at once panics.
    pub fn session(mut self, session: &TextSession) -> Self {
        self.data.session = Some(session.clone());
        self
    }

    /// Colors ranges of the text and fills behind them, as a code view colors its syntax or marks
    /// search matches. Make `runs` with [`ViewContext::builder`], so it reads the component's
    /// state, as list rows do.
    ///
    /// Each time the field paints, `runs` is called once with the range of the value it shows,
    /// in UTF-8 byte offsets, and returns runs in the same offsets, in any order. Only the
    /// visible paragraphs are asked for, so a large document's cost follows the view. Later runs
    /// win where they overlap. Ranges past the text are cut at its end, and offsets inside a
    /// character move to its start. Selected text is drawn in the selection colors over the
    /// runs, and a composition in progress keeps the field's text color. A
    /// [`password`](Self::password) field ignores runs, which could show where its characters
    /// differ.
    pub fn runs(mut self, runs: Builder<Range<usize>, Vec<TextRun>>) -> Self {
        self.data.runs = Some(runs);
        self
    }
}

impl From<TextField> for Element {
    fn from(value: TextField) -> Self {
        value.frame.build(Kind::TextField(value.data))
    }
}
