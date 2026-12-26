//! Headless interaction through the same driver as the desktop host.
use super::*;

pub struct Harness<C: Component>(Driver<C>);

pub struct Query(String);

impl Query {
    pub fn name(name: &str) -> Self {
        Self(name.to_owned())
    }
}

impl<C: Component> Harness<C> {
    pub fn new(component: C) -> Self {
        Self(Driver::new(component)).size(800.0, 600.0)
    }

    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.0.dispatch(Event::Resize(width as u32, height as u32));
        self
    }

    pub fn component(&self) -> &C {
        self.0.component()
    }

    pub fn advance(&mut self, elapsed: std::time::Duration) {
        assert!(elapsed.is_zero(), "the slice has no timer service");
        self.0.drain();
    }

    pub fn send(&mut self, message: C::Message) {
        self.0.update(message);
    }

    #[track_caller]
    pub fn click(&mut self, query: impl Into<Query>) {
        let (x, y) = self.point(query.into());
        self.0.dispatch(Event::Down(x, y));
        self.0.dispatch(Event::Up(x, y));
    }

    #[track_caller]
    pub fn wheel(&mut self, query: impl Into<Query>, notches: f32) {
        let (x, y) = self.point(query.into());
        self.0.dispatch(Event::Wheel(
            x,
            y,
            (-notches * PIXELS_PER_NOTCH as f32).round() as i32,
        ));
    }

    #[track_caller]
    fn point(&mut self, Query(name): Query) -> (i32, i32) {
        self.0.drain();
        self.0.render(|_| Ok::<_, ()>(true)).unwrap();
        let mut rows = self.0.rows().filter(|row| row.text == name);
        let row = rows
            .next()
            .unwrap_or_else(|| panic!("no visible row named {name:?}"));
        assert!(
            rows.next().is_none(),
            "multiple visible rows named {name:?}"
        );
        let start = row.top.max(row.clip.0).max(0);
        let end = (row.top + row.height)
            .min(row.clip.1)
            .min(self.0.size().1 as i32);
        (row.left + row.width / 2, start + (end - start) / 2)
    }
}
