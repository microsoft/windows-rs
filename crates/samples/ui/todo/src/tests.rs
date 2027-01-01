use super::*;
use testing::*;

#[test]
fn filtering_keeps_actions_with_the_task_and_counts_all_remaining_tasks() {
    let mut ui = Harness::new(Todo::default()).size(360.0, 320.0);
    ui.find(Query::name("Add your first task above."));
    for title in ["Milk", "Bread"] {
        ui.type_text(title);
        ui.key(VirtualKey::Enter);
    }
    ui.find(Query::name("2 tasks left"));
    ui.click(Query::name("Complete task 1"));
    ui.click(Query::name("Active"));
    ui.find(Query::name("1 task left"));
    assert!(ui.try_find(Query::name("Task 1")).is_none());
    ui.click(Query::name("Complete task 2"));
    ui.find(Query::name("No active tasks."));
    ui.find(Query::name("0 tasks left"));
    ui.click(Query::name("Completed"));
    ui.click(Query::name("Remove task 1"));
    assert_eq!(ui.find(Query::name("Task 2")).text(), Some("Bread"));
    ui.click(Query::name("Complete task 2"));
    ui.find(Query::name("No completed tasks."));
    ui.find(Query::name("1 task left"));
}

#[test]
fn adding_and_promoting_scroll_the_task_into_view() {
    let mut ui = Harness::new(Todo::default()).size(360.0, 320.0);
    ui.click(Query::name("Completed"));
    ui.focus(Query::name("New task"));
    for n in 1..=10 {
        ui.type_text(&format!("Item {n}"));
        ui.key(VirtualKey::Enter);
    }
    assert!(ui.find(Query::name("New task")).is_focused());
    assert!(ui.find(Query::name("Task 10")).is_visible());
    ui.click(Query::name("Move task 10 to top"));
    assert!(ui.find(Query::name("Task 10")).is_visible());
    assert!(ui.find(Query::name("Task 1")).is_visible());
}

#[test]
fn editing_follows_the_item_when_it_moves() {
    let mut ui = Harness::new(Todo::default()).size(520.0, 360.0);
    ui.focus(Query::name("New task"));
    for title in ["Milk", "Bread"] {
        ui.type_text(title);
        ui.key(VirtualKey::Enter);
    }
    let bread = ui.find(Query::name("Task 2"));
    ui.focus(&bread);
    ui.key(VirtualKey::Home);
    ui.key(Shortcut::new(VirtualKey::Right).shift());
    ui.key(Shortcut::new(VirtualKey::Enter).ctrl());
    assert_eq!(ui.component().items[0].title, "Bread");
    assert_eq!(ui.find(&bread).name(), "Task 2");
    assert!(ui.find(&bread).is_focused());
    assert_eq!(ui.find(&bread).selection(), Some(0..1));
    ui.type_text("T");
    ui.click(Query::name("Complete task 2"));
    ui.click(Query::name("Remove task 1"));
    let app = ui.component();
    assert_eq!(app.items.len(), 1);
    assert_eq!(app.items[0].title, "Tread");
    assert!(app.items[0].done);
}
