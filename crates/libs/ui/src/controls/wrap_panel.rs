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
    /// The position of each child of `sizes` within `width`, and the size of all of them.
    fn flow(&self, width: f32, sizes: &[Vector2]) -> (Vec<Vector2>, Vector2) {
        let spacing = if self.spacing.is_finite() {
            self.spacing.max(0.0)
        } else {
            0.0
        };
        let (mut x, mut y, mut line, mut widest) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut positions = Vec::with_capacity(sizes.len());
        for size in sizes {
            if x > 0.0 && x + size.x > width {
                (x, y, line) = (0.0, y + line + spacing, 0.0);
            }
            positions.push(Vector2::new(x, y));
            widest = widest.max(x + size.x);
            line = line.max(size.y);
            x += size.x + spacing;
        }
        (positions, Vector2::new(widest, y + line))
    }
}

impl Layout for Flow {
    type Child = ();

    fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
        let sizes: Vec<_> = (0..children.len())
            .map(|index| children.measure(index, width))
            .collect();
        self.flow(width, &sizes).1
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        let sizes: Vec<_> = (0..children.len())
            .map(|index| children.desired(index))
            .collect();
        let (positions, _) = self.flow(size.x, &sizes);
        for (index, (at, size)) in positions.into_iter().zip(sizes).enumerate() {
            children.place(index, Rect::from_xywh(at.x, at.y, size.x, size.y));
        }
    }
}
