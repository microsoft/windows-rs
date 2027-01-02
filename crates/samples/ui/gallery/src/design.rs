use super::*;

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
        let session = preview("Session details")
            .child(
                label("")
                    .size(Metric::SubtitleFontSize)
                    .span(span("Designing for touch").semibold())
                    .wrap(),
            )
            .child(
                label("10:30 AM, Main hall")
                    .size(Metric::CaptionFontSize)
                    .color(Color::TextSecondary),
            )
            .child(
                label("Choose sizes and spacing that work for both fingers and a mouse.").wrap(),
            );
        cards([scale, session])
    }

    pub fn colors(&self, cx: &ViewContext<Self>) -> Element {
        let palette = card("Gallery theme")
            .child(self.appearance(cx))
            .child(self.palettes(cx));
        let samples = [
            (
                "Accent",
                "Text on accent",
                Color::Accent,
                Color::TextOnAccent,
            ),
            ("Background", "Body text", Color::Background, Color::Text),
            (
                "Surface",
                "Secondary text",
                Color::Surface,
                Color::TextSecondary,
            ),
            ("Success", "Saved", Color::SuccessBackground, Color::Success),
            (
                "Caution",
                "Low disk space",
                Color::CautionBackground,
                Color::Caution,
            ),
            (
                "Critical",
                "Cannot connect",
                Color::CriticalBackground,
                Color::Critical,
            ),
        ];
        let pairs =
            preview("Fill and foreground").children(samples.map(|(name, example, fill, text)| {
                row()
                    .spacing(12.0)
                    .align(Align::Center)
                    .child(
                        row()
                            .role(Role::Text)
                            .name(format!("{name} swatch: {example}"))
                            .width(Length::Fixed(160.0))
                            .height(Length::Fixed(36.0))
                            .align(Align::Center)
                            .justify(Align::Center)
                            .corner_radius(Metric::CornerRadius)
                            .style(Style::new().fill(fill).stroke(Color::ControlStroke))
                            .child(label(example).color(text)),
                    )
                    .child(label(name))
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
        let gap = |spacing: Metric| {
            let sample = row().spacing(spacing).children(["A", "B"].map(|name| {
                row()
                    .padding_xy(Metric::ControlPaddingX, Metric::ControlPaddingY)
                    .corner_radius(Metric::CornerRadius)
                    .style(Style::new().fill(Color::Accent))
                    .child(label(name).color(Color::TextOnAccent))
            }));
            measurement(sample, format!("{} DIP gap", metrics.resolve(spacing)))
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
            preview("Fixed and theme spacing")
                .child(gap(Metric::Fixed(4.0)))
                .child(gap(Metric::ControlPaddingX)),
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
            .child(icon(glyph).size(24.0))
            .child(label(name))
            .child(
                label(code)
                    .size(Metric::CaptionFontSize)
                    .color(Color::TextSecondary),
            )
    });
    let catalog = row()
        .roving_axis(Roving::Focus)
        .width(Length::Fill(1.0))
        .child(wrap_panel(8.0).width(Length::Fill(1.0)).children(tiles));
    card("Segoe Fluent Icons").child(catalog).into()
}
