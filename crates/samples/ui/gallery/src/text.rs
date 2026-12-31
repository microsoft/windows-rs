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
    Reset,
    Name(String),
    Notes(String),
}

impl Component for Text {
    type Message = TextMessage;

    fn update(&mut self, message: TextMessage, _: &mut Context<Self>) {
        match message {
            TextMessage::Click => self.clicks += 1,
            TextMessage::Reset => self.clicks = 0,
            TextMessage::Name(name) => self.name = name,
            TextMessage::Notes(notes) => self.notes = notes,
        }
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        card("Wrapping and trimming")
            .child(label(PARAGRAPH).wrap())
            .child(label(PARAGRAPH).max_lines(2))
            .child(label(PARAGRAPH).ellipsis())
            .into()
    }
}

impl Text {
    pub fn links(&self, cx: &ViewContext<Self>) -> Element {
        card("Formatted text")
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
                    .span(span("reset the count").on_click(cx.message(TextMessage::Reset)))
                    .span(format!(
                        ", and each is its own Tab stop. Clicked {} times.",
                        self.clicks
                    ))
                    .wrap(),
            )
            .into()
    }

    pub fn fields(&self, cx: &ViewContext<Self>) -> Element {
        card("Single line")
            .child(
                text_field(self.name.as_str())
                    .name("Name")
                    .placeholder("Name")
                    .width(Length::Fixed(280.0))
                    .on_change(cx.callback(TextMessage::Name)),
            )
            .into()
    }

    pub fn areas(&self, cx: &ViewContext<Self>) -> Element {
        // Size the editor from the available space, not the length of the notes.
        let editor = cx
            .responsive(|text, _, cx| {
                scroll_view(
                    text_area(text.notes.as_str())
                        .name("Notes")
                        .placeholder("Notes")
                        .on_change(cx.callback(TextMessage::Notes)),
                )
                .into()
            })
            .min_height(120.0);
        fill_card("Multiple lines").child(editor).into()
    }
}
