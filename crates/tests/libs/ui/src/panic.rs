//! Panics in application code reached from the place named by its argument: `view` panics while
//! building the first view, `task` in `update` for a message from a task that finished on another
//! thread, and `input` in `update` when its button is clicked; `canvas` draws a canvas that fails
//! with an error other than device loss. Each must abort the process.

#![windows_subsystem = "windows"]

use windows_core::{Error, HRESULT};
use windows_ui::*;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetErrorMode(mode: u32) -> u32;
}

struct Panic {
    case: String,
    task: Option<Task>,
}

impl Component for Panic {
    type Message = ();

    fn start(&mut self, cx: &mut Context<Self>) {
        if self.case == "task" {
            self.task = Some(cx.spawn(async { background(|| ()).await }));
        }
    }

    fn update(&mut self, (): (), _: &mut Context<Self>) {
        panic!("update for {}", self.case);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        assert_ne!(self.case, "view");
        let mut content = column()
            .padding(24.0)
            .child(button("Panic").id("panic").on_click(cx.message(())));
        if self.case == "canvas" {
            content = content.child(
                canvas::canvas(|_| Err(Error::from_hresult(HRESULT(0x80004005_u32 as i32))))
                    .width(Length::Fixed(10.0))
                    .height(Length::Fixed(10.0)),
            );
        }
        content.into()
    }
}

fn main() -> Result<()> {
    // Without error reporting dialogs, Windows ends the process at once.
    unsafe { SetErrorMode(0x8003) };
    Application::new("Panic fixture")
        .size(300.0, 200.0)
        .run(Panic {
            case: std::env::args().nth(1).unwrap(),
            task: None,
        })
}
