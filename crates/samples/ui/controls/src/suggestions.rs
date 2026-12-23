//! A short list of completions. As in WinUI's AutoSuggestBox, the arrows preview a
//! suggestion in the field without changing the query that produced the list.

use windows_ui::*;

pub struct Suggestions {
    name: &'static str,
    choices: &'static [&'static str],
    field: FocusHandle,
    query: String,
    matches: Vec<&'static str>,
    preview: Option<usize>,
}

#[derive(Clone)]
pub enum SuggestionMessage {
    Edit(String),
    Next,
    Previous,
    Focus(bool),
    Finish(Option<&'static str>),
}

impl Suggestions {
    pub fn new(name: &'static str, choices: &'static [&'static str]) -> Self {
        Self {
            name,
            choices,
            field: FocusHandle::new(),
            query: String::new(),
            matches: Vec::new(),
            preview: None,
        }
    }

    fn text(&self) -> &str {
        self.preview.map_or(&self.query, |i| self.matches[i])
    }
}

impl Component for Suggestions {
    type Message = SuggestionMessage;

    fn update(&mut self, message: Self::Message, cx: &mut Context<Self>) {
        use SuggestionMessage::*;
        match message {
            Edit(text) => {
                self.query = text;
                self.preview = None;
                let query = self.query.to_lowercase();
                self.matches.clear();
                if !query.is_empty() {
                    self.matches.extend(
                        self.choices
                            .iter()
                            .copied()
                            .filter(|item| item.to_lowercase().starts_with(&query)),
                    );
                }
                return;
            }
            Next | Previous => {
                // The typed query is the extra stop between the last suggestion and the first.
                let count = self.matches.len();
                let current = self.preview.unwrap_or(count);
                let step = if matches!(message, Next) { 1 } else { count };
                let next = (current + step) % (count + 1);
                self.preview = (next < count).then_some(next);
            }
            Focus(true) => return,
            Focus(false) => {
                if let Some(i) = self.preview.take() {
                    self.query = self.matches[i].into();
                }
                self.matches.clear();
                return;
            }
            Finish(item) => {
                if let Some(item) = item {
                    self.query = item.into();
                }
                self.matches.clear();
                self.preview = None;
            }
        }
        let end = self.text().len();
        cx.select_text(&self.field, end..end);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        use SuggestionMessage::*;
        let mut field = text_field(self.text().to_string())
            .name(self.name)
            .focus_handle(&self.field)
            .on_change(cx.callback(Edit));
        let open = !self.matches.is_empty();
        if open {
            let choice = self.preview.map(|i| self.matches[i]);
            field = field
                .on_key(VirtualKey::Down, cx.message(Next))
                .on_key(VirtualKey::Up, cx.message(Previous))
                .on_key(VirtualKey::Enter, cx.message(Finish(choice)));
        }
        let items = self.matches.iter().enumerate().map(|(i, &item)| {
            let selected = self.preview == Some(i);
            let row = subtle(
                row()
                    .padding_xy(Metric::ControlPaddingX, Metric::ControlPaddingY)
                    .min_height(Metric::ControlHeight)
                    .align(Align::Center),
            )
            .child(label(item))
            .focusable(false)
            .role(Role::ListItem)
            .selected(selected)
            .position_in_set(i, self.matches.len())
            .on_click(cx.message(Finish(Some(item))));
            if selected {
                row.style(Style::new().fill(Color::SubtleFillPressed))
            } else {
                row
            }
        });
        let list = surface(
            column()
                .width(Length::Fill(1.0))
                .role(Role::List)
                .name(self.name)
                .padding(4.0)
                .children(items),
        );
        column()
            .spacing(4.0)
            .child(label(self.name))
            .on_focus(cx.callback(Focus))
            .child(
                popup(field, list)
                    .non_blocking()
                    .open(open, cx.callback(|_| Finish(None))),
            )
            .into()
    }
}
