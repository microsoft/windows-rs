#![windows_subsystem = "windows"]

//! The list shows matching contact IDs. The editor belongs to the selected contact,
//! even when an edit takes it out of the search results.

use std::collections::BTreeMap;
use windows_ui::*;

#[cfg(test)]
mod tests;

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

#[derive(Default)]
struct Contact {
    name: String,
    email: String,
    city: String,
}

impl Contact {
    fn sample(id: usize) -> Self {
        let first = FIRST[id % FIRST.len()];
        let last = LAST[id / FIRST.len() % LAST.len()];
        Self {
            name: format!("{first} {last}"),
            email: format!("{first}.{last}{id}@example.com").to_lowercase(),
            city: CITIES[id * 7 % CITIES.len()].into(),
        }
    }

    fn matches(&self, filter: &str) -> bool {
        filter.is_empty()
            || self.name.to_lowercase().contains(filter)
            || self.email.to_lowercase().contains(filter)
            || self.city.to_lowercase().contains(filter)
    }
}

struct Contacts {
    contacts: BTreeMap<usize, Contact>,
    filter: String,
    visible: Vec<usize>,
    selected: Option<usize>,
    next_id: usize,
}

#[derive(Clone, Copy)]
enum Field {
    Name,
    Email,
    City,
}

#[derive(Clone)]
enum Message {
    Filter(String),
    Select(usize),
    Edit(usize, Field, String),
    Add,
    Delete,
}

impl Contacts {
    fn new() -> Self {
        Self {
            contacts: (0..COUNT).map(|id| (id, Contact::sample(id))).collect(),
            filter: String::new(),
            visible: (0..COUNT).collect(),
            selected: None,
            next_id: COUNT,
        }
    }

    fn search(&mut self, text: String) {
        self.filter = text;
        let filter = self.filter.to_lowercase();
        self.visible.clear();
        self.visible.extend(
            self.contacts
                .iter()
                .filter_map(|(&id, contact)| contact.matches(&filter).then_some(id)),
        );
    }
}

impl Component for Contacts {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Filter(text) => self.search(text),
            Message::Select(row) => self.selected = Some(self.visible[row]),
            Message::Edit(id, field, text) => {
                let Some(contact) = self.contacts.get_mut(&id) else {
                    return;
                };
                match field {
                    Field::Name => contact.name = text,
                    Field::Email => contact.email = text,
                    Field::City => contact.city = text,
                }
                // Only this contact can enter or leave the filtered list.
                let matches = contact.matches(&self.filter.to_lowercase());
                match self.visible.binary_search(&id) {
                    Ok(row) if !matches => {
                        self.visible.remove(row);
                    }
                    Err(row) if matches => self.visible.insert(row, id),
                    _ => {}
                }
            }
            Message::Add => {
                let id = self.next_id;
                self.next_id += 1;
                self.contacts.insert(id, Contact::default());
                self.selected = Some(id);
                self.search(String::new());
                cx.focus("name");
                cx.reveal("contacts");
            }
            Message::Delete => {
                if let Some(id) = self.selected.take() {
                    self.contacts.remove(&id);
                    self.visible.retain(|&other| other != id);
                    cx.focus("search");
                }
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let total = self.contacts.len();
        let count = if self.filter.is_empty() {
            total.to_string()
        } else {
            format!("{} of {total}", self.visible.len())
        };
        let header = row()
            .align(Align::Center)
            .spacing(12.0)
            .child(
                label("Contacts")
                    .size(Metric::TitleFontSize)
                    .width(Length::Fill(1.0)),
            )
            .child(label(count).color(Color::TextSecondary));
        let search = row()
            .spacing(8.0)
            .child(
                text_field(&self.filter)
                    .width(Length::Fill(1.0))
                    .id("search")
                    .name("Search contacts")
                    .placeholder("Search by name, email or city")
                    .on_change(cx.callback(Message::Filter)),
            )
            .child(button("Add").accent().on_click(cx.message(Message::Add)));
        let detail = match self.selected {
            Some(id) => self.contacts[&id].editor(id, cx),
            None => column()
                .spacing(8.0)
                .child(label("No contact selected").wrap())
                .child(
                    label("Select a contact or add a new one.")
                        .wrap()
                        .color(Color::TextSecondary),
                ),
        };
        let card = column()
            .padding(16.0)
            .corner_radius(Metric::OverlayCornerRadius)
            .style(
                Style::new()
                    .fill(Color::ControlFill)
                    .stroke(Color::ControlStroke),
            )
            .child(detail);
        let page = column()
            .padding(16.0)
            .spacing(12.0)
            .child(header)
            .child(search)
            .child(
                row()
                    .spacing(16.0)
                    .height(Length::Fill(1.0))
                    .child(self.results(cx))
                    .child(scroll_view(card).width(Length::Fill(1.0))),
            );
        window(page).min_width(400.0).min_height(320.0).into()
    }
}

impl Contacts {
    fn results(&self, cx: &ViewContext<Self>) -> Element {
        if self.visible.is_empty() {
            return column()
                .width(Length::Fill(1.0))
                .padding(12.0)
                .child(
                    label("No matching contacts")
                        .wrap()
                        .color(Color::TextSecondary),
                )
                .into();
        }
        let selected = self
            .selected
            .and_then(|id| self.visible.binary_search(&id).ok());
        cx.list(self.visible.len(), 56.0, |app, index, _| {
            let id = app.visible[index];
            app.contacts[&id].row().key(id).into()
        })
        .width(Length::Fill(1.0))
        .id("contacts")
        .name("Contacts")
        .selected(selected)
        .on_select(cx.callback(Message::Select))
        .into()
    }
}

impl Contact {
    fn title(&self) -> &str {
        if self.name.trim().is_empty() {
            "New contact"
        } else {
            &self.name
        }
    }

    fn row(&self) -> Stack {
        let initials: String = self
            .title()
            .split_whitespace()
            .take(2)
            .filter_map(|word| word.chars().next())
            .collect();
        let badge = row()
            .width(Length::Fixed(36.0))
            .height(Length::Fixed(36.0))
            .corner_radius(18.0)
            .align(Align::Center)
            .justify(Align::Center)
            .style(Style::new().fill(Color::SubtleFillSelected))
            .child(label(initials).color(Color::AccentText));
        row()
            .padding_xy(8.0, 0.0)
            .spacing(10.0)
            .align(Align::Center)
            .child(badge)
            .child(
                column()
                    .width(Length::Fill(1.0))
                    .child(label(self.title()).ellipsis())
                    .child(label(&self.city).color(Color::TextSecondary).ellipsis()),
            )
    }

    fn editor(&self, id: usize, cx: &ViewContext<Contacts>) -> Stack {
        let field = |title: &'static str, value: &String, field: Field| {
            column()
                .spacing(4.0)
                .child(label(title).color(Color::TextSecondary))
                .child(
                    text_field(value)
                        .name(title)
                        .on_change(cx.callback(move |text| Message::Edit(id, field, text))),
                )
        };
        column()
            .key(id)
            .spacing(12.0)
            .child(
                label(self.title())
                    .size(Metric::SubtitleFontSize)
                    .ellipsis(),
            )
            .child(field("Contact name", &self.name, Field::Name).id("name"))
            .child(field("Email", &self.email, Field::Email))
            .child(field("City", &self.city, Field::City))
            .child(row().child(button("Delete").on_click(cx.message(Message::Delete))))
    }
}

fn main() -> Result<()> {
    Application::new("Contacts")
        .size(720.0, 600.0)
        .run(Contacts::new())
}
