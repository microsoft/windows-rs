use super::*;

/// System colors that are distinct from each other, so each role is identifiable.
const COLORS: SystemColors = SystemColors {
    window: Rgba::from_rgb8(0x00, 0x00, 0x00),
    window_text: Rgba::from_rgb8(0xFF, 0xFF, 0xFF),
    highlight: Rgba::from_rgb8(0x1A, 0xEB, 0xFF),
    highlight_text: Rgba::from_rgb8(0x00, 0x00, 0x80),
    hotlight: Rgba::from_rgb8(0xFF, 0xFF, 0x00),
    gray_text: Rgba::from_rgb8(0x3F, 0xF2, 0x3F),
};

fn controls(_: bool) -> Element {
    let link = span("help").on_click(Callback::new(|()| {}));
    column()
        .spacing(4.0)
        .child(button("Go").id("button").on_click(Callback::new(|()| {})))
        .child(
            row()
                .spacing(4.0)
                .child(button("Off").id("disabled").enabled(false))
                .child(button("Save").accent().id("accent").enabled(false)),
        )
        .child(
            check_box(true, "On")
                .id("check")
                .on_change(Callback::new(|_| {})),
        )
        .child(
            toggle_switch(true, "Switch")
                .id("switch")
                .on_change(Callback::new(|_| {})),
        )
        .child(slider(50.0, 0.0..=100.0).width(Length::Fixed(120.0)))
        .child(label("See ").span(link).id("link"))
        .child(text_field("abc".to_string()).id("field"))
        .child(
            check_box(false, "Off")
                .id("unchecked")
                .on_change(Callback::new(|_| {})),
        )
        .into()
}

/// Where `pixel` lies between `a` (0) and `b` (1), if it is a mix of the two.
fn mix(pixel: [u8; 3], a: Rgba, b: Rgba) -> Option<f32> {
    let pixel = pixel.map(|c| c as f32 / 255.0);
    let (a, b) = ([a.r, a.g, a.b], [b.r, b.g, b.b]);
    let length: f32 = (0..3).map(|i| (b[i] - a[i]).powi(2)).sum();
    let t = (0..3)
        .map(|i| (pixel[i] - a[i]) * (b[i] - a[i]))
        .sum::<f32>()
        / length;
    let t = t.clamp(0.0, 1.0);
    (0..3)
        .all(|i| (pixel[i] - (a[i] + t * (b[i] - a[i]))).abs() <= 3.0 / 255.0)
        .then_some(t)
}

/// Whether `pixel` is one of a legible pair of system colors or an antialiased mix of them.
fn legible(pixel: [u8; 3]) -> bool {
    let SystemColors {
        window,
        window_text,
        highlight,
        highlight_text,
        hotlight,
        gray_text,
    } = COLORS;
    [
        (window, window_text),
        (window, gray_text),
        (window, hotlight),
        (window, highlight),
        (highlight, highlight_text),
    ]
    .iter()
    .any(|(a, b)| mix(pixel, *a, *b).is_some())
}
/// A frame and the pixel counts of a color within a node's bounds.
struct Shot(Screenshot);

impl Shot {
    fn illegible(&self) -> Vec<(u32, u32, [u8; 3])> {
        (0..self.0.height())
            .flat_map(|y| (0..self.0.width()).map(move |x| (x, y, self.0.pixel(x, y))))
            .filter(|&(_, _, pixel)| !legible(pixel))
            .collect()
    }

    /// The pixels in `rect` nearer `foreground` and nearer `background`, among their mixes.
    fn ink(&self, rect: Rect, foreground: Rgba, background: Rgba) -> (usize, usize) {
        let (left, top) = (rect.left as u32, rect.top as u32);
        let right = (rect.right as u32).min(self.0.width());
        let bottom = (rect.bottom as u32).min(self.0.height());
        let mixes = (top..bottom)
            .flat_map(|y| (left..right).map(move |x| self.0.pixel(x, y)))
            .filter_map(|pixel| mix(pixel, background, foreground));
        mixes.fold((0, 0), |(fore, back), t| {
            if t >= 0.5 {
                (fore + 1, back)
            } else {
                (fore, back + 1)
            }
        })
    }
    /// The color of the pixel at a point.
    fn at(&self, x: f32, y: f32) -> [u8; 3] {
        self.0.pixel(x as u32, y as u32)
    }

    /// Asserts that the frame is legible and `rect` shows both `foreground` and `background`.
    fn shows(&self, rect: Rect, foreground: Rgba, background: Rgba, what: &str) {
        // The rounded corners where a field's focus underline meets its border mix three colors.
        let illegible = self.illegible();
        assert!(illegible.len() <= 16, "{what}: {illegible:?}");
        // Inside the corners, which show whatever is behind a control.
        let inset = Metrics::STANDARD.corner_radius;
        let inner = Rect::new(
            rect.left + inset,
            rect.top + inset,
            rect.right - inset,
            rect.bottom - inset,
        );
        let (fore, back) = self.ink(inner, foreground, background);
        assert!(
            fore >= 10 && back >= 10,
            "{what}: {fore} foreground, {back} background"
        );
    }
}

#[test]
fn high_contrast_paints_only_legible_system_color_pairs() {
    let mut ui = flag(controls);
    ui.set_appearance(false, Some(COLORS));
    let bounds = |id| ui.find(Query::id(id)).bounds();
    assert!(bounds("unchecked").bottom <= 300.0);
    let center = |rect: Rect| {
        Vector2::new(
            (rect.left + rect.right) / 2.0,
            (rect.top + rect.bottom) / 2.0,
        )
    };
    let SystemColors {
        window,
        window_text,
        highlight,
        highlight_text,
        hotlight,
        gray_text,
    } = COLORS;

    let shot = Shot(ui.screenshot());
    shot.shows(bounds("button"), window_text, window, "button");
    shot.shows(bounds("disabled"), gray_text, window, "disabled button");
    shot.shows(
        bounds("accent"),
        window,
        gray_text,
        "disabled accent button",
    );
    shot.shows(bounds("check"), highlight_text, highlight, "checked box");
    shot.shows(bounds("link"), hotlight, window, "link");

    // Hovered controls show the highlight color, as in WinUI, and pressed controls keep their text
    // legible.
    for id in ["button", "check", "switch", "unchecked"] {
        let rect = ui.find(Query::id(id)).bounds();
        let point = center(rect);
        ui.pointer(Pointer::Move(point));
        let shot = Shot(ui.screenshot());
        shot.shows(rect, highlight, window, "hovered");
        if id == "button" {
            // The whole outline, including the bottom edge raised controls draw over it.
            let edges = [
                shot.at(rect.left, point.y),
                shot.at(rect.right - 1.0, point.y),
                shot.at(point.x, rect.top),
                shot.at(point.x, rect.bottom - 1.0),
            ];
            assert!(
                edges
                    .iter()
                    .all(|pixel| mix(*pixel, window, highlight).is_some_and(|t| t > 0.9)),
                "hovered outline: {edges:?}"
            );
        }
        ui.pointer(Pointer::Down(point, 1));
        Shot(ui.screenshot()).shows(rect, window_text, window, "pressed");
        ui.pointer(Pointer::Up(point));
    }

    // Focused, with the text selected.
    ui.set_window_focus(true);
    ui.click(Query::id("field"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    Shot(ui.screenshot()).shows(
        ui.find(Query::id("field")).bounds(),
        highlight_text,
        highlight,
        "selected text",
    );
}

/// Text in disabled elements of each kind, including a label disabled itself.
struct Disabled;

impl Component for Disabled {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let row = |_: &Self, _, _: &ViewContext<Self>| label("Off").into();
        column()
            .spacing(4.0)
            .child(label("Off").id("label").enabled(false))
            .child(column().enabled(false).child(label("Off").id("column")))
            .child(
                cx.list(1, 30.0, row)
                    .id("list")
                    .height(Length::Fixed(30.0))
                    .enabled(false),
            )
            .child(
                scroll_view(label("Off"))
                    .id("scroll view")
                    .height(Length::Fixed(30.0))
                    .enabled(false),
            )
            .into()
    }
}

#[test]
fn disabled_text_is_dimmed_whatever_disables_it() {
    let mut ui = Harness::new(Disabled).size(300.0, 300.0);
    ui.set_appearance(false, Some(COLORS));
    let shot = Shot(ui.screenshot());
    for what in ["label", "column", "list", "scroll view"] {
        let bounds = ui.find(Query::id(what)).bounds();
        let (dimmed, _) = shot.ink(bounds, COLORS.gray_text, COLORS.window);
        let (plain, _) = shot.ink(bounds, COLORS.window_text, COLORS.window);
        assert!(
            dimmed >= 10 && plain == 0,
            "{what}: {dimmed} dimmed, {plain} plain"
        );
    }
}
