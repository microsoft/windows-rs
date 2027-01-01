use super::*;
use std::cell::Cell;

#[expect(clippy::upper_case_acronyms)]
mod bindings {
    include!(concat!(env!("OUT_DIR"), "/resize.rs"));
}
use bindings::*;

fn window_handle() -> HWND {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    let hwnd = line.trim().parse::<usize>().unwrap() as HWND;
    let mut owner = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
    assert_eq!(owner, std::process::id());
    hwnd
}

pub struct Destroy {
    mode: Mode,
    restyle: bool,
    destroyed: bool,
}

#[derive(PartialEq, Eq)]
pub enum Mode {
    Resize,
    Restyle,
    Paint,
    Check(HWND),
}

impl Destroy {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            restyle: false,
            destroyed: false,
        }
    }
}

#[derive(Clone)]
pub enum Message {
    Start,
    Arm,
    Restyle,
    Destroy(usize),
}

impl Component for Destroy {
    type Message = Message;

    fn update(&mut self, message: Self::Message, cx: &mut Context<Self>) {
        match message {
            Message::Start => cx.spawn(async { Message::Arm }).detach(),
            Message::Arm if self.mode != Mode::Resize => {
                cx.spawn(async { Message::Restyle }).detach();
            }
            Message::Arm | Message::Restyle => {
                let hwnd = window_handle();
                if self.mode == Mode::Resize {
                    // Resize during update. The driver queues WM_SIZE.
                    resize(hwnd);
                } else {
                    // Changing the frame sends WM_SIZE with the driver free.
                    self.restyle = true;
                }
                cx.spawn(async move { Message::Destroy(hwnd as usize) })
                    .detach();
            }
            Message::Destroy(hwnd) if self.mode == Mode::Paint => {
                // Reverse the pending topmost change from inside WM_SIZE.
                self.mode = Mode::Check(hwnd as HWND);
            }
            Message::Destroy(hwnd) => {
                unsafe { DestroyWindow(hwnd as HWND).ok().unwrap() };
                self.destroyed = true;
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        if let Mode::Check(hwnd) = self.mode {
            return window(
                drawing(move |_| unsafe {
                    assert_eq!(
                        GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST as u32,
                        0
                    );
                    DestroyWindow(hwnd).ok().unwrap();
                })
                .width(Length::Fill(1.0))
                .height(Length::Fill(1.0)),
            )
            .title_bar(label("Changing frame"))
            .into();
        }
        let window = window(
            button("Resize")
                .id("resize")
                .on_click(cx.message(Message::Start)),
        )
        .always_on_top(self.destroyed || self.restyle && self.mode == Mode::Paint);
        if self.restyle {
            window.title_bar(label("Changing frame")).into()
        } else {
            window.into()
        }
    }
}

fn resize(hwnd: HWND) {
    unsafe {
        SetWindowPos(
            hwnd,
            core::ptr::null_mut(),
            0,
            0,
            420,
            250,
            (SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER) as u32,
        )
        .ok()
        .unwrap();
    }
}

fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rect = RECT::default();
    unsafe { GetClientRect(hwnd, &mut rect) }.ok().unwrap();
    (rect.right, rect.bottom)
}

pub struct Hidden {
    window: Option<HWND>,
    restored: bool,
    resize_first: bool,
}

impl Hidden {
    pub fn new(resize_first: bool) -> Self {
        Self {
            window: None,
            restored: false,
            resize_first,
        }
    }
}

impl Component for Hidden {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {
        if let Some(hwnd) = self.window {
            self.restored = true;
            unsafe { _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        } else {
            self.window = Some(window_handle());
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let content = window(cx.responsive(|this: &Self, size, _| {
            if let Some(hwnd) = this.window {
                assert!(unsafe { IsWindowVisible(hwnd) }.as_bool());
                if this.restored {
                    let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
                    let pixels = (
                        (size.x * scale).round() as i32,
                        (size.y * scale).round() as i32,
                    );
                    assert_eq!(pixels, client_size(hwnd));
                }
            }
            this.content().into()
        }));
        if self.restored {
            content.into()
        } else {
            content.on_close(cx.callback(|_| ())).into()
        }
    }
}

impl Hidden {
    fn content(&self) -> Drawing {
        let hwnd = self.window;
        let restored = self.restored;
        let resize_first = self.resize_first;
        drawing(move |_| unsafe {
            let Some(hwnd) = hwnd else { return };
            assert!(IsWindowVisible(hwnd).as_bool());
            if !restored {
                let original = client_size(hwnd);
                // An unchanged frame keeps its drawing permit. The queued resize can draw
                // immediately, before the posted close request shows the window again.
                if resize_first {
                    resize(hwnd);
                }
                _ = ShowWindow(hwnd, SW_HIDE);
                assert!(!IsWindowVisible(hwnd).as_bool());
                if !resize_first {
                    resize(hwnd);
                }
                assert_ne!(client_size(hwnd), original);
            }
            PostMessageW(hwnd, WM_CLOSE as u32, 0, 0).ok().unwrap();
        })
    }
}

#[derive(Default)]
pub struct Resize {
    window: Option<HWND>,
}

impl Component for Resize {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {
        let hwnd = window_handle();
        unsafe {
            self.window = Some(hwnd);
            // The driver is busy. Queue a resize and leave the client invalid when it draws.
            resize(hwnd);
            InvalidateRect(hwnd, core::ptr::null(), false.into())
                .ok()
                .unwrap();
            assert!(GetUpdateRect(hwnd, core::ptr::null_mut(), false.into()).as_bool());
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let Some(hwnd) = self.window else {
            return button("Resize")
                .id("resize")
                .on_click(cx.message(()))
                .into();
        };
        let first = Cell::new(true);
        drawing(move |_| unsafe {
            if first.replace(false) {
                assert!(!GetUpdateRect(hwnd, core::ptr::null_mut(), false.into()).as_bool());
                InvalidateRect(hwnd, core::ptr::null(), false.into())
                    .ok()
                    .unwrap();
            } else {
                // Only the independent repaint should reach here.
                PostMessageW(hwnd, WM_CLOSE as u32, 0, 0).ok().unwrap();
            }
        })
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
        .into()
    }
}
