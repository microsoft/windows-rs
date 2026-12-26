//! Resizing, focus reveal and wheel delivery across nested scopes.
use windows_ui_next::{Event::*, *};
fn names<C: Component>(ui: &Driver<C>) -> Vec<(String, i32)> {
    ui.rows().map(|r| (r.text.to_string(), r.top)).collect()
}
struct Side;
impl Component for Side {
    type Message = ();
    fn update(&mut self, _: (), _: &mut Context<Self>) {}
    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let p = |name: &'static str, cx: &ViewContext<Self>| {
            cx.responsive(move |_, size, cx| {
                let n = if size.x > 300.0 { 3 } else { 1 };
                column()
                    .children((0..n).map(|i| button(format!("{name}{i}"))))
                    .child(
                        cx.responsive(move |_, size, _| {
                            let n = if size.x > 300.0 { 1 } else { 3 };
                            column()
                                .children((0..n).map(|i| button(format!("{name}n{i}"))))
                                .into()
                        })
                        .height(Length::Fixed(150.0)),
                    )
                    .into()
            })
            .height(Length::Fixed(320.0))
        };
        column()
            .child(p("a", cx))
            .child(p("b", cx))
            .child(button("end"))
            .into()
    }
}
#[test]
fn width_dependent_counts_in_sibling_and_nested_panels() {
    let mut fresh = vec![];
    for w in [300, 400] {
        let mut ui = Driver::new(Side);
        ui.dispatch(Resize(w, 1000));
        fresh.push(names(&ui));
    }
    let mut ui = Driver::new(Side);
    for i in 0..6 {
        ui.dispatch(Resize([300, 400][i % 2], 1000));
        assert_eq!(names(&ui), fresh[i % 2]);
        ui.render(|_| Ok::<_, ()>(true)).unwrap();
    }
}
struct Deep;
impl Component for Deep {
    type Message = ();
    fn update(&mut self, _: (), _: &mut Context<Self>) {}
    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        cx.list(10, 120.0, |_, o, cx| {
            cx.list(10, 40.0, move |_, i, _| button(format!("{o}:{i}")))
                .height(Length::Fixed(120.0))
        })
        .height(Length::Fixed(100.0))
    }
}
#[test]
fn reveal_through_two_viewports_and_the_page_shows_the_whole_row() {
    for (page, inner) in [(60, 50), (80, 30), (120, 10), (60, 0)] {
        let mut ui = Driver::new(Deep);
        ui.dispatch(Resize(300, 200));
        ui.render(|_| Ok::<_, ()>(true)).unwrap();
        ui.dispatch(Wheel(30, 30, inner));
        ui.dispatch(Resize(300, page));
        for t in 0..5 {
            ui.dispatch(Tab {
                reverse: t % 2 == 0,
            });
            let f = ui.rows().find(|r| r.focused).unwrap();
            let (top, end) = (f.clip.0.max(0), f.clip.1.min(page as i32));
            assert!(
                f.top >= top && f.top + f.height <= end,
                "{page} {inner} tab {t}: {} {}..{} in {top}..{end}",
                f.text,
                f.top,
                f.top + f.height
            );
        }
    }
}
struct L;
impl Component for L {
    type Message = ();
    fn update(&mut self, _: (), _: &mut Context<Self>) {}
    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        cx.list(3, 40.0, |_, i, _| button(i.to_string()))
            .height(Length::Fixed(80.0))
    }
}
#[test]
fn opposite_wheels_do_not_merge_past_the_end() {
    let mut ui = Driver::new(L);
    ui.dispatch(Resize(300, 200));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    let i = ui.inbox();
    assert!(i.post(Wheel(30, 30, 100)));
    assert!(i.post(Wheel(30, 30, -40)));
    ui.drain();
    assert_eq!(names(&ui)[0], ("0".into(), 20));
}
