#![windows_subsystem = "windows"]

use windows_ui::*;

#[derive(Default)]
struct Hello {
    name: String,
}

impl Component for Hello {
    type Message = String;

    fn update(&mut self, name: String, _: &mut Context<Self>) {
        self.name = name;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let name = if self.name.is_empty() {
            "world"
        } else {
            &self.name
        };
        column()
            .padding(24.0)
            .spacing(12.0)
            .child(label(format!("Hello, {name}!")))
            .child(
                text_field(&self.name)
                    .name("Name")
                    .placeholder("Your name")
                    .on_change(cx.callback(|name| name)),
            )
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Hello")
        .size(320.0, 160.0)
        .run(Hello::default())
}

#[test]
fn greeting() {
    use testing::*;

    let mut ui = Harness::new(Hello::default()).size(320.0, 160.0);
    ui.find(Query::name("Hello, world!"));
    ui.type_text("Rust");
    ui.find(Query::name("Hello, Rust!"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.key(VirtualKey::Backspace);
    ui.find(Query::name("Hello, world!"));
}
