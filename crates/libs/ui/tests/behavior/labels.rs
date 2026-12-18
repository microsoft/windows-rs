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
