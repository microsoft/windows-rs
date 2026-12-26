//! An unpublished vertical slice of a declarative UI.

mod component;
mod host;
mod input;
mod layers;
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
    fn parked(&self, index: usize) -> bool {
        self.1.parked(index)
    }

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
    queue: Queue,
    component: C,
    messages: Rc<RefCell<VecDeque<C::Message>>>,
    layers: layers::Layers,
}

impl<C: Component> Driver<C> {
    pub fn new(component: C) -> Self {
        Self::build(component, Declarations::default())
    }

    /// Measure labels using the host's font and wrapping rules. The function receives the
    /// available width in pixels and must return a positive height in pixels. The same text
    /// and width must give the same height for the lifetime of the driver.
    pub fn with_label_height(component: C, measure: impl Fn(&str, i32) -> i32 + 'static) -> Self {
        Self::build(component, Declarations::with_label_height(measure))
    }

    fn build(component: C, elements: Declarations) -> Self {
        let messages = Rc::new(RefCell::new(VecDeque::new()));
        let pending = messages.clone();
        let mut driver = Self {
            queue: Queue::new(move || !pending.borrow().is_empty()),
            component,
            messages,
            layers: layers::Layers::new(elements),
        };
        driver.prepare();
        driver
    }

    pub fn component(&self) -> &C {
        &self.component
    }

    /// Deliver previously posted input, then queue this change behind pending callbacks.
    /// A long backlog can leave the change pending when this returns.
    pub fn update(&mut self, message: C::Message) {
        self.drain();
        self.messages.borrow_mut().push_back(message);
        self.flush();
    }

    fn apply(&mut self, message: C::Message) {
        self.layers.release();
        self.component
            .update(message, &mut Context(std::marker::PhantomData));
        self.prepare();
    }

    fn prepare(&mut self) {
        let mut cx = ViewContext {
            queue: Rc::downgrade(&self.messages),
        };
        let root = self.component.view(&mut cx);
        self.layers.update(Change::View(root), &self.component);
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
        self.layers.size()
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
            match self.layers.route(event, hit) {
                Effect::None => (),
                Effect::Resize(w, h) => self.layers.resize(w, h, &self.component),
                Effect::Dismiss => {
                    let tab = self.layers.dismiss(event);
                    self.flush();
                    if let Some(tab) = tab {
                        self.layers.continue_tab(tab, &self.component);
                    }
                }
                Effect::Scroll(delta) => self.layers.scroll(delta),
                Effect::ScrollAt(id, delta) => {
                    self.layers
                        .update(Change::Scroll(&[(id, delta)]), &self.component);
                }
                Effect::Reveal => self.layers.reveal(&self.component),
                Effect::Edit(index, edit) => {
                    self.layers.row(index).editor().unwrap().1.call(edit);
                    self.flush();
                    self.layers.reveal(&self.component);
                }
                Effect::Activate { index, reveal } => {
                    self.layers.row(index).activate();
                    self.flush();
                    if reveal {
                        self.layers.reveal(&self.component);
                    }
                }
            }
        }
    }

    /// Paint back to front, including the opaque background of each popup.
    pub fn paint(&self) -> impl Iterator<Item = Paint<'_>> {
        self.layers.paint()
    }

    pub fn rows(&self) -> impl Iterator<Item = Row<'_>> {
        self.paint().filter_map(|item| match item {
            Paint::Row(row) => Some(row),
            Paint::Popup { .. } => None,
        })
    }

    /// The view cannot change between drawing and submission. Only `Ok(true)` publishes hits.
    pub fn render<E>(&mut self, submit: impl FnOnce(&Self) -> Result<bool, E>) -> Result<bool, E> {
        let submitted = submit(self)?;
        if submitted {
            self.layers.publish(&self.queue);
        }
        Ok(submitted)
    }
}
