use super::*;
use std::any::Any;

#[derive(Default)]
pub(crate) struct Layer {
    #[cfg(test)]
    pub arranged: usize,
    pub elements: Declarations,
    layout: layout::Layout,
    input: Input,
    anchor: Option<Id>,
    dismiss: Option<Callback<bool>>,
    top: i32,
}

impl Layer {
    fn update(&mut self, change: Change, model: &dyn Any) {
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

    fn focused(&self) -> Option<usize> {
        self.input.focus().and_then(|id| self.elements.index(id))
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

pub(crate) struct Layers {
    ordered: Vec<Layer>,
    // Returning to the same depth does not make the last submitted hits current again.
    generation: u64,
}

impl Default for Layers {
    fn default() -> Self {
        Self {
            ordered: vec![Layer::default()],
            generation: 0,
        }
    }
}

impl Layers {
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
        let active = self.active();
        let follow = active
            .focused()
            .is_some_and(|i| active.layout.was_visible(i));
        self.ordered[0].layout.resize(w, h);
        if !self.ordered[0].layout.usable() {
            self.route(Event::Cancel, Hit::None);
        } else {
            self.update(Change::Resize, model);
            if follow {
                self.reveal(model);
            }
        }
    }

    pub fn reveal(&mut self, model: &dyn Any) {
        let moves = self.active_mut().reveal();
        if !moves.is_empty() {
            self.update(Change::Scroll(&moves), model);
        }
    }

    pub fn continue_tab(&mut self, from: usize, reverse: bool, model: &dyn Any) {
        if self.ordered.len() + 1 != from {
            return;
        }
        let layer = self.active_mut();
        layer
            .input
            .tab(reverse, &Snapshot(&layer.elements, &layer.layout));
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
        let mut depth = if matches!(change, Change::Scroll(_)) {
            self.ordered.len() - 1
        } else {
            0
        };
        self.ordered[depth].update(change, model);
        let (width, height) = self.size();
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
                    self.reveal(model);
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
                self.ordered.push(Layer {
                    anchor: Some(anchor),
                    ..Default::default()
                });
                self.generation = self.generation.checked_add(1).unwrap();
            }
            let child = &mut self.ordered[depth];
            child.dismiss = Some(dismiss);
            child.layout.resize(width, height);
            child.update(content.map_or(Change::Resize, Change::View), model);
            child.top = child.layout.place(bounds, height as i32);
            if child.input.focus().is_none() && child.layout.usable() {
                child.input.enter(&Snapshot(&child.elements, &child.layout));
                let moves = child.reveal();
                if !moves.is_empty() {
                    child.update(Change::Scroll(&moves), model);
                }
            }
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
            Hit::Row(g, _) | Hit::Outside(g) | Hit::Wheel(g, _) if g != generation => {
                return Effect::None;
            }
            _ if outside => (Event::Cancel, None),
            Hit::Outside(_) => (Event::Escape, None),
            Hit::Row(_, id) => (event, id),
            Hit::Wheel(_, path) => {
                let Event::Wheel(_, _, delta) = event else {
                    unreachable!()
                };
                (event, layer.elements.scroll_target(&path, delta))
            }
        };
        layer
            .input
            .route(event, target, &Snapshot(&layer.elements, &layer.layout))
    }

    pub fn dismiss(&self) -> usize {
        if let Some(request) = &self.active().dismiss {
            request.call(false);
        }
        self.ordered.len()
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
                top: layer.top,
                height: layer.layout.size().1 as i32,
                popup: layer.anchor.is_some(),
            },
            &layer.layout,
            |i| layer.elements.id(i),
        );
    }
}
