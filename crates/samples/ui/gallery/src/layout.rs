use super::*;

pub fn layout_page(width: f64, cx: &ViewContext<Gallery>, example: Stack) -> Element {
    let slider = row()
        .spacing(16.0)
        .align(Align::Center)
        .child(label(format!("Maximum width: {width}")))
        .child(
            slider(width, 288.0..=640.0)
                .step(8.0)
                .width(Length::Fill(1.0))
                .name("Maximum width")
                .on_change(cx.callback(Message::PreviewWidth)),
        );
    column().spacing(12.0).child(slider).child(example).into()
}

pub fn grid_example(width: f32) -> Stack {
    let tracks = grid()
        .width(Length::Fill(1.0))
        .max_width(width)
        .spacing(8.0)
        .columns([
            Length::Fixed(72.0),
            Length::Auto,
            Length::Fill(1.0),
            Length::Fill(2.0),
        ])
        .cell(0, 0, tile("72"))
        .cell(0, 1, tile("Auto"))
        .cell(0, 2, tile("1x"))
        .cell(0, 3, tile("2x"))
        .cell_span(1, 0, 1, 2, tile("Fixed + auto"))
        .cell_span(1, 2, 1, 2, tile("Shared space"));

    card("Column widths").child(tracks)
}

pub fn panes_example(width: f32, cx: &ViewContext<Gallery>) -> Stack {
    let panes = cx
        .responsive(|_, size, _| {
            let layout = if size.x >= 440.0 { row() } else { column() };
            layout
                .spacing(8.0)
                .children(["Inbox", "Reading pane"].map(|name| {
                    tile(name)
                        .width(Length::Fill(1.0))
                        .height(Length::Fill(1.0))
                }))
                .into()
        })
        .max_width(width)
        .height(Length::Fixed(80.0));

    card("Mail").child(panes)
}

pub fn wrap_example(width: f32) -> Stack {
    let days = wrap_panel(8.0)
        .width(Length::Fill(1.0))
        .max_width(width)
        .children(
            [
                "Monday",
                "Tuesday",
                "Wednesday",
                "Thursday",
                "Friday",
                "Saturday",
                "Sunday",
            ]
            .map(tile),
        );

    card("Days of the week").child(days)
}

fn tile(name: &str) -> Stack {
    row()
        .padding_xy(10.0, 6.0)
        .align(Align::Center)
        .justify(Align::Center)
        .corner_radius(Metric::CornerRadius)
        .style(
            Style::new()
                .fill(Color::SubtleFillSelected)
                .stroke(Color::Accent),
        )
        .child(label(name))
}
