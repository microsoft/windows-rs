use super::*;
use std::cell::Cell;

#[expect(clippy::upper_case_acronyms)]
mod bindings {
    include!(concat!(env!("OUT_DIR"), "/resize.rs"));
}
use bindings::*;

#[derive(Default)]
pub struct Resize {
    window: Option<HWND>,
}

impl Component for Resize {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).unwrap();
        let hwnd = line.trim().parse::<usize>().unwrap() as HWND;
        unsafe {
            let mut owner = 0;
            GetWindowThreadProcessId(hwnd, &mut owner);
            assert_eq!(owner, std::process::id());
            self.window = Some(hwnd);
            // The driver is busy. Queue a resize and leave the client invalid when it draws.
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
