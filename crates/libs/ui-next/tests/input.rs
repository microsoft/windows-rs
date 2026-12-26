#[path = "../src/input/mod.rs"]
mod input;
use input::{Effect, Input, Targets};
use windows_ui_next::{Event, Role, TextEdit};

type Id = char;
impl Targets for [(Id, Option<Role>); 2] {
    fn len(&self) -> usize {
        2
    }
    fn target(&self, index: usize) -> Option<Role> {
        self[index].1
    }
    fn text(&self, index: usize) -> Option<&str> {
        (self[index].1 == Some(Role::Field)).then_some("model")
    }
    fn index(&self, id: Id) -> Option<usize> {
        self.iter().position(|&(x, _)| x == id)
    }

    fn id(&self, index: usize) -> Id {
        self[index].0
    }
}

#[test]
fn suspension_cancels_the_press_and_entry_does_not_steal_existing_focus() {
    let rows = [('a', Some(Role::Button)), ('b', Some(Role::Button))];
    let mut input = Input::default();
    input.enter(&rows);
    assert_eq!(input.focus(), Some('a'));
    input.route(Event::Down(0, 0), Some('a'), &rows);
    input.suspend('b');
    input.enter(&rows);
    assert_eq!(input.focus(), Some('b'));
    assert_eq!(input.route(Event::Up(0, 0), Some('a'), &rows), Effect::None);
    assert_eq!(input.route(Event::Escape, None, &rows), Effect::Dismiss);
}

#[test]
fn retained_id_resolves_the_current_target_after_reorder() {
    let mut input = Input::default();
    let old = [('a', Some(Role::Button)), ('b', None)];
    let moved = [old[1], old[0]];
    input.route(Event::Down(0, 0), Some('a'), &old);
    input.retain(&moved);
    assert!(input.pressed('a'));
    let effect = input.route(Event::Up(0, 0), Some('a'), &moved);
    assert!(matches!(
        effect,
        Effect::Activate {
            index: 1,
            reveal: false
        }
    ));
    assert_eq!(input.focus(), Some('a'));
}

#[test]
fn a_rejected_id_is_not_a_background_click() {
    let mut input = Input::default();
    let rows = [('x', Some(Role::Button)), ('y', None)];
    for rejected in ['y', 'z'] {
        input.route(Event::Down(0, 0), Some('x'), &rows);
        input.route(Event::Down(0, 0), Some(rejected), &rows);
        assert_eq!(input.focus(), Some('x'));
        assert!(!input.pressed('x'));
    }
    input.route(Event::Down(0, 0), None, &rows);
    assert_eq!(input.focus(), None);
}

#[test]
fn minimizing_cancels_a_press_while_scrolling_alone_does_not() {
    let mut input = Input::default();
    let rows = [('x', Some(Role::Button)), ('y', Some(Role::Button))];
    input.route(Event::Down(0, 0), Some('x'), &rows);
    assert!(matches!(
        input.route(Event::Scroll(44), None, &rows),
        Effect::Scroll(44)
    ));
    assert!(input.pressed('x'));
    assert!(matches!(
        input.route(Event::Resize(0, 0), None, &rows),
        Effect::Resize(0, 0)
    ));
    assert!(!input.pressed('x'));
    assert_eq!(input.focus(), Some('x'));
}

#[test]
fn edit_is_only_a_proposal_until_the_next_declaration() {
    let mut input = Input::default();
    let rows = [('x', None), ('y', Some(Role::Field))];
    input.route(Event::Tab { reverse: false }, None, &rows);
    for ch in ['A', 'B'] {
        let effect = input.route(Event::Text(ch), None, &rows);
        assert_eq!(effect, Effect::Edit(1, TextEdit::Append(ch)));
        assert_eq!(rows.text(1), Some("model"));
    }
}
