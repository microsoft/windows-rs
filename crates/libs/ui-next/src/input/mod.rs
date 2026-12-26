mod focus;
mod pointer;

use super::{Event, Id, Role, TextEdit};

pub(crate) trait Targets {
    fn parked(&self, _index: usize) -> bool {
        false
    }
    fn len(&self) -> usize;
    fn target(&self, index: usize) -> Option<Role>;
    fn text(&self, index: usize) -> Option<&str>;
    fn index(&self, id: Id) -> Option<usize>;
    fn id(&self, index: usize) -> Id;
}

#[derive(Default)]
pub(crate) struct Input {
    focus: Option<Id>,
    pointer: pointer::Pointer,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    None,
    Resize(u32, u32),
    Scroll(i32),
    ScrollAt(Id, i32),
    Reveal,
    Dismiss,
    Activate { index: usize, reveal: bool },
    Edit(usize, TextEdit),
}

impl Input {
    pub(crate) fn suspend(&mut self, anchor: Id) {
        self.pointer.down(None);
        self.focus.get_or_insert(anchor);
    }

    pub(crate) fn enter(&mut self, rows: &impl Targets) {
        if self.focus.is_none() {
            self.tab(false, rows);
        }
    }

    pub(crate) fn tab(&mut self, reverse: bool, rows: &impl Targets) {
        let current = self.focus.and_then(|id| rows.index(id));
        self.focus = focus::step(current, rows.len(), reverse, |i| {
            !rows.parked(i) && rows.target(i).is_some()
        })
        .map(|i| rows.id(i));
    }

    pub(crate) fn focus(&self) -> Option<Id> {
        self.focus
    }

    pub(crate) fn pressed(&self, id: Id) -> bool {
        self.pointer.pressed(id)
    }

    pub(crate) fn retain(&mut self, rows: &impl Targets) {
        let eligible = |id| rows.index(id).filter(|&i| rows.target(i).is_some());
        self.focus = self.focus.filter(|&id| eligible(id).is_some());
        self.pointer
            .retain(|id| eligible(id).is_some_and(|i| !rows.parked(i)));
    }

    pub(crate) fn route(&mut self, event: Event, hit: Option<Id>, rows: &impl Targets) -> Effect {
        let target = |id| rows.index(id).filter(|&i| rows.target(i).is_some());
        let activate = |id, reveal| match target(id) {
            Some(index) => Effect::Activate { index, reveal },
            None => Effect::None,
        };
        match event {
            Event::Resize(w, h) => {
                if w == 0 || h == 0 {
                    self.pointer.down(None);
                }
                return Effect::Resize(w, h);
            }
            Event::Scroll(delta) => return Effect::Scroll(delta),
            Event::Wheel(_, _, delta) => {
                return match hit {
                    Some(id) => Effect::ScrollAt(id, delta),
                    None => Effect::Scroll(delta),
                };
            }
            Event::Cancel => self.pointer.down(None),
            Event::Escape => {
                self.pointer.down(None);
                return Effect::Dismiss;
            }
            Event::Down(..) => {
                let role = hit
                    .and_then(|id| rows.index(id))
                    .filter(|&i| !rows.parked(i))
                    .and_then(|i| rows.target(i));
                if hit.is_none() || role.is_some() {
                    self.focus = hit;
                }
                self.pointer
                    .down(hit.filter(|_| role == Some(Role::Button)));
            }
            Event::Up(..) => {
                if let Some(id) = self.pointer.up(hit) {
                    return activate(id, false);
                }
            }
            Event::Tab { reverse } => {
                self.tab(reverse, rows);
                return if self.focus.is_some() {
                    Effect::Reveal
                } else {
                    Effect::Dismiss
                };
            }
            Event::Enter => {
                if let Some(id) = self.focus {
                    return activate(id, true);
                }
            }
            Event::Text(_) | Event::Backspace => {
                if let Some(index) = self.focus.and_then(target)
                    && let Some(value) = rows.text(index)
                {
                    let change = match event {
                        Event::Text(c) if !c.is_control() => TextEdit::Append(c),
                        Event::Backspace if !value.is_empty() => TextEdit::Backspace,
                        _ => return Effect::None,
                    };
                    return Effect::Edit(index, change);
                }
            }
        }
        Effect::None
    }
}
