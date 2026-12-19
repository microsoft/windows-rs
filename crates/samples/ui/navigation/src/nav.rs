use windows_ui::*;

/// A vertical navigation pane, as in WinUI's `NavigationView`: one item selected, shown by an
/// accent pill and a fill. The items are one Tab stop; the arrow keys move focus among them, and
/// Space, Enter, or a click selects one.
pub fn nav_pane<'a>(
    items: impl IntoIterator<Item = (char, &'a str)>,
    selected: usize,
    on_select: Callback<usize>,
) -> Stack {
    let items = items.into_iter().enumerate().map(|(index, (glyph, text))| {
        let selected = index == selected;
        let pill = row()
            .width(Length::Fixed(3.0))
            .height(Length::Fixed(16.0))
            .corner_radius(1.5);
        let pill = if selected {
            pill.style(Style::new().fill(Color::Accent))
        } else {
            pill
        };
        let rest = Style::new().foreground(Color::Text);
        let (rest, hover) = if selected {
            (
                rest.fill(Color::SubtleFillSelected),
                Color::SubtleFillSelectedHover,
            )
        } else {
            (rest, Color::SubtleFillHover)
        };
        let on_select = on_select.clone();
        row()
            .height(Length::Fixed(36.0))
            .spacing(12.0)
            .align(Align::Center)
            .corner_radius(Metric::CornerRadius)
            .selected(selected)
            .style(rest)
            .hover(Style::new().fill(hover))
            .pressed(
                Style::new()
                    .fill(Color::SubtleFillPressed)
                    .foreground(Color::TextSecondary),
            )
            .name(text)
            .role(Role::ListItem)
            .selected(selected)
            .on_click(Callback::new(move |()| on_select.call(index)))
            .child(pill)
            .child(icon(glyph))
            .child(label(text))
    });
    column()
        .spacing(4.0)
        .padding(4.0)
        .roving(Roving::Focus)
        .role(Role::List)
        .name("Navigation")
        .children(items)
}
