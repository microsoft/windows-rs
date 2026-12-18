use super::*;
use theme::SystemColors;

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
        .child(button("Go").on_click(Callback::new(|()| {})))
        .child(button("Off").enabled(false))
        .child(check_box(true, "On").on_change(Callback::new(|_| {})))
        .child(toggle_switch(true, "Switch").on_change(Callback::new(|_| {})))
        .child(slider(50.0, 0.0..=100.0).width(Length::Fixed(120.0)))
        .child(label("See ").span(link))
        .child(text_field("abc".to_string()))
        .child(check_box(false, "Off").on_change(Callback::new(|_| {})))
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
struct Shot(Vec<[u8; 3]>);

impl Shot {
    fn new(ui: &mut Ui<impl Component>) -> Self {
        Self(frame(ui))
    }

    fn illegible(&self) -> Vec<(usize, usize, [u8; 3])> {
        let pixels = self.0.iter().enumerate();
        pixels
            .filter(|(_, pixel)| !legible(**pixel))
            .map(|(index, pixel)| (index % 300, index / 300, *pixel))
            .collect()
    }

    /// The pixels in `rect` nearer `foreground` and nearer `background`, among their mixes.
    fn ink(&self, rect: Rect, foreground: Rgba, background: Rgba) -> (usize, usize) {
        let (left, top) = (rect.left.max(0.0) as usize, rect.top.max(0.0) as usize);
        let (right, bottom) = (
            rect.right.min(300.0) as usize,
            rect.bottom.min(300.0) as usize,
        );
        let mixes = (top..bottom)
            .flat_map(|y| (left..right).map(move |x| y * 300 + x))
            .filter_map(|index| mix(self.0[index], background, foreground));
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
        self.0[y as usize * 300 + x as usize]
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
    let mut ui = fixed(controls);
    ui.set_appearance(false, Some(COLORS));
    present(&mut ui);
    let bounds: Vec<_> = ui
        .root(MAIN)
        .children
        .iter()
        .map(|node| node.bounds)
        .collect();
    assert!(bounds[7].bottom <= 300.0);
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

    let shot = Shot::new(&mut ui);
    shot.shows(bounds[0], window_text, window, "button");
    shot.shows(bounds[1], gray_text, window, "disabled button");
    shot.shows(bounds[2], highlight_text, highlight, "checked box");
    shot.shows(bounds[5], hotlight, window, "link");

    // Hovered controls show the highlight color, as in WinUI, and pressed controls keep their text
    // legible.
    for index in [0, 2, 3, 7] {
        let point = center(bounds[index]);
        send(&mut ui, Event::PointerMove(point));
        let shot = Shot::new(&mut ui);
        shot.shows(bounds[index], highlight, window, "hovered");
        if index == 0 {
            // The whole outline, including the bottom edge raised controls draw over it.
            let rect = bounds[0];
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
        send(&mut ui, down(point));
        Shot::new(&mut ui).shows(bounds[index], window_text, window, "pressed");
        send(&mut ui, Event::PointerUp(point));
    }

    // Focused, with the text selected.
    send(&mut ui, Event::FocusIn);
    click_at(&mut ui, center(bounds[6]));
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Letter(b'A'),
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
    Shot::new(&mut ui).shows(bounds[6], highlight_text, highlight, "selected text");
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
            .child(label("Off").enabled(false))
            .child(column().enabled(false).child(label("Off")))
            .child(
                cx.list(1, 30.0, row)
                    .height(Length::Fixed(30.0))
                    .enabled(false),
            )
            .child(
                scroll_view(label("Off"))
                    .height(Length::Fixed(30.0))
                    .enabled(false),
            )
            .into()
    }
}

#[test]
fn disabled_text_is_dimmed_whatever_disables_it() {
    let mut ui = new_ui(Disabled);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.set_appearance(false, Some(COLORS));
    present(&mut ui);
    let bounds: Vec<_> = ui
        .root(MAIN)
        .children
        .iter()
        .map(|node| node.bounds)
        .collect();
    let shot = Shot::new(&mut ui);
    for (index, what) in ["label", "column", "list", "scroll view"]
        .iter()
        .enumerate()
    {
        let (dimmed, _) = shot.ink(bounds[index], COLORS.gray_text, COLORS.window);
        let (plain, _) = shot.ink(bounds[index], COLORS.window_text, COLORS.window);
        assert!(
            dimmed >= 10 && plain == 0,
            "{what}: {dimmed} dimmed, {plain} plain"
        );
    }
}
