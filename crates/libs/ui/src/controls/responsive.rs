use super::*;

/// The panel behind [`ViewContext::responsive`].
pub fn responsive(build: Builder<Vector2>) -> Panel<impl Layout> {
    panel(Responsive { build, built: None })
}

struct Responsive {
    build: Builder<Vector2>,
    /// The size the content was built for, once built.
    built: Option<Vector2>,
}

impl Layout for Responsive {
    type Child = ();
    const BUILDS: bool = true;

    fn measure(&mut self, _: f32, _: &mut Measure) -> Vector2 {
        Vector2::zero()
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        if self.built != Some(size) {
            let content = children.build(&self.build, size);
            children.rebuild([content]);
            self.built = Some(size);
        }
        if !children.is_empty() {
            children.measure(0, size.x);
            children.place(0, Rect::from_xywh(0.0, 0.0, size.x, size.y));
        }
    }
}
