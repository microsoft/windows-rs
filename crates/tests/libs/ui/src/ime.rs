use super::*;

#[expect(clippy::upper_case_acronyms)]
mod bindings {
    include!(concat!(env!("OUT_DIR"), "/ime.rs"));
}
use bindings::*;

#[derive(Default)]
pub struct Fields {
    first: String,
    second: String,
    context: Option<(bool, usize)>,
    disabled: bool,
}

impl Fields {
    pub fn disabled() -> Self {
        unsafe { ImmDisableIME(0).ok().unwrap() };
        Self {
            disabled: true,
            ..Default::default()
        }
    }
}

impl Component for Fields {
    type Message = (bool, String);

    fn start(&mut self, cx: &mut Context<Self>) {
        cx.focus("first");
    }

    fn update(&mut self, (first, text): Self::Message, cx: &mut Context<Self>) {
        let context = unsafe {
            let hwnd = GetActiveWindow();
            assert!(!hwnd.is_null());
            if ImmGetDefaultIMEWnd(hwnd).is_null() {
                // ImmDisableIME suppresses the IME window, not necessarily the default HIMC.
                None
            } else {
                assert!(!self.disabled);
                let context = ImmGetContext(hwnd);
                assert!(!context.is_null());
                ImmReleaseContext(hwnd, context).ok().unwrap();
                Some(context as usize)
            }
        };
        if let Some(context) = context
            && let Some((was_first, previous)) = self.context.replace((first, context))
        {
            if was_first == first {
                assert_eq!(context, previous);
            } else {
                assert_ne!(context, previous);
            }
        }
        if first {
            self.first = text;
            cx.focus("second");
        } else {
            self.second = text;
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .child(
                text_field(self.first.clone())
                    .id("first")
                    .on_change(cx.callback(|s| (true, s))),
            )
            .child(
                text_field(self.second.clone())
                    .id("second")
                    .on_change(cx.callback(|s| (false, s))),
            )
            .into()
    }
}
