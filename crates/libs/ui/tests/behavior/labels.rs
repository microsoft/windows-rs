use super::*;

/// The names of the anchors whose popups are open, outermost first.
fn open<C: Component>(harness: &Harness<C>) -> Vec<String> {
    harness
        .find_all(&Query::matching("open anchor", |found| {
            found.expanded() == Some(true)
        }))
        .iter()
        .map(|found| found.name().to_string())
        .collect()
}

fn shift(key: VirtualKey) -> Shortcut {
    Shortcut::new(key).shift()
}

/// A, a label with the links "docs" (0) and "read the help" (1), and B. The label does not wrap:
/// a click aims at the center of a link's bounds, which for a wrapped link is between its lines.
fn links(cx: &mut ViewContext<App>) -> Element {
    column()
        .align(Align::Start)
        .child(button("A"))
        .child(
            label("See ")
                .span(span("docs").on_click(cx.message(0)))
                .span(" or ")
                .span(span("read the help").on_click(cx.message(1))),
        )
        .child(button("B"))
        .into()
}

#[test]
fn each_link_is_a_tab_stop_and_enter_invokes_it() {
    let mut harness = app(links);
    // The harness starts with focus on the first Tab stop.
    assert_eq!(focused(&harness), "A");
    let mut stops = Vec::new();
    for _ in 0..3 {
        harness.key(VirtualKey::Tab);
        stops.push(focused(&harness));
    }
    assert_eq!(stops, ["docs", "read the help", "B"]);
    harness.key(shift(VirtualKey::Tab));
    harness.key(VirtualKey::Space);
    harness.key(VirtualKey::Enter);
    harness.key(shift(VirtualKey::Tab));
    harness.key(VirtualKey::Enter);
    assert_eq!(harness.component().clicks, [1, 0]);

    // Clicking another control starts its own stop, not the link the label had focused.
    harness.click(Query::name("read the help"));
    assert_eq!(focused(&harness), "read the help");
    harness.click(Query::name("B"));
    harness.key(shift(VirtualKey::Tab));
    assert_eq!(focused(&harness), "read the help");
}

/// A label with two links, as a popup anchor or its content.
fn link_pair(first: &str, second: &str, message: u32, cx: &mut ViewContext<App>) -> Label {
    label("")
        .span(span(first.to_string()).on_click(cx.message(message)))
        .span(" ")
        .span(span(second.to_string()).on_click(cx.message(message + 1)))
}

#[test]
fn links_open_popups_and_focus_returns_to_the_same_link() {
    let mut harness = app(|cx| {
        column()
            .align(Align::Start)
            .child(popup(
                link_pair("one", "two", 0, cx),
                link_pair("three", "four", 2, cx),
            ))
            .into()
    });
    assert_eq!(focused(&harness), "one");
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Enter);
    // Focus moves to the first link in the content, not the anchor's link index.
    assert_eq!(
        (focused(&harness), open(&harness)),
        ("three".into(), vec!["one two".into()])
    );
    harness.key(VirtualKey::Escape);
    assert_eq!((focused(&harness), open(&harness)), ("two".into(), vec![]));

    // Invoking a link in the content closes the popup.
    harness.key(VirtualKey::Enter);
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Enter);
    assert_eq!((focused(&harness), open(&harness)), ("two".into(), vec![]));
    assert_eq!(harness.component().clicks, [1, 1, 3]);
}

/// Two labels with the links "one" and "two"; a message takes the first label's links away.
struct LinkedPair {
    linked: bool,
}

impl Component for LinkedPair {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {
        self.linked = false;
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let pair = |linked: bool| {
            let link = |text: &str| {
                let text = span(text.to_string());
                if linked {
                    text.on_click(Callback::new(|()| {}))
                } else {
                    text
                }
            };
            label("").span(link("one")).span(" ").span(link("two"))
        };
        column()
            .align(Align::Start)
            .child(pair(self.linked))
            .child(pair(true))
            .into()
    }
}

#[test]
fn focus_moving_to_a_nearby_label_starts_at_its_first_link() {
    let mut harness = Harness::new(LinkedPair { linked: true }).size(300.0, 300.0);
    let links = harness.find_all(&Query::role(Role::Link));
    assert_eq!(links.len(), 4);
    assert!(links[0].is_focused());
    harness.key(VirtualKey::Tab);
    assert!(harness.find(&links[1]).is_focused());

    // The focused label stops being focusable, and focus moves to the next label's first link,
    // not to the link index the first label had.
    harness.send(());
    assert_eq!(harness.find_all(&Query::role(Role::Link)).len(), 2);
    assert!(harness.find(&links[2]).is_focused());
}

const BLUE: [u8; 3] = [0, 0, 255];

/// The frame's pixels, row by row.
fn pixels<C: Component>(harness: &Harness<C>) -> Vec<[u8; 3]> {
    let screenshot = harness.screenshot();
    (0..screenshot.height())
        .flat_map(|y| (0..screenshot.width()).map(move |x| (x, y)))
        .map(|(x, y)| screenshot.pixel(x, y))
        .collect()
}

/// The columns of pixels close to `color` in a 300-pixel-wide frame.
fn columns_of(pixels: &[[u8; 3]], color: [u8; 3]) -> Vec<usize> {
    let close = |pixel: &[u8; 3]| (0..3).all(|i| pixel[i].abs_diff(color[i]) < 90);
    let mut columns: Vec<_> = (0..pixels.len())
        .filter(|i| close(&pixels[*i]))
        .map(|i| i % 300)
        .collect();
    columns.sort_unstable();
    columns.dedup();
    columns
}

#[test]
fn span_colors_apply_to_their_range_for_each_frame() {
    let mut harness = flag(|colored| {
        let tail = span("MMM").bold();
        let tail = if colored {
            tail.color(Color::rgb(255, 0, 0))
        } else {
            tail
        };
        column()
            .align(Align::Start)
            .child(
                label("MMM")
                    .size(40.0)
                    .color(Color::rgb(0, 0, 255))
                    .span(tail),
            )
            .into()
    });
    let red = [255, 0, 0];

    let frame = pixels(&harness);
    let (blue, red) = (columns_of(&frame, BLUE), columns_of(&frame, red));
    assert!(!blue.is_empty() && !red.is_empty());
    assert!(blue.last() < red.first());

    // Removing the color draws the range in the label's color again.
    harness.send(false);
    let frame = pixels(&harness);
    assert!(columns_of(&frame, [255, 0, 0]).is_empty());
    assert!(columns_of(&frame, BLUE).last() > red.first());
}

#[test]
fn span_decorations_draw_over_their_range() {
    // The spaces draw nothing but their decorations, which take the span's color.
    let mut harness = flag(|underline| {
        let spaces = span("      ").color(Color::rgb(0, 0, 255));
        let spaces = if underline {
            spaces.underline()
        } else {
            spaces.strikethrough()
        };
        column()
            .align(Align::Start)
            .child(label("x").size(40.0).span(spaces).span("x"))
            .into()
    });
    let rows = |pixels: &[[u8; 3]]| -> Vec<usize> {
        let rows: Vec<_> = (0..pixels.len())
            .filter(|i| pixels[*i] == BLUE)
            .map(|i| i / 300)
            .collect();
        assert!(!rows.is_empty());
        rows
    };

    let underline = rows(&pixels(&harness));
    harness.send(false);
    let strikethrough = rows(&pixels(&harness));
    assert!(strikethrough.iter().max() < underline.iter().min());
}

#[test]
fn links_with_their_own_color_keep_it() {
    let harness = flag(|_| {
        column()
            .align(Align::Start)
            .child(
                label("").size(40.0).span(
                    span("MMM")
                        .color(Color::rgb(0, 0, 255))
                        .on_click(Callback::new(|()| {})),
                ),
            )
            .into()
    });
    assert!(!columns_of(&pixels(&harness), BLUE).is_empty());
}

#[test]
fn text_fields_show_the_ibeam_even_while_dragging_away() {
    let mut harness = app(|_| {
        column()
            .child(text_field("").on_change(Callback::new(|_: String| {})))
            .child(button("Next"))
            .into()
    });
    let bounds = harness.find(Query::role(Role::Edit)).bounds();
    let inside = Vector2::new(
        (bounds.left + bounds.right) / 2.0,
        (bounds.top + bounds.bottom) / 2.0,
    );
    let outside = Vector2::new(bounds.right + 20.0, bounds.bottom + 20.0);
    harness.click(Query::role(Role::Edit));
    harness.pointer(Pointer::Leave);
    assert_eq!(harness.cursor(), None);
    harness.pointer(Pointer::Move(inside));
    assert_eq!(harness.cursor(), Some(Cursor::IBeam));
    harness.pointer(Pointer::Down(inside, 1));
    harness.pointer(Pointer::Move(outside));
    assert_eq!(harness.cursor(), Some(Cursor::IBeam));
    harness.pointer(Pointer::Up(outside));
    assert_eq!(harness.cursor(), Some(Cursor::Arrow));
    harness.pointer(Pointer::Leave);
    assert_eq!(harness.cursor(), None);
}
