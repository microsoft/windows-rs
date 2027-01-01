use super::*;
use testing::*;

fn field(name: &str) -> Query {
    Query::name(name).and(Query::role(Role::Edit))
}

#[test]
fn a_narrow_list_still_shows_who_is_being_edited() {
    let mut ui = Harness::new(Contacts::new()).size(720.0, 600.0).scale(1.5);
    let name = Query::name("Avery Abbott").inside(Query::role(Role::ListItem));
    ui.click(name.clone());
    ui.focus(field("Contact name"));
    let mut ui = ui.size(400.0, 480.0);
    assert!(ui.find(name).is_visible());
    assert!(ui.find(field("Contact name")).is_focused());
    ui.click(Query::name("Delete"));
    assert!(ui.find(Query::name("No contact selected")).is_visible());
}

#[test]
fn a_late_edit_cannot_rename_the_current_selection() {
    let mut ui = Harness::new(Contacts::new());
    let name = ui.component().contacts[&1].name.clone();
    ui.send(Message::Select(0));
    ui.send(Message::Select(1));
    ui.send(Message::Edit(0, Field::Name, "Edited".into()));
    assert_eq!(ui.component().contacts[&0].name, "Edited");
    assert_eq!(ui.component().contacts[&1].name, name);
}

#[test]
fn editing_a_contact_out_of_the_filter_keeps_its_editor() {
    let mut ui = Harness::new(Contacts::new()).size(720.0, 600.0);
    ui.focus(Query::role(Role::Edit));
    ui.type_text("Avery Abbott");
    let rows = Query::role(Role::ListItem);
    ui.wheel(Query::role(Role::List), -1.0);
    let before = ui.find_all(&rows);
    let edited = &before[1];
    let next = &before[2];
    let position = edited.position().unwrap().0;
    assert!(position > 2);
    ui.click(edited);
    let field = ui.find(field("Contact name"));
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
    let mut ui = Harness::new(Contacts::new()).size(720.0, 600.0);
    let rows = ui.find_all(&Query::role(Role::ListItem));
    let name = ui.component().contacts[&1].name.clone();
    ui.click(&rows[0]);
    ui.click(field("Contact name"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.type_text(&name);
    assert_eq!(ui.component().contacts[&0].name, name);
    ui.click(&rows[1]);
    ui.click(field("Contact name"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'Z')).ctrl());
    assert_eq!(ui.component().contacts[&1].name, name);
}

#[test]
fn add_opens_a_blank_contact_and_delete_returns_to_search() {
    let mut ui = Harness::new(Contacts::new()).size(400.0, 480.0);
    assert!(ui.find(field("Search contacts")).is_focused());
    ui.type_text("No such person");
    ui.find(Query::name("No matching contacts"));
    ui.click(Query::name("Add"));
    assert!(ui.find(field("Contact name")).is_focused());
    for name in ["Contact name", "Email", "City"] {
        assert_eq!(ui.find(field(name)).text(), Some(""));
    }
    ui.type_text("Ada Lovelace");
    ui.key(VirtualKey::Tab);
    ui.type_text("ada@example.com");
    ui.key(VirtualKey::Tab);
    ui.type_text("London");
    let selected = Query::role(Role::ListItem).and(Query::selected(true));
    assert!(
        ui.find(Query::name("Ada Lovelace").inside(selected.clone()))
            .is_visible()
    );
    ui.find(Query::name("London").inside(selected));
    ui.click(Query::name("Delete"));
    assert!(ui.find(Query::name("Search contacts")).is_focused());
    ui.find(Query::name("No contact selected"));
    ui.type_text("ada@example.com");
    ui.find(Query::name("No matching contacts"));
}

#[test]
fn editing_the_only_email_match_keeps_the_editor_and_undo_restores_the_row() {
    let mut ui = Harness::new(Contacts::new()).size(720.0, 600.0);
    ui.focus(Query::role(Role::Edit));
    ui.type_text("AVERY.ABBOTT0@");
    let rows = Query::role(Role::ListItem);
    assert_eq!(ui.find_all(&rows).len(), 1);
    ui.click(rows.clone());
    let email = ui.find(field("Email"));
    ui.focus(&email);
    ui.key(VirtualKey::Home);
    ui.key(VirtualKey::Delete);
    ui.find(Query::name("No matching contacts"));
    assert!(ui.find(&email).is_focused());
    ui.key(Shortcut::new(VirtualKey::Letter(b'Z')).ctrl());
    ui.find(rows.and(Query::selected(true)));
    assert_eq!(ui.find(&email).text(), Some("avery.abbott0@example.com"));
}
