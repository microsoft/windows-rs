use super::*;

pub fn theme_page(gallery: &Gallery, cx: &ViewContext<Gallery>) -> Element {
    let modes = [
        ("Same as Windows", Appearance::System),
        ("Light", Appearance::Light),
        ("Dark", Appearance::Dark),
    ]
    .map(|(name, appearance)| {
        radio_button(gallery.theme.appearance == appearance, name)
            .on_select(cx.callback(move |()| Message::Appearance(appearance)))
    });
    let mode =
        card("Light and dark").child(row().spacing(16.0).roving(Roving::Select).children(modes));
    let brand = card("Brand and density")
        .child(
            toggle_switch(gallery.dense, "Dense branded style")
                .on_change(cx.callback(Message::Dense)),
        )
        .child(
            row()
                .spacing(8.0)
                .child(button("Accent").accent())
                .child(button("Standard"))
                .child(button("Disabled").enabled(false)),
        );
    cards([mode, brand])
}

/// A dense style in another brand: compact controls, smaller text, square corners, and a teal
/// accent in both modes.
pub fn dense_theme() -> Theme {
    let teal = |palette: Palette, text: Rgba| Palette {
        accent: Rgba::from_rgb8(0x00, 0x80, 0x80),
        accent_hover: Rgba::from_rgb8(0x00, 0x73, 0x73),
        accent_pressed: Rgba::from_rgb8(0x00, 0x66, 0x66),
        accent_text: text,
        accent_text_hover: text,
        accent_text_pressed: text,
        text_on_accent: Rgba::from_rgb8(0xFF, 0xFF, 0xFF),
        ..palette
    };
    Theme {
        light: teal(Palette::LIGHT, Rgba::from_rgb8(0x00, 0x66, 0x66)),
        dark: teal(Palette::DARK, Rgba::from_rgb8(0x4D, 0xD0, 0xD0)),
        metrics: Metrics {
            font_size: 12.0,
            caption_font_size: 11.0,
            body_large_font_size: 14.0,
            subtitle_font_size: 16.0,
            title_font_size: 20.0,
            corner_radius: 0.0,
            overlay_corner_radius: 2.0,
            control_padding_x: 8.0,
            field_padding_x: 6.0,
            ..Metrics::COMPACT
        },
        ..Theme::FLUENT
    }
}
