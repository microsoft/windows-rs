//! Runs a nested modal loop, a message box, from each kind of application code: `update`, a
//! click handler, and a task. It also shows a box owned by the main window and runs a second
//! application from `update`. The test closes the boxes and windows through UI Automation.
//!
//! The task waits forever after the box closes, so it sends no message that would cause another
//! frame.

#![windows_subsystem = "windows"]

use windows_core::w;
use windows_ui::*;

#[expect(clippy::upper_case_acronyms)]
mod bindings {
    include!(concat!(env!("OUT_DIR"), "/modal.rs"));
}

/// Shows a message box captioned `caption` with no owner, so the application's windows stay
/// enabled and keep receiving messages while it is open.
fn alert(caption: windows_core::PCWSTR) {
    alert_owned(core::ptr::null_mut(), caption);
}

/// Shows a message box owned by `owner`, which is disabled while it is open.
fn alert_owned(owner: bindings::HWND, caption: windows_core::PCWSTR) {
    unsafe {
        bindings::MessageBoxW(
            owner,
            w!("A nested modal loop"),
            caption,
            bindings::MB_OK as u32,
        );
    }
}

#[derive(Default)]
struct Modal {
    count: u32,
    other: bool,
    /// The invokes (`i`) and closes of the other window (`c`), in the order applied.
    order: String,
    task: Option<Task>,
}

#[derive(Clone)]
enum Message {
    Update,
    Owned,
    Nested,
    Task,
    Increment,
    Other(bool),
}

impl Component for Modal {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Update => alert(w!("From update")),
            // The window that was clicked is active.
            Message::Owned => alert_owned(unsafe { bindings::GetActiveWindow() }, w!("Owned")),
            Message::Nested => Application::new("Nested")
                .size(200.0, 150.0)
                .run(Nested::default())
                .unwrap(),
            Message::Task => {
                self.task = Some(cx.spawn(async {
                    alert(w!("From task"));
                    std::future::pending().await
                }));
            }
            Message::Increment => {
                self.count += 1;
                self.order.push('i');
            }
            Message::Other(other) => {
                self.other = other;
                if !other {
                    self.order.push('c');
                }
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let main = window(
            column()
                .padding(24.0)
                .spacing(12.0)
                .child(
                    button("Update")
                        .id("update")
                        .on_click(cx.message(Message::Update)),
                )
                .child(
                    button("Owned")
                        .id("owned")
                        .on_click(cx.message(Message::Owned)),
                )
                .child(
                    button("Nested")
                        .id("nested")
                        .on_click(cx.message(Message::Nested)),
                )
                .child(
                    button("Handler")
                        .id("handler")
                        .on_click(Callback::new(|()| alert(w!("From handler")))),
                )
                .child(
                    button("Task")
                        .id("task")
                        .on_click(cx.message(Message::Task)),
                )
                .child(
                    button("Other")
                        .id("other")
                        .on_click(cx.message(Message::Other(true))),
                )
                .child(
                    button("Increment")
                        .id("increment")
                        .on_click(cx.message(Message::Increment)),
                )
                .child(label(format!("Count {}", self.count)).id("count"))
                .child(label(format!("Order {}", self.order)).id("order"))
                // Spans the window's width, so its bounds show the size the app laid out for.
                .child(button("Wide").id("wide").width(Length::Fill(1.0))),
        )
        .key(0u32);
        let other = self.other.then(|| {
            window(label("Other"))
                .key(1u32)
                .title("Other")
                .size(200.0, 100.0)
                .on_close(cx.callback(|_| Message::Other(false)))
        });
        windows(std::iter::once(main).chain(other))
    }
}

/// A second application, run from the first one's `update`.
#[derive(Default)]
struct Nested {
    count: u32,
}

impl Component for Nested {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {
        self.count += 1;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .padding(12.0)
            .spacing(8.0)
            .child(
                button("Nested increment")
                    .id("nested-increment")
                    .on_click(cx.message(())),
            )
            .child(label(format!("Nested count {}", self.count)).id("nested-count"))
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Modal fixture")
        .size(300.0, 400.0)
        .run(Modal::default())
}
