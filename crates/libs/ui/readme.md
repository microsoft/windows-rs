# windows-ui

Build Windows desktop apps in Rust. A component owns its state, handles messages in `update`
and describes its controls in `view`. `windows-ui` handles layout, input and focus, draws the
controls with Direct2D and exposes them through UI Automation by default.

Requires Windows 10 version 1703 or later for ICU text segmentation. This is a preview;
public APIs may change.

- 📖 [Guide](https://github.com/microsoft/windows-rs/blob/master/crates/libs/ui/guide.md)
- 🧩 [Samples](https://github.com/microsoft/windows-rs/tree/master/crates/samples/ui)
- 📁 [Source](https://github.com/microsoft/windows-rs/tree/master/crates/libs/ui)

## Get started

Use a [windows-rs checkout](https://github.com/microsoft/windows-rs) for this preview.
Create a binary crate next to `windows-rs` with `cargo new counter`. In `counter/Cargo.toml`,
replace the empty `[dependencies]` section with:

```toml
[dependencies]
windows-ui = { path = "../windows-rs/crates/libs/ui" }

[dev-dependencies]
windows-ui = { path = "../windows-rs/crates/libs/ui", features = ["testing"] }
```

Put this counter and its test in `src/main.rs`:

```rust,no_run
use windows_ui::*;

#[derive(Default)]
struct Counter {
    count: i32,
}

#[derive(Clone)]
enum Message {
    Increment,
}

impl Component for Counter {
    type Message = Message;

    fn update(&mut self, message: Message, _: &Context<Self>) {
        match message {
            Message::Increment => self.count += 1,
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        column()
            .padding(24.0)
            .spacing(12.0)
            .child(label(format!("Count: {}", self.count)))
            .child(button("Increment").on_click(cx.message(Message::Increment)))
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Counter").size(400.0, 200.0).run(Counter::default())
}

#[test]
fn increment() {
    use windows_ui::testing::*;

    let mut ui = Harness::new(Counter::default());
    ui.click(Query::name("Increment"));
    assert_eq!(ui.find(Query::role(Role::Text)).name(), "Count: 1");
}
```

From the `counter` directory, `cargo run` opens the window. `cargo test` clicks the button
and reads the updated label offscreen with `windows_ui::testing::Harness`. Use `ui.dump()`
to see the accessibility tree or `ui.screenshot()` to inspect pixels. A failed `find` prints
the tree automatically.

## Beyond the counter

Keep these rules in mind as the app grows:

- Give movable rows and their editors stable `.key(id)` values, unique among siblings.
  Otherwise focus and undo history follow position.
- Keep the `Task` returned by `cx.spawn` while you want its result. Dropping it cancels the
  future, not work already running on a background thread.
- Closing any window exits the app unless that window handles `on_close`.
- Sizes are in device-independent pixels. Pointer hit testing uses the last submitted frame.

For custom drawing, start with `drawing`. Use `windows_ui::canvas::canvas` for effects and
styled strokes. Each canvas retains an offscreen image, so group related plots together. The
[Clock sample](https://github.com/microsoft/windows-rs/tree/master/crates/samples/ui/clock)
shows cached resources and a shadow effect.
