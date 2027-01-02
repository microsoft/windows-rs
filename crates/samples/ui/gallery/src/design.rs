use super::*;

fn preview(title: &str) -> Stack {
    card(title).focusable(true).role(Role::Group).name(title)
}

fn measurement(sample: impl Into<Element>, value: String) -> Stack {
    row()
        .align(Align::Center)
        .child(row().width(Length::Fixed(144.0)).child(sample))
        .child(label(value).color(Color::TextSecondary).wrap())
}

impl ThemePage {
    pub fn typography(&self, cx: &ViewContext<Self>) -> Element {
        let metrics = &self.current.metrics;
        let sizes = [
            ("Title", Metric::TitleFontSize),
            ("Subtitle", Metric::SubtitleFontSize),
            ("Body large", Metric::BodyLargeFontSize),
            ("Body", Metric::Fixed(metrics.font_size)),
            ("Caption", Metric::CaptionFontSize),
        ];
        let scale = card("Type scale")
            .child(self.compact(cx))
            .children(sizes.map(|(name, size)| {
                measurement(
                    label(name).size(size),
                    format!("{} DIP", metrics.resolve(size)),
                )
            }));
        let article = preview("Text hierarchy")
            .child(
                label("")
                    .size(Metric::SubtitleFontSize)
                    .span(span("A walk along the coast").semibold())
                    .wrap(),
            )
            .child(
                label("Saturday, 9:00 AM")
                    .size(Metric::CaptionFontSize)
                    .color(Color::TextSecondary),
            )
            .child(
                label("Meet at the lighthouse for a guided walk. Bring ")
                    .span(span("water and a rain jacket").semibold())
                    .span(".")
                    .wrap(),
            );
        cards([scale, article])
    }

    pub fn colors(&self, cx: &ViewContext<Self>) -> Element {
        let palette = card("Gallery theme")
            .child(self.appearance(cx))
            .child(self.palettes(cx));
        let samples = [
            ("Accent", Color::Accent, Color::TextOnAccent),
            ("Background", Color::Background, Color::Text),
            ("Surface", Color::Surface, Color::TextSecondary),
            ("Success", Color::SuccessBackground, Color::Success),
            ("Caution", Color::CautionBackground, Color::Caution),
            ("Critical", Color::CriticalBackground, Color::Critical),
        ];
        let pairs = preview("Fill and foreground").children(samples.map(|(name, fill, text)| {
            row()
                .spacing(12.0)
                .align(Align::Center)
                .child(
                    row()
                        .role(Role::Text)
                        .name(format!("{name} swatch"))
                        .width(Length::Fixed(64.0))
                        .height(Length::Fixed(36.0))
                        .align(Align::Center)
                        .justify(Align::Center)
                        .corner_radius(Metric::CornerRadius)
                        .style(Style::new().fill(fill).stroke(Color::ControlStroke))
                        .child(label("Aa").color(text).size(Metric::BodyLargeFontSize)),
                )
                .child(label(format!("{fill:?} / {text:?}")).wrap())
        }));
        cards([palette, pairs])
    }

    pub fn spacing(&self, cx: &ViewContext<Self>) -> Element {
        let metrics = &self.current.metrics;
        let padding = |name: &str, x: Metric, y: Metric| {
            let sample = row()
                .padding_xy(x, y)
                .role(Role::Text)
                .name(name)
                .style(
                    Style::new()
                        .fill(Color::SubtleFillSelected)
                        .stroke(Color::Accent),
                )
                .child(label(name));
            measurement(
                sample,
                format!("{} x {} DIP", metrics.resolve(x), metrics.resolve(y)),
            )
        };
        let corners = |name: &str, radius: Metric| {
            let sample = row()
                .width(Length::Fixed(96.0))
                .height(Length::Fixed(metrics.control_height))
                .corner_radius(radius)
                .style(Style::new().fill(Color::Accent))
                .align(Align::Center)
                .justify(Align::Center)
                .child(label(name).color(Color::TextOnAccent));
            measurement(
                sample,
                format!(
                    "{} DIP tall, {} DIP radius",
                    metrics.control_height,
                    metrics.resolve(radius)
                ),
            )
        };
        cards([
            card("Horizontal and vertical padding")
                .child(self.compact(cx))
                .child(padding(
                    "Control padding",
                    Metric::ControlPaddingX,
                    Metric::ControlPaddingY,
                ))
                .child(padding(
                    "Field padding",
                    Metric::FieldPaddingX,
                    Metric::FieldPaddingY,
                )),
            preview("Height and corners")
                .child(corners("Control", Metric::CornerRadius))
                .child(corners("Overlay", Metric::OverlayCornerRadius)),
        ])
    }
}

pub fn icons() -> Element {
    let symbols = [
        ("Home", '\u{E80F}'),
        ("Settings", '\u{E713}'),
        ("Search", '\u{E721}'),
        ("Mail", '\u{E715}'),
        ("Camera", '\u{E722}'),
        ("Edit", '\u{E70F}'),
        ("Favorite", '\u{E734}'),
        ("Flag", '\u{E7C1}'),
        ("World", '\u{E909}'),
        ("Help", '\u{E897}'),
        ("More", '\u{E712}'),
        ("People", '\u{E716}'),
    ];
    let tiles = symbols.map(|(name, glyph)| {
        let code = format!("U+{:04X}", glyph as u32);
        column()
            .focusable(true)
            .role(Role::Group)
            .name(format!("{name} {code}"))
            .width(Length::Fixed(96.0))
            .align(Align::Center)
            .spacing(4.0)
            .padding(8.0)
            .child(icon(glyph).size(24.0).name(format!("{name} icon")))
            .child(label(name))
            .child(
                label(code)
                    .size(Metric::CaptionFontSize)
                    .color(Color::TextSecondary),
            )
    });
    card("Segoe Fluent Icons")
        .roving(Roving::Focus)
        .child(wrap_panel(8.0).width(Length::Fill(1.0)).children(tiles))
        .into()
}
