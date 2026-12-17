use super::*;

/// A button that shows the selected item of a list and opens the list to change it. Created with
/// [`combo_box`].
pub struct ComboBox {
    frame: Frame,
    items: Vec<String>,
    selected: Option<usize>,
    placeholder: String,
    on_select: Option<Callback<usize>>,
}

/// Creates a combo box showing the item at `selected`.
pub fn combo_box<T: Into<String>>(
    items: impl IntoIterator<Item = T>,
    selected: Option<usize>,
) -> ComboBox {
    ComboBox {
        frame: Frame::default(),
        items: items.into_iter().map(Into::into).collect(),
        selected,
        placeholder: String::new(),
        on_select: None,
    }
}

impl Framed for ComboBox {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl ComboBox {
    /// Sets the handler invoked with the index of an item chosen from the list, including the
    /// selected item.
    pub fn on_select(mut self, callback: Callback<usize>) -> Self {
        self.on_select = Some(callback);
        self
    }

    /// Sets the text shown when no item is selected.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = text.into();
        self
    }
}

impl From<ComboBox> for Element {
    fn from(value: ComboBox) -> Self {
        let text = value
            .selected
            .and_then(|index| value.items.get(index).cloned());
        // Like a text field, the combo box is named by its placeholder unless it is given a name.
        let name = (!value.placeholder.is_empty()).then(|| value.placeholder.clone());
        let shown = match &text {
            Some(text) => label(text.clone()),
            None => label(value.placeholder).color(Color::TextSecondary),
        };
        let button = raised(row().spacing(8.0))
            .min_width(120.0)
            .child(shown.width(Length::Fill(1.0)))
            .child(icon(CHEVRON_DOWN_GLYPH).size(12.0));
        let button = pressable(button, None);

        let (items, selected, on_select) = (value.items, value.selected, value.on_select);
        // Built only while open, so a long list costs nothing while the combo box is closed.
        let list = move || options(items, selected, on_select);
        let mut popup = popup_with(button, list)
            .role(Role::ComboBox)
            .value(text.unwrap_or_default());
        if let Some(name) = name {
            popup = popup.name(name);
        }
        value.frame.apply(popup)
    }
}

/// The open list of a combo box.
fn options(
    items: Vec<String>,
    selected: Option<usize>,
    on_select: Option<Callback<usize>>,
) -> Element {
    let items = items.into_iter().enumerate().map(|(index, text)| {
        let selected = selected == Some(index);
        let item = row()
            .spacing(8.0)
            .padding_xy(0.0, Metric::ControlPaddingY)
            .align(Align::Center)
            .min_height(Metric::ControlHeight)
            .corner_radius(Metric::CornerRadius)
            .style(Style::new().foreground(Color::Text))
            .hover(Style::new().fill(Color::SubtleFillHover))
            .pressed(
                Style::new()
                    .fill(Color::SubtleFillPressed)
                    .foreground(Color::TextSecondary),
            )
            .child(pill(selected))
            .child(label(text));
        let item = if selected {
            item.style(
                Style::new()
                    .fill(Color::SubtleFillPressed)
                    .foreground(Color::Text),
            )
        } else {
            item
        };
        let on_select = on_select.clone();
        item.role(Role::ListItem(selected))
            .on_click(Callback::new(move |()| {
                if let Some(callback) = &on_select {
                    callback.call(index);
                }
            }))
    });
    column()
        .width(Length::Fill(1.0))
        .corner_radius(Metric::OverlayCornerRadius)
        .style(
            Style::new()
                .fill(Color::Surface)
                .stroke(Color::SurfaceStroke),
        )
        // The padding is inside the scroll view, so it does not clip the items' focus rings.
        .child(
            scroll_view(column().padding(4.0).spacing(2.0).children(items))
                .height(Length::Fill(1.0)),
        )
        .into()
}

/// The accent mark beside a selected item, or the same space for others.
fn pill(selected: bool) -> Stack {
    let pill = row()
        .width(Length::Fixed(3.0))
        .height(Length::Fixed(16.0))
        .corner_radius(1.5);
    if selected {
        pill.style(Style::new().fill(Color::Accent))
    } else {
        pill
    }
}
