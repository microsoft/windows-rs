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

    fn matches(&self, filter: &str) -> bool {
        filter.is_empty()
            || self.name.to_lowercase().contains(filter)
            || self.city.to_lowercase().contains(filter)
    }
}

struct Contacts {
    // New IDs are appended, so deleting a contact preserves ID order.
    contacts: Vec<Contact>,
    filter: String,
    // Matching indices in contact order.
    visible: Vec<usize>,
    selected: Option<u64>,
    next_id: u64,
}

#[derive(Clone)]
enum Message {
    Filter(String),
    Select(usize),
    Rename(u64, String),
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
        self.visible.clear();
        self.visible.extend(
            (0..self.contacts.len()).filter(|&index| self.contacts[index].matches(&filter)),
        );
    }

    fn index(&self, id: u64) -> Option<usize> {
        self.contacts
            .binary_search_by_key(&id, |contact| contact.id)
            .ok()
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
            Message::Rename(id, name) => {
                let Some(index) = self.index(id) else {
                    return;
                };
                let contact = &mut self.contacts[index];
                contact.name = name;
                // Only this contact can enter or leave the filtered list.
                let matches = contact.matches(&self.filter.to_lowercase());
                match self.visible.binary_search(&index) {
                    Ok(row) if !matches => {
                        self.visible.remove(row);
                    }
                    Err(row) if matches => self.visible.insert(row, index),
                    _ => {}
                }
                return;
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
                if let Some(index) = self.selected.and_then(|id| self.index(id)) {
                    self.contacts.remove(index);
                    self.selected = None;
                }
            }
        }
        self.refresh();
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let selected = self.selected.and_then(|id| self.index(id));
        let selected_row = selected.and_then(|index| self.visible.binary_search(&index).ok());

        let mut detail = column().width(Length::Fill(1.0)).spacing(8.0);
        detail = match selected {
            Some(index) => {
                let contact = &self.contacts[index];
                let id = contact.id;
                detail
                    .child(
                        label(contact.name.clone())
                            .size(Metric::SubtitleFontSize)
                            .ellipsis(),
                    )
                    .child(label(contact.email.clone()).wrap())
                    .child(label(contact.city))
                    .child(
                        text_field(contact.name.clone())
                            .key(id)
                            .name("Contact name")
                            .placeholder("Name")
                            .on_change(cx.callback(move |name| Message::Rename(id, name))),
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
                        .enabled(selected.is_some())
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
                            .width(Length::Fill(1.0)),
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
                                    .child(
                                        label(contact.name.clone())
                                            .width(Length::Fill(1.0))
                                            .ellipsis(),
                                    )
                                    .child(label(contact.city))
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

#[test]
fn a_narrow_list_still_shows_who_is_being_edited() {
    use testing::*;

    let mut ui = Harness::new(Contacts::new()).size(720.0, 600.0).scale(1.5);
    let name = Query::name("Avery Abbott").inside(Query::role(Role::ListItem));
    ui.click(name.clone());
    ui.focus(Query::name("Contact name"));
    let mut ui = ui.size(400.0, 480.0);
    assert!(ui.find(name).is_visible());
    assert!(ui.find(Query::name("Contact name")).is_focused());
    ui.click(Query::name("Delete"));
    assert!(ui.find(Query::name("No contact selected")).is_visible());
}

#[test]
fn a_late_edit_cannot_rename_the_current_selection() {
    let mut ui = testing::Harness::new(Contacts::new());
    let name = ui.component().contacts[1].name.clone();
    ui.send(Message::Select(0));
    ui.send(Message::Select(1));
    ui.send(Message::Rename(0, "Edited".into()));
    assert_eq!(ui.component().contacts[0].name, "Edited");
    assert_eq!(ui.component().contacts[1].name, name);
}

#[test]
fn editing_a_contact_out_of_the_filter_keeps_its_editor() {
    use testing::*;

    let mut ui = Harness::new(Contacts::new()).size(720.0, 600.0);
    ui.focus(Query::role(Role::Edit));
    ui.type_text("Avery Abbott");
    let rows = Query::role(Role::ListItem);
    ui.wheel(Query::name("Contacts"), -1.0);
    let before = ui.find_all(&rows);
    let edited = &before[1];
    let next = &before[2];
    let position = edited.position().unwrap().0;
    assert!(position > 2);
    ui.click(edited);
    let field = ui.find(Query::name("Contact name"));
    ui.focus(&field);
    ui.key(VirtualKey::Home);
    ui.key(VirtualKey::Delete);
    assert!(ui.try_find(edited).is_none());
    assert_eq!(ui.find(next).position().unwrap().0, position);
    assert!(
        ui.find_all(&rows)
            .iter()
            .all(|row| row.selected() == Some(false))
    );
    assert!(ui.find(&field).is_focused());
    assert_eq!(ui.find(&field).text(), Some("very Abbott"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'Z')).ctrl());
    assert_eq!(ui.find(&field).text(), Some("Avery Abbott"));
    assert_eq!(
        ui.find(rows.and(Query::selected(true)))
            .position()
            .unwrap()
            .0,
        position
    );
    assert_eq!(ui.find(next).position().unwrap().0, position + 1);
}

#[test]
fn undo_belongs_to_the_contact_even_when_names_match() {
    use windows_ui::testing::*;

    let mut ui = Harness::new(Contacts::new()).size(720.0, 600.0);
    let rows = ui.find_all(&Query::role(Role::ListItem));
    let name = ui.component().contacts[1].name.clone();
    ui.click(&rows[0]);
    ui.click(Query::name("Contact name"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.type_text(&name);
    assert_eq!(ui.component().contacts[0].name, name);
    ui.click(&rows[1]);
    ui.click(Query::name("Contact name"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'Z')).ctrl());
    assert_eq!(ui.component().contacts[1].name, name);
}
