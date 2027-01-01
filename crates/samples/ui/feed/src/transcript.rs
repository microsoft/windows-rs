use super::*;
use std::ops::Range;

pub fn view(count: usize, selected: Option<usize>, build: Builder<usize>) -> Element {
    panel(Transcript {
        count,
        selected,
        build,
        edges: vec![0.0],
        first: 0,
        built: None,
    })
    .role(Role::List)
    .name("Messages")
    .into()
}

/// Only the visible messages need controls. Keep their measured heights across declarations
/// as cumulative row edges, so scrolling can find a row by binary search.
struct Transcript {
    count: usize,
    selected: Option<usize>,
    build: Builder<usize>,
    edges: Vec<f64>,
    first: usize,
    built: Option<Range<usize>>,
}

impl Layout for Transcript {
    type Child = ();
    const BUILDS: bool = true;

    fn update(&mut self, new: Self) {
        self.count = new.count;
        self.selected = new.selected;
        self.build = new.build;
        self.built = None;
    }

    fn measure(&mut self, width: f32, _: &mut Measure) -> Vector2 {
        // After a resize, the old heights are estimates until each row comes back into view.
        // Keeping them preserves the position of the first visible row.
        while self.edges.len() <= self.count {
            self.edges.push(self.edges.last().unwrap() + 100.0);
        }
        Vector2::new(width, self.edges[self.count] as f32)
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        let mut visible = children.visible();
        let mut range = self.range(visible);
        loop {
            if self.built.as_ref() != Some(&range) {
                let mut rows: Vec<_> = range
                    .clone()
                    .map(|i| children.build(&self.build, i))
                    .collect();
                rows.push(row().id("selected").into());
                rows.push(row().id("end").into());
                children.rebuild(rows);
                self.built = Some(range.clone());
            }

            // When scrolling up, new measurements above the previous first row must move
            // the scroll offset by the same amount. A large jump starts at its own first row.
            let anchor = if range.contains(&self.first) {
                self.first
            } else {
                range.start
            };
            let before = self.edges[anchor];
            let end = self.edges[range.end];
            for (child, index) in range.clone().enumerate() {
                let bottom = self.edges[index] + children.measure(child, size.x).y as f64;
                self.edges[index + 1] = bottom;
            }
            let shift = self.edges[anchor] - before;
            let delta = self.edges[range.end] - end;
            if delta != 0.0 {
                for edge in &mut self.edges[range.end + 1..] {
                    *edge += delta;
                }
            }
            if delta != 0.0 || shift != 0.0 {
                children.revise_height(self.edges[self.count] as f32, shift as f32);
                visible = children.visible();
            }
            let next = self.range(visible);
            if next == range {
                break;
            }
            range = next;
        }
        self.first = range.start;
        let total = self.edges[self.count];
        for (child, index) in range.clone().enumerate() {
            children.place(
                child,
                Rect::new(
                    0.0,
                    self.edges[index] as f32,
                    size.x,
                    self.edges[index + 1] as f32,
                ),
            );
        }
        // Reveal a viewport starting at the requested message, even when it has no control.
        if let Some(index) = self.selected {
            let y = self.edges[index] as f32;
            children.place(
                range.len(),
                Rect::new(0.0, y, size.x, (y + visible.height()).min(total as f32)),
            );
        }
        children.place(
            range.len() + 1,
            Rect::from_xywh(0.0, total as f32, size.x, 0.0),
        );
    }
}

impl Transcript {
    fn range(&self, visible: Rect) -> Range<usize> {
        let first = self.edges[1..].partition_point(|&y| y as f32 <= visible.top);
        let last = self.edges[..self.count].partition_point(|&y| (y as f32) < visible.bottom);
        first..last.max(first)
    }
}
