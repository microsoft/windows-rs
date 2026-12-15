use super::*;

struct Nested {
    align: Option<Align>,
}

impl Component for Nested {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let mut column = column();
        if let Some(align) = self.align {
            column = column.align(align);
        }
        column
            .child(row().child(label("fill").width(Length::Fill(1.0))))
            .child(label("fixed").width(Length::Fixed(50.0)))
            .into()
    }
}

#[test]
fn stacks_stretch_auto_children_across_by_default() {
    for align in [None, Some(Align::Stretch), Some(Align::Start)] {
        let mut ui = new_ui(Nested { align });
        ui.resize(Vector2::new(300.0, 300.0));
        ui.prepare();
        let root = ui.root();
        let row = &root.children[0];
        let width = if align == Some(Align::Start) {
            row.desired.x
        } else {
            300.0
        };
        assert!(row.desired.x < 300.0);
        assert_eq!(row.bounds.width(), width);
        assert_eq!(row.children[0].bounds.width(), width);
        assert_eq!(root.children[1].bounds.width(), 50.0);
    }
}

#[test]
fn stacks_justify_pad_and_keep_min_sizes() {
    let mut ui = fixed(|fill| {
        let inner = label("x").min_width(50.0).min_height(20.0);
        let justified = row()
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(100.0))
            .padding_xy(10.0, 5.0)
            .justify(Align::Center)
            .align(Align::End)
            .child(inner);
        let justified = if fill {
            justified.child(label("y").width(Length::Fill(1.0)))
        } else {
            justified
        };
        column()
            .align(Align::Start)
            .child(justified)
            .child(
                row()
                    .padding_xy(10.0, 5.0)
                    .child(label("x").min_width(50.0).min_height(20.0)),
            )
            .into()
    });

    ui.queue(false);
    ui.update();
    ui.prepare();
    let root = ui.root();
    let child = root.children[0].children[0].bounds;
    assert_eq!(
        (child.left, child.top, child.width(), child.height()),
        (75.0, 75.0, 50.0, 20.0)
    );
    assert_eq!(root.children[1].desired, Vector2::new(70.0, 30.0));

    // Justification only places children that do not fill the stack.
    ui.queue(true);
    ui.update();
    ui.prepare();
    let child = ui.root().children[0].children[0].bounds;
    assert_eq!(child.left, 10.0);
}
