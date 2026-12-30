use windows_ui::*;

/// A text field with a search icon, and a button that clears it once it has text. Escape clears
/// it too.
pub struct SearchBox {
    pub text: String,
    placeholder: String,
    field: FocusHandle,
}

#[derive(Clone)]
pub enum SearchBoxMessage {
    Change(String),
    Clear,
}

impl SearchBox {
    pub fn new(placeholder: impl Into<String>) -> Self {
        Self {
            text: String::new(),
            placeholder: placeholder.into(),
            field: FocusHandle::new(),
        }
    }
}

impl Component for SearchBox {
    type Message = SearchBoxMessage;

    fn update(&mut self, message: SearchBoxMessage, cx: &mut Context<Self>) {
        match message {
            SearchBoxMessage::Change(text) => self.text = text,
            SearchBoxMessage::Clear => {
                // An edit rather than a new value, so Ctrl+Z brings the text back.
                let all = std::iter::once(0..self.text.len());
                cx.replace_text(&self.field, all, "");
                cx.focus(&self.field);
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let field = text_field(self.text.as_str())
            .name(self.placeholder.as_str())
            .placeholder(self.placeholder.as_str())
            .focus_handle(&self.field)
            .width(Length::Fill(1.0))
            .padding_xy(32.0, Metric::FieldPaddingY)
            .on_key(VirtualKey::Escape, cx.message(SearchBoxMessage::Clear))
            .on_change(cx.callback(SearchBoxMessage::Change));
        let search = icon('\u{E721}').size(12.0).color(Color::TextSecondary);
        let content = grid()
            .width(Length::Fill(1.0))
            .columns([Length::Fixed(32.0), Length::Fill(1.0), Length::Fixed(32.0)])
            .align(Align::Center)
            .justify(Align::Center)
            .cell_span(0, 0, 1, 3, field)
            .cell(0, 0, search);
        if self.text.is_empty() {
            return content.into();
        }
        let clear = icon_button(icon('\u{E711}').size(12.0), "Clear")
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(24.0))
            .focusable(false)
            .on_click(cx.message(SearchBoxMessage::Clear));
        content.cell(0, 2, clear).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_ui::testing::*;

    #[test]
    fn clearing_keeps_focus_and_can_be_undone() {
        let mut ui = Harness::new(SearchBox::new("Find"));
        let field = || Query::role(Role::Edit);
        let clear = || Query::name("Clear");
        assert!(ui.try_find(clear()).is_none());
        ui.click(field());
        ui.type_text("basil");
        ui.click(clear());
        assert_eq!(ui.component().text, "");
        assert!(ui.try_find(clear()).is_none());
        assert!(ui.find(field()).is_focused());
        ui.key(Shortcut::new(VirtualKey::Letter(b'Z')).ctrl());
        assert_eq!(ui.component().text, "basil");
        ui.key(VirtualKey::Escape);
        assert_eq!(ui.component().text, "");
    }
}
