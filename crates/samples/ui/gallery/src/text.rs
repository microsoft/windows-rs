use super::*;

const PARAGRAPH: &str = "Labels wrap at word boundaries to fit the width they are given and grow \
    as tall as their lines need. Resize the window to watch this paragraph reflow, the next one \
    stop at two lines with an ellipsis, and the last one stay on a single trimmed line.";

#[derive(Default)]
pub struct Text {
    clicks: u32,
    code: String,
    code_valid: Option<bool>,
    password: String,
    notes: String,
}

#[derive(Clone)]
pub enum TextMessage {
    Click,
    Reset,
    Code(String),
    CheckCode,
    Password(String),
    Notes(String),
}

impl Component for Text {
    type Message = TextMessage;

    fn update(&mut self, message: TextMessage, cx: &Context<Self>) {
        match message {
            TextMessage::Click => self.clicks += 1,
            TextMessage::Reset => self.clicks = 0,
            TextMessage::Code(code) => {
                self.code = code;
                self.code_valid = None;
            }
            TextMessage::CheckCode => {
                let valid = self.code.len() == 4 && self.code.bytes().all(|b| b.is_ascii_digit());
                self.code_valid = Some(valid);
                if !valid {
                    cx.focus("code");
                    cx.select_text("code", 0..self.code.len());
                }
            }
            TextMessage::Password(password) => self.password = password,
            TextMessage::Notes(notes) => self.notes = notes,
        }
    }

    fn view(&self, _: &ViewContext<Self>) -> Element {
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
                    .span(". Each link is a Tab stop.")
                    .wrap(),
            )
            .child(label(format!("Clicks: {}", self.clicks)).live(Politeness::Polite))
            .into()
    }

    pub fn fields(&self, cx: &ViewContext<Self>) -> Element {
        let check = cx.message(TextMessage::CheckCode);
        let code = card("Pickup code")
            .child(
                row()
                    .spacing(8.0)
                    .child(
                        text_field(&self.code)
                            .id("code")
                            .name("Pickup code")
                            .placeholder("Four digits (0-9)")
                            .width(Length::Fixed(160.0))
                            .on_change(cx.callback(TextMessage::Code))
                            .on_key(VirtualKey::Enter, check.clone()),
                    )
                    .child(button("Check code").on_click(check)),
            )
            .children(self.code_valid.map(|valid| {
                let result = if valid {
                    label("Code accepted.")
                } else {
                    label("Enter four digits (0-9).").color(Color::Critical)
                };
                result.live(Politeness::Polite)
            }));
        let account = card("Disabled account and masked password")
            .child(
                text_field("Guest")
                    .name("Account")
                    .width(Length::Fixed(280.0))
                    .enabled(false),
            )
            .child(
                text_field(&self.password)
                    .name("Sample password")
                    .placeholder("Sample password")
                    .password()
                    .width(Length::Fixed(280.0))
                    .on_change(cx.callback(TextMessage::Password)),
            );
        cards([code, account])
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
