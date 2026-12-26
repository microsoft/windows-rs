use super::*;
use std::any::Any;

#[derive(Default)]
pub(crate) struct Layer {
    #[cfg(test)]
    pub arranged: usize,
    pub elements: Declarations,
    layout: layout::Layout,
    input: Input,
    // Generation at creation, unchanged while a child covers this layer.
    born: u64,
    anchor: Option<Id>,
    needs_entry: bool,
    dismiss: Option<Callback<bool>>,
    top: i32,
}

impl Layer {
    fn update(&mut self, change: Change, model: &dyn Any) {
        self.elements.focus = self.input.focus();
        if self
            .elements
            .update(change, model, self.layout.content_width())
        {
            let tracks = self.elements.tracks();
            #[cfg(test)]
            let tracks = tracks.inspect(|_| self.arranged += 1);
            self.layout.arrange(tracks);
        }
        let targets = Snapshot(&self.elements, &self.layout);
        self.input.retain(&targets);
    }

    fn place(
        &mut self,
        size: (u32, u32),
        bounds: (i32, i32),
        content: Option<Element>,
        model: &dyn Any,
    ) {
        self.layout.resize(size.0, size.1);
        self.update(content.map_or(Change::Resize, Change::View), model);
        self.top = self.layout.place(bounds, size.1 as i32);
    }

    fn focused(&self) -> Option<usize> {
        self.input.focus().and_then(|id| self.elements.index(id))
    }

    fn focus_visible(&self) -> bool {
        self.focused().is_some_and(|i| self.layout.was_visible(i))
    }

    fn reveal(&mut self) -> Vec<(Id, i32)> {
        self.focused()
            .map_or_else(Vec::new, |i| self.layout.reveal(i))
    }

    fn paint(&self, active: bool) -> impl Iterator<Item = Paint<'_>> {
        let (width, height) = self.layout.size();
        let background = self.anchor.map(|_| Paint::Popup {
            top: self.top,
            height: height as i32,
            width: width as i32,
        });
        background
            .into_iter()
            .chain(self.layout.visible().map(move |(i, b)| {
                let e = self.elements.row(i);
                let id = self.elements.id(i);
                let clip = if self.anchor.is_some() {
                    (
                        self.top + b.clip.0.max(0),
                        self.top + b.clip.1.min(height as i32),
                    )
                } else {
                    b.clip
                };
                Paint::Row(Row {
                    role: e.role,
                    text: e.text(),
                    enabled: e.enabled,
                    focused: active && self.input.focus() == Some(id),
                    pressed: active && self.input.pressed(id),
                    left: b.left,
                    top: self.top + b.top,
                    width: b.width,
                    height: b.height,
                    clip,
                })
            }))
    }
}

pub(crate) struct Tab {
    parent: u64,
    reverse: bool,
}

pub(crate) struct Layers {
    ordered: Vec<Layer>,
    // Returning to the same depth does not make the last submitted hits current again.
    generation: u64,
}

impl Layers {
    pub fn new(elements: Declarations) -> Self {
        Self {
            ordered: vec![Layer {
                elements,
                ..Default::default()
            }],
            generation: 0,
        }
    }

    pub fn row(&self, index: usize) -> Declaration<'_> {
        self.active().elements.row(index)
    }

    pub fn scroll(&mut self, delta: i32) {
        self.active_mut().layout.scroll(delta);
    }

    pub fn size(&self) -> (u32, u32) {
        self.ordered[0].layout.size()
    }

    pub fn resize(&mut self, w: u32, h: u32, model: &dyn Any) {
        let follow = self.active().focus_visible();
        self.ordered[0].layout.resize(w, h);
        if !self.ordered[0].layout.usable() {
            self.route(Event::Cancel, Hit::None);
        } else {
            self.update_stack(Change::Resize, follow, model);
        }
    }

    pub fn reveal(&mut self, model: &dyn Any) {
        let layer = self.active();
        if layer.focused().is_some_and(|i| layer.layout.parked(i)) {
            self.update(Change::Show, model);
        }
        let moves = self.active_mut().reveal();
        if !moves.is_empty() {
            self.update(Change::Scroll(&moves), model);
        }
    }

    pub fn continue_tab(&mut self, tab: Tab, model: &dyn Any) {
        let layer = self.active_mut();
        if layer.born != tab.parent {
            return;
        }
        layer
            .input
            .tab(tab.reverse, &Snapshot(&layer.elements, &layer.layout));
        self.reveal(model);
    }

    pub fn active(&self) -> &Layer {
        self.ordered.last().unwrap()
    }

    pub fn active_mut(&mut self) -> &mut Layer {
        self.ordered.last_mut().unwrap()
    }

    pub fn release(&mut self) {
        for layer in &mut self.ordered {
            layer.elements.release();
            layer.dismiss = None;
        }
    }

    pub fn update(&mut self, change: Change, model: &dyn Any) {
        let follow = matches!(change, Change::View(_)) && self.active().focus_visible();
        self.update_stack(change, follow, model);
    }

    fn update_stack(&mut self, change: Change, follow: bool, model: &dyn Any) {
        let previous = self.active().born;
        let resize = matches!(change, Change::Resize);
        self.reconcile(change, model);
        let layer = self.active_mut();
        if !layer.layout.usable() {
            return;
        }
        let enter = std::mem::take(&mut layer.needs_entry)
            || (follow && layer.anchor.is_some() && layer.input.focus().is_none());
        if enter {
            layer.input.enter(&Snapshot(&layer.elements, &layer.layout));
        }
        // A refresh must not snap a partially scrolled row back into place.
        let reveal_after_layout = follow
            && (resize || !layer.focus_visible())
            && !layer.focused().is_some_and(|i| layer.layout.parked(i));
        if enter || layer.born != previous || reveal_after_layout {
            self.reveal(model);
        }
    }

    fn reconcile(&mut self, change: Change, model: &dyn Any) {
        let mut depth = if matches!(change, Change::Scroll(_) | Change::Show) {
            self.ordered.len() - 1
        } else {
            0
        };
        self.ordered[depth].update(change, model);
        let size = self.size();
        loop {
            let parent = &mut self.ordered[depth];
            let Some((index, content, dismiss)) = parent
                .elements
                .popup()
                .filter(|(i, ..)| parent.layout.fits(*i))
            else {
                if self.ordered.len() > depth + 1 {
                    self.ordered.truncate(depth + 1);
                    self.generation = self.generation.checked_add(1).unwrap();
                }
                break;
            };
            let anchor = parent.elements.id(index);
            parent.input.suspend(anchor);
            let (start, end) = parent.layout.anchor(index);
            let bounds = (parent.top + start, parent.top + end);
            depth += 1;
            if self
                .ordered
                .get(depth)
                .is_none_or(|layer| layer.anchor != Some(anchor))
            {
                self.ordered.truncate(depth);
                self.generation = self.generation.checked_add(1).unwrap();
                self.ordered.push(Layer {
                    elements: self.active().elements.empty_like(),
                    born: self.generation,
                    anchor: Some(anchor),
                    needs_entry: true,
                    ..Default::default()
                });
            }
            let child = &mut self.ordered[depth];
            child.dismiss = Some(dismiss);
            child.place(size, bounds, content, model);
        }
    }

    pub fn route(&mut self, event: Event, hit: Hit) -> Effect {
        let generation = self.generation;
        let outside = match event {
            Event::Down(x, y) | Event::Up(x, y) => !self.ordered[0].layout.contains(x, y),
            _ => false,
        };
        let layer = self.active_mut();
        let (event, target) = match hit {
            Hit::None => (event, None),
            Hit::Row(g, ..) | Hit::Outside(g) | Hit::Wheel(g, ..) if g != generation => {
                return Effect::None;
            }
            _ if outside => (Event::Cancel, None),
            Hit::Outside(_) => (Event::Escape, None),
            Hit::Row(_, revision, Some(id)) if !layer.elements.current(id, revision) => {
                (Event::Cancel, None)
            }
            Hit::Row(_, _, id) => (event, id),
            Hit::Wheel(_, revision, path) => {
                let Event::Wheel(_, _, delta) = event else {
                    unreachable!()
                };
                (event, layer.elements.scroll_target(&path, delta, revision))
            }
        };
        layer
            .input
            .route(event, target, &Snapshot(&layer.elements, &layer.layout))
    }

    pub fn dismiss(&self, event: Event) -> Option<Tab> {
        let [.., parent, layer] = self.ordered.as_slice() else {
            return None;
        };
        layer.dismiss.as_ref().unwrap().call(false);
        match event {
            Event::Tab { reverse } => Some(Tab {
                parent: parent.born,
                reverse,
            }),
            _ => None,
        }
    }

    pub fn paint(&self) -> impl Iterator<Item = Paint<'_>> {
        let count = if self.ordered[0].layout.usable() {
            self.ordered.len()
        } else {
            0
        };
        self.ordered[..count]
            .iter()
            .enumerate()
            .flat_map(move |(i, layer)| layer.paint(i + 1 == count))
    }

    pub fn publish(&self, queue: &Queue) {
        let layer = self.active();
        queue.publish(
            Surface {
                generation: self.generation,
                revision: layer.elements.revision,
                top: layer.top,
                height: layer.layout.size().1 as i32,
                popup: layer.anchor.is_some(),
            },
            &layer.layout,
            |i| layer.elements.id(i),
        );
    }
}
