use super::*;

mod charts;
mod performance;
mod processes;
mod properties;

pub use charts::Resource;
pub use processes::COLUMNS;

pub const THEME: Theme = Theme {
    metrics: Metrics {
        font_size: 13.0,
        corner_radius: 6.0,
        ..Metrics::COMPACT
    },
    ..Theme::FLUENT
};

fn panel() -> Stack {
    column().width(Length::Fill(1.0)).corner_radius(12.0).style(
        Style::new()
            .fill(Color::ControlFill)
            .stroke(Color::ControlStroke),
    )
}

fn caption(text: impl Into<String>) -> Label {
    label(text)
        .size(Metric::CaptionFontSize)
        .color(Color::TextSecondary)
}

fn byte_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = "B";
    for next in ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    format!("{value:.1} {unit}")
}

fn column_value(name: &str, value: String) -> Stack {
    column()
        .spacing(3.0)
        .child(caption(name))
        .child(label(value))
}

const COMMAND_SIZE: f32 = 28.0;

fn title_command(name: &str, glyph: char) -> Stack {
    subtle(row())
        .align(Align::Center)
        .justify(Align::Center)
        .width(Length::Fixed(COMMAND_SIZE))
        .height(Length::Fixed(COMMAND_SIZE))
        .name(name)
        .child(icon(glyph).size(16.0))
}

fn page_tabs(app: &Monitor, cx: &ViewContext<Monitor>) -> Stack {
    let tab = |name, performance| {
        let selected = app.performance == performance;
        let tab = if selected {
            row().style(
                Style::new()
                    .fill(Color::ControlFill)
                    .stroke(Color::Adaptive(0, 0, 0, 0, Contrast::Highlight)),
            )
        } else {
            subtle(row())
                .corner_radius(0.0)
                .style(Style::new().foreground(Color::TextSecondary))
                .hover(Style::new().fill(Color::SubtleFillSelected))
        };
        tab.align(Align::Center)
            .padding_xy(14.0, 0.0)
            .height(Length::Fixed(COMMAND_SIZE))
            .role(Role::Tab)
            .selected(selected)
            .on_click(cx.callback(move |()| Message::Performance(performance)))
            .child(label(name))
    };
    row()
        .role(Role::TabList)
        .roving(Roving::Select)
        .spacing(4.0)
        .child(tab("Processes", false))
        .child(tab("Performance", true))
}

fn status(app: &Monitor) -> String {
    if app.unavailable {
        "Unavailable".into()
    } else if let Some(outline) = &app.outline {
        format!("PID {}", outline.target.pid)
    } else if app.stopped.is_some() {
        "Stopped".into()
    } else if app.paused {
        "Paused".into()
    } else {
        match app.mode {
            Mode::Demo => "Demo",
            Mode::Live => "",
        }
        .into()
    }
}

fn search_bar(app: &Monitor, size: Vector2, cx: &ViewContext<Monitor>) -> Element {
    let clear = cx.callback(|()| Message::Search(String::new()));
    let field = text_input(app.model.filter.clone())
        .id("search")
        .name("Search processes")
        .placeholder("Search processes")
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
        .padding_xy(COMMAND_SIZE, 0.0)
        .corner_radius(Metric::CornerRadius)
        .style(Style::new().fill(Color::ControlAltFill))
        .focused(Style::new().stroke(Color::Accent))
        .on_key(VirtualKey::Enter, cx.callback(|()| Message::OpenFirst))
        .on_key(VirtualKey::Escape, clear.clone())
        .on_change(cx.callback(Message::Search));
    let end: Element = if app.model.filter.is_empty() {
        row().padding_xy(8.0, 0.0).child(caption("Ctrl+F")).into()
    } else {
        title_command("Clear search", '\u{E711}')
            .tooltip("Clear search")
            .on_click(clear)
            .into()
    };
    let search = icon('\u{E721}').size(12.0).color(Color::TextSecondary);
    row()
        .align(Align::Center)
        .spacing(8.0)
        .child(caption(status(app)).width(Length::Fill(1.0)))
        .child(
            grid()
                .width(Length::Fixed((size.x * 0.6).clamp(200.0, 360.0)))
                .height(Length::Fixed(COMMAND_SIZE))
                .columns([Length::Fixed(COMMAND_SIZE), Length::Fill(1.0), Length::Auto])
                .rows([Length::Fill(1.0)])
                .align(Align::Center)
                .justify(Align::Center)
                .cell_span(0, 0, 1, 3, field)
                .cell(0, 0, search)
                .cell(0, 2, end),
        )
        .into()
}

pub fn view(app: &Monitor, cx: &ViewContext<Monitor>) -> Element {
    let find = Shortcut::new(VirtualKey::Letter(b'F')).ctrl();
    let search = cx.callback(|()| Message::Find);
    let (action, glyph) = if app.paused {
        ("Resume", '\u{E768}')
    } else {
        ("Pause", '\u{E769}')
    };
    let toolbar = row()
        .on_key(find, search.clone())
        .padding_xy(12.0, 4.0)
        .align(Align::Center)
        .spacing(8.0)
        .child(icon('\u{E9D9}').color(Color::AccentText).size(22.0))
        .child(page_tabs(app, cx))
        .child(
            cx.responsive(search_bar)
                .width(Length::Fill(1.0))
                .height(Length::Fixed(COMMAND_SIZE)),
        )
        .children((app.mode == Mode::Live).then(|| {
            title_command("Find window's process", '\u{E81D}')
                .style(Style::new().foreground(Color::AccentText))
                .tooltip("Drag to a window to select its process. Press Esc to cancel.")
                .cursor(Cursor::Crosshair)
                .on_drag(finder::on_drag(app, cx))
        }))
        .child(
            title_command(action, glyph)
                .tooltip(action)
                .enabled(app.stopped.is_none())
                .on_click(cx.callback(|()| Message::Pause)),
        );
    let main = window(cx.responsive(page).on_key(find, search))
        .key(0u64)
        .on_close(cx.callback(Message::Close))
        .title_bar(toolbar)
        .min_width(800.0)
        .min_height(420.0);
    windows(
        std::iter::once(main).chain(app.properties.iter().map(|p| properties::view(p, app, cx))),
    )
}

fn page(app: &Monitor, size: Vector2, cx: &ViewContext<Monitor>) -> Element {
    // Share extra height between the table and the surrounding whitespace up to 540 DIPs.
    let inset = (8.0 + (size.y - 420.0) / 10.0).clamp(8.0, 20.0);
    let mut page = column().padding(inset).spacing(inset.min(16.0));
    if app.performance {
        page = page.child(performance::view(app, cx));
    } else {
        let (cards, body) = processes::view(app, cx, inset);
        page = page.child(cards).child(body);
    }
    if let Some(status) = &app.stopped {
        page = page.child(label(status.clone()).wrap());
    }
    page.into()
}
