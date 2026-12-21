//! Invalid builder numbers, checked by walking the bounds of every node, including nodes the
//! public testing harness cannot find.

use super::*;

const BAD: [f32; 5] = [f32::NAN, -10.0, 0.0, f32::INFINITY, f32::NEG_INFINITY];

/// Declares every builder number from one value, as a view computing them from data might.
struct Values {
    value: f32,
}

impl Component for Values {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let v = self.value;
        let wide = f64::from(v);
        column()
            .spacing(v)
            .padding(v)
            .corner_radius(v)
            .min_width(v)
            .min_height(v)
            .style(Style::new().fill(Color::Accent))
            .child(
                row()
                    .width(Length::Fixed(v))
                    .height(Length::Fixed(v))
                    .child(label("fixed").size(v)),
            )
            .child(
                row()
                    .child(label("fill").width(Length::Fill(v)).max_lines(0))
                    .child(label("other").width(Length::Fill(1.0)).size(v).wrap()),
            )
            .child(slider(wide, wide..=-wide).step(wide))
            .child(slider(wide, 0.0..=1.0))
            .child(progress_bar(v))
            .child(tabs(["a", "b"], 7))
            .child(combo_box(["a", "b"], Some(7)))
            .child(
                cx.list(3, v, |_, index, _| label(format!("row {index}")).into())
                    .selected(Some(9))
                    .height(Length::Fixed(60.0)),
            )
            .child(scroll_view(text_area("text")).height(Length::Fixed(v)))
            .into()
    }
}

#[test]
fn invalid_numbers_draw_without_panicking() {
    for value in BAD {
        let mut ui = new_ui(Values { value });
        ui.resize(MAIN, Vector2::new(300.0, 300.0));
        frame(&mut ui);
        for key_code in [
            VirtualKey::Tab,
            VirtualKey::Down,
            VirtualKey::Up,
            VirtualKey::End,
        ] {
            key(&mut ui, key_code, false);
            frame(&mut ui);
        }
        wheel_at(&mut ui, Vector2::new(150.0, 150.0), -3.0);
        let mut nodes = vec![ui.root(MAIN)];
        while let Some(node) = nodes.pop() {
            let bounds = node.bounds;
            assert!(
                [bounds.left, bounds.top, bounds.right, bounds.bottom]
                    .iter()
                    .all(|edge| edge.is_finite()),
                "{value}: {bounds:?}"
            );
            assert!(bounds.right >= bounds.left && bounds.bottom >= bounds.top);
            nodes.extend(&node.children);
        }
    }
}
