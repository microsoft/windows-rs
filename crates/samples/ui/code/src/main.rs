#![windows_subsystem = "windows"]
//! A code view: a bare text input in a monospaced font, colored by a Rust lexer that runs only
//! over the paragraphs being painted, with find matches highlighted. Find, replace, and the
//! caret's line and column work from the selection the input reports, through text requests.
//!
//! F3 and Enter in the find box select the next match, and Shift with either the previous one,
//! wrapping. Replace replaces the selection if it is a match, then selects the next match;
//! Replace all is one undo step. Ctrl+F and Ctrl+H go to the find and replace boxes.

mod find;
mod highlight;
mod lex;

use highlight::Highlighter;
use std::ops::Range;
use windows_ui::*;

const CODE: &str = "code";
const FIND: &str = "find";
const REPLACE: &str = "replace";

struct Code {
    text: Rope,
    /// The selection as the code view last reported it, or as a request last set it.
    selection: TextSelection,
    find: String,
    replacement: String,
    /// The outcome of the last search or replacement.
    status: String,
    highlighter: Highlighter,
    /// Draws no colors or match highlights, with `--plain`. The status line's line number
    /// still comes from the highlighter, which lexes to save line states up to the caret.
    plain: bool,
}

#[derive(Clone)]
enum Message {
    Edit(Rope),
    Selected(TextSelection),
    Find(String),
    Replacement(String),
    /// Goes to the find box, or the replace box with `true`.
    Open(bool),
    Next,
    Previous,
    Replace,
    ReplaceAll,
    Close,
}

impl Code {
    /// Selects a match, so a second Next in the same batch moves past it.
    fn select(&mut self, found: Option<Range<usize>>, cx: &mut Context<Self>) {
        if self.find.is_empty() {
            return;
        }
        match found {
            Some(range) => {
                self.status.clear();
                self.selection = TextSelection {
                    anchor: range.start,
                    caret: range.end,
                };
                cx.select_text(CODE, range);
            }
            None => self.status = format!("Cannot find \"{}\"", self.find),
        }
    }
}

impl Component for Code {
    type Message = Message;

    fn start(&mut self, cx: &mut Context<Self>) {
        cx.focus(CODE);
    }

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Edit(text) => {
                self.highlighter.edit(&self.text, &text);
                self.text = text;
            }
            Message::Selected(selection) => self.selection = selection,
            Message::Find(find) => {
                self.find = find;
                self.status.clear();
            }
            Message::Replacement(replacement) => self.replacement = replacement,
            Message::Open(replace) => {
                let (id, len) = if replace {
                    (REPLACE, self.replacement.len())
                } else {
                    (FIND, self.find.len())
                };
                cx.focus(id);
                cx.select_text(id, 0..len);
            }
            Message::Next => {
                let found = find::next(&self.text, &self.find, self.selection.range().end);
                self.select(found, cx);
            }
            Message::Previous => {
                let found = find::previous(&self.text, &self.find, self.selection.range().start);
                self.select(found, cx);
            }
            Message::Replace => {
                let current = self.selection.range();
                let matched = find::next(&self.text, &self.find, current.start);
                if self.find.is_empty() || matched.as_ref() != Some(&current) {
                    let found = find::next(&self.text, &self.find, current.end);
                    return self.select(found, cx);
                }
                // The next match is found in the text the replacement makes, after it.
                let replaced = self.text.replace(current.clone(), &self.replacement);
                let after = current.start + self.replacement.len();
                cx.replace_text(CODE, [current], self.replacement.clone());
                self.select(find::next(&replaced, &self.find, after), cx);
            }
            Message::ReplaceAll => {
                let ranges = find::all(&self.text, &self.find);
                self.status = match ranges.len() {
                    _ if self.find.is_empty() => String::new(),
                    0 => format!("Cannot find \"{}\"", self.find),
                    1 => "Replaced 1 match".to_string(),
                    count => format!("Replaced {count} matches"),
                };
                if !ranges.is_empty() {
                    cx.replace_text(CODE, ranges, self.replacement.clone());
                }
            }
            Message::Close => {
                self.status.clear();
                cx.focus(CODE);
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let field = |id, value: &str, placeholder, change: fn(String) -> Message| {
            text_field(value)
                .id(id)
                .placeholder(placeholder)
                .width(Length::Fill(1.0))
                .on_change(cx.callback(change))
        };
        let find = field(FIND, &self.find, "Find", Message::Find)
            .on_key(VirtualKey::Enter, cx.message(Message::Next))
            .on_key(
                Shortcut::new(VirtualKey::Enter).shift(),
                cx.message(Message::Previous),
            );
        let replace = field(REPLACE, &self.replacement, "Replace", Message::Replacement)
            .on_key(VirtualKey::Enter, cx.message(Message::Replace));
        let bar = column()
            .padding_xy(12.0, 6.0)
            .spacing(8.0)
            .on_key(VirtualKey::Escape, cx.message(Message::Close))
            .child(
                row()
                    .spacing(8.0)
                    .child(find)
                    .child(button("Previous").on_click(cx.message(Message::Previous)))
                    .child(button("Next").on_click(cx.message(Message::Next))),
            )
            .child(
                row()
                    .spacing(8.0)
                    .child(replace)
                    .child(button("Replace").on_click(cx.message(Message::Replace)))
                    .child(button("Replace all").on_click(cx.message(Message::ReplaceAll))),
            );

        let mut code = text_input(self.text.clone())
            .id(CODE)
            .name("Code")
            .multiline()
            .wrap(false)
            .font("Consolas")
            .padding_xy(8.0, 6.0)
            .on_change(cx.callback(Message::Edit))
            .on_select(cx.callback(Message::Selected));
        if !self.plain {
            code = code.runs(cx.builder(|this: &Self, range, _| {
                this.highlighter.runs(&this.text, range, &this.find)
            }));
        }

        let (line, col) = self.highlighter.position(&self.text, self.selection.caret);
        let secondary = |text: String| label(text).color(Color::TextSecondary);
        let status = row()
            .padding_xy(12.0, 4.0)
            .spacing(24.0)
            .child(
                secondary(self.status.clone())
                    .width(Length::Fill(1.0))
                    .ellipsis(),
            )
            .child(secondary(format!("Ln {line}, Col {col}")));

        let shortcut = |letter| Shortcut::new(VirtualKey::Letter(letter)).ctrl();
        column()
            .on_key(shortcut(b'F'), cx.message(Message::Open(false)))
            .on_key(shortcut(b'H'), cx.message(Message::Open(true)))
            .on_key(VirtualKey::Function(3), cx.message(Message::Next))
            .on_key(
                Shortcut::new(VirtualKey::Function(3)).shift(),
                cx.message(Message::Previous),
            )
            .child(bar)
            .child(scroll_view(code).horizontal(true).height(Length::Fill(1.0)))
            .child(status)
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
    Application::new("Code")
        .size(1000.0, 700.0)
        .run(Code::new(text.into(), plain))
}

impl Code {
    fn new(text: Rope, plain: bool) -> Self {
        Self {
            text,
            selection: TextSelection::default(),
            find: String::new(),
            replacement: String::new(),
            status: String::new(),
            highlighter: Highlighter::default(),
            plain,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_ui::testing::*;

    #[test]
    fn find_and_replace_follow_the_reported_selection() {
        let mut harness = Harness::new(Code::new("let a = 1;\nlet b = a;\nb + a\n".into(), false))
            .size(800.0, 400.0);
        let selection = |harness: &Harness<Code>| harness.find(Query::id(CODE)).selection();
        let text = |harness: &Harness<Code>| harness.component().text.to_string();
        let ctrl = |letter| Shortcut::new(VirtualKey::Letter(letter)).ctrl();

        harness.key(ctrl(b'F'));
        harness.type_text("a");
        harness.key(VirtualKey::Enter);
        assert_eq!(selection(&harness), Some(4..5));
        assert_eq!(harness.focused().unwrap().automation_id(), Some(FIND));
        harness.key(VirtualKey::Function(3));
        assert_eq!(selection(&harness), Some(19..20));
        harness.find(Query::name("Ln 2, Col 10"));
        harness.key(Shortcut::new(VirtualKey::Function(3)).shift());
        assert_eq!(selection(&harness), Some(4..5));

        // Moving the caret in the code moves where the search starts.
        harness.focus(Query::id(CODE));
        harness.key(Shortcut::new(VirtualKey::End).ctrl());
        harness.find(Query::name("Ln 4, Col 1"));
        harness.key(VirtualKey::Function(3));
        assert_eq!(selection(&harness), Some(4..5));

        // The next match is found in the replaced text, past the replacement.
        harness.key(ctrl(b'H'));
        harness.type_text("ab");
        harness.key(VirtualKey::Enter);
        assert_eq!(text(&harness), "let ab = 1;\nlet b = a;\nb + a\n");
        assert_eq!(selection(&harness), Some(20..21));
        // A selection that is not a match is not replaced.
        harness.focus(Query::id(CODE));
        harness.key(Shortcut::new(VirtualKey::Home).ctrl());
        for _ in 0..3 {
            harness.key(Shortcut::new(VirtualKey::Right).shift());
        }
        assert_eq!(selection(&harness), Some(0..3));
        harness.key(ctrl(b'H'));
        harness.key(VirtualKey::Enter);
        assert_eq!(text(&harness), "let ab = 1;\nlet b = a;\nb + a\n");
        assert_eq!(selection(&harness), Some(4..5));

        let replace_all = harness.find(Query::name("Replace all"));
        harness.assert_labels_fit();
        assert!(replace_all.bounds().right <= 800.0);
        harness.click(replace_all);
        assert_eq!(text(&harness), "let abb = 1;\nlet b = ab;\nb + ab\n");
        harness.find(Query::name("Replaced 3 matches"));
        harness.focus(Query::id(CODE));
        harness.key(ctrl(b'Z'));
        assert_eq!(text(&harness), "let ab = 1;\nlet b = a;\nb + a\n");
    }
}
