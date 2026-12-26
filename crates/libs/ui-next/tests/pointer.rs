// Compile without the driver, layout or tree, and with a different identity representation.
#[path = "../src/input/pointer.rs"]
mod input;
use input::Pointer;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Id(u32);

#[test]
fn another_down_replaces_the_owner() {
    let mut pointer = Pointer::default();
    pointer.down(Some(Id(1)));
    pointer.down(Some(Id(2)));
    assert!(pointer.pressed(Id(2)));
    assert!(!pointer.pressed(Id(1)));
    assert_eq!(pointer.up(Some(Id(2))), Some(Id(2)));
    pointer.down(Some(Id(1)));
    pointer.down(None);
    pointer.retain(|_| panic!("a miss must clear the owner"));
}

#[test]
fn cancellation_survives_return() {
    let mut pointer = Pointer::default();
    let a = Some(Id(1));
    pointer.down(a);
    pointer.retain(|_| false);
    pointer.retain(|_| true);
    assert_eq!(pointer.up(a), None);
    pointer.down(a);
    pointer.retain(|id| id == Id(1));
    assert_eq!(pointer.up(a), a);
    assert_eq!(pointer.up(a), None);
}

#[test]
fn miss_or_different_target_consumes_the_press() {
    let mut pointer = Pointer::default();
    let a = Some(Id(1));
    for other in [None, Some(Id(2))] {
        pointer.down(a);
        assert_eq!(pointer.up(other), None);
        assert_eq!(pointer.up(a), None);
        pointer.down(other);
        assert_eq!(pointer.up(a), None);
    }
    pointer.retain(|_| panic!("no target to check"));
}
