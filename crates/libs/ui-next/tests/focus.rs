#[path = "../src/input/focus.rs"]
mod focus;

#[test]
fn a_lap_visits_each_position_once_including_disabled_rows() {
    for reverse in [false, true] {
        for stride in [1, 10, 100] {
            let mut visits = 0;
            let mut current = None;
            for i in 0..10000 / stride {
                current = focus::step(current, 10000, reverse, |i| {
                    visits += 1;
                    i % stride == 0
                });
                let expected = if reverse {
                    10000 - (i + 1) * stride
                } else {
                    i * stride
                };
                assert_eq!(current, Some(expected));
            }
            assert!(visits <= 10000, "{visits} visits");
            assert_eq!(
                focus::step(current, 10000, reverse, |i| i % stride == 0),
                Some(if reverse { 10000 - stride } else { 0 })
            );
        }
        assert_eq!(focus::step(None, 0, reverse, |_| unreachable!()), None);
        assert_eq!(focus::step(None, 5, reverse, |_| false), None);
    }
}
