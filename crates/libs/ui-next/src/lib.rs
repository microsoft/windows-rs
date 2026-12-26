//! An unpublished vertical slice of a declarative UI.

mod component;
mod host;
mod input;
mod layout;
mod realize;
mod shape;
pub mod testing;
mod tree;
mod viewport;

#[cfg(test)]
mod tests;

pub use component::*;
pub use host::*;
use input::{Effect, Input, Targets};
use realize::{Change, Declarations};
use shape::{Key, Kind, Node, Span};
use std::{cell::RefCell, collections::VecDeque, rc::Rc};
use tree::Id;
use viewport::Viewport;

struct Snapshot<'a>(&'a Declarations, &'a layout::Layout);

impl Targets for Snapshot<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn target(&self, index: usize) -> Option<Role> {
        let row = self.0.row(index);
        (row.interactive() && self.1.fits(index)).then_some(row.role)
    }

    fn text(&self, index: usize) -> Option<&str> {
        self.0.row(index).editor().map(|(text, _)| text)
    }

    fn index(&self, id: Id) -> Option<usize> {
        self.0.index(id)
    }

    fn id(&self, index: usize) -> Id {
        self.0.id(index)
    }
}

/// Serializes updates. No application code runs while the host queue is borrowed.
pub struct Driver<C: Component> {
    #[cfg(test)]
    arranged: usize,
    queue: Queue,
    component: C,
    messages: Rc<RefCell<VecDeque<C::Message>>>,
    elements: Declarations,
    layout: layout::Layout,
    input: Input,
}

impl<C: Component> Driver<C> {
    pub fn new(component: C) -> Self {
        let messages = Rc::new(RefCell::new(VecDeque::new()));
        let pending = messages.clone();
        let mut driver = Self {
            #[cfg(test)]
            arranged: 0,
            queue: Queue::new(move || !pending.borrow().is_empty()),
            component,
            messages,
            elements: Declarations::default(),
            layout: layout::Layout::default(),
            input: Input::default(),
        };
        driver.prepare();
        driver
    }

    pub fn component(&self) -> &C {
        &self.component
    }

    /// Deliver previously posted input before this external model change.
    pub fn update(&mut self, message: C::Message) {
        self.drain();
        self.apply(message);
        self.flush();
    }

    fn apply(&mut self, message: C::Message) {
        self.elements.release();
        self.component
            .update(message, &mut Context(std::marker::PhantomData));
        self.prepare();
    }

    fn prepare(&mut self) {
        let mut cx = ViewContext {
            queue: Rc::downgrade(&self.messages),
        };
        let root = self.component.view(&mut cx);
        self.realize(Change::View(root));
    }

    fn realize(&mut self, change: Change) {
        if self
            .elements
            .update(change, &self.component, self.layout.content_width())
        {
            let tracks = self.elements.tracks();
            #[cfg(test)]
            let tracks = tracks.inspect(|_| self.arranged += 1);
            self.layout.arrange(tracks);
        }
        self.input.retain(&Snapshot(&self.elements, &self.layout));
    }

    fn flush(&mut self) {
        // A callback can enqueue itself. Yield to host input after a bounded chain.
        for _ in 0..64 {
            let Some(message) = self.messages.borrow_mut().pop_front() else {
                break;
            };
            self.apply(message);
        }
    }

    pub fn inbox(&self) -> Inbox {
        self.queue.inbox()
    }

    pub fn size(&self) -> (u32, u32) {
        self.layout.size()
    }

    pub fn dispatch(&mut self, event: Event) {
        self.deliver(Some(event));
    }

    /// Process the batch present at entry. Reentrant posts wait for the next turn.
    pub fn drain(&mut self) {
        self.deliver(None);
    }

    fn deliver(&mut self, extra: Option<Event>) {
        let batch = self.queue.batch(extra);
        self.flush();
        for (event, hit) in batch {
            let hit = match hit {
                Hit::Row(id) => id,
                Hit::Wheel(path) => {
                    let Event::Wheel(_, _, delta) = event else {
                        unreachable!()
                    };
                    self.elements.scroll_target(&path, delta)
                }
            };
            let event = match event {
                Event::Down(x, y) | Event::Up(x, y) if !self.layout.contains(x, y) => Event::Cancel,
                _ => event,
            };
            match self
                .input
                .route(event, hit, &Snapshot(&self.elements, &self.layout))
            {
                Effect::None => (),
                Effect::Resize(w, h) => {
                    let follow = self.focused().is_some_and(|i| self.layout.was_visible(i));
                    self.layout.resize(w, h);
                    if !self.layout.usable() {
                        self.input.route(
                            Event::Cancel,
                            None,
                            &Snapshot(&self.elements, &self.layout),
                        );
                    } else {
                        self.realize(Change::Resize);
                        if follow {
                            self.reveal_focus();
                        }
                    }
                }
                Effect::Scroll(delta) => self.layout.scroll(delta),
                Effect::ScrollAt(id, delta) => {
                    self.realize(Change::Scroll(&[(id, delta)]));
                }
                Effect::Reveal => self.reveal_focus(),
                Effect::Edit(index, edit) => {
                    self.elements.row(index).editor().unwrap().1.call(edit);
                    self.flush();
                    self.reveal_focus();
                }
                Effect::Activate { index, reveal } => {
                    self.elements.row(index).activate();
                    self.flush();
                    if reveal {
                        self.reveal_focus();
                    }
                }
            }
        }
    }

    fn focused(&self) -> Option<usize> {
        self.input.focus().and_then(|id| self.elements.index(id))
    }

    fn reveal_focus(&mut self) {
        if let Some(i) = self.focused() {
            let moves = self.layout.reveal(i);
            if !moves.is_empty() {
                self.realize(Change::Scroll(&moves));
            }
        }
    }

    pub fn rows(&self) -> impl Iterator<Item = Row<'_>> {
        self.layout.visible().map(|(i, b)| {
            let e = self.elements.row(i);
            let id = self.elements.id(i);
            Row {
                role: e.role,
                text: e.text(),
                enabled: e.enabled,
                focused: self.input.focus() == Some(id),
                pressed: self.input.pressed(id),
                left: b.left,
                top: b.top,
                width: b.width,
                height: b.height,
                clip: b.clip,
            }
        })
    }

    /// The view cannot change between drawing and submission. Only `Ok(true)` publishes hits.
    pub fn render<E>(&mut self, submit: impl FnOnce(&Self) -> Result<bool, E>) -> Result<bool, E> {
        let submitted = submit(self)?;
        if submitted {
            self.queue.publish(&self.layout, |i| self.elements.id(i));
        }
        Ok(submitted)
    }
}
