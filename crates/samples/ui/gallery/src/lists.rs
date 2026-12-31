use super::*;

#[derive(Default)]
pub struct Lists {
    multiples: bool,
    selected: Option<usize>,
    open: Option<usize>,
}

#[derive(Clone)]
pub enum ListsMessage {
    Filter(bool),
    Select(usize),
    Open(usize),
    Close,
}

impl Component for Lists {
    type Message = ListsMessage;

    fn update(&mut self, message: ListsMessage, _: &mut Context<Self>) {
        match message {
            ListsMessage::Filter(multiples) => self.multiples = multiples,
            ListsMessage::Select(number) => self.selected = Some(number),
            ListsMessage::Open(number) => self.open = Some(number),
            ListsMessage::Close => self.open = None,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let step = if self.multiples { 5 } else { 1 };
        let number = move |index: usize| (index + 1) * step;
        // The number identifies the row. Its index belongs only to this filtered view.
        let selected = self
            .selected
            .filter(|n| n.is_multiple_of(step))
            .map(|n| n / step - 1);
        let list = cx
            .list(100_000 / step, Metric::ControlHeight, move |_, index, _| {
                let n = number(index);
                row()
                    .key(n)
                    .padding_xy(Metric::ControlPaddingX, 0.0)
                    .align(Align::Center)
                    .child(label(n.to_string()))
                    .into()
            })
            .name("Numbers")
            .height(Length::Fill(1.0))
            .min_height(160.0)
            .selected(selected)
            .on_select(cx.callback(move |index| ListsMessage::Select(number(index))))
            .on_invoke(cx.callback(move |index| ListsMessage::Open(number(index))));

        fill_card("Virtualized list")
            .child(label("Select 5, then filter to see the selection move with it.").wrap())
            .child(
                row()
                    .spacing(16.0)
                    .align(Align::Center)
                    .child(
                        check_box(self.multiples, "Multiples of 5 only")
                            .on_change(cx.callback(ListsMessage::Filter)),
                    )
                    .child(
                        label(if self.multiples {
                            "20,000 rows"
                        } else {
                            "100,000 rows"
                        })
                        .color(Color::TextSecondary),
                    ),
            )
            .child(list)
            .children(self.open.map(|n| {
                dialog(
                    format!("Number {n}"),
                    column()
                        .spacing(8.0)
                        .child(label(format!("Binary: {n:b}")))
                        .child(label(format!("Octal: {n:o}")))
                        .child(label(format!("Hexadecimal: {n:X}"))),
                )
                .on_close(cx.message(ListsMessage::Close))
            }))
            .into()
    }
}
