use super::*;

const PARAGRAPH: &str = "Labels wrap at word boundaries to fit the width they are given and grow \
    as tall as their lines need. Resize the window to watch this paragraph reflow, the next one \
    stop at two lines with an ellipsis, and the last one stay on a single trimmed line.";

#[derive(Default)]
pub struct Text {
    clicks: u32,
    name: String,
    notes: String,
}

#[derive(Clone)]
pub enum TextMessage {
    Click,
    Name(String),
    Notes(String),
}

impl Component for Text {
    type Message = TextMessage;

    fn update(&mut self, message: TextMessage, _: &mut Context<Self>) {
        match message {
            TextMessage::Click => self.clicks += 1,
            TextMessage::Name(name) => self.name = name,
            TextMessage::Notes(notes) => self.notes = notes,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let labels = card("Label")
            .child(label(PARAGRAPH).wrap())
            .child(label(PARAGRAPH).max_lines(2))
            .child(label(PARAGRAPH).ellipsis());
        let spans = card("Spans and links")
            .child(
                label("Spans can be ")
                    .span(span("bold").bold())
                    .span(", ")
                    .span(span("italic").italic())
                    .span(", ")
                    .span(span("underlined").underline())
                    .span(", ")
                    .span(span("struck").strikethrough())
                    .span(", ")
                    .span(span("accented").color(Color::AccentText))
                    .span(", or ")
                    .span(span("monospaced").font("Consolas"))
                    .span(", and they wrap with the rest of the text.")
                    .wrap(),
            )
            .child(
                label("Links can ")
                    .span(span("count a click").on_click(cx.message(TextMessage::Click)))
                    .span(" or ")
                    .span(
                        span("clear the notes below")
                            .on_click(cx.message(TextMessage::Notes(String::new()))),
                    )
                    .span(format!(
                        ", and each is its own Tab stop. Clicked {} times.",
                        self.clicks
                    ))
                    .wrap(),
            );
        let fields = card("Text field and text area")
            .child(
                text_field(self.name.as_str())
                    .name("Name")
                    .placeholder("Name")
                    .width(Length::Fixed(280.0))
                    .on_change(cx.callback(TextMessage::Name)),
            )
            .child(
                scroll_view(
                    text_area(self.notes.as_str())
                        .name("Notes")
                        .placeholder("Notes")
                        .on_change(cx.callback(TextMessage::Notes)),
                )
                .width(Length::Fill(1.0))
                .height(Length::Fixed(120.0)),
            );
        cards([labels, spans, fields])
    }
}
