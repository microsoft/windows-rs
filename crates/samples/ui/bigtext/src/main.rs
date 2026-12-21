#![windows_subsystem = "windows"]
use windows_ui::*;

struct Editor {
    text: Rope,
}

impl Component for Editor {
    type Message = Rope;

    fn update(&mut self, text: Rope, _: &mut Context<Self>) {
        self.text = text;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        scroll_view(
            text_area(self.text.clone())
                .name("Text")
                .on_change(cx.callback(|text| text)),
        )
        .height(Length::Fill(1.0))
        .into()
    }
}

fn main() -> Result<()> {
    let text = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    Application::new("bigtext")
        .size(800.0, 600.0)
        .run(Editor { text: text.into() })
}
