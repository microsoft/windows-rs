use super::*;
use theme::SystemColors;

struct Themed {
    theme: Theme,
}

impl Component for Themed {
    type Message = Theme;

    fn update(&mut self, theme: Theme, _: &mut Context<Self>) {
        self.theme = theme;
    }

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(button("OK").id("button"))
            .child(label("Text").id("label"))
            .child(
                button("OK")
                    .accent()
                    .id("accent")
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0)),
            )
            .child(
                row()
                    .style(Style::new().fill(Color::Accent))
                    .id("reference")
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0)),
            )
            .into()
    }
}

fn themed(theme: Theme) -> Ui<Themed> {
    let mut ui = new_ui(Themed { theme });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
}

fn bounds(ui: &Ui<Themed>, tag: &str) -> Rect {
    let mut found = None;
    ui.root(MAIN).visit(&mut |node| {
        if node.tag == Some(tag) {
            found = Some(node.bounds);
        }
    });
    found.unwrap()
}

fn height(ui: &Ui<Themed>, tag: &str) -> f32 {
    bounds(ui, tag).height()
}

/// Presents a frame and returns the color at the center of the tagged node, left of any text.
fn color(ui: &mut Ui<Themed>, tag: &str) -> [u8; 3] {
    let bounds = bounds(ui, tag);
    let point = (
        bounds.left as u32 + 8,
        ((bounds.top + bounds.bottom) / 2.0) as u32,
    );
    colors(ui, [point])[0]
}

const RED: Rgba = Rgba::from_rgb8(200, 0, 0);

fn branded() -> Theme {
    let palette = Palette {
        accent: RED,
        ..Palette::LIGHT
    };
    Theme {
        light: palette.clone(),
        dark: palette,
        metrics: Metrics::COMPACT,
    }
}

#[test]
fn metric_roles_follow_the_theme_and_its_changes() {
    let mut ui = themed(Theme::FLUENT);
    assert_eq!(height(&ui, "button"), 32.0);
    let label = height(&ui, "label");

    ui.queue(Theme {
        metrics: Metrics::COMPACT,
        ..Theme::FLUENT
    });
    ui.update();
    present(&mut ui);
    assert_eq!(height(&ui, "button"), 24.0);
    assert_eq!(height(&ui, "label"), label);

    ui.queue(Theme {
        metrics: Metrics {
            font_size: 28.0,
            ..Metrics::COMPACT
        },
        ..Theme::FLUENT
    });
    ui.update();
    present(&mut ui);
    assert!(height(&ui, "label") > label * 1.5);
    assert!(height(&ui, "button") > 24.0);
}

#[test]
fn the_theme_palette_follows_the_system_mode_until_high_contrast() {
    let mut ui = themed(branded());
    assert_eq!(color(&mut ui, "accent"), [200, 0, 0]);
    assert_eq!(color(&mut ui, "reference"), [200, 0, 0]);

    ui.set_appearance(true, None);
    assert_eq!(color(&mut ui, "reference"), [200, 0, 0]);

    let colors_hc = SystemColors {
        window: Rgba::from_rgb8(0, 0, 0),
        window_text: Rgba::from_rgb8(255, 255, 255),
        highlight: Rgba::from_rgb8(0, 255, 255),
        highlight_text: Rgba::from_rgb8(0, 0, 0),
        hotlight: Rgba::from_rgb8(255, 255, 0),
        gray_text: Rgba::from_rgb8(0, 255, 0),
    };
    ui.set_appearance(false, Some(colors_hc));
    assert_eq!(color(&mut ui, "reference"), [0, 255, 255]);
    // The metrics still apply.
    assert_eq!(height(&ui, "button"), 24.0);
}
