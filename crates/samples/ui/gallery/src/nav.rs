use super::*;

pub fn home(cx: &ViewContext<Gallery>) -> Element {
    let featured = [
        (Page::Inbox, '\u{E715}'),
        (Page::Theme, '\u{E790}'),
        (Page::Grid, '\u{E80A}'),
        (Page::DatePicker, '\u{E787}'),
    ];
    let links = featured.map(|(page, glyph)| {
        subtle(row())
            .name(format!("Explore {}", page.title()))
            .padding(16.0)
            .spacing(16.0)
            .align(Align::Center)
            .corner_radius(Metric::OverlayCornerRadius)
            .style(
                Style::new()
                    .fill(Color::ControlFill)
                    .stroke(Color::ControlStroke),
            )
            .child(icon(glyph).size(24.0).color(Color::AccentText))
            .child(
                column()
                    .width(Length::Fill(1.0))
                    .spacing(4.0)
                    .child(label("").span(span(page.title()).semibold()))
                    .child(label(page.about()).color(Color::TextSecondary).wrap()),
            )
            .child(icon('\u{E76C}').size(12.0))
            .on_click(cx.callback(move |()| Message::Navigate(page)))
    });
    column().spacing(12.0).children(links).into()
}

/// The page list is one Tab stop. Arrow keys move focus without leaving the current example.
pub fn navigation(gallery: &Gallery, cx: &ViewContext<Gallery>) -> Stack {
    let filter = gallery.filter.text.trim().to_lowercase();
    let mut search = row()
        .padding(8.0)
        .child(cx.view(gallery, |g| &g.filter, Message::Filter));
    let link = |page: Page| {
        nav_item(page.title(), page == gallery.page)
            .key(page as usize)
            .id(page.title())
            .on_click(cx.callback(move |()| Message::Navigate(page)))
    };
    let mut list = column()
        .padding_xy(8.0, 4.0)
        .spacing(2.0)
        .roving_axis(Roving::Focus)
        .role(Role::List)
        .name("Pages");
    if filter.is_empty() {
        list = list.child(link(Page::Home));
        for (index, &(heading, pages)) in SECTIONS.iter().enumerate() {
            let expanded = gallery.section == Some(index);
            let group = subtle(row())
                .name(heading)
                .expanded(expanded)
                .min_height(Metric::ControlHeight)
                .padding_xy(8.0, 0.0)
                .align(Align::Center)
                .child(
                    label("")
                        .span(span(heading).semibold())
                        .width(Length::Fill(1.0)),
                )
                .child(icon(if expanded { '\u{E70D}' } else { '\u{E76C}' }).size(10.0))
                .on_click(cx.callback(move |()| Message::ToggleSection(index)));
            list = list.child(group);
            if expanded {
                list = list.children(pages.iter().copied().map(link));
            }
        }
    } else {
        let mut matches = Vec::new();
        for &(_, pages) in SECTIONS {
            for &page in pages {
                let (title, topics) = page.entry();
                let title = title.to_lowercase();
                if title.starts_with(&filter) {
                    matches.push((0, page));
                } else if title.contains(&filter) {
                    matches.push((1, page));
                } else if topics.contains(&filter) {
                    matches.push((2, page));
                }
            }
        }
        matches.sort_by_key(|&(rank, _)| rank);
        let mut matches = matches.into_iter().map(|(_, page)| page);
        if let Some(first) = matches.next() {
            search = search.on_key(
                VirtualKey::Enter,
                cx.callback(move |()| Message::Navigate(first)),
            );
            list = list
                .child(link(first).focus_handle(&gallery.first_result))
                .children(matches.map(link));
        } else {
            list = list.child(label("No matching examples").color(Color::TextSecondary));
        }
    }
    column()
        .width(Length::Fixed(200.0))
        .height(Length::Fill(1.0))
        .child(search)
        .child(scroll_view(list).height(Length::Fill(1.0)))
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
