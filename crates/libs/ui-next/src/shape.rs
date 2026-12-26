use super::{Id, Role};

pub(crate) const GAP: i32 = 8;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Explicit(u64),
    Position(usize),
}

pub(crate) type Node = (usize, Option<Key>, Kind);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Column,
    Split,
    Pane,
    Panel,
    List,
    Item,
    Row(Role),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Span {
    Column,
    Pane {
        right: bool,
        width: i32,
        height: i32,
    },
    Row(i32),
    Panel(i32),
    List {
        id: Id,
        height: i32,
        skip: i32,
    },
    Item(i32),
    Parked {
        before: bool,
    },
}
