#![windows_subsystem = "windows"]

use std::rc::Rc;
use windows_reactor::*;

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
    Filter(Rc<str>),
    Select(Option<usize>),
    Rename(Rc<str>),
    Add,
    Delete,
}

impl Contacts {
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
    type Input = ();
    type Message = Message;

    fn create(_: &(), _: &ComponentContext<Self>) -> Self {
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

    fn update(&mut self, message: Message, _: &ComponentContext<Self>) {
        match message {
            Message::Filter(filter) => self.filter = filter.to_string(),
            // Selection does not change which contacts are visible. The list reports no selection
            // when the selected contact is filtered out; keep it.
            Message::Select(None) => return,
            Message::Select(Some(row)) => {
                self.selected = Some(self.contacts[self.visible[row]].id);
                return;
            }
            Message::Rename(name) => {
                if let Some(index) = self.selected() {
                    self.contacts[index].name = name.to_string();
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

    fn view(&self, _: &(), context: &mut ViewContext<Self>) -> View {
        let selected_row = self.selected.and_then(|id| {
            self.visible
                .iter()
                .position(|&index| self.contacts[index].id == id)
        });

        let items = self.visible.iter().map(|&index| {
            let contact = &self.contacts[index];
            DataItem::new(contact.id, &contact.name).content(
                Grid::new()
                    .column_spacing(12.0)
                    .columns([GridLength::STAR, GridLength::Pixel(100.0)])
                    .children((
                        TextBlock::new().text(&contact.name),
                        TextBlock::new().grid_column(1).text(contact.city),
                    )),
            )
        });

        let mut detail: Vec<View> = match self.selected() {
            Some(index) => {
                let contact = &self.contacts[index];
                vec![
                    TextBlock::new().text(&contact.name).font_size(20.0).into(),
                    TextBlock::new().text(&contact.email).into(),
                    TextBlock::new().text(contact.city).into(),
                    TextBox::new()
                        .placeholder_text("Name")
                        .text(&contact.name)
                        .on_text_changed(context.callback(Message::Rename))
                        .into(),
                ]
            }
            None => vec![TextBlock::new().text("No contact selected").into()],
        };
        detail.push(
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(8.0)
                .children((
                    Button::new()
                        .content("Add")
                        .on_click(context.message(Message::Add)),
                    Button::new()
                        .content("Delete")
                        .on_click(context.message(Message::Delete)),
                ))
                .into(),
        );

        context.window_visuals(WindowVisuals::new().client_size(720.0, 600.0));
        context.window_frame(
            "Contacts",
            Grid::new()
                .margin(16.0)
                .row_spacing(12.0)
                .column_spacing(16.0)
                .rows([GridLength::Auto, GridLength::STAR])
                .columns([GridLength::STAR, GridLength::Pixel(260.0)])
                .children((
                    TextBox::new()
                        .placeholder_text("Filter by name or city")
                        .text(&self.filter)
                        .on_text_changed(context.callback(Message::Filter)),
                    TextBlock::new()
                        .grid_column(1)
                        .vertical_alignment(VerticalAlignment::Center)
                        .text(format!("{} of {}", self.visible.len(), self.contacts.len())),
                    ListView::new()
                        .grid_row(1)
                        .items(items)
                        .selected_index(selected_row)
                        .on_selection_changed(context.callback(Message::Select)),
                    StackPanel::new()
                        .grid_row(1)
                        .grid_column(1)
                        .spacing(8.0)
                        .children(detail),
                )),
        )
    }
}

fn main() {
    App::run_component::<Contacts>(()).unwrap();
}
