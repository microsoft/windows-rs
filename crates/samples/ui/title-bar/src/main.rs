#![windows_subsystem = "windows"]

use windows_ui::*;

const FRUIT: [&str; 8] = [
    "Apple", "Banana", "Cherry", "Fig", "Grape", "Lemon", "Mango", "Pear",
];

#[derive(Default)]
struct App {
    search: String,
    opened: Option<&'static str>,
}

#[derive(Clone)]
enum Message {
    Search(String),
    Open(&'static str),
    Back,
}

impl Component for App {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Search(search) => {
                self.search = search;
                self.opened = None;
            }
            Message::Open(fruit) => self.opened = Some(fruit),
            Message::Back => self.opened = None,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let title_bar = row()
            .padding(8.0)
            .spacing(12.0)
            .align(Align::Center)
            .child(
                button("Back")
                    .enabled(self.opened.is_some())
                    .on_click(cx.message(Message::Back)),
            )
            .child(label("Fruit"))
            .child(
                text_field(&self.search)
                    .placeholder("Search")
                    .name("Search")
                    .width(Length::Fill(1.0))
                    .on_change(cx.callback(Message::Search)),
            );
        let content = column().padding(24.0).spacing(8.0).align(Align::Start);
        let content = if let Some(fruit) = self.opened {
            content.child(label(fruit).size(28.0))
        } else {
            let search = self.search.to_lowercase();
            content.children(
                FRUIT
                    .into_iter()
                    .filter(|fruit| fruit.to_lowercase().contains(&search))
                    .map(|fruit| button(fruit).on_click(cx.message(Message::Open(fruit)))),
            )
        };
        window(scroll_view(content)).title_bar(title_bar).into()
    }
}

fn main() -> Result<()> {
    Application::new("Fruit")
        .size(560.0, 420.0)
        .run(App::default())
}

#[test]
fn narrow_window_can_reach_the_last_fruit() {
    let mut ui = testing::Harness::new(App::default()).size(480.0, 360.0);
    ui.assert_labels_fit();
    ui.wheel(testing::Query::name("Apple"), -10.0);
    ui.click(testing::Query::name("Pear"));
    assert_eq!(ui.component().opened, Some("Pear"));
}
