use super::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context as PollContext, Wake, Waker};

#[expect(clippy::upper_case_acronyms)]
mod bindings {
    include!(concat!(env!("OUT_DIR"), "/picker.rs"));
}
use bindings::*;

#[derive(Default)]
struct Owner {
    choice: Rc<Cell<Option<FileChoice>>>,
    destroy: Option<Task>,
}

impl Component for Owner {
    type Message = Option<usize>;

    fn update(&mut self, owner: Self::Message, cx: &mut Context<Self>) {
        if let Some(owner) = owner {
            unsafe {
                let mut pid = 0;
                GetWindowThreadProcessId(owner as HWND, &mut pid);
                assert_eq!(pid, std::process::id());
                DestroyWindow(owner as HWND).ok().unwrap();
            }
        } else {
            self.choice.set(Some(
                cx.choose_file(FileDialog::open().title("Fixture file")),
            ));
            self.destroy = Some(cx.spawn(async {
                background(|| {
                    let mut line = String::new();
                    std::io::stdin().read_line(&mut line).unwrap();
                    Some(line.trim().parse().unwrap())
                })
                .await
            }));
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        button("Choose")
            .id("choose")
            .on_click(cx.message(None))
            .into()
    }
}

pub fn run(app: Application) -> Result<()> {
    struct Waiting(std::thread::Thread);
    impl Wake for Waiting {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    let owner = Owner::default();
    let choice = owner.choice.clone();
    app.run(owner)?;

    // Neither the component nor the executor owns the choice. Only the host can cancel it.
    let mut choice = std::pin::pin!(choice.take().unwrap());
    let waker = Waker::from(Arc::new(Waiting(std::thread::current())));
    let mut cx = PollContext::from_waker(&waker);
    loop {
        if let std::task::Poll::Ready(result) = choice.as_mut().poll(&mut cx) {
            assert_eq!(result?, None);
            break;
        }
        std::thread::park();
    }
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    let dialog = line.trim().parse::<usize>().unwrap() as HWND;
    assert!(!unsafe { IsWindow(dialog) }.as_bool());
    Ok(())
}
