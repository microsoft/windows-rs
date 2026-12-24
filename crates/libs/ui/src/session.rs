//! Text sessions, text request targets, and focus handles.
//!
//! A session's kept layout is reused unless it showed a composition or was laid out for the
//! other of single- and multi-line. Whenever a list reconciles its rows (after a view, a restore,
//! or a scroll), its old rows release their sessions first, so each session goes to the first row
//! declaring it. A scroll reconciles only that list, so a row it brings into view takes a session
//! only if no field still shown holds it, and scrolling never moves editing state away from a
//! visible field. Focusing a text area taller than a list or scroll view around it leaves the
//! scroll where it is if part of the area shows through all of them, and otherwise reveals its
//! caret line, so focus after a switch keeps the restored offset. Switching state cancels the
//! composition and changes the field's generation, which the host reads to cancel the IME's.
//! An application value that changed while the session was hidden applies as any declared change
//! does, clearing the history.

use super::*;

/// The editing state of one document, kept by the application while no field shows it.
///
/// A [`TextField`] declared with [`session`](TextField::session) takes the session's undo
/// history, selection, caret, horizontal scroll, laid-out text, and the vertical offset of its
/// nearest enclosing [`scroll_view`], and returns them to the session when it is removed or
/// declared with another session. Keep a session beside each document in the model and declare
/// one field with the shown document's session: switching documents then keeps each document's
/// state without keeping hidden fields.
///
/// A session is shown by one field at a time. When several fields declare it, the first in
/// declaration order shows it and the others start with empty state, discarding any composition. An
/// IME composition is not kept: switching sessions cancels it. Dropping the last clone of a session
/// discards its state.
#[derive(Clone, Default)]
pub struct TextSession(Rc<RefCell<SessionSlot>>);

#[derive(Default)]
enum SessionSlot {
    #[default]
    New,
    Held,
    Saved(Box<SavedEditing>),
}

impl TextSession {
    /// Creates a session for a document no field has shown.
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn take(&self) -> Option<SavedEditing> {
        match self.0.replace(SessionSlot::Held) {
            SessionSlot::New => Some(SavedEditing::default()),
            SessionSlot::Held => None,
            SessionSlot::Saved(saved) => Some(*saved),
        }
    }

    pub(crate) fn save(&self, saved: SavedEditing) {
        *self.0.borrow_mut() = SessionSlot::Saved(Box::new(saved));
    }

    pub(crate) fn same(a: Option<&Self>, b: Option<&Self>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => Rc::ptr_eq(&a.0, &b.0),
            (None, None) => true,
            _ => false,
        }
    }
}

/// The text field a [`Context::select_text`] or [`Context::replace_text`] request applies to:
/// one with an [id](Framed::id) or [handle](Framed::focus_handle), or inside an element with
/// it, or the field showing a [`TextSession`].
///
/// A request for a session applies to the document it was made for. A request for an id or
/// handle applies to whichever field has it when the request resolves, which can show another
/// document if the same update batch switched documents.
///
/// While a minimized window waits for layout to rebuild a field, its session can still take a
/// selection without calling the old handler. Replacements and requests by id or handle need a
/// current declaration and are dropped if none matches.
#[derive(Clone)]
pub struct TextTarget(pub(crate) FieldTarget);

#[derive(Clone)]
pub(crate) enum FieldTarget {
    Mark(Mark),
    Session(TextSession),
}

impl From<&'static str> for TextTarget {
    fn from(id: &'static str) -> Self {
        Self(FieldTarget::Mark(Mark::Id(id)))
    }
}

impl From<&FocusHandle> for TextTarget {
    fn from(handle: &FocusHandle) -> Self {
        Self(FieldTarget::Mark(Mark::Handle(handle.clone())))
    }
}

/// A text field's selection, as UTF-8 byte offsets in its text. The anchor is where the
/// selection started and the caret where it ends, so a selection made backward has its caret
/// before its anchor. They are equal for a caret with nothing selected.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct TextSelection {
    pub anchor: usize,
    pub caret: usize,
}

impl TextSelection {
    /// The selected text's range, from the earlier offset to the later.
    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
}

/// Identifies an element for requests, such as [`Context::focus`], from the component that
/// declares it rather than by an [id](Framed::id) shared with every other component.
///
/// Keep a handle in the component's state, attach it with [`Framed::focus_handle`], and pass it
/// to requests. Each handle is distinct, so every instance of a component finds its own
/// elements, as do list rows that keep a handle in their model. A clone is the same handle.
#[derive(Clone, Default)]
pub struct FocusHandle(Rc<()>);

impl FocusHandle {
    /// Creates a handle no element has.
    pub fn new() -> Self {
        Self::default()
    }
}

impl PartialEq for FocusHandle {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for FocusHandle {}

impl std::fmt::Debug for FocusHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FocusHandle({:p})", Rc::as_ptr(&self.0))
    }
}

/// The element a [`Context::focus`] request moves focus to: one with an [id](Framed::id) or a
/// [handle](Framed::focus_handle), or the first focusable element inside it.
#[derive(Clone)]
pub struct FocusTarget(pub(crate) Mark);

/// An id or handle that requests find elements by.
#[derive(Clone)]
pub(crate) enum Mark {
    Id(&'static str),
    Handle(FocusHandle),
}

impl From<&'static str> for FocusTarget {
    fn from(id: &'static str) -> Self {
        Self(Mark::Id(id))
    }
}

impl From<&FocusHandle> for FocusTarget {
    fn from(handle: &FocusHandle) -> Self {
        Self(Mark::Handle(handle.clone()))
    }
}

impl From<&TextSession> for TextTarget {
    fn from(session: &TextSession) -> Self {
        Self(FieldTarget::Session(session.clone()))
    }
}

impl std::fmt::Debug for TextSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextSession")
            .field("held", &matches!(*self.0.borrow(), SessionSlot::Held))
            .finish()
    }
}

/// A scroll view's offset from the left and top of its content.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ScrollOffset {
    pub x: f64,
    pub y: f64,
}

/// Returns the state of every field holding a session in `node` to its session, recording the
/// offset of each field's nearest enclosing scroll view. Called before a view is reconciled, so
/// fields adopt sessions in declaration order whatever order the old tree had. A list's rows are
/// released too: reconciling the list makes the next layout declare every visible row again,
/// after the header and the rest of the view, so a row reclaims its state only if nothing
/// declared before it took the session.
pub(crate) fn release_sessions(node: &mut Node, outer: Option<ScrollOffset>) {
    let outer = match &mut node.kind {
        NodeKind::TextField(field) => {
            field.release(outer);
            return;
        }
        // The header scrolls with the enclosing view; rows scroll with the list.
        NodeKind::List(list) => {
            let header = list.header as usize;
            for (index, child) in node.children.iter_mut().enumerate() {
                release_sessions(child, if index < header { outer } else { None });
            }
            return;
        }
        NodeKind::Scroll(view) => {
            let scroll = &view.scroll;
            let target = |offset: f64, glide: &Option<Glide>| glide.map_or(offset, |g| g.to);
            Some(ScrollOffset {
                x: target(scroll.offset_x, &scroll.glide_x),
                y: target(scroll.offset, &scroll.glide),
            })
        }
        // Popup content is placed over the window, so scroll views around the popup do not
        // move it.
        NodeKind::Popup(_) => {
            for (index, child) in node.children.iter_mut().enumerate() {
                release_sessions(child, if index == 1 { None } else { outer });
            }
            return;
        }
        _ => outer,
    };
    for child in &mut node.children {
        release_sessions(child, outer);
    }
}

/// Gives the fields the view released and did not declare again their own state back unless a
/// declared field took the session. Called before layout, so children a layout kept without
/// rebuilding them are measured with their state; layout releases the list rows and rebuilt
/// children it replaces again before declaring them.
pub(crate) fn reclaim_sessions(node: &mut Node) {
    if let NodeKind::TextField(field) = &mut node.kind {
        field.reclaim();
    }
    for child in &mut node.children {
        reclaim_sessions(child);
    }
}

/// Takes the scroll offset a field adopting another session restores, from the fields whose nearest
/// enclosing scroll view is the one holding `children`, outside popup content and content built
/// during layout (list rows, children of a building panel), whose fields this scroll view does not
/// reconcile with. Every such request is cleared; the first is returned.
pub(crate) fn restored_offset(children: &mut [Node]) -> Option<ScrollOffset> {
    let mut first = None;
    for child in children {
        let found = match &mut child.kind {
            NodeKind::TextField(field) => field.restore.take(),
            NodeKind::Scroll(_) => None,
            NodeKind::List(list) if list.header => restored_offset(&mut child.children[..1]),
            NodeKind::List(_) => None,
            NodeKind::Panel(layout) if layout.builds() => None,
            NodeKind::Popup(_) => restored_offset(&mut child.children[..1]),
            _ => restored_offset(&mut child.children),
        };
        first = first.or(found);
    }
    first
}
