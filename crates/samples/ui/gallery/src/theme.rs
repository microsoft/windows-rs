use super::*;

pub struct ThemePage {
    pub current: Theme,
    palette: usize,
    output: usize,
    volume: f64,
    muted: bool,
}

impl Default for ThemePage {
    fn default() -> Self {
        Self {
            current: Theme::FLUENT,
            palette: 0,
            output: 0,
            volume: 60.0,
            muted: false,
        }
    }
}

#[derive(Clone)]
pub enum ThemeMessage {
    Appearance(Appearance),
    Palette(usize),
    Compact(bool),
    Reset,
    Output(usize),
    Volume(f64),
    Mute(bool),
}

impl Component for ThemePage {
    type Message = ThemeMessage;

    fn update(&mut self, message: ThemeMessage, cx: &Context<Self>) {
        match message {
            ThemeMessage::Appearance(mode) => self.current.appearance = mode,
            ThemeMessage::Palette(index) => {
                self.palette = index;
                let (_, light, dark) = &PALETTES[index];
                self.current.light = light.clone();
                self.current.dark = dark.clone();
            }
            ThemeMessage::Compact(compact) => {
                self.current.metrics = if compact { COMPACT } else { Metrics::STANDARD };
            }
            ThemeMessage::Reset => {
                self.current = Theme::FLUENT;
                self.palette = 0;
                cx.focus("appearance");
            }
            ThemeMessage::Output(index) => self.output = index,
            ThemeMessage::Volume(volume) => self.volume = volume,
            ThemeMessage::Mute(muted) => self.muted = muted,
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let appearance = card("Appearance").child(self.appearance(cx).id("appearance"));
        let style = card("Palette and density")
            .child(self.palettes(cx))
            .child(self.compact(cx))
            .child(
                button("Reset theme")
                    .accent()
                    .enabled(self.current != Theme::FLUENT)
                    .on_click(cx.message(ThemeMessage::Reset)),
            );
        let preview = card("Sound preview")
            .child(
                combo_box(["Speakers", "Headphones", "Monitor"], Some(self.output))
                    .name("Output device")
                    .width(Length::Fixed(240.0))
                    .on_select(cx.callback(ThemeMessage::Output)),
            )
            .child(
                row()
                    .align(Align::Center)
                    .spacing(12.0)
                    .child(
                        slider(self.volume, 0.0..=100.0)
                            .name("Volume")
                            .width(Length::Fixed(240.0))
                            .enabled(!self.muted)
                            .on_change(cx.callback(ThemeMessage::Volume)),
                    )
                    .child(label(format!("{:.0}%", self.volume))),
            )
            .child(check_box(self.muted, "Mute").on_change(cx.callback(ThemeMessage::Mute)));
        cards([appearance, style, preview])
    }
}

impl ThemePage {
    pub fn appearance(&self, cx: &ViewContext<Self>) -> Stack {
        let modes = [
            ("Same as Windows", Appearance::System),
            ("Light", Appearance::Light),
            ("Dark", Appearance::Dark),
        ]
        .map(|(name, mode)| {
            radio_button(self.current.appearance == mode, name)
                .on_select(cx.message(ThemeMessage::Appearance(mode)))
        });
        row().spacing(16.0).roving(Roving::Select).children(modes)
    }

    pub fn palettes(&self, cx: &ViewContext<Self>) -> Element {
        let names = PALETTES.iter().map(|(name, ..)| *name);
        tabs(names, self.palette)
            .on_select(cx.callback(ThemeMessage::Palette))
            .into()
    }

    pub fn compact(&self, cx: &ViewContext<Self>) -> ToggleSwitch {
        toggle_switch(self.current.metrics == COMPACT, "Compact")
            .on_change(cx.callback(ThemeMessage::Compact))
    }
}

const COMPACT: Metrics = Metrics {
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
};

const PALETTES: [(&str, Palette, Palette); 3] = [
    ("Fluent", Palette::LIGHT, Palette::DARK),
    (
        "Teal",
        tinted(
            Palette::LIGHT,
            Rgba::from_rgb8(0x00, 0x73, 0x73),
            Rgba::from_rgb8(0x13, 0x46, 0x46),
        ),
        tinted(
            Palette::DARK,
            Rgba::from_rgb8(0x4D, 0xD0, 0xD0),
            Rgba::from_rgb8(0xBD, 0xEF, 0xEF),
        ),
    ),
    (
        "Rose",
        tinted(
            Palette::LIGHT,
            Rgba::from_rgb8(0xA1, 0x41, 0x35),
            Rgba::from_rgb8(0x63, 0x29, 0x21),
        ),
        tinted(
            Palette::DARK,
            Rgba::from_rgb8(0xD9, 0x8B, 0x7C),
            Rgba::from_rgb8(0xF0, 0xC6, 0xAC),
        ),
    ),
];

const fn tinted(base: Palette, accent: Rgba, text: Rgba) -> Palette {
    let hover = Rgba { a: 0.9, ..accent };
    let pressed = Rgba { a: 0.8, ..accent };
    Palette {
        text,
        text_hover: text,
        accent,
        accent_hover: hover,
        accent_pressed: pressed,
        accent_text: accent,
        accent_text_hover: hover,
        accent_text_pressed: pressed,
        ..base
    }
}
