//! Text sessions, text request targets, and focus handles.
//!
//! Focusing a text area taller than the exposed part of a list or scroll view leaves the
//! scroll where it is if any of the area is visible. Otherwise focus reveals the caret line,
//! or the part of the field its slot can show if the slot clips that line. Switching state
//! cancels the composition and changes the field's generation, which the host reads to cancel
//! the IME's.
//! An application value that changed while the session was hidden applies as any declared change
//! does, clearing the history.

use super::*;

/// The editing state of one document.
///
/// Keep a session beside each document in the model and pass it to [`TextField::session`].
/// The session keeps undo history, selection, caret, laid-out text and scroll position even
/// when no field shows the document. An IME composition belongs to the field and is canceled
/// when the field goes away or switches sessions.
///
/// A session can move between fields and windows. Showing it in two fields at once panics.
#[derive(Clone, Default)]
pub struct TextSession(pub(crate) Rc<RefCell<Editing>>);

impl TextSession {
    /// Creates a session for a document no field has shown.
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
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
        f.debug_struct("TextSession").finish_non_exhaustive()
    }
}

/// A scroll view's offset from the left and top of its content.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ScrollOffset {
    pub x: f64,
    pub y: f64,
}

/// Only settled content counts. In particular a minimized panel can still contain the old
/// field after the document has moved to another window.
pub(crate) fn settle_sessions<'a>(roots: impl Iterator<Item = &'a Node>) {
    let mut seen = std::collections::HashSet::new();
    for root in roots {
        save_session_offsets(root, |session| {
            assert!(
                seen.insert(Rc::as_ptr(&session.0)),
                "duplicate text session"
            );
        });
    }
}

pub(crate) fn save_session_offsets(root: &Node, mut check: impl FnMut(&TextSession)) {
    visit(root, ScrollOffset::default(), &mut check);

    fn visit(node: &Node, outer: ScrollOffset, check: &mut impl FnMut(&TextSession)) {
        let outer = match &node.kind {
            NodeKind::TextField(field) => {
                if !field.private {
                    check(&field.session);
                    field.session.0.borrow_mut().outer = outer;
                }
                return;
            }
            NodeKind::Scroll(view) => {
                let scroll = &view.scroll;
                let target = |offset: f64, glide: &Option<Glide>| glide.map_or(offset, |g| g.to);
                ScrollOffset {
                    x: target(scroll.offset_x, &scroll.glide_x),
                    y: target(scroll.offset, &scroll.glide),
                }
            }
            _ => outer,
        };
        for (index, child) in node.current_children().iter().enumerate() {
            let offset = match &node.kind {
                NodeKind::List(list) if index >= list.header as usize => ScrollOffset::default(),
                NodeKind::Popup(_) if index == 1 => ScrollOffset::default(),
                _ => outer,
            };
            visit(child, offset, check);
        }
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
