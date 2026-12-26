#[path = "../src/layout.rs"]
mod layout;
#[path = "../src/shape.rs"]
#[allow(dead_code, reason = "Layout does not match identities")]
mod shape;
use layout::Layout;
use shape::Span;
use windows_ui_next::Role;

type Id = char;

#[test]
fn retained_items_have_no_extent_or_hits() {
    let mut layout = Layout::default();
    layout.resize(240, 160);
    layout.arrange([
        (
            0,
            Span::List {
                id: 'v',
                height: 40,
                skip: 0,
            },
        ),
        (1, Span::Parked { before: true }),
        (2, Span::Row(44)),
        (1, Span::Item(40)),
        (2, Span::Row(44)),
        (1, Span::Parked { before: false }),
        (2, Span::Row(44)),
        (0, Span::Row(44)),
    ]);
    assert!(layout.parked(0) && layout.parked(2));
    assert_eq!(
        layout
            .visible()
            .map(|(i, b)| (i, b.top))
            .collect::<Vec<_>>(),
        [(1, 20), (3, 68)]
    );
    let mut hits = layout::Hits::default();
    layout.publish(&mut hits, |i| ['a', 'b', 'c', 'd'][i]);
    assert_eq!(hits.hit(30, 30), Some('b'));
    assert_eq!(hits.hit(30, 60), None);
}

#[test]
fn placement_tracks_the_scrolled_anchor_and_caps_oversized_content() {
    let mut page = Layout::default();
    page.resize(240, 200);
    page.arrange([(0, Span::Row(44)); 8]);
    let mut child = Layout::default();
    child.resize(240, 200);
    child.arrange([(0, Span::Row(44))]);
    assert_eq!(child.place(page.anchor(2), 200), 40);
    page.scroll(104);
    assert_eq!(child.place(page.anchor(2), 200), 64);
    child.arrange([(0, Span::Row(44)); 10]);
    assert_eq!(child.place(page.anchor(2), 200), 0);
    assert_eq!(child.size(), (240, 200));
}

#[test]
fn a_partial_item_keeps_its_origin_but_only_the_viewport_accepts_hits() {
    let mut layout = Layout::default();
    layout.resize(240, 120);
    layout.arrange([
        (
            0,
            Span::List {
                id: 'v',
                height: 65,
                skip: 10,
            },
        ),
        (1, Span::Item(40)),
        (2, Span::Row(44)),
        (1, Span::Item(40)),
        (2, Span::Row(44)),
    ]);
    let mut hits = layout::Hits::default();
    layout.publish(&mut hits, |i| ['a', 'b'][i]);
    let first = layout.visible().next().unwrap().1;
    assert_eq!((first.top, first.height, first.clip), (10, 40, (20, 85)));
    for (y, target) in [
        (19, None),
        (20, Some('a')),
        (49, Some('a')),
        (50, Some('b')),
        (84, Some('b')),
        (85, None),
    ] {
        assert_eq!(hits.hit(30, y), target);
        assert!(hits.viewports(30, y).into_iter().eq(target.map(|_| 'v')));
    }
}

#[test]
fn a_fixed_parent_clips_rows_and_nested_scroll_regions() {
    let mut layout = Layout::default();
    layout.resize(240, 240);
    layout.arrange([
        (0, Span::Panel(60)),
        (1, Span::Row(44)),
        (1, Span::Row(44)),
        (1, Span::Row(44)),
        (
            1,
            Span::List {
                id: 'v',
                height: 80,
                skip: 0,
            },
        ),
        (2, Span::Item(40)),
        (3, Span::Row(44)),
        (0, Span::Row(44)),
    ]);
    assert_eq!(
        (0..5).map(|i| layout.fits(i)).collect::<Vec<_>>(),
        [true, true, false, false, true]
    );
    let mut hits = layout::Hits::default();
    layout.publish(&mut hits, |i| ['a', 'b', 'c', 'd', 'e'][i]);
    assert_eq!(hits.hit(30, 79), Some('b'));
    assert_eq!(hits.hit(30, 80), None);
    assert_eq!(hits.hit(30, 88), Some('e'));
    assert!(hits.viewports(30, 180).is_empty());
}

#[test]
fn nested_panels_reserve_their_bounds_even_when_empty() {
    let mut layout = Layout::default();
    layout.resize(240, 300);
    assert_eq!(layout.content_size(), (200, 260));
    layout.arrange([
        (0, Span::Panel(140)),
        (1, Span::Panel(40)),
        (2, Span::Row(44)),
        (1, Span::Panel(30)),
        (1, Span::Row(28)),
        (0, Span::Row(44)),
    ]);
    assert_eq!(
        layout
            .visible()
            .map(|(_, b)| (b.top, b.height, b.clip.1))
            .collect::<Vec<_>>(),
        [(20, 44, 60), (106, 28, 160), (168, 44, i32::MAX)]
    );
}

#[test]
fn scroll_moves_paint_before_it_moves_hits() {
    let mut layout = Layout::default();
    layout.resize(300, 120);
    let mut hits = layout::Hits::default();
    layout.arrange([(0, Span::Row(44)); 3]);
    let (_, first) = layout.visible().next().unwrap();
    assert_eq!(hits.hit(first.left, first.top), None);
    layout.publish(&mut hits, |i| ['a', 'b', 'c'][i]);
    assert_eq!(hits.hit(first.left, first.top), Some('a'));
    assert_eq!(hits.hit(first.left + first.width, first.top), None);
    assert_eq!(hits.hit(first.left, first.top + first.height), None);
    layout.scroll(52);
    assert!(!layout.contains(300, 0));
    assert_eq!(layout.visible().last().unwrap().0, 2);
    assert_eq!(hits.hit(first.left, first.top), Some('a'));
    layout.publish(&mut hits, |i| ['a', 'b', 'c'][i]);
    assert_eq!(hits.hit(first.left, first.top), Some('b'));
    assert_eq!(hits.hit(first.left, -1), None);
    assert_eq!(hits.hit(first.left, layout.size().1 as i32), None);
}

#[test]
fn reveal_and_shrink_clamp_without_rebuilding_on_scroll() {
    let mut layout = Layout::default();
    layout.resize(240, 96);
    layout.arrange([(0, Span::Row(44)); 1000]);
    layout.reveal(999);
    let (index, last) = layout.visible().last().unwrap();
    assert_eq!(index, 999);
    assert!(last.top >= 0 && last.top + last.height <= 96);
    layout.resize(240, 20);
    layout.reveal(0);
    layout.reveal(999);
    assert_eq!(layout.visible().last().unwrap().1.top, 0);
    layout.resize(0, 0);
    assert!(layout.was_visible(999));
    assert_eq!(layout.visible().count(), 0);
    layout.resize(240, 96);
    assert_eq!(layout.visible().last().unwrap().0, 999);
    layout.arrange([(0, Span::Row(28))]);
    assert!(layout.visible().next().unwrap().1.top >= 0);
}
