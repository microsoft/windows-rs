#![windows_subsystem = "windows"]

use windows_ui::*;

#[derive(Default)]
struct Controls {
    checked: bool,
    volume: f64,
    extra: bool,
    name: String,
    fruit: Option<usize>,
    details: bool,
    visits: u32,
    notes: String,
    confirming: bool,
    edited: bool,
    closing: bool,
}

#[derive(Clone)]
enum Message {
    Check(bool),
    Volume(f64),
    Add,
    Name(String),
    Fruit(usize),
    Details(bool),
    Visit,
    Notes(String),
    Confirm(bool),
    Discard,
    Close,
}

impl Component for Controls {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Check(checked) => self.checked = checked,
            Message::Volume(volume) => self.volume = volume,
            Message::Add => self.extra = true,
            Message::Name(name) => self.name = name,
            Message::Fruit(fruit) => self.fruit = Some(fruit),
            Message::Details(details) => self.details = details,
            Message::Visit => self.visits += 1,
            Message::Notes(notes) => {
                self.notes = notes;
                self.edited = true;
            }
            Message::Confirm(confirming) => {
                self.confirming = confirming;
                self.closing = false;
            }
            Message::Discard => {
                self.notes.clear();
                self.edited = false;
                self.confirming = false;
                if self.closing {
                    cx.exit();
                }
            }
            // Edited notes are confirmed before closing.
            Message::Close if self.edited => {
                self.confirming = true;
                self.closing = true;
            }
            Message::Close => cx.exit(),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut root = column()
            .padding(24.0)
            .spacing(12.0)
            .child(
                check_box(self.checked, "Remember me")
                    .id("check")
                    .on_change(cx.callback(Message::Check)),
            )
            .child(button("Add").id("add").on_click(cx.message(Message::Add)))
            .child(button("Disabled").id("disabled").enabled(false))
            .child(
                slider(self.volume, 0.0..=100.0)
                    .id("volume")
                    .name("Volume")
                    .on_change(cx.callback(Message::Volume)),
            )
            .child(label(format!("Volume {}", self.volume)).id("volume-label"))
            .child(
                text_field(self.name.clone())
                    .id("name")
                    .name("Name")
                    .on_change(cx.callback(Message::Name)),
            )
            .child(label(format!("Hello {}", self.name)).id("greeting"))
            .child(text_field("Read only").id("fixed"))
            .child(
                combo_box(["Apple", "Pear"], self.fruit)
                    .id("fruit")
                    .name("Fruit")
                    .on_select(cx.callback(Message::Fruit)),
            )
            .child(
                expander("Details", self.details, label("Shown"))
                    .on_toggle(cx.callback(Message::Details)),
            )
            .child(
                label("Visit the ")
                    .span(span("site").on_click(cx.message(Message::Visit)))
                    .span(format!(", visited {}", self.visits))
                    .id("visits"),
            )
            .child(
                scroll_view(
                    text_area(self.notes.clone())
                        .id("notes")
                        .name("Notes")
                        .on_change(cx.callback(Message::Notes)),
                )
                .height(Length::Fixed(60.0)),
            )
            .child(
                button("Discard notes")
                    .id("discard")
                    .on_click(cx.message(Message::Confirm(true))),
            )
            .children(self.confirming.then(|| {
                dialog("Discard notes?", label("The notes are cleared.").wrap())
                    .id("dialog")
                    .primary_button("Discard", cx.message(Message::Discard))
                    .close_button("Keep")
                    .on_close(cx.message(Message::Confirm(false)))
            }));
        if self.extra {
            root = root.child(label("Extra").id("extra"));
        }
        let window = window(root).on_close(cx.callback(|_| Message::Close));
        if self.edited {
            window.title("windows-ui test fixture (edited)").into()
        } else {
            window.into()
        }
    }
}

fn main() -> Result<()> {
    Application::new("windows-ui test fixture")
        .size(400.0, 700.0)
        .run(Controls {
            notes: (1..=20)
                .map(|line| format!("line {line}\n"))
                .collect::<String>()
                + "last",
            ..Default::default()
        })
}
