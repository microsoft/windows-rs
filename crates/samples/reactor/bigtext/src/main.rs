#![windows_subsystem = "windows"]
use windows_reactor::*;

struct Editor {
    text: String,
}

impl Component for Editor {
    type Message = String;
    type Input = String;

    fn create(input: &String, _: &ComponentContext<Self>) -> Self {
        Self {
            text: input.clone(),
        }
    }

    fn update(&mut self, text: String, _: &ComponentContext<Self>) {
        self.text = text;
    }

    fn view(&self, _: &Self::Input, context: &mut ViewContext<Self>) -> View {
        TextBox::new()
            .text(self.text.clone())
            .accepts_return(true)
            .text_wrapping(TextWrapping::Wrap)
            .on_text_changed(context.callback(|value: std::rc::Rc<str>| value.to_string()))
            .into()
    }
}

fn main() {
    let text = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    App::run_component::<Editor>(text).unwrap();
}
