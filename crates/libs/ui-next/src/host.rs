use super::{Id, layout::Hits};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

pub const PIXELS_PER_NOTCH: i32 = 52;

/// Coordinates are client pixels. Positive scroll moves toward the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Resize(u32, u32),
    Down(i32, i32),
    Up(i32, i32),
    Cancel,
    Scroll(i32),
    /// Client coordinates and signed pixel delta. Posting captures the submitted scroll path.
    Wheel(i32, i32, i32),
    Tab {
        reverse: bool,
    },
    Enter,
    Escape,
    Backspace,
    Text(char),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Heading,
    Label,
    Button,
    Field,
}

/// A visible row. Clip drawing to the vertical interval and the client area.
pub struct Row<'a> {
    pub role: Role,
    pub text: &'a str,
    pub enabled: bool,
    pub focused: bool,
    pub pressed: bool,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub clip: (i32, i32),
}

/// Draw in order. A popup covers the full client width, including gaps between rows.
pub enum Paint<'a> {
    Popup { top: i32, height: i32, width: i32 },
    Row(Row<'a>),
}

#[derive(PartialEq)]
pub(crate) enum Hit {
    None,
    Row(u64, u64, Option<Id>),
    Outside(u64),
    Wheel(u64, u64, Vec<Id>),
}

#[derive(Default)]
pub(crate) struct Surface {
    pub generation: u64,
    pub revision: u64,
    pub top: i32,
    pub height: i32,
    pub popup: bool,
}

struct State {
    surface: Surface,
    has_messages: Box<dyn Fn() -> bool>,
    hits: Hits,
    pending: VecDeque<(Event, Hit)>,
    remaining: usize,
}

impl State {
    fn resolve(&self, event: Event) -> (Event, Hit) {
        let surface = &self.surface;
        let generation = surface.generation;
        let hit = match event {
            Event::Down(_, y)
                if surface.popup && !(surface.top..surface.top + surface.height).contains(&y) =>
            {
                Hit::Outside(generation)
            }
            Event::Down(x, y) | Event::Up(x, y) => Hit::Row(
                generation,
                surface.revision,
                self.hits.hit(x, y.saturating_sub(surface.top)),
            ),
            Event::Wheel(x, y, _) => Hit::Wheel(
                generation,
                surface.revision,
                self.hits.viewports(x, y.saturating_sub(surface.top)),
            ),
            _ => Hit::None,
        };
        (event, hit)
    }
}

/// A window callback can enqueue input but cannot run the component.
#[derive(Clone)]
pub struct Inbox(Weak<RefCell<State>>);

impl Inbox {
    /// Returns false if the driver has retired or the 256 pending slots are full.
    /// A rejected event was not queued. Do not continue an input stream with a missing event.
    #[must_use]
    pub fn post(&self, event: Event) -> bool {
        let Some(owner) = self.0.upgrade() else {
            return false;
        };
        let mut state = owner.borrow_mut();
        let resolved = state.resolve(event);
        // Never merge into a batch already being delivered or erase a press cancellation.
        if state.pending.len() > state.remaining
            && let Some((last, hit)) = state.pending.back_mut()
            && *hit == resolved.1
        {
            match (*last, event) {
                (Event::Scroll(a), Event::Scroll(b)) if a.signum() == b.signum() => {
                    *last = Event::Scroll(a.saturating_add(b));
                    return true;
                }
                (Event::Wheel(_, _, a), Event::Wheel(x, y, b)) if a.signum() == b.signum() => {
                    *last = Event::Wheel(x, y, a.saturating_add(b));
                    return true;
                }
                (Event::Resize(w, h), Event::Resize(x, y))
                    if super::layout::usable(w, h) == super::layout::usable(x, y) =>
                {
                    *last = event;
                    return true;
                }
                _ => (),
            }
        }
        if state.pending.len() == 256 {
            return false;
        }
        state.pending.push_back(resolved);
        true
    }

    /// True when neither host input nor component messages need a turn.
    pub fn is_empty(&self) -> bool {
        self.0.upgrade().is_none_or(|owner| {
            let state = owner.borrow();
            state.pending.is_empty() && !(state.has_messages)()
        })
    }
}

pub(crate) struct Queue(Rc<RefCell<State>>);

impl Queue {
    pub(crate) fn new(has_messages: impl Fn() -> bool + 'static) -> Self {
        Self(Rc::new(RefCell::new(State {
            surface: Surface::default(),
            has_messages: Box::new(has_messages),
            hits: Hits::default(),
            pending: VecDeque::new(),
            remaining: 0,
        })))
    }

    pub(crate) fn inbox(&self) -> Inbox {
        Inbox(Rc::downgrade(&self.0))
    }

    pub(crate) fn batch(&self, extra: Option<Event>) -> impl Iterator<Item = (Event, Hit)> + use<> {
        let queue = self.0.clone();
        let extra = extra.map(|event| queue.borrow().resolve(event));
        let count = queue.borrow().pending.len();
        queue.borrow_mut().remaining = count;
        (0..count)
            .map(move |_| {
                let mut state = queue.borrow_mut();
                state.remaining -= 1;
                state.pending.pop_front().unwrap()
            })
            .chain(extra)
    }

    pub(crate) fn publish(
        &self,
        surface: Surface,
        layout: &super::layout::Layout,
        id: impl Fn(usize) -> Id,
    ) {
        let mut state = self.0.borrow_mut();
        state.surface = surface;
        layout.publish(&mut state.hits, id);
    }
}
