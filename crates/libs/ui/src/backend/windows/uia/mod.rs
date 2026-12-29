//! The UI Automation provider: COM objects that answer assistive technology from the last
//! published [`AccessTree`] and post its requests to the UI thread.
//!
//! Nothing is created until a client sends `WM_GETOBJECT`, and the snapshot is built only from
//! then on. Providers never touch the host, so calls that UI Automation makes while the UI thread
//! pumps messages cannot reenter it. Each queued action posts its own `WM_ACCESS` and each message
//! applies one action, so actions stay in order with input deferred during a nested modal loop.
//! The providers use `implement_decl!`, whose objects have no `IRustObject` and cannot be
//! downcast with `cast_object_ref`, so a text range a client passes back is read through the
//! private `IRangeSpan` interface.
//!
//! A scroll view is a pane with the Scroll pattern, as WinUI exposes a ScrollViewer, except inside
//! a list, tab list, or combo box, whose items stay their children. Every element supports
//! ScrollItem, which scrolls enclosing lists and scroll views as keyboard focus does; reveals
//! (ScrollIntoView on elements and text ranges) work on disabled elements. Only built list rows
//! have elements: `GetSelection` returns only built rows, a grid's `GetItem` fails with
//! `UIA_E_ELEMENTNOTAVAILABLE` for others, and ItemContainer and VirtualizedItem are not
//! implemented. A held row element follows its keyed row through collapse and sort and expires
//! once the row is not built. Keyboard focus is the list's, and UIA reports it on the selected
//! row once that row is built, as WinUI's ListView does, so a screen reader reads each row as
//! arrows move the selection; `SetFocus` on a row focuses the list and selects the row. A
//! Transform `Resize` takes physical pixels and divides by the scale.

// Patterns match the generated UIA constants by their Windows names.
#![expect(non_upper_case_globals)]

use super::*;
use bindings::TextUnit;
use bindings::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use windows_core::*;

#[expect(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    clippy::upper_case_acronyms
)]
mod bindings;

/// Posted when assistive technology has queued requests for the UI thread.
pub(super) const WM_ACCESS: i32 = WM_APP + 1;

/// The host's side of UI Automation, connected when a client first asks for the window.
#[derive(Default)]
pub(super) struct Access {
    shared: Option<Arc<Shared>>,
    /// Changes to report once the host is no longer borrowed.
    events: Vec<AccessEvent>,
    /// The snapshot clients last heard about: the first one, then the one changes were last
    /// raised from. Property changes report their old values from it.
    raised: Option<Arc<AccessTree>>,
}

impl Access {
    #[cfg(test)]
    pub fn connected(&self) -> bool {
        self.shared.is_some()
    }

    /// Whether a `WM_GETOBJECT` asks for the window's UI Automation provider.
    pub fn is_request(lparam: isize) -> bool {
        lparam as i32 == UiaRootObjectId
    }

    /// Connects the providers, building the first snapshot with `tree`.
    pub fn connect(
        &mut self,
        hwnd: super::bindings::HWND,
        dpi: u32,
        tree: impl FnOnce() -> Arc<AccessTree>,
    ) -> Connection {
        let shared = self.shared.get_or_insert_with(|| {
            let tree = tree();
            self.raised = Some(Arc::clone(&tree));
            Shared::new(hwnd, dpi, tree)
        });
        Connection(Arc::clone(shared))
    }

    /// Publishes the snapshot of a submitted frame and keeps its changes to report.
    pub fn publish(&mut self, submitted: Option<(Arc<AccessTree>, Vec<AccessEvent>)>, dpi: u32) {
        if let Some((tree, events)) = submitted {
            self.shared.as_ref().unwrap().publish(tree, dpi);
            self.events.extend(events);
        }
    }

    /// Takes the changes to report. UI Automation can call back into the providers while they
    /// are raised, so they are raised without the host borrowed.
    pub fn pending(&mut self) -> Pending {
        Pending(self.shared.clone().map(|shared| {
            let new = shared.tree();
            let old = self.raised.replace(Arc::clone(&new)).unwrap();
            let events = std::mem::take(&mut self.events);
            Changes {
                shared,
                old,
                new,
                events,
            }
        }))
    }

    /// Takes the oldest queued request. Each request posts one `WM_ACCESS`, so taking one per
    /// message keeps requests in order with the input around them, such as a close requested
    /// between two invokes.
    pub fn action(&self) -> Option<(NodeId, Action)> {
        self.shared.as_ref()?.take_action()
    }

    /// Disconnects the providers from a window being destroyed. Call
    /// [`Closed::release`] once the host is no longer borrowed.
    pub fn close(&mut self) -> Closed {
        Closed(self.shared.take().inspect(|shared| shared.close()))
    }
}

/// The providers connected for a `WM_GETOBJECT` request.
pub(super) struct Connection(Arc<Shared>);

impl Connection {
    pub fn answer(self, hwnd: super::bindings::HWND, wparam: usize, lparam: isize) -> isize {
        answer(&self.0, hwnd, wparam, lparam)
    }
}

/// Changes taken from [`Access::pending`].
pub(super) struct Pending(Option<Changes>);

/// Events since clients last heard, with the snapshots before and after them.
struct Changes {
    shared: Arc<Shared>,
    old: Arc<AccessTree>,
    new: Arc<AccessTree>,
    events: Vec<AccessEvent>,
}

impl Pending {
    /// Whether there are no events to raise.
    pub fn is_empty(&self) -> bool {
        self.0
            .as_ref()
            .is_none_or(|changes| changes.events.is_empty())
    }

    pub fn raise(self) {
        if let Some(changes) = self.0 {
            raise(changes);
        }
    }
}

/// Providers taken from [`Access::close`].
pub(super) struct Closed(Option<Arc<Shared>>);

impl Closed {
    pub fn release(self, hwnd: super::bindings::HWND) {
        if self.0.is_some() {
            disconnect(hwnd);
        }
    }
}

/// What the providers of a window share with its UI thread.
struct Shared {
    /// The window, or zero once it is destroyed.
    hwnd: AtomicUsize,
    dpi: AtomicU32,
    tree: Mutex<Arc<AccessTree>>,
    actions: Mutex<VecDeque<(NodeId, Action)>>,
}

impl Shared {
    pub fn new(hwnd: super::bindings::HWND, dpi: u32, tree: Arc<AccessTree>) -> Arc<Self> {
        Arc::new(Self {
            hwnd: AtomicUsize::new(hwnd as usize),
            dpi: AtomicU32::new(dpi),
            tree: Mutex::new(tree),
            actions: Mutex::default(),
        })
    }

    pub fn publish(&self, tree: Arc<AccessTree>, dpi: u32) {
        self.dpi.store(dpi, Ordering::Relaxed);
        *self.tree.lock().unwrap() = tree;
    }

    pub fn take_action(&self) -> Option<(NodeId, Action)> {
        self.actions.lock().unwrap().pop_front()
    }

    /// Disconnects the providers from a destroyed window.
    pub fn close(&self) {
        // Clients can hold providers long after WM_DESTROY. Retire the snapshot and
        // serialize disconnection with posting so no request can refill the queue.
        let mut actions = self.actions.lock().unwrap();
        self.hwnd.store(0, Ordering::Release);
        *actions = VecDeque::new();
        *self.tree.lock().unwrap() = Arc::default();
    }

    fn tree(&self) -> Arc<AccessTree> {
        Arc::clone(&self.tree.lock().unwrap())
    }

    fn hwnd(&self) -> Result<HWND> {
        match self.hwnd.load(Ordering::Acquire) {
            0 => Err(not_available()),
            hwnd => Ok(hwnd as HWND),
        }
    }

    fn scale(&self) -> f64 {
        self.dpi.load(Ordering::Relaxed) as f64 / 96.0
    }

    /// The screen position of the client area, which UI Automation coordinates are relative to.
    fn origin(&self) -> Result<POINT> {
        let mut origin = POINT::default();
        unsafe { ClientToScreen(self.hwnd()?, &mut origin).ok()? };
        Ok(origin)
    }

    /// Queues a request for an element that is still present and, unless the request only
    /// changes what is shown, enabled.
    fn act(&self, id: NodeId, action: Action) -> Result<()> {
        match self.tree().get(id) {
            None => return Err(not_available()),
            Some(node) if !node.enabled && !action.reads() => {
                return Err(HRESULT(UIA_E_ELEMENTNOTENABLED as i32).into());
            }
            Some(_) => {}
        }
        // The message is posted with the queue locked and the request queued only if it was
        // posted, so every queued request has its own message.
        let mut actions = self.actions.lock().unwrap();
        unsafe { PostMessageW(self.hwnd()?, WM_ACCESS as u32, 0, 0).ok()? };
        actions.push_back((id, action));
        Ok(())
    }
}

fn not_available() -> Error {
    HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32).into()
}

/// Answers `WM_GETOBJECT` with the window's root provider.
fn answer(
    shared: &Arc<Shared>,
    hwnd: super::bindings::HWND,
    wparam: usize,
    lparam: isize,
) -> isize {
    let root: IRawElementProviderSimple = Root(Arc::clone(shared)).into();
    unsafe { UiaReturnRawElementProvider(hwnd.cast(), wparam, lparam, root.as_raw()) }
}

/// Releases the providers UI Automation holds for a window being destroyed.
fn disconnect(hwnd: super::bindings::HWND) {
    unsafe { UiaReturnRawElementProvider(hwnd.cast(), 0, 0, core::ptr::null_mut()) };
}

/// Reports changes between snapshots to listening clients.
fn raise(changes: Changes) {
    let Changes {
        shared,
        old,
        new,
        events,
    } = changes;
    if events.is_empty() || !unsafe { UiaClientsAreListening() }.as_bool() {
        return;
    }
    let provider = |id: NodeId| -> IRawElementProviderSimple {
        if id == AccessTree::WINDOW {
            Root(Arc::clone(&shared)).into()
        } else {
            Element::new(&shared, id).into()
        }
    };
    // Failures mean the client went away, which leaves nothing to report.
    for notice in notices(&old, &new, events) {
        unsafe {
            match notice {
                Notice::Event(id, event) => {
                    _ = UiaRaiseAutomationEvent(provider(id).as_raw(), event);
                }
                Notice::Children(id) => {
                    // Only ChildRemoved takes a runtime id.
                    _ = UiaRaiseStructureChangedEvent(
                        provider(id).as_raw(),
                        StructureChangeType_ChildrenInvalidated,
                        core::ptr::null_mut(),
                        0,
                    );
                }
                Notice::Property(id, property, old, new) => {
                    let old = old.map_or_else(VARIANT::default, |old| old.variant());
                    let new = new.variant();
                    _ = UiaRaiseAutomationPropertyChangedEvent(
                        provider(id).as_raw(),
                        property,
                        old.clone(),
                        new.clone(),
                    );
                    free(old);
                    free(new);
                }
            }
        }
    }
}

/// What to tell clients about events between the snapshot they last heard about and the newest.
#[derive(Debug, PartialEq)]
pub(crate) enum Notice {
    Event(NodeId, EVENTID),
    /// The element's children were invalidated.
    Children(NodeId),
    /// A property changed from the value clients last heard, or none for an element or property
    /// that is new.
    Property(NodeId, PROPERTYID, Option<Property>, Property),
}

/// Decides the notices for `events`. A property is reported once, with the value clients last
/// heard, and not at all if it is back at that value; an item reports being selected only when
/// clients last heard it was not. Events for elements missing from `new` are dropped, since
/// clients can no longer reach them.
pub(crate) fn notices(old: &AccessTree, new: &AccessTree, events: Vec<AccessEvent>) -> Vec<Notice> {
    let mut notices = Vec::new();
    let mut reported = std::collections::HashSet::new();
    for event in events {
        let id = match event {
            AccessEvent::Focus(id)
            | AccessEvent::Name(id)
            | AccessEvent::Toggle(id)
            | AccessEvent::Selected(id)
            | AccessEvent::Range(id)
            | AccessEvent::Enabled(id)
            | AccessEvent::Children(id)
            | AccessEvent::Text(id)
            | AccessEvent::TextSelection(id)
            | AccessEvent::Expanded(id)
            | AccessEvent::Value(id)
            | AccessEvent::Scroll(id, _)
            | AccessEvent::ScrollSize(id, _)
            | AccessEvent::Live(id) => id,
        };
        let Some(node) = new.get(id) else { continue };
        let before = old.get(id);
        // Reports a property from its value clients last heard to its value in `node`, and
        // whether it changed.
        let mut changed =
            |property: PROPERTYID, read: &dyn Fn(&AccessNode) -> Option<Property>| -> bool {
                let Some(after) = read(node) else {
                    return false;
                };
                let before = before.and_then(read);
                if before.as_ref() == Some(&after) || !reported.insert((id, property)) {
                    return false;
                }
                notices.push(Notice::Property(id, property, before, after));
                true
            };
        match event {
            AccessEvent::Focus(id) => {
                notices.push(Notice::Event(id, UIA_AutomationFocusChangedEventId));
            }
            AccessEvent::Children(id) => notices.push(Notice::Children(id)),
            AccessEvent::Live(id) => notices.push(Notice::Event(id, UIA_LiveRegionChangedEventId)),
            AccessEvent::Name(_) => {
                changed(UIA_NamePropertyId, &|node| {
                    Some(Property::Text(node.name.clone()))
                });
            }
            AccessEvent::Enabled(_) => {
                changed(UIA_IsEnabledPropertyId, &|node| {
                    Some(Property::Bool(node.enabled))
                });
            }
            AccessEvent::Toggle(_) => {
                changed(UIA_ToggleToggleStatePropertyId, &|node| {
                    node.toggle
                        .map(|toggle| Property::Int(toggle_state(toggle)))
                });
            }
            AccessEvent::Selected(id) => {
                if changed(UIA_SelectionItemIsSelectedPropertyId, &|node| {
                    node.selected.map(Property::Bool)
                }) && node.selected == Some(true)
                {
                    notices.push(Notice::Event(id, UIA_SelectionItem_ElementSelectedEventId));
                }
            }
            AccessEvent::Range(_) => {
                changed(UIA_RangeValueValuePropertyId, &|node| {
                    node.range.map(|range| Property::Double(range.value))
                });
            }
            AccessEvent::Text(id) => {
                // A text area's value is its whole text, so raising it per edit would copy the
                // text for every keystroke; clients read it on request and follow the text
                // pattern's events instead, as they do for RichEdit.
                changed(UIA_ValueValuePropertyId, &|node| {
                    let text = node.text.as_ref().filter(|text| !text.multiline)?;
                    Some(Property::Text(String::from(&text.text)))
                });
                notices.push(Notice::Event(id, UIA_Text_TextChangedEventId));
            }
            AccessEvent::Expanded(_) => {
                changed(UIA_ExpandCollapseExpandCollapseStatePropertyId, &|node| {
                    node.expanded
                        .map(|expanded| Property::Int(expand_state(expanded)))
                });
            }
            AccessEvent::Value(_) => {
                changed(UIA_ValueValuePropertyId, &|node| {
                    node.value.clone().map(Property::Text)
                });
            }
            AccessEvent::Scroll(_, axis) => {
                let property = match axis {
                    Axis::Horizontal => UIA_ScrollHorizontalScrollPercentPropertyId,
                    Axis::Vertical => UIA_ScrollVerticalScrollPercentPropertyId,
                };
                changed(property, &|node| {
                    node.scroll
                        .map(|scroll| Property::Double(percent(scroll.axis(axis))))
                });
            }
            AccessEvent::ScrollSize(_, axis) => {
                let (view, scrollable) = match axis {
                    Axis::Horizontal => (
                        UIA_ScrollHorizontalViewSizePropertyId,
                        UIA_ScrollHorizontallyScrollablePropertyId,
                    ),
                    Axis::Vertical => (
                        UIA_ScrollVerticalViewSizePropertyId,
                        UIA_ScrollVerticallyScrollablePropertyId,
                    ),
                };
                changed(view, &|node| {
                    node.scroll
                        .map(|scroll| Property::Double(scroll.axis(axis).view))
                });
                changed(scrollable, &|node| {
                    node.scroll
                        .map(|scroll| Property::Bool(scroll.axis(axis).percent.is_some()))
                });
            }
            AccessEvent::TextSelection(id) => {
                notices.push(Notice::Event(id, UIA_Text_TextSelectionChangedEventId));
            }
        }
    }
    notices
}

/// A property value as clients see it, compared before it becomes a VARIANT.
#[derive(Debug, PartialEq)]
pub(crate) enum Property {
    Text(String),
    Bool(bool),
    Int(i32),
    Double(f64),
}

impl Property {
    fn variant(&self) -> VARIANT {
        match self {
            Self::Text(text) => bstr(text),
            Self::Bool(value) => boolean(*value),
            Self::Int(value) => int(*value),
            Self::Double(value) => double(*value),
        }
    }
}

fn variant(vt: VARENUM, set: impl FnOnce(&mut tagVARIANT_0_0_0)) -> VARIANT {
    let mut inner = tagVARIANT_0_0 {
        vt: vt as u16,
        ..Default::default()
    };
    set(&mut inner.Anonymous);
    VARIANT {
        Anonymous: tagVARIANT_0 {
            Anonymous: core::mem::ManuallyDrop::new(inner),
        },
    }
}

fn bstr(text: &str) -> VARIANT {
    variant(VT_BSTR, |value| {
        value.bstrVal = core::mem::ManuallyDrop::new(BSTR::from(text));
    })
}

fn boolean(value: bool) -> VARIANT {
    variant(VT_BOOL, |v| v.boolVal = if value { -1 } else { 0 })
}

fn int(value: i32) -> VARIANT {
    variant(VT_I4, |v| v.lVal = value)
}

fn double(value: f64) -> VARIANT {
    variant(VT_R8, |v| v.dblVal = value)
}

/// Frees a VARIANT built here and not handed to UI Automation.
fn free(value: VARIANT) {
    // SAFETY: only VT_BSTR values built here own anything.
    unsafe {
        let mut inner = core::mem::ManuallyDrop::into_inner(value.Anonymous.Anonymous);
        if inner.vt == VT_BSTR as u16 {
            core::mem::ManuallyDrop::drop(&mut inner.Anonymous.bstrVal);
        }
    }
}

fn toggle_state(toggle: Toggle) -> ToggleState {
    match toggle {
        Toggle::Off => ToggleState_Off,
        Toggle::On => ToggleState_On,
        Toggle::Indeterminate => ToggleState_Indeterminate,
    }
}

/// Layout snaps edges to device pixels, so each edge is rounded to the pixel it lies on rather
/// than scaling the width, whose `f32` error can truncate a pixel in clients that use integers.
fn ui_rect(rect: Rect, scale: f64, origin: POINT) -> UiaRect {
    let pixel = |dips: f32| (dips as f64 * scale).round();
    let (left, top) = (pixel(rect.left), pixel(rect.top));
    UiaRect {
        left: origin.x as f64 + left,
        top: origin.y as f64 + top,
        width: (pixel(rect.right) - left).max(0.0),
        height: (pixel(rect.bottom) - top).max(0.0),
    }
}

/// The provider for the window, which the system's window provider hosts.
struct Root(Arc<Shared>);

implement_decl! {
    impl Root as Root_Impl: [
        IRawElementProviderSimple,
        IRawElementProviderFragment,
        IRawElementProviderFragmentRoot,
    ]
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, _: PATTERNID) -> Result<IUnknown> {
        Err(Error::empty())
    }

    fn GetPropertyValue(&self, property: PROPERTYID) -> Result<VARIANT> {
        Ok(match property {
            UIA_FrameworkIdPropertyId => bstr("windows-ui"),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        let hwnd = self.0.hwnd()?;
        let mut host = core::ptr::null_mut();
        unsafe {
            UiaHostProviderFromHwnd(hwnd, &mut host).ok()?;
            if host.is_null() {
                return Err(Error::empty());
            }
            Ok(IRawElementProviderSimple::from_raw(host))
        }
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let tree = self.0.tree();
        let child = match direction {
            NavigateDirection_FirstChild => tree.child(AccessTree::WINDOW, false),
            NavigateDirection_LastChild => tree.child(AccessTree::WINDOW, true),
            _ => None,
        };
        child
            .map(|id| Element::new(&self.0, id).into())
            .ok_or_else(Error::empty)
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(core::ptr::null_mut())
    }

    fn get_BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(UiaRect::default())
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(core::ptr::null_mut())
    }

    fn SetFocus(&self) -> HRESULT {
        HRESULT(0)
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.to_interface())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let scale = self.0.scale();
        let origin = self.0.origin()?;
        let point = Vector2::new(
            ((x - origin.x as f64) / scale) as f32,
            ((y - origin.y as f64) / scale) as f32,
        );
        match self.0.tree().hit(point) {
            Some(id) => Ok(Element::new(&self.0, id).into()),
            None => Ok(self.to_interface()),
        }
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        self.0
            .tree()
            .focus
            .map(|id| Element::new(&self.0, id).into())
            .ok_or_else(Error::empty)
    }
}

/// The provider for an element, found by its id in the current snapshot.
struct Element {
    shared: Arc<Shared>,
    id: NodeId,
}

impl Element {
    fn new(shared: &Arc<Shared>, id: NodeId) -> Self {
        Self {
            shared: Arc::clone(shared),
            id,
        }
    }

    /// Reads the element from the current snapshot.
    fn with<T>(&self, f: impl FnOnce(&AccessTree, &AccessNode) -> T) -> Result<T> {
        self.shared.hwnd()?;
        let tree = self.shared.tree();
        let node = tree.get(self.id).ok_or_else(not_available)?;
        Ok(f(&tree, node))
    }

    fn role(&self) -> Result<Option<Role>> {
        self.with(|_, node| node.role)
    }

    /// Reads the element's text from the current snapshot.
    fn text<T>(&self, f: impl FnOnce(&AccessNode, &AccessText) -> T) -> Result<T> {
        self.with(|_, node| node.text.as_deref().map(|text| f(node, text)))?
            .ok_or_else(Error::empty)
    }

    fn text_range(&self, range: Range<usize>) -> ITextRangeProvider {
        TextRange {
            shared: Arc::clone(&self.shared),
            id: self.id,
            range: Mutex::new(range),
        }
        .into()
    }

    fn range(&self) -> Result<RangeValue> {
        self.with(|_, node| node.range)?.ok_or_else(Error::empty)
    }
}

implement_decl! {
    impl Element as Element_Impl: [
        IRawElementProviderSimple,
        IRawElementProviderFragment,
        IInvokeProvider,
        IToggleProvider,
        IRangeValueProvider,
        ISelectionItemProvider,
        IValueProvider,
        ITextProvider,
        IExpandCollapseProvider,
        IScrollProvider,
        IScrollItemProvider,
        ISelectionProvider,
        IGridProvider,
        ITableProvider,
        IGridItemProvider,
        ITableItemProvider,
    ]
}

impl IRawElementProviderSimple_Impl for Element_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, pattern: PATTERNID) -> Result<IUnknown> {
        let (
            role,
            text,
            value,
            expanded,
            scroll,
            invokable,
            cell,
            resizable,
            toggle,
            selected,
            range,
        ) = self.with(|_, node| {
            let text = node.text.is_some();
            (
                node.role,
                text,
                text || node.value.is_some(),
                node.expanded.is_some(),
                node.scroll.is_some(),
                node.invokable,
                node.cell.is_some(),
                node.resizable,
                node.toggle.is_some(),
                node.selected.is_some(),
                node.range.is_some(),
            )
        })?;
        if resizable && pattern == UIA_TransformPatternId {
            let transform: ITransformProvider =
                Transform(Element::new(&self.shared, self.id)).into();
            return Ok(transform.into());
        }
        let supported = pattern == UIA_ScrollItemPatternId
            || invokable && pattern == UIA_InvokePatternId
            || cell && (pattern == UIA_GridItemPatternId || pattern == UIA_TableItemPatternId)
            || scroll && pattern == UIA_ScrollPatternId
            || text && pattern == UIA_TextPatternId
            || value && pattern == UIA_ValuePatternId
            || expanded && pattern == UIA_ExpandCollapsePatternId
            || toggle && pattern == UIA_TogglePatternId
            || selected && pattern == UIA_SelectionItemPatternId
            || range && pattern == UIA_RangeValuePatternId
            // A button that toggles is toggled rather than invoked, as WinUI's ToggleButton.
            || !toggle
                && pattern == UIA_InvokePatternId
                && matches!(
                    role,
                    Some(Role::Button | Role::Link | Role::MenuItem | Role::SplitButton)
                )
            || matches!(
                (role, pattern),
                (
                    Some(Role::List | Role::TabList | Role::ComboBox | Role::Table),
                    UIA_SelectionPatternId
                ) | (Some(Role::Table), UIA_GridPatternId | UIA_TablePatternId)
            );
        if supported {
            Ok(self.to_interface())
        } else {
            Err(Error::empty())
        }
    }

    fn GetPropertyValue(&self, property: PROPERTYID) -> Result<VARIANT> {
        let focus = self.shared.tree().focus;
        self.with(|_, node| match property {
            UIA_ControlTypePropertyId => int(control_type(node.role)),
            UIA_NamePropertyId if !node.name.is_empty() => bstr(&node.name),
            UIA_HelpTextPropertyId if !node.help.is_empty() => bstr(&node.help),
            UIA_AccessKeyPropertyId => match node.access_key {
                Some(key) => bstr(&format!("Alt+{key}")),
                None => VARIANT::default(),
            },
            UIA_AutomationIdPropertyId => match node.automation_id {
                Some(id) => bstr(id),
                None => VARIANT::default(),
            },
            UIA_FrameworkIdPropertyId => bstr("windows-ui"),
            UIA_IsEnabledPropertyId => boolean(node.enabled),
            UIA_IsKeyboardFocusablePropertyId => boolean(node.focusable),
            UIA_HasKeyboardFocusPropertyId => boolean(focus == Some(node.id)),
            UIA_IsOffscreenPropertyId => boolean(node.offscreen()),
            UIA_IsPasswordPropertyId => {
                boolean(node.text.as_ref().is_some_and(|text| text.password))
            }
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => boolean(true),
            UIA_IsDialogPropertyId => boolean(node.role == Some(Role::Dialog)),
            UIA_LiveSettingPropertyId if let Some(live) = node.live => int(match live {
                Politeness::Polite => Polite,
                Politeness::Assertive => Assertive,
            }),
            UIA_PositionInSetPropertyId if let Some((position, _)) = node.position => {
                int(position as i32)
            }
            UIA_SizeOfSetPropertyId if let Some((_, size)) = node.position => int(size as i32),
            UIA_LevelPropertyId if let Some(level) = node.level => int(level as i32),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        Err(Error::empty())
    }
}

fn control_type(role: Option<Role>) -> i32 {
    match role {
        Some(Role::CheckBox) => UIA_CheckBoxControlTypeId,
        Some(Role::RadioButton) => UIA_RadioButtonControlTypeId,
        Some(Role::Slider) => UIA_SliderControlTypeId,
        Some(Role::Spinner) => UIA_SpinnerControlTypeId,
        Some(Role::SplitButton) => UIA_SplitButtonControlTypeId,
        Some(Role::ProgressBar) => UIA_ProgressBarControlTypeId,
        Some(Role::Tab) => UIA_TabItemControlTypeId,
        Some(Role::TabList) => UIA_TabControlTypeId,
        Some(Role::List) => UIA_ListControlTypeId,
        Some(Role::ListItem) => UIA_ListItemControlTypeId,
        Some(Role::Text) => UIA_TextControlTypeId,
        Some(Role::Edit) => UIA_EditControlTypeId,
        Some(Role::Group) => UIA_GroupControlTypeId,
        // As WinUI exposes an InfoBar.
        Some(Role::Status) => UIA_StatusBarControlTypeId,
        Some(Role::ComboBox) => UIA_ComboBoxControlTypeId,
        Some(Role::Link) => UIA_HyperlinkControlTypeId,
        Some(Role::Image) => UIA_ImageControlTypeId,
        // As browsers expose a dialog: a pane that reports itself as a dialog.
        Some(Role::Dialog) => UIA_PaneControlTypeId,
        // As WinUI exposes a ScrollViewer.
        Some(Role::ScrollView) => UIA_PaneControlTypeId,
        Some(Role::MenuBar) => UIA_MenuBarControlTypeId,
        Some(Role::Menu) => UIA_MenuControlTypeId,
        Some(Role::MenuItem) => UIA_MenuItemControlTypeId,
        Some(Role::Separator) => UIA_SeparatorControlTypeId,
        // As WinUI and browsers expose a grid with selectable rows, and the cells in its rows.
        Some(Role::Table) => UIA_DataGridControlTypeId,
        Some(Role::TableRow | Role::Cell) => UIA_DataItemControlTypeId,
        Some(Role::Header) => UIA_HeaderControlTypeId,
        Some(Role::ColumnHeader) => UIA_HeaderItemControlTypeId,
        // WinUI exposes a toggle switch as a button with the toggle pattern.
        Some(Role::Button | Role::Switch) => UIA_ButtonControlTypeId,
        // Only the window has no role, and the window's own provider answers for it.
        None => UIA_PaneControlTypeId,
    }
}

impl IRawElementProviderFragment_Impl for Element_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let next = self.with(|tree, node| match direction {
            NavigateDirection_Parent => tree.parent(node.id),
            NavigateDirection_FirstChild => tree.child(node.id, false),
            NavigateDirection_LastChild => tree.child(node.id, true),
            NavigateDirection_NextSibling => tree.sibling(node.id, true),
            NavigateDirection_PreviousSibling => tree.sibling(node.id, false),
            _ => None,
        })?;
        match next {
            Some(AccessTree::WINDOW) => Ok(Root(Arc::clone(&self.shared)).into()),
            Some(id) => Ok(Element::new(&self.shared, id).into()),
            None => Err(Error::empty()),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let parts = [
            UiaAppendRuntimeId,
            self.id.0 as i32,
            (self.id.0 >> 32) as i32,
        ];
        unsafe {
            let array = SafeArrayCreateVector(VT_I4 as u16, 0, parts.len() as u32);
            if array.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            for (mut index, part) in (0..).zip(parts) {
                SafeArrayPutElement(array, &mut index, (&part as *const i32).cast()).ok()?;
            }
            Ok(array)
        }
    }

    fn get_BoundingRectangle(&self) -> Result<UiaRect> {
        let scale = self.shared.scale();
        let origin = self.shared.origin()?;
        self.with(|_, node| {
            if node.offscreen() {
                UiaRect::default()
            } else {
                ui_rect(node.visible, scale, origin)
            }
        })
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(core::ptr::null_mut())
    }

    fn SetFocus(&self) -> HRESULT {
        result(self.shared.act(self.id, Action::Focus))
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        self.shared.hwnd()?;
        Ok(Root(Arc::clone(&self.shared)).into())
    }
}

fn result(result: Result<()>) -> HRESULT {
    match result {
        Ok(()) => HRESULT(0),
        Err(error) => error.code(),
    }
}

impl IInvokeProvider_Impl for Element_Impl {
    fn Invoke(&self) -> HRESULT {
        result(self.shared.act(self.id, Action::Click))
    }
}

impl IToggleProvider_Impl for Element_Impl {
    fn Toggle(&self) -> HRESULT {
        result(self.shared.act(self.id, Action::Click))
    }

    fn ToggleState(&self) -> Result<ToggleState> {
        let toggle = self.with(|_, node| node.toggle)?;
        toggle.map(toggle_state).ok_or_else(Error::empty)
    }
}

impl IRangeValueProvider_Impl for Element_Impl {
    fn SetValue(&self, value: f64) -> HRESULT {
        let range = self.with(|_, node| node.range.filter(|_| node.settable));
        match range {
            Ok(Some(range)) if (range.min..=range.max).contains(&value) => {
                result(self.shared.act(self.id, Action::SetValue(value)))
            }
            Ok(Some(_)) => E_INVALIDARG,
            Ok(None) => HRESULT(UIA_E_ELEMENTNOTENABLED as i32),
            Err(error) => error.code(),
        }
    }

    fn Value(&self) -> Result<f64> {
        Ok(self.range()?.value)
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        self.with(|_, node| (!node.settable || !node.enabled).into())
    }

    fn Maximum(&self) -> Result<f64> {
        Ok(self.range()?.max)
    }

    fn Minimum(&self) -> Result<f64> {
        Ok(self.range()?.min)
    }

    fn LargeChange(&self) -> Result<f64> {
        Ok(self.range()?.large_change)
    }

    fn SmallChange(&self) -> Result<f64> {
        Ok(self.range()?.small_change)
    }
}

/// The Transform pattern of a resizable element, such as a column header, which can be resized
/// but not moved or rotated. It is its own object, since an element implements the most
/// interfaces `implement_decl!` allows.
struct Transform(Element);

implement_decl! {
    impl Transform as Transform_Impl: [ITransformProvider]
}

impl ITransformProvider_Impl for Transform_Impl {
    fn Move(&self, _: f64, _: f64) -> HRESULT {
        E_INVALIDOPERATION
    }

    fn Resize(&self, width: f64, _: f64) -> HRESULT {
        if !width.is_finite() || width < 0.0 {
            return E_INVALIDARG;
        }
        // UI Automation sizes are in physical pixels.
        let width = (width / self.0.shared.scale()) as f32;
        result(self.0.shared.act(self.0.id, Action::SetWidth(width)))
    }

    fn Rotate(&self, _: f64) -> HRESULT {
        E_INVALIDOPERATION
    }

    fn CanMove(&self) -> Result<BOOL> {
        Ok(false.into())
    }

    fn CanResize(&self) -> Result<BOOL> {
        self.0
            .with(|_, node| (node.resizable && node.enabled).into())
    }

    fn CanRotate(&self) -> Result<BOOL> {
        Ok(false.into())
    }
}

impl ISelectionItemProvider_Impl for Element_Impl {
    fn Select(&self) -> HRESULT {
        result(self.shared.act(self.id, Action::Select))
    }

    fn AddToSelection(&self) -> HRESULT {
        // Single selection: adding is selecting, which is all a client may ask of an unselected
        // item.
        result(self.shared.act(self.id, Action::Select))
    }

    fn RemoveFromSelection(&self) -> HRESULT {
        E_INVALIDOPERATION
    }

    fn IsSelected(&self) -> Result<BOOL> {
        let selected = self.with(|_, node| node.selected)?;
        selected.map(BOOL::from).ok_or_else(Error::empty)
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        let parent = self.with(|tree, node| tree.parent(node.id))?;
        match parent {
            Some(AccessTree::WINDOW) | None => Err(Error::empty()),
            Some(id) => Ok(Element::new(&self.shared, id).into()),
        }
    }
}

impl ISelectionProvider_Impl for Element_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        // Only built items are exposed, so a selected row outside a list's viewport is not part
        // of the selection a client sees.
        let selected: Vec<_> = self.with(|tree, node| {
            node.children
                .iter()
                .map(|&index| &tree.nodes[index])
                .filter(|item| item.selected == Some(true))
                .map(|item| item.id)
                .collect()
        })?;
        let providers: Vec<IRawElementProviderSimple> = selected
            .into_iter()
            .map(|id| Element::new(&self.shared, id).into())
            .collect();
        interfaces(&providers)
    }

    fn CanSelectMultiple(&self) -> Result<BOOL> {
        Ok(false.into())
    }

    fn IsSelectionRequired(&self) -> Result<BOOL> {
        Ok((self.role()? == Some(Role::TabList)).into())
    }
}

impl Element_Impl {
    fn providers(&self, ids: Vec<NodeId>) -> Result<*mut SAFEARRAY> {
        let providers: Vec<IRawElementProviderSimple> = ids
            .into_iter()
            .map(|id| Element::new(&self.shared, id).into())
            .collect();
        interfaces(&providers)
    }

    fn cell(&self) -> Result<(usize, usize)> {
        self.with(|_, node| node.cell)?.ok_or_else(Error::empty)
    }

    fn grid(&self) -> Result<(usize, usize)> {
        self.with(|_, node| node.grid)?.ok_or_else(Error::empty)
    }
}

// Only built rows are exposed, so asking for a cell in a row outside the viewport fails as an
// element that is not available.
impl IGridProvider_Impl for Element_Impl {
    fn GetItem(&self, row: i32, column: i32) -> Result<IRawElementProviderSimple> {
        let (rows, columns) = self.grid()?;
        let (Ok(row), Ok(column)) = (usize::try_from(row), usize::try_from(column)) else {
            return Err(E_INVALIDARG.into());
        };
        if row >= rows || column >= columns {
            return Err(E_INVALIDARG.into());
        }
        let cell = self.with(|tree, node| tree.table_cell(node.id, row, column))?;
        let cell = cell.ok_or_else(not_available)?;
        Ok(Element::new(&self.shared, cell).into())
    }

    fn RowCount(&self) -> Result<i32> {
        Ok(self.grid()?.0 as i32)
    }

    fn ColumnCount(&self) -> Result<i32> {
        Ok(self.grid()?.1 as i32)
    }
}

impl ITableProvider_Impl for Element_Impl {
    fn GetRowHeaders(&self) -> Result<*mut SAFEARRAY> {
        self.providers(Vec::new())
    }

    fn GetColumnHeaders(&self) -> Result<*mut SAFEARRAY> {
        let headers = self.with(|tree, node| tree.column_headers(node.id))?;
        self.providers(headers)
    }

    fn RowOrColumnMajor(&self) -> Result<RowOrColumnMajor> {
        Ok(RowOrColumnMajor_RowMajor)
    }
}

impl IGridItemProvider_Impl for Element_Impl {
    fn Row(&self) -> Result<i32> {
        Ok(self.cell()?.0 as i32)
    }

    fn Column(&self) -> Result<i32> {
        Ok(self.cell()?.1 as i32)
    }

    fn RowSpan(&self) -> Result<i32> {
        Ok(1)
    }

    fn ColumnSpan(&self) -> Result<i32> {
        Ok(1)
    }

    fn ContainingGrid(&self) -> Result<IRawElementProviderSimple> {
        let table = self.with(|tree, node| tree.table_of(node.id))?;
        Ok(Element::new(&self.shared, table.ok_or_else(Error::empty)?).into())
    }
}

impl ITableItemProvider_Impl for Element_Impl {
    fn GetRowHeaderItems(&self) -> Result<*mut SAFEARRAY> {
        self.providers(Vec::new())
    }

    fn GetColumnHeaderItems(&self) -> Result<*mut SAFEARRAY> {
        let (_, column) = self.cell()?;
        let header = self.with(|tree, node| {
            let table = tree.table_of(node.id)?;
            tree.column_headers(table).get(column).copied()
        })?;
        self.providers(header.into_iter().collect())
    }
}

impl IScrollItemProvider_Impl for Element_Impl {
    fn ScrollIntoView(&self) -> HRESULT {
        result(self.shared.act(self.id, Action::Reveal))
    }
}

impl Element {
    fn scroll(&self) -> Result<AccessScroll> {
        self.with(|_, node| node.scroll)?.ok_or_else(Error::empty)
    }
}

/// The scroll percentage UI Automation reports, which is a sentinel for content that fits.
fn percent(axis: AccessAxis) -> f64 {
    axis.percent.unwrap_or(UIA_ScrollPatternNoScroll)
}

/// The scroll step for a UI Automation amount.
fn step(amount: ScrollAmount) -> Result<Option<Scroll>> {
    Ok(match amount {
        ScrollAmount_NoAmount => None,
        ScrollAmount_SmallDecrement => Some(Scroll::Lines(-1.0)),
        ScrollAmount_SmallIncrement => Some(Scroll::Lines(1.0)),
        ScrollAmount_LargeDecrement => Some(Scroll::Pages(-1.0)),
        ScrollAmount_LargeIncrement => Some(Scroll::Pages(1.0)),
        _ => return Err(E_INVALIDARG.into()),
    })
}

impl Element_Impl {
    /// Scrolls along each axis that has a step, after checking that every such axis scrolls.
    fn scroll_axes(&self, steps: [(Axis, Option<Scroll>); 2]) -> HRESULT {
        let scroll = match self.scroll() {
            Ok(scroll) => scroll,
            Err(error) => return error.code(),
        };
        if steps
            .iter()
            .any(|(axis, step)| step.is_some() && scroll.axis(*axis).percent.is_none())
        {
            return E_INVALIDOPERATION;
        }
        for (axis, step) in steps {
            if let Some(step) = step {
                let code = result(self.shared.act(self.id, Action::Scroll(axis, step)));
                if code.is_err() {
                    return code;
                }
            }
        }
        HRESULT(0)
    }
}

impl IScrollProvider_Impl for Element_Impl {
    fn Scroll(&self, horizontal: ScrollAmount, vertical: ScrollAmount) -> HRESULT {
        match (step(horizontal), step(vertical)) {
            (Ok(horizontal), Ok(vertical)) => {
                self.scroll_axes([(Axis::Horizontal, horizontal), (Axis::Vertical, vertical)])
            }
            (Err(error), _) | (_, Err(error)) => error.code(),
        }
    }

    fn SetScrollPercent(&self, horizontal: f64, vertical: f64) -> HRESULT {
        let percent = |value: f64| {
            if value == UIA_ScrollPatternNoScroll {
                Ok(None)
            } else if (0.0..=100.0).contains(&value) {
                Ok(Some(Scroll::Percent(value)))
            } else {
                Err(E_INVALIDARG)
            }
        };
        match (percent(horizontal), percent(vertical)) {
            (Ok(horizontal), Ok(vertical)) => {
                self.scroll_axes([(Axis::Horizontal, horizontal), (Axis::Vertical, vertical)])
            }
            (Err(code), _) | (_, Err(code)) => code,
        }
    }

    fn HorizontalScrollPercent(&self) -> Result<f64> {
        Ok(percent(self.scroll()?.horizontal))
    }

    fn VerticalScrollPercent(&self) -> Result<f64> {
        Ok(percent(self.scroll()?.vertical))
    }

    fn HorizontalViewSize(&self) -> Result<f64> {
        Ok(self.scroll()?.horizontal.view)
    }

    fn VerticalViewSize(&self) -> Result<f64> {
        Ok(self.scroll()?.vertical.view)
    }

    fn HorizontallyScrollable(&self) -> Result<BOOL> {
        Ok(self.scroll()?.horizontal.percent.is_some().into())
    }

    fn VerticallyScrollable(&self) -> Result<BOOL> {
        Ok(self.scroll()?.vertical.percent.is_some().into())
    }
}

const E_INVALIDARG: HRESULT = HRESULT(0x80070057_u32 as i32);
const E_OUTOFMEMORY: HRESULT = HRESULT(0x8007000E_u32 as i32);
/// UIA_E_INVALIDOPERATION.
const E_INVALIDOPERATION: HRESULT = HRESULT(0x80131509_u32 as i32);

impl IValueProvider_Impl for Element_Impl {
    fn SetValue(&self, value: &PCWSTR) -> HRESULT {
        // UIA rejects values that report IsReadOnly, such as a combo box's, before calling this.
        if value.is_null() {
            return E_INVALIDARG;
        }
        match unsafe { value.to_string() } {
            Ok(value) => result(self.shared.act(self.id, Action::SetText(value))),
            Err(_) => E_INVALIDARG,
        }
    }

    fn Value(&self) -> Result<BSTR> {
        self.with(|_, node| match (&node.text, &node.value) {
            (Some(text), _) => BSTR::from(&String::from(&text.text)),
            (None, Some(value)) => BSTR::from(value.as_str()),
            (None, None) => BSTR::new(),
        })
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        self.with(|_, node| node.text.as_ref().is_none_or(|text| text.read_only).into())
    }
}

impl IExpandCollapseProvider_Impl for Element_Impl {
    fn Expand(&self) -> HRESULT {
        result(self.shared.act(self.id, Action::Expand(true)))
    }

    fn Collapse(&self) -> HRESULT {
        result(self.shared.act(self.id, Action::Expand(false)))
    }

    fn ExpandCollapseState(&self) -> Result<ExpandCollapseState> {
        self.with(|_, node| expand_state(node.expanded.unwrap_or_default()))
    }
}

fn expand_state(expanded: bool) -> ExpandCollapseState {
    if expanded {
        ExpandCollapseState_Expanded
    } else {
        ExpandCollapseState_Collapsed
    }
}

impl ITextProvider_Impl for Element_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        let selection = self.text(|_, text| text.selection.clone())?;
        interfaces(&[self.text_range(selection)])
    }

    fn GetVisibleRanges(&self) -> Result<*mut SAFEARRAY> {
        let visible = self.text(|_, text| text.visible())?;
        interfaces(&[self.text_range(visible)])
    }

    fn RangeFromChild(&self, _: Ref<IRawElementProviderSimple>) -> Result<ITextRangeProvider> {
        // Text fields have no embedded elements.
        Err(E_INVALIDARG.into())
    }

    fn RangeFromPoint(&self, point: &UiaPoint) -> Result<ITextRangeProvider> {
        let scale = self.shared.scale();
        let origin = self.shared.origin()?;
        let point = Vector2::new(
            ((point.x - origin.x as f64) / scale) as f32,
            ((point.y - origin.y as f64) / scale) as f32,
        );
        let offset = self.text(|_, text| text.hit(point).unwrap_or(text.visible().start))?;
        Ok(self.text_range(offset..offset))
    }

    fn DocumentRange(&self) -> Result<ITextRangeProvider> {
        let len = self.text(|_, text| text.len())?;
        Ok(self.text_range(0..len))
    }

    fn SupportedTextSelection(&self) -> Result<SupportedTextSelection> {
        Ok(SupportedTextSelection_Single)
    }
}

/// A SAFEARRAY of interfaces, such as text ranges or element providers.
fn interfaces<T: Interface>(items: &[T]) -> Result<*mut SAFEARRAY> {
    unsafe {
        let array = SafeArrayCreateVector(VT_UNKNOWN as u16, 0, items.len() as u32);
        if array.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        for (mut index, item) in (0..).zip(items) {
            // The array takes its own reference to each interface.
            SafeArrayPutElement(array, &mut index, item.as_raw()).ok()?;
        }
        Ok(array)
    }
}

/// A range of a text field's text. Offsets are clamped to the text of the current snapshot, so
/// a range outlives edits that shorten the text.
struct TextRange {
    shared: Arc<Shared>,
    id: NodeId,
    range: Mutex<Range<usize>>,
}

// The element and offsets of a range from this provider. UI Automation passes ranges back as the
// provider's own objects, but `implement_decl!` objects cannot be downcast.
interface_decl! {
    unsafe trait IRangeSpan(IRangeSpan_Vtbl, IRangeSpan_Impl): IUnknown
        = 0xbcc5721d_8882_4076_9730_eb8fadac0af7 {
        unsafe fn offsets(
            &self,
            shared: *mut usize,
            id: *mut u64,
            start: *mut usize,
            end: *mut usize,
        ) -> HRESULT;
    }
}

implement_decl! {
    impl TextRange as TextRange_Impl: [ITextRangeProvider, IRangeSpan]
}

impl IRangeSpan_Impl for TextRange_Impl {
    unsafe fn offsets(
        &self,
        shared: *mut usize,
        id: *mut u64,
        start: *mut usize,
        end: *mut usize,
    ) -> HRESULT {
        match self.get() {
            Ok(range) => unsafe {
                *shared = Arc::as_ptr(&self.shared) as usize;
                *id = self.id.0;
                *start = range.start;
                *end = range.end;
                HRESULT(0)
            },
            Err(error) => error.code(),
        }
    }
}

impl TextRange {
    /// Reads the text from the current snapshot along with the clamped range, which `f` may
    /// change.
    fn with<T>(&self, f: impl FnOnce(&AccessText, &mut Range<usize>) -> T) -> Result<T> {
        self.shared.hwnd()?;
        let tree = self.shared.tree();
        let node = tree.get(self.id).ok_or_else(not_available)?;
        let text = node.text.as_deref().ok_or_else(not_available)?;
        let mut range = self.range.lock().unwrap();
        let start = text.clamp(range.start);
        *range = start..text.clamp(range.end).max(start);
        Ok(f(text, &mut range))
    }

    fn get(&self) -> Result<Range<usize>> {
        self.with(|_, range| range.clone())
    }

    fn endpoint(&self, endpoint: TextPatternRangeEndpoint) -> Result<usize> {
        self.get().map(|range| edge(&range, endpoint))
    }

    fn new_range(&self, range: Range<usize>) -> ITextRangeProvider {
        Self {
            shared: Arc::clone(&self.shared),
            id: self.id,
            range: Mutex::new(range),
        }
        .into()
    }

    /// The offsets of a range from this provider, or `None` if it is from another element.
    fn span(&self, range: &Ref<ITextRangeProvider>) -> Result<Option<Range<usize>>> {
        let span: IRangeSpan = range.ok()?.cast().map_err(|_| Error::from(E_INVALIDARG))?;
        let (mut shared, mut id, mut start, mut end) = (0, 0, 0, 0);
        unsafe {
            span.offsets(&mut shared, &mut id, &mut start, &mut end)
                .ok()?;
        }
        let same = shared == Arc::as_ptr(&self.shared) as usize && id == self.id.0;
        Ok(same.then_some(start..end))
    }

    /// Another range from the same element.
    fn other(&self, range: &Ref<ITextRangeProvider>) -> Result<Range<usize>> {
        self.span(range)?.ok_or_else(|| E_INVALIDARG.into())
    }
}

fn edge(range: &Range<usize>, endpoint: TextPatternRangeEndpoint) -> usize {
    if endpoint == TextPatternRangeEndpoint_End {
        range.end
    } else {
        range.start
    }
}

fn text_unit(unit: TextUnit) -> access::TextUnit {
    use crate::access::TextUnit as Unit;
    // An unsupported unit acts as the next larger one.
    match unit {
        TextUnit_Character => Unit::Character,
        TextUnit_Format | TextUnit_Word => Unit::Word,
        TextUnit_Line => Unit::Line,
        TextUnit_Paragraph => Unit::Paragraph,
        _ => Unit::Document,
    }
}

impl ITextRangeProvider_Impl for TextRange_Impl {
    fn Clone(&self) -> Result<ITextRangeProvider> {
        Ok(self.new_range(self.get()?))
    }

    fn Compare(&self, range: Ref<ITextRangeProvider>) -> Result<BOOL> {
        Ok((self.span(&range)? == Some(self.get()?)).into())
    }

    fn CompareEndpoints(
        &self,
        endpoint: TextPatternRangeEndpoint,
        target: Ref<ITextRangeProvider>,
        target_endpoint: TextPatternRangeEndpoint,
    ) -> Result<i32> {
        let target = edge(&self.other(&target)?, target_endpoint);
        let offset = self.endpoint(endpoint)?;
        Ok((offset as i64 - target as i64).clamp(i32::MIN as i64, i32::MAX as i64) as i32)
    }

    fn ExpandToEnclosingUnit(&self, unit: TextUnit) -> HRESULT {
        result(self.with(|text, range| *range = text.expand(range.clone(), text_unit(unit))))
    }

    fn FindAttribute(
        &self,
        _: TEXTATTRIBUTEID,
        _: &VARIANT,
        _: BOOL,
    ) -> Result<ITextRangeProvider> {
        // No text attributes are exposed, so none are found.
        Err(Error::empty())
    }

    fn FindText(
        &self,
        needle: &BSTR,
        backward: BOOL,
        ignore_case: BOOL,
    ) -> Result<ITextRangeProvider> {
        let needle = String::from_utf16_lossy(needle);
        let found = self.with(|text, range| {
            text.find(
                range.clone(),
                &needle,
                backward.as_bool(),
                ignore_case.as_bool(),
            )
        })?;
        found
            .map(|found| self.new_range(found))
            .ok_or_else(Error::empty)
    }

    fn GetAttributeValue(&self, _: TEXTATTRIBUTEID) -> Result<VARIANT> {
        self.get()?;
        let mut unknown = core::ptr::null_mut();
        unsafe {
            UiaGetReservedNotSupportedValue(&mut unknown).ok()?;
            let unknown = IUnknown::from_raw(unknown);
            Ok(variant(VT_UNKNOWN, |value| {
                value.punkVal = core::mem::ManuallyDrop::new(Some(unknown));
            }))
        }
    }

    fn GetBoundingRectangles(&self) -> Result<*mut SAFEARRAY> {
        let scale = self.shared.scale();
        let origin = self.shared.origin()?;
        let rects = self.with(|text, range| text.bounds(range.clone()))?;
        let values: Vec<f64> = rects
            .into_iter()
            .flat_map(|rect| {
                let rect = ui_rect(rect, scale, origin);
                [rect.left, rect.top, rect.width, rect.height]
            })
            .collect();
        unsafe {
            let array = SafeArrayCreateVector(VT_R8 as u16, 0, values.len() as u32);
            if array.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            for (mut index, value) in (0..).zip(values) {
                SafeArrayPutElement(array, &mut index, (&value as *const f64).cast()).ok()?;
            }
            Ok(array)
        }
    }

    fn GetEnclosingElement(&self) -> Result<IRawElementProviderSimple> {
        self.get()?;
        Ok(Element::new(&self.shared, self.id).into())
    }

    fn GetText(&self, max: i32) -> Result<BSTR> {
        self.with(|text, range| BSTR::from(&*text.slice(range.clone(), max)))
    }

    fn Move(&self, unit: TextUnit, count: i32) -> Result<i32> {
        self.with(|text, range| {
            let (moved, count) = text.move_by(range.clone(), text_unit(unit), count);
            *range = moved;
            count
        })
    }

    fn MoveEndpointByUnit(
        &self,
        endpoint: TextPatternRangeEndpoint,
        unit: TextUnit,
        count: i32,
    ) -> Result<i32> {
        let end = endpoint == TextPatternRangeEndpoint_End;
        self.with(|text, range| {
            let (moved, count) = text.move_end(range.clone(), end, text_unit(unit), count);
            *range = moved;
            count
        })
    }

    fn MoveEndpointByRange(
        &self,
        endpoint: TextPatternRangeEndpoint,
        target: Ref<ITextRangeProvider>,
        target_endpoint: TextPatternRangeEndpoint,
    ) -> HRESULT {
        let target = match self.other(&target) {
            Ok(other) => edge(&other, target_endpoint),
            Err(error) => return error.code(),
        };
        let end = endpoint == TextPatternRangeEndpoint_End;
        result(self.with(|_, range| *range = set_end(range.clone(), end, target)))
    }

    fn Select(&self) -> HRESULT {
        match self.get() {
            Ok(range) => result(self.shared.act(self.id, Action::SelectText(range))),
            Err(error) => error.code(),
        }
    }

    fn AddToSelection(&self) -> HRESULT {
        E_INVALIDOPERATION
    }

    fn RemoveFromSelection(&self) -> HRESULT {
        E_INVALIDOPERATION
    }

    fn ScrollIntoView(&self, _: BOOL) -> HRESULT {
        // The views move as little as shows the range, whichever edge is asked to align.
        match self.get() {
            Ok(range) => result(self.shared.act(self.id, Action::RevealText(range))),
            Err(error) => error.code(),
        }
    }

    fn GetChildren(&self) -> Result<*mut SAFEARRAY> {
        interfaces::<IRawElementProviderSimple>(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_provider_releases_snapshot_and_requests_on_close() {
        let mut access = Access::default();
        let tree = Arc::new(AccessTree::default());
        let snapshot = Arc::downgrade(&tree);
        let provider = access.connect(core::ptr::dangling_mut(), 96, || tree);
        provider
            .0
            .actions
            .lock()
            .unwrap()
            .push_back((AccessTree::WINDOW, Action::SetText("pending".into())));
        assert!(snapshot.upgrade().is_some());
        drop(access.close());
        drop(access);
        assert!(snapshot.upgrade().is_none());
        assert!(provider.0.take_action().is_none());
        assert_eq!(
            provider.0.hwnd().unwrap_err().code(),
            not_available().code()
        );
    }

    #[test]
    fn ui_rect_reports_whole_device_pixels() {
        let scale = 1.5;
        for pixel in 0..2000 {
            let edge = |pixels: i32| pixels as f32 / scale as f32;
            let rect = Rect {
                left: edge(pixel),
                top: edge(pixel),
                right: edge(pixel + 96),
                bottom: edge(pixel + 48),
            };
            let ui = ui_rect(rect, scale, POINT { x: 10, y: 20 });
            assert_eq!(
                (ui.left, ui.top, ui.width, ui.height),
                (pixel as f64 + 10.0, pixel as f64 + 20.0, 96.0, 48.0)
            );
        }
    }
}
