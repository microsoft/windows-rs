use super::*;
use testing::*;

fn action(name: &str) -> Query {
    Query::role(Role::Button).inside(Query::role(Role::ListItem).and(Query::name(name)))
}

fn status(name: &str, text: &str) -> Query {
    Query::name(text).inside(Query::role(Role::ListItem).and(Query::name(name)))
}

#[test]
fn a_failed_transfer_can_retry_while_another_finishes() {
    let mut ui = Harness::new(Downloads::new()).size(640.0, 480.0);
    ui.click(action("Music.mp3"));
    ui.click(action("Notes.pdf"));
    ui.advance(Duration::from_secs(2));
    ui.find(status("Music.mp3", "25%"));
    ui.advance(Duration::from_secs(2));
    ui.find(status("Music.mp3", "Connection lost"));
    ui.find(status("Notes.pdf", "50%"));
    assert_eq!(ui.find(action("Music.mp3")).name(), "Retry");
    ui.click(action("Music.mp3"));
    ui.find(status("Music.mp3", "0%"));
    ui.advance(Duration::from_secs(4));
    ui.find(status("Notes.pdf", "Completed"));
    ui.find(status("Music.mp3", "50%"));
    ui.advance(Duration::from_secs(4));
    ui.find(status("Music.mp3", "Completed"));
}

#[test]
fn cancel_stops_the_producer_and_retry_owns_fresh_progress() {
    let mut ui = Harness::new(Downloads::new()).size(640.0, 480.0);
    ui.click(action("Photos.zip"));
    ui.advance(Duration::from_secs(2));
    let progress = match &ui.component().files[0].state {
        State::Running { percent, .. } => percent.clone(),
        _ => panic!(),
    };
    ui.click(action("Photos.zip"));
    ui.click(action("Photos.zip"));
    ui.advance(Duration::from_secs(6));
    assert_eq!(progress.get(), 25);
    ui.find(status("Photos.zip", "75%"));
    ui.click(action("Photos.zip"));
    assert!(ui.component().refresh.is_none());
}

#[test]
fn sorting_keeps_offscreen_focus_separate_from_selection() {
    let mut app = Downloads::new();
    for n in 0..30 {
        app.add(format!("File {n}.txt"));
    }
    app.add("Video.mp4".into());
    let mut ui = Harness::new(app).size(640.0, 480.0);
    ui.send(Message::Select(1));
    let selected = ui.component().selected;
    ui.focus(action("Video.mp4"));
    // Sort without moving focus to the toolbar.
    ui.send(Message::Sort);
    assert!(ui.find(action("File 0.txt")).is_visible());
    ui.key(VirtualKey::Space);
    ui.advance(Duration::from_secs(8));
    assert_eq!(ui.component().selected, selected);
    ui.send(Message::Sort);
    assert_eq!(ui.find(action("Video.mp4")).name(), "Download again");
    assert_eq!(ui.find(action("File 29.txt")).name(), "Download");
}

#[test]
fn cancel_and_retry_affect_only_one_download() {
    let mut ui = Harness::new(Downloads::new()).size(640.0, 480.0);
    ui.click(action("Photos.zip"));
    ui.click(action("Notes.pdf"));
    ui.advance(Duration::from_secs(1));
    ui.click(Query::name("Sort by name"));
    assert_eq!(ui.find(action("Photos.zip")).name(), "Cancel");
    ui.click(action("Photos.zip"));
    assert_eq!(ui.find(action("Photos.zip")).name(), "Retry");
    ui.advance(Duration::from_secs(1));
    assert_eq!(ui.find(action("Photos.zip")).name(), "Retry");
    ui.click(action("Photos.zip"));
    ui.advance(Duration::from_secs(6));
    ui.click(Query::name("Clear completed"));
    assert!(ui.try_find(action("Notes.pdf")).is_none());
    assert_eq!(ui.find(action("Photos.zip")).name(), "Cancel");
    ui.advance(Duration::from_secs(2));
    assert!(ui.find(Query::name("Clear completed")).is_enabled());
    ui.click(Query::name("Clear completed"));
    assert!(ui.try_find(action("Photos.zip")).is_none());
    assert_eq!(ui.find(action("Music.mp3")).name(), "Download");
}

#[test]
fn adding_a_download_keeps_the_draft_ready_and_the_action_visible() {
    let mut ui = Harness::new(Downloads::new()).size(640.0, 480.0).scale(1.5);
    ui.focus(Query::role(Role::Edit));
    ui.type_text("Report.pdf");
    ui.key(VirtualKey::Enter);
    let ui = ui.size(360.0, 480.0);
    assert!(ui.find(Query::role(Role::Edit)).is_focused());
    assert_eq!(ui.find(Query::role(Role::Edit)).text(), Some(""));
    let cancel = ui.find(action("Report.pdf"));
    assert_eq!(cancel.name(), "Cancel");
    assert!(cancel.is_visible() && cancel.bounds().right <= 360.0);
    assert!(
        ui.find(Query::role(Role::Text).and(Query::name("Report.pdf")))
            .is_visible()
    );
}
