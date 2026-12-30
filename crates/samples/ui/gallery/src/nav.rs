use super::*;

/// A list of the pages under their headings. It is one Tab stop: Up and Down move focus, and
/// Space, Enter, or a click shows a page.
pub fn nav_list(page: Page, on_select: Callback<Page>) -> ScrollView {
    let mut list = column()
        .padding_xy(8.0, 12.0)
        .spacing(2.0)
        .roving_axis(Roving::Focus)
        .role(Role::List)
        .name("Pages");
    for (heading, pages) in SECTIONS {
        let heading = label(heading)
            .size(Metric::CaptionFontSize)
            .color(Color::TextSecondary);
        list = list
            .child(row().padding_xy(12.0, 8.0).child(heading))
            .children(pages.iter().map(|&item| {
                let on_select = on_select.clone();
                nav_item(item.title(), item == page)
                    .on_click(Callback::new(move |()| on_select.call(item)))
            }));
    }
    scroll_view(list)
        .width(Length::Fixed(200.0))
        .height(Length::Fill(1.0))
}

fn nav_item(text: &str, selected: bool) -> Stack {
    let pill = row()
        .width(Length::Fixed(3.0))
        .height(Length::Fixed(16.0))
        .corner_radius(1.5);
    let item = subtle(row())
        .min_height(Metric::ControlHeight)
        .spacing(9.0)
        .align(Align::Center)
        .role(Role::ListItem)
        .name(text)
        .selected(selected);
    if selected {
        item.style(
            Style::new()
                .fill(Color::SubtleFillSelected)
                .foreground(Color::Text),
        )
        .hover(Style::new().fill(Color::SubtleFillSelectedHover))
        .child(pill.style(Style::new().fill(Color::Accent)))
        .child(label(text))
    } else {
        item.child(pill).child(label(text))
    }
}
