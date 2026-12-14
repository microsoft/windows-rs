# windows-ui

An experimental UI toolkit that draws its own controls with Direct2D. Components describe their
interface with typed builders; the toolkit keeps a retained tree, lays it out, draws it with
`windows-canvas`, and handles pointer, keyboard, and focus input in one window.

This crate is unpublished while the experiment decides whether the approach is worth pursuing.
It has buttons, labels, and stacks only. It has no text input, scrolling, or accessibility yet.

- 🧩 [Samples](https://github.com/microsoft/windows-rs/tree/master/crates/samples/ui)
- 📁 [Source](https://github.com/microsoft/windows-rs/tree/master/crates/libs/ui)

## Get started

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

    fn update(&mut self, message: Message) {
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
```

Input is resolved against the geometry of the last frame submitted to the swap chain, so a click
reaches the control that was on screen. Sizes are in device-independent pixels.
