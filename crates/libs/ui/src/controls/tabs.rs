use super::*;

/// A row of tabs, one of them selected. The tabs are a single Tab stop, and the arrow keys move
/// the selection. Created with [`tabs`].
pub struct Tabs {
    frame: Frame,
    items: Vec<String>,
    selected: usize,
    on_select: Option<Callback<usize>>,
}

/// Creates a row of tabs with the tab at `selected` selected.
pub fn tabs<T: Into<String>>(items: impl IntoIterator<Item = T>, selected: usize) -> Tabs {
    Tabs {
        frame: Frame::default(),
        items: items.into_iter().map(Into::into).collect(),
        selected,
        on_select: None,
    }
}

impl Framed for Tabs {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Tabs {
    /// Sets the handler invoked with the index of a tab when it is clicked, activated with Space
    /// or Enter, or reached with the arrow keys.
    pub fn on_select(mut self, callback: Callback<usize>) -> Self {
        self.on_select = Some(callback);
        self
    }
}

impl From<Tabs> for Element {
    fn from(value: Tabs) -> Self {
        let tabs = value.items.into_iter().enumerate().map(|(index, text)| {
            let selected = index == value.selected;
            let on_click = value
                .on_select
                .clone()
                .map(|callback| Callback::new(move |()| callback.call(index)));
            let foreground = if selected {
                Color::Text
            } else {
                Color::TextSecondary
            };
            let underline = row()
                .width(Length::Fixed(16.0))
                .height(Length::Fixed(3.0))
                .corner_radius(1.5);
            let underline = if selected {
                underline.style(Style::new().fill(Color::Accent))
            } else {
                underline
            };
            let tab = column()
                .padding_xy(12.0, 6.0)
                .spacing(3.0)
                .align(Align::Center)
                .corner_radius(Metric::CornerRadius)
                .selected(selected)
                .style(Style::new().foreground(foreground))
                .hover(
                    Style::new()
                        .fill(Color::SubtleFillHover)
                        .foreground(Color::Text),
                )
                .pressed(
                    Style::new()
                        .fill(Color::SubtleFillPressed)
                        .foreground(Color::TextSecondary),
                )
                .disabled(Style::new().foreground(Color::TextDisabled))
                .child(label(text))
                .child(underline);
            pressable(tab, on_click).role(Role::Tab(selected))
        });
        let stack = row()
            .spacing(4.0)
            .align(Align::Start)
            .roving(Roving::Select)
            .role(Role::TabList)
            .children(tabs);
        value.frame.apply(stack)
    }
}
