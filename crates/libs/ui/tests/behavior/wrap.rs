use super::*;

/// A text area that wraps or not, in a scroll view 100 DIPs tall that scrolls horizontally when
/// it does not.
struct Wide {
    value: String,
    wrap: bool,
}

#[derive(Clone)]
enum WideMessage {
    Changed(String),
    Wrap(bool),
}

impl Component for Wide {
    type Message = WideMessage;

    fn update(&mut self, message: WideMessage, _: &mut Context<Self>) {
        match message {
            WideMessage::Changed(value) => self.value = value,
            WideMessage::Wrap(wrap) => self.wrap = wrap,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let area = text_area(self.value.clone())
            .id("area")
            .wrap(self.wrap)
            .on_change(cx.callback(WideMessage::Changed));
        column()
            .child(
                scroll_view(area)
                    .horizontal(!self.wrap)
                    .height(Length::Fixed(100.0)),
            )
            .child(button("After"))
            .into()
    }
}

/// An unwrapped area in a 300 DIP wide window holding a long first line ending in "end", then
/// a short one, focused with the caret at the start.
fn wide() -> Harness<Wide> {
    let harness = Harness::new(Wide {
        value: format!("{}end\nshort", "word ".repeat(60)),
        wrap: false,
    })
    .size(300.0, 300.0);
    assert_eq!(harness.focused().unwrap().automation_id(), Some("area"));
    harness
}

fn area_width(harness: &Harness<Wide>) -> f32 {
    harness.find(Query::id("area")).bounds().width()
}

#[test]
fn unwrapped_text_area_is_as_wide_as_its_longest_line() {
    let mut harness = wide();
    // The first line, at about 7 DIPs a character, is far wider than the view.
    assert!(area_width(&harness) > 1000.0);

    // Wrapping again fits the area to the view.
    harness.send(WideMessage::Wrap(true));
    assert_eq!(area_width(&harness), 300.0);

    harness.send(WideMessage::Wrap(false));
    assert!(area_width(&harness) > 1000.0);
}

#[test]
fn end_goes_to_the_end_of_the_line_in_an_unwrapped_area() {
    let mut harness = wide();
    harness.key(VirtualKey::End);
    harness.type_text("s");
    let expected = format!("{}ends\nshort", "word ".repeat(60));
    assert_eq!(harness.component().value, expected);
}
