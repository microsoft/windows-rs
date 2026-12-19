#![windows_subsystem = "windows"]
//! A code view: a bare text input in a monospaced font, colored by a Rust lexer that runs only
//! over the paragraphs being painted, with find matches highlighted.

mod highlight;
mod lex;

use highlight::Highlighter;
use windows_ui::*;

struct Code {
    text: Rope,
    find: String,
    highlighter: Highlighter,
    plain: bool,
}

enum Message {
    Edit(Rope),
    Find(String),
}

impl Component for Code {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Edit(text) => {
                self.highlighter.edit(&self.text, &text);
                self.text = text;
            }
            Message::Find(find) => self.find = find,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let find = text_field(self.find.as_str())
            .placeholder("Find")
            .width(Length::Fixed(280.0))
            .on_change(cx.callback(Message::Find));
        let mut code = text_input(self.text.clone())
            .name("Code")
            .multiline()
            .wrap(false)
            .font("Consolas")
            .padding_xy(8.0, 6.0)
            .on_change(cx.callback(Message::Edit));
        if !self.plain {
            code = code.runs(cx.builder(|this: &Self, range, _| {
                this.highlighter.runs(&this.text, range, &this.find)
            }));
        }
        column()
            .child(row().padding_xy(12.0, 6.0).child(find))
            .child(scroll_view(code).horizontal(true).height(Length::Fill(1.0)))
            .into()
    }
}

fn main() -> Result<()> {
    let mut plain = false;
    let mut path = None;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--plain" => plain = true,
            _ => path = Some(arg),
        }
    }
    let text = match path {
        Some(path) => std::fs::read_to_string(path).unwrap(),
        None => include_str!("lex.rs").to_string(),
    };
    Application::new("Code").size(1000.0, 700.0).run(Code {
        text: text.into(),
        find: String::new(),
        highlighter: Highlighter::default(),
        plain,
    })
}
