use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use windows_ui_next::{Event::*, *};

#[derive(Default)]
struct Page {
    built: Cell<usize>,
    long: bool,
}

impl Component for Page {
    type Message = ();
    fn update(&mut self, (): (), _: &mut Context<Self>) {
        self.long = !self.long;
    }
    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .child(label(if self.long { "long title" } else { "title" }))
            .child(split(
                120.0,
                column().child(button("side")).child(label("hint")),
                cx.list(10_000, 40.0, |page, index, _| {
                    page.built.set(page.built.get() + 1);
                    button(index.to_string())
                })
                .height(Length::Fill),
            ))
            .child(label("footer"))
            .into()
    }
}

#[test]
fn measure_siblings_before_realizing_the_remaining_viewport() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let mut ui = Driver::with_label_height(Page::default(), |text, width| {
        CALLS.fetch_add(1, Ordering::Relaxed);
        match text {
            "hint" => {
                assert_eq!(width, 120);
                24
            }
            "footer" => 24,
            "long title" => 104,
            _ if width < 500 => 64,
            _ => 24,
        }
    });
    let check = |ui: &Driver<Page>, width, height, title, measures| {
        let rows: Vec<_> = ui.rows().collect();
        let side = &rows[1];
        let list = &rows[3];
        let footer = rows.last().unwrap();
        assert_eq!(rows[0].height, title);
        assert_eq!((side.left, side.width, side.top), (20, 120, 28 + title));
        assert_eq!(
            (list.left, list.width, list.top),
            (148, width - 168, side.top)
        );
        assert_eq!(footer.text, "footer");
        assert_eq!(footer.top + footer.height, height - 20);
        assert_eq!(list.clip, (side.top, footer.top - 8));
        let count = (list.clip.1 - list.clip.0 + 39) / 40;
        assert_eq!(ui.component().built.replace(0), count as usize);
        assert_eq!(rows.len(), count as usize + 4);
        assert_eq!(CALLS.swap(0, Ordering::Relaxed), measures);
    };
    ui.dispatch(Resize(640, 504));
    check(&ui, 640, 504, 24, 3);
    ui.dispatch(Resize(400, 504));
    check(&ui, 400, 504, 64, 2);
    ui.dispatch(Resize(400, 544));
    check(&ui, 400, 544, 64, 0);
    ui.update(());
    check(&ui, 400, 544, 104, 1);
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Wheel(40, 140, 40));
    assert_eq!(ui.component().built.get(), 0);
    ui.dispatch(Wheel(160, 140, 40));
    assert_eq!(ui.rows().nth(3).unwrap().text, "1");
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Down(160, 140));
    assert_eq!(ui.rows().find(|r| r.pressed).unwrap().text, "1");
}

#[test]
fn a_fill_inside_a_panel_uses_its_slot_and_can_collapse() {
    struct Nested(Cell<usize>);
    impl Component for Nested {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Context<Self>) {}
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            column()
                .child(button("before"))
                .child(
                    cx.responsive(|_, size, cx| {
                        assert_eq!(size.x, 300.0);
                        split(
                            100.0,
                            button("left"),
                            cx.list(10_000, 40.0, |app, i, _| {
                                app.0.set(app.0.get() + 1);
                                button(i.to_string())
                            })
                            .height(Length::Fill),
                        )
                    })
                    .height(Length::Fill),
                )
                .child(button("after"))
                .into()
        }
    }
    let mut ui = Driver::new(Nested(Cell::new(0)));
    for height in [225, 144, 225] {
        ui.dispatch(Resize(340, height));
        let rows: Vec<_> = ui.rows().collect();
        assert_eq!(rows.last().unwrap().top, height as i32 - 64);
        if height == 144 {
            assert_eq!(rows.len(), 2);
            assert_eq!(ui.component().0.get(), 0);
        } else {
            assert_eq!(ui.component().0.replace(0), 3);
            assert_eq!(rows[2].clip, (72, 153));
            assert_eq!(rows[2].width, 192);
        }
    }
}
