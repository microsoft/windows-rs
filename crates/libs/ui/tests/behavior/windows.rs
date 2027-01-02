use super::*;

#[test]
fn removing_the_last_window_retires_its_controls_but_keeps_the_root() {
    struct App(bool);

    impl Component for App {
        type Message = bool;

        fn update(&mut self, open: bool, _: &Context<Self>) {
            self.0 = open;
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            windows(
                self.0
                    .then(|| window(button("Close").on_click(cx.message(false)))),
            )
        }
    }

    let mut ui = Harness::with_application(Application::new("App").keep_alive(true), App(false));
    let close = || Query::name("Close");
    ui.send(true);
    ui.click(close());
    assert!(ui.try_find(close()).is_none());
    assert!(ui.focused().is_none());
    ui.send(true);
    ui.find(close());
}

/// A main window keyed 0 and a set of document windows, each with a button and a text field.
#[derive(Default)]
struct Documents {
    documents: Vec<u64>,
    log: Vec<(u64, &'static str)>,
}

#[derive(Clone)]
enum Step {
    Open(u64),
    Click(u64),
    Focus(&'static str),
    Order(Vec<u64>),
    /// Opens a document, if any, then asks to activate each window in turn.
    Activate(Option<u64>, Vec<u64>),
}

impl Component for Documents {
    type Message = Step;

    fn update(&mut self, step: Step, cx: &Context<Self>) {
        match step {
            Step::Open(document) => self.documents.push(document),
            Step::Click(document) => self.log.push((document, "click")),
            Step::Focus(tag) => cx.focus(tag),
            Step::Order(documents) => self.documents = documents,
            Step::Activate(open, keys) => {
                self.documents.extend(open);
                for key in keys {
                    cx.activate(key);
                }
            }
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let main = window(content(0, "main", cx)).key(0u64);
        let documents = self.documents.iter().map(|&document| {
            let tag = if document == 1 { "one" } else { "other" };
            window(content(document, tag, cx)).key(document)
        });
        windows(std::iter::once(main).chain(documents))
    }
}

fn content(document: u64, tag: &'static str, cx: &ViewContext<Documents>) -> Element {
    column()
        .child(
            button("Click")
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(40.0))
                .on_click(cx.message(Step::Click(document))),
        )
        .child(text_field("").id(tag).width(Length::Fixed(100.0)))
        .into()
}

fn documents(documents: &[u64]) -> Harness<Documents> {
    Harness::new(Documents {
        documents: documents.to_vec(),
        ..Documents::default()
    })
    .size(300.0, 300.0)
}

/// The automation id of the focused element.
#[track_caller]
fn focused_id<C: Component>(harness: &Harness<C>) -> Option<String> {
    let focused = harness.focused().expect("nothing is focused");
    focused.automation_id().map(str::to_string)
}

#[test]
#[should_panic(expected = "duplicate window key")]
fn duplicate_window_keys_are_rejected_when_opened() {
    documents(&[1]).send(Step::Open(1));
}

#[test]
fn reordered_windows_keep_their_own_focus() {
    let mut harness = documents(&[1]);
    // A new key creates a window.
    harness.send(Step::Open(2));
    harness.send(Step::Focus("one"));
    harness.send(Step::Order(vec![2, 1]));
    harness.window(1u64);
    assert_eq!(focused_id(&harness).as_deref(), Some("one"));
    // Window 2 had nothing focused, so activating it focuses its first Tab stop, not the field
    // window 1 had focused before the windows were reordered.
    harness.window(2u64);
    assert_eq!(focused(&harness), "Click");

    // A window declared again after it was removed is a new window, without the old focus.
    harness.send(Step::Order(vec![2]));
    harness.send(Step::Open(1));
    harness.window(1u64);
    assert_eq!(focused(&harness), "Click");
}

#[test]
fn initial_focus_finds_controls_built_during_layout() {
    struct Editor(bool);

    impl Component for Editor {
        type Message = ();

        fn start(&mut self, cx: &Context<Self>) {
            cx.focus("row");
        }

        fn update(&mut self, _: (), cx: &Context<Self>) {
            self.0 = true;
            cx.focus("name");
            cx.select_text("name", 1..3);
        }

        fn view(&self, cx: &ViewContext<Self>) -> Element {
            let rows = cx
                .list(1, 40.0, |_, _, _| button("Open").id("row").into())
                .height(Length::Fixed(40.0));
            let mut pages = vec![window(column().child(button("Other")).child(rows))];
            if self.0 {
                let panel = cx
                    .responsive(|_, _, _| text_field("Alice").id("name").into())
                    .width(Length::Fixed(160.0))
                    .height(Length::Fixed(40.0));
                pages.push(window(column().child(button("Cancel")).child(panel)).key(1u64));
            }
            windows(pages)
        }
    }

    let mut harness = Harness::new(Editor(false));
    assert_eq!(focused_id(&harness).as_deref(), Some("row"));
    harness.send(());
    harness.window(1u64);
    assert_eq!(focused_id(&harness).as_deref(), Some("name"));
    assert_eq!(harness.find(Query::id("name")).selection(), Some(1..3));
}

#[test]
fn a_missing_focus_target_is_not_retried_when_a_window_opens() {
    let mut harness = documents(&[]);
    harness.send(Step::Focus("one"));
    harness.send(Step::Open(1));
    harness.window(1u64);
    assert_eq!(focused(&harness), "Click");
}

#[test]
fn focus_requests_find_the_window_with_the_tag() {
    let mut harness = documents(&[1, 2]);
    assert_eq!(focused(&harness), "Click");
    harness.send(Step::Focus("other"));
    // The driven window keeps its focus.
    assert_eq!(focused(&harness), "Click");
    harness.window(2u64);
    assert_eq!(focused_id(&harness).as_deref(), Some("other"));
    // Window 1 had nothing focused, so it gets its first Tab stop.
    harness.window(1u64);
    assert_eq!(focused(&harness), "Click");
}

#[test]
fn activation_requests_find_the_window_last_asked_for() {
    let mut harness = documents(&[1]);
    // A window the same update declares can be activated, and a later request replaces an
    // earlier one.
    harness.send(Step::Activate(Some(2), vec![1, 2]));
    harness.click(Query::name("Click"));
    assert_eq!(harness.component().log, [(2, "click")]);

    // A key the view does not declare is dropped: the driven window stays window 1 rather than
    // returning to the last window activated.
    harness.window(1u64);
    harness.send(Step::Activate(None, vec![9]));
    harness.click(Query::name("Click"));
    assert_eq!(harness.component().log, [(2, "click"), (1, "click")]);
}
