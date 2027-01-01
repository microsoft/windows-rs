//! The internal `Rope`: edits against a `String` model, piece sizes, and sharing.

use super::*;
use crate::rope::{common_prefix, common_suffix};

/// A deterministic pseudo-random sequence.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n.max(1)
    }
}

#[test]
fn floor_char_boundary_matches_str_across_pieces() {
    let text = "a\u{e9}\u{20ac}\u{1f600}".repeat(1000);
    let rope = Rope::from(&text);
    assert!(rope.chunks().count() > 1);
    for offset in (0..=text.len()).chain([usize::MAX]) {
        assert_eq!(
            rope.floor_char_boundary(offset),
            text.floor_char_boundary(offset)
        );
    }
    assert_eq!(Rope::default().floor_char_boundary(usize::MAX), 0);
}

/// Every piece but the last holds at least half the piece size, and none holds more than
/// twice it plus a character.
fn assert_pieces(rope: &Rope) {
    let lens = rope.piece_lens();
    assert!(
        lens.iter().all(|len| *len > 0 && *len < 2 * 4096 + 4),
        "{lens:?}"
    );
    if let Some((_, rest)) = lens.split_last() {
        assert!(rest.iter().all(|len| *len >= 2048), "{lens:?}");
    }
}

#[test]
fn edits_match_a_string() {
    let words = [
        "a",
        "bc ",
        "\u{e9}t\u{e9}",
        "\r\n",
        "\u{1f600}",
        "",
        "x".repeat(5000).leak(),
    ];
    let mut random = Lcg(7);
    let mut model = "line \u{3b1}\u{3b2}\n".repeat(3000);
    let mut rope = Rope::from(&model);
    for _ in 0..600 {
        let start = model.floor_char_boundary(random.below(model.len() + 1));
        let end = model.floor_char_boundary(start + random.below(9000));
        let end = end.max(start);
        let text = words[random.below(words.len())];
        let edited = rope.replace(start..end, text);
        model.replace_range(start..end, text);

        assert_eq!(edited, model);
        assert_eq!(edited.len(), model.len());
        assert_pieces(&edited);
        let a = String::from(&rope);
        assert_eq!(
            rope.common_prefix(&edited),
            common_prefix(a.as_bytes(), model.as_bytes())
        );
        assert_eq!(
            rope.common_suffix(&edited),
            common_suffix(a.as_bytes(), model.as_bytes())
        );
        rope = edited;

        let from = model.floor_char_boundary(random.below(model.len() + 1));
        let to = model.floor_char_boundary(from + random.below(10000));
        assert_eq!(rope.slice(from..to), &model[from..to]);
        assert_eq!(rope.char_before(from), model[..from].chars().next_back());
        assert_eq!(rope.char_after(from), model[from..].chars().next());
        let newline = |ch: char| ch == '\n';
        assert_eq!(
            rope.find(from, newline),
            model[from..].find(newline).map(|i| from + i)
        );
        assert_eq!(rope.rfind(from, newline), model[..from].rfind(newline));
        let any = random.below(model.len() + 1);
        assert_eq!(rope.is_char_boundary(any), model.is_char_boundary(any));
        assert_eq!(
            rope.floor_char_boundary(any),
            model.floor_char_boundary(any)
        );
    }
    assert!(!rope.is_char_boundary(rope.len() + 1));
}

#[test]
fn an_edit_copies_only_the_pieces_it_touches() {
    let rope = Rope::from("0123456789".repeat(100_000));
    let pieces = rope.piece_lens().len();
    // "678" also begins the piece at 4096, which then follows equal text at another offset.
    let cases = [
        (500_000..500_000, "x"),
        (500_000..500_010, ""),
        (0..0, "x"),
        (4096..4096, "678"),
    ];
    for (range, text) in cases {
        let edited = rope.replace(range, text);
        assert!(edited.shared_pieces(&rope) >= pieces - 2);
        assert_eq!(rope.common_prefix(&edited) + rope.common_suffix(&edited), {
            let (a, b) = (String::from(&rope), String::from(&edited));
            common_prefix(a.as_bytes(), b.as_bytes()) + common_suffix(a.as_bytes(), b.as_bytes())
        });
    }
}

#[test]
fn many_edits_in_one_pass_match_a_string() {
    let words = [
        "",
        "a",
        "\u{e9}t\u{e9}",
        "\r\n",
        "\u{1f600}",
        "x".repeat(9000).leak(),
    ];
    let mut random = Lcg(11);
    let mut model = "line \u{3b1}\u{3b2}\n".repeat(3000);
    let mut rope = Rope::from(&model);
    for round in 0..200 {
        let mut edits = Vec::new();
        let mut at = 0;
        // Up to 50 edits in order, sometimes adjacent, sometimes at the very end.
        while edits.len() < random.below(50) + 1 && at <= model.len() {
            let start = model.floor_char_boundary(at + random.below(round * 50 + 2));
            let end = model.floor_char_boundary(start + random.below(6000));
            edits.push((start..end, words[random.below(words.len())]));
            at = end + 1;
        }
        let edited = rope.edit(edits.iter().cloned());
        for (range, text) in edits.iter().rev() {
            model.replace_range(range.clone(), text);
        }
        assert_eq!(edited, model);
        assert_pieces(&edited);
        rope = edited;
    }
    assert_eq!(rope.edit([(0..rope.len(), "")]), "");
    assert_eq!(Rope::new().edit([(0..0, "a")]), "a");
}

#[test]
fn edits_in_one_pass_share_the_pieces_between_them() {
    let rope = Rope::from("0123456789".repeat(100_000));
    let pieces = rope.piece_lens().len();
    let edits = [
        (10..12, "x"),
        (500_000..500_000, "y"),
        (999_990..1_000_000, ""),
    ];
    let edited = rope.edit(edits.iter().cloned());
    assert!(edited.shared_pieces(&rope) >= pieces - 6);
}
