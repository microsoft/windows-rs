#![windows_subsystem = "windows"]

use windows_ui::*;

const FIRST: [&str; 16] = [
    "Avery", "Blake", "Carmen", "Diego", "Elena", "Farah", "Gavin", "Harper", "Ivan", "Jada",
    "Kenji", "Lena", "Mina", "Noah", "Omar", "Priya",
];
const LAST: [&str; 25] = [
    "Abbott", "Barnes", "Castro", "Dalton", "Ellis", "Fischer", "Garcia", "Hughes", "Ibarra",
    "Jensen", "Khan", "Lopez", "Moreau", "Nakamura", "Olsen", "Patel", "Quinn", "Reyes", "Sato",
    "Turner", "Ueda", "Varga", "Walsh", "Young", "Zhang",
];
const CITIES: [&str; 8] = [
    "Seattle", "Lisbon", "Osaka", "Nairobi", "Toronto", "Berlin", "Lima", "Sydney",
];
const COUNT: usize = 10_000;

struct Contact {
    id: u64,
    name: String,
    email: String,
    city: &'static str,
}

impl Contact {
    fn new(id: u64) -> Self {
        let first = FIRST[id as usize % FIRST.len()];
        let last = LAST[id as usize / FIRST.len() % LAST.len()];
        Self {
            id,
            name: format!("{first} {last}"),
            email: format!("{first}.{last}{id}@example.com").to_lowercase(),
            city: CITIES[id as usize * 7 % CITIES.len()],
        }
    }
}

struct Contacts {
    contacts: Vec<Contact>,
    filter: String,
    visible: Vec<usize>,
    selected: Option<u64>,
    next_id: u64,
}

#[derive(Clone)]
enum Message {
    Filter(String),
    Select(usize),
    Rename(String),
    Add,
    Delete,
}

impl Contacts {
    fn new() -> Self {
        let mut contacts = Self {
            contacts: (0..COUNT as u64).map(Contact::new).collect(),
            filter: String::new(),
            visible: Vec::new(),
            selected: None,
            next_id: COUNT as u64,
        };
        contacts.refresh();
        contacts
    }

    fn refresh(&mut self) {
        let filter = self.filter.to_lowercase();
        self.visible = (0..self.contacts.len())
            .filter(|&index| {
                let contact = &self.contacts[index];
                contact.name.to_lowercase().contains(&filter)
                    || contact.city.to_lowercase().contains(&filter)
            })
            .collect();
    }

    fn selected(&self) -> Option<usize> {
        let id = self.selected?;
        self.contacts.iter().position(|contact| contact.id == id)
    }
}

impl Component for Contacts {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Filter(filter) => self.filter = filter,
            // Selection does not change which contacts are visible.
            Message::Select(row) => {
                self.selected = Some(self.contacts[self.visible[row]].id);
                return;
            }
            Message::Rename(name) => {
                if let Some(index) = self.selected() {
                    self.contacts[index].name = name;
                }
            }
            Message::Add => {
                let mut contact = Contact::new(self.next_id);
                contact.name = "New contact".to_string();
                self.selected = Some(contact.id);
                self.next_id += 1;
                self.contacts.push(contact);
                self.filter.clear();
            }
            Message::Delete => {
                if let Some(index) = self.selected() {
                    self.contacts.remove(index);
                    self.selected = None;
                }
            }
        }
        self.refresh();
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let selected_row = self.selected.and_then(|id| {
            self.visible
                .iter()
                .position(|&index| self.contacts[index].id == id)
        });

        let mut detail = column().width(Length::Fixed(260.0)).spacing(8.0);
        detail = match self.selected() {
            Some(index) => {
                let contact = &self.contacts[index];
                detail
                    .child(label(contact.name.clone()).size(Metric::SubtitleFontSize))
                    .child(label(contact.email.clone()))
                    .child(label(contact.city))
                    .child(
                        text_field(contact.name.clone())
                            .placeholder("Name")
                            .on_change(cx.callback(Message::Rename)),
                    )
            }
            None => detail.child(label("No contact selected")),
        };
        detail = detail.child(
            row()
                .spacing(8.0)
                .child(button("Add").on_click(cx.message(Message::Add)))
                .child(
                    button("Delete")
                        .enabled(self.selected().is_some())
                        .on_click(cx.message(Message::Delete)),
                ),
        );

        column()
            .padding(16.0)
            .spacing(12.0)
            .child(
                row()
                    .spacing(16.0)
                    .align(Align::Center)
                    .child(
                        text_field(self.filter.clone())
                            .placeholder("Filter by name or city")
                            .width(Length::Fill(1.0))
                            .on_change(cx.callback(Message::Filter)),
                    )
                    .child(
                        label(format!("{} of {}", self.visible.len(), self.contacts.len()))
                            .width(Length::Fixed(260.0)),
                    ),
            )
            .child(
                row()
                    .spacing(16.0)
                    .height(Length::Fill(1.0))
                    .child(
                        cx.list(
                            self.visible.len(),
                            Metric::ControlHeight,
                            |app: &Self, index, _| {
                                let contact = &app.contacts[app.visible[index]];
                                row()
                                    .key(contact.id)
                                    .padding(6.0)
                                    .spacing(12.0)
                                    .child(label(contact.name.clone()).width(Length::Fill(1.0)))
                                    .child(label(contact.city).width(Length::Fixed(100.0)))
                                    .into()
                            },
                        )
                        .name("Contacts")
                        .width(Length::Fill(1.0))
                        .selected(selected_row)
                        .on_select(cx.callback(Message::Select)),
                    )
                    .child(detail),
            )
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Contacts")
        .size(720.0, 600.0)
        .run(Contacts::new())
}
