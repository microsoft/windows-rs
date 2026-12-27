# windows-ui

An experimental declarative UI library that draws its own controls with Direct2D. Components
describe their interface with typed builders; the library keeps a retained tree, lays it out,
draws it with `windows-canvas`, and handles pointer, keyboard, and focus input.

`windows-ui` is a preview; public APIs may change.

It has common controls, single- and multi-line text, images, custom drawing, smooth scrolling,
popups, menus, dialogs and multiple windows, file dialogs, tasks, and state fades that follow the
system animation setting. It requires Windows 10 version 1703 or later, which provides the ICU
text segmentation it uses for carets and accessibility.

The default `accessibility` feature exposes windows to screen readers through UI Automation. An
application that turns it off saves about 100 KB. The `testing` feature adds
`windows_ui::testing::Harness`, which runs a component without a window for tests: it finds
elements by name and role, clicks and types through the same input paths as a window, and runs
timers on a virtual clock. Enable it in `[dev-dependencies]`.

- 📦 [crates.io](https://crates.io/crates/windows-ui)
- 📖 [docs.rs](https://docs.rs/windows-ui)
- 🧩 [Samples](https://github.com/microsoft/windows-rs/tree/master/crates/samples/ui)
- 📁 [Source](https://github.com/microsoft/windows-rs/tree/master/crates/libs/ui)

## Get started

```toml
[dependencies]
windows-ui = "0.101"

[dev-dependencies]
windows-ui = { version = "0.101", features = ["testing"] }
```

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

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Increment => self.count += 1,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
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

`cargo test` clicks the button and reads the updated label without opening a window.
`ui.dump()` shows the current accessibility tree. A failed `find` prints it automatically.
Use `ui.screenshot()` to inspect the rendered pixels.

`update` receives a `Context` for asynchronous work. `spawn` runs a future on the UI thread and
delivers its output as a message; dropping the returned `Task` cancels it. `timer` provides a
future for a delay, and the free function `background` one for work on another thread, which a
task can start after awaiting a timer.

A component can hold others as fields. The parent passes each child a context from
`ViewContext::child` in `view` and `Context::child` in `update`, which map the child's messages into
its own. The
[timers sample](https://github.com/microsoft/windows-rs/tree/master/crates/samples/ui/components)
uses an index to find a child in the current view, but a stable id to deliver task results after
a reorder. The parent ignores messages for timers it has removed.

Use `.key(id)` where ownership changes. Key both a movable row and any separate editor that
switches between items. Otherwise focus and undo history follow position. Keys must be unique
among siblings. Use the same id in messages that can outlive the view.

The view's root declares its windows with `window` or `windows`; without one there is a single
window. Closing a window ends the application unless the window declares `on_close`, which makes
closing a request the component decides.

Input is resolved against the geometry of the last frame submitted to the swap chain, so a click
reaches the control that was on screen. Sizes are in device-independent pixels.

Use `drawing` for small custom controls. On Windows, `windows_ui::canvas::canvas` adds effects,
styled strokes, and other `windows-canvas` operations. It shares the window's GPU device and
composites a retained offscreen image. Group related plots in one canvas rather than allocating a
surface per plot; request frames only while animating. The
[Clock sample](https://github.com/microsoft/windows-rs/tree/master/crates/samples/ui/clock)
shows cached resources and a shadow effect.
