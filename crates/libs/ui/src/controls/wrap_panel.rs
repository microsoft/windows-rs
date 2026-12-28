use super::*;

/// Creates a panel that flows its children left to right in lines, starting a new line when the
/// next child does not fit, with `spacing` between children and between lines. Each child keeps
/// the size it measures at the panel's width, as in the Windows Community Toolkit's `WrapPanel`.
pub fn wrap_panel(spacing: f32) -> Panel<impl Layout> {
    panel(Flow { spacing })
}

struct Flow {
    spacing: f32,
}

impl Flow {
    fn flow(&self, width: f32) -> impl FnMut(Vector2) -> Rect {
        let spacing = if self.spacing.is_finite() {
            self.spacing.max(0.0)
        } else {
            0.0
        };
        let (mut x, mut y, mut line) = (0.0, 0.0, 0.0f32);
        move |size| {
            if x > 0.0 && x + size.x > width {
                (x, y, line) = (0.0, y + line + spacing, 0.0);
            }
            let rect = Rect::from_xywh(x, y, size.x, size.y);
            line = line.max(size.y);
            x += size.x + spacing;
            rect
        }
    }
}

impl Layout for Flow {
    type Child = ();

    fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
        let mut next = self.flow(width);
        let mut size = Vector2::zero();
        for index in 0..children.len() {
            let rect = next(children.measure(index, width));
            size.x = size.x.max(rect.right);
            size.y = size.y.max(rect.bottom);
        }
        size
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        let mut next = self.flow(size.x);
        for index in 0..children.len() {
            children.place(index, next(children.desired(index)));
        }
    }
}
