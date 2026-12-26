use Event::*;
use windows_ui_next::*;
struct P {
    menu: bool,
}
impl Component for P {
    type Message = ();
    fn update(&mut self, (): (), _: &mut Context<Self>) {}
    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let list = column().child(
            cx.list(100, 40.0, |_, i, _| button(format!("i{i}")).key(i as u64))
                .height(Length::Fixed(120.0)),
        );
        if self.menu {
            popup(button("anchor"), list).open(true, cx.callback(|_| ()))
        } else {
            list.into()
        }
    }
}
/// The user scrolled. Focus may be lost or kept, but the list must stay where the wheel put it.
#[test]
fn a_wheel_scrolls_a_popup_list_past_its_focused_row() {
    for menu in [false, true] {
        let mut ui = Driver::new(P { menu });
        ui.dispatch(Resize(300, 400));
        if !menu {
            ui.dispatch(Tab { reverse: false });
        }
        ui.render(|_| Ok::<_, ()>(true)).unwrap();
        let first = ui.rows().find(|r| r.text == "i0").unwrap();
        assert!(first.focused);
        let y = first.top + 5;
        for _ in 0..4 {
            ui.dispatch(Wheel(50, y, 52));
            ui.render(|_| Ok::<_, ()>(true)).unwrap();
        }
        let rows: Vec<_> = ui
            .rows()
            .map(|r| (r.text.to_string(), r.top, r.focused))
            .collect();
        assert_eq!(
            rows.iter().find(|r| r.0.starts_with('i')).unwrap().0,
            "i5",
            "popup {menu}"
        );
    }
}
