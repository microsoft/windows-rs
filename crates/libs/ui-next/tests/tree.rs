#[path = "../src/shape.rs"]
#[allow(dead_code, reason = "The tree does not measure rows")]
mod shape;
#[path = "../src/tree.rs"]
mod tree;
use shape::{Key, Kind, Node};
use tree::{Id, Tree};
impl Tree {
    fn reconcile(&mut self, nodes: impl Iterator<Item = (usize, Option<u64>, Kind)>) {
        let mut walk = self.begin(Id::default(), 0..self.len());
        for (depth, key, kind) in nodes {
            walk.push((depth, key.map(Key::Explicit), kind));
        }
        walk.finish();
    }
}
use windows_ui_next::Role;

#[test]
fn a_local_walk_replaces_only_one_parents_children() {
    let mut tree = Tree::default();
    let mut walk = tree.begin(Id::default(), 0..0);
    let parent = walk.push((0, None, Kind::Column));
    let row = (0, Some(Key::Explicit(3)), Kind::Row(Button));
    let child = walk.push((1, row.1, row.2));
    let sibling = walk.push(row);
    walk.finish();

    let mut walk = tree.begin(parent, 0..1);
    walk.push((0, None, Kind::Row(Field)));
    assert_eq!(walk.push(row), child);
    walk.finish();
    assert_eq!(tree.index(child), Some(1));
    assert_eq!(tree.index(sibling), Some(2));

    tree.begin(parent, 0..2).finish();
    assert_eq!(tree.index(child), None);
    assert_eq!(tree.index(sibling), Some(0));
    let mut walk = tree.begin(parent, 0..0);
    assert_ne!(walk.push(row), child);
    walk.finish();
    assert_eq!(tree.id(1), sibling);
}

fn reconcile(tree: &mut Tree, items: impl Iterator<Item = (u64, Role)>) {
    tree.reconcile(items.map(|(key, role)| (0, Some(key), Kind::Row(role))));
}

#[test]
fn reordering_keeps_identity_but_a_role_change_retires_it() {
    let mut tree = Tree::default();
    reconcile(&mut tree, [1, 2, 3, 4].into_iter().map(|key| (key, Button)));
    let first = tree.id(0);
    let last = tree.id(3);
    reconcile(&mut tree, [3, 4, 1, 2].into_iter().map(|key| (key, Button)));
    assert_eq!(tree.index(first), Some(2));
    assert_eq!(tree.index(last), Some(1));
    reconcile(&mut tree, [(4, Button), (1, Button)].into_iter());
    assert_eq!(tree.index(first), Some(1));
    assert_eq!(tree.index(last), Some(0));
    reconcile(&mut tree, [(1, Button), (4, Field)].into_iter());
    assert_eq!(tree.index(first), Some(0));
    assert_eq!(tree.index(last), None);
}

#[test]
fn equal_child_keys_follow_their_parent_not_their_flat_position() {
    let mut tree = Tree::default();
    let branches = |keys: [u64; 2]| {
        keys.into_iter().flat_map(|k| {
            [
                (0, Some(k), Kind::Column),
                (1, Some(1), Kind::Row(Button)),
                (1, None, Kind::Row(Field)),
            ]
        })
    };
    tree.reconcile(branches([1, 2]));
    let first = tree.id(0);
    let field = tree.id(1);
    tree.reconcile(branches([2, 1]));
    assert_eq!(tree.index(first), Some(2));
    assert_eq!(tree.index(field), Some(3));
    tree.reconcile(branches([2, 3]));
    assert_eq!(tree.index(first), None);
    assert_eq!(tree.index(field), None);
}

#[test]
#[should_panic(expected = "duplicate sibling key")]
fn duplicate_siblings_are_rejected_even_across_roles() {
    let mut tree = Tree::default();
    reconcile(&mut tree, (1..=3).map(|key| (key, Button)));
    reconcile(
        &mut tree,
        [(4, Label), (2, Label)]
            .into_iter()
            .chain((1..=3).map(|key| (key, Button))),
    );
}

#[test]
fn values_alone_do_not_invalidate_identity() {
    let mut tree = Tree::default();
    let items = || (0..10_000).map(|key| (key, Button));
    reconcile(&mut tree, items());
    let first = tree.id(0);
    for _ in 0..32 {
        reconcile(&mut tree, items());
        assert_eq!(tree.index(first), Some(0));
    }
    reconcile(&mut tree, items().rev());
    assert_eq!(tree.index(first), Some(9999));
    reconcile(&mut tree, std::iter::empty());
    assert_eq!(tree.index(first), None);
}

#[test]
fn churn_matches_a_fresh_index_and_never_resurrects_retired_ids() {
    use std::collections::HashMap;
    let mut seed = 72u64;
    let mut random = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as usize
    };
    let mut tree = Tree::default();
    let mut previous = HashMap::new();
    let mut retired = Vec::new();
    let mut keys: Vec<_> = (0..128u64).collect();
    for _ in 0..1000 {
        for i in 1..keys.len() {
            keys.swap(i, random() % (i + 1));
        }
        let mut next = Vec::new();
        let mut nodes = Vec::new();
        for &parent in keys.iter().take(random() % 16) {
            nodes.push((0, Some(parent), Kind::Column));
            for (position, &key) in keys.iter().take(random() % 16).enumerate() {
                let role = [Button, Field, Label][random() % 3];
                let key = (random() % 3 != 0).then_some(key);
                nodes.push((1, key, Kind::Row(role)));
                next.push((parent, key.ok_or(position), role as u8));
            }
        }
        tree.reconcile(nodes.into_iter());
        let mut current = HashMap::new();
        for (i, &path) in next.iter().enumerate() {
            let id = tree.id(i);
            assert_eq!(tree.index(id), Some(i));
            if let Some(old) = previous.remove(&path) {
                assert_eq!(id, old);
            }
            current.insert(path, id);
        }
        for old in previous.into_values() {
            assert_eq!(tree.index(old), None);
            retired.push(old);
        }
        previous = current;
    }
    for old in retired {
        assert_eq!(tree.index(old), None);
    }
}
use windows_ui_next::Role::*;

#[test]
fn match_only_surviving_siblings_of_the_same_kind() {
    let mut tree = Tree::default();
    reconcile(
        &mut tree,
        [(1, Field), (2, Button), (3, Button)].into_iter(),
    );
    let (a, b, c) = (tree.id(0), tree.id(1), tree.id(2));
    reconcile(&mut tree, [(3, Button), (1, Label)].into_iter());
    assert_eq!(tree.index(a), None);
    assert_eq!(tree.index(b), None);
    assert_eq!(tree.index(c), Some(0));
    reconcile(
        &mut tree,
        [(1, Field), (2, Button), (3, Button)].into_iter(),
    );
    assert_eq!(tree.index(a), None);
    assert_eq!(tree.index(b), None);
    assert_eq!(tree.index(c), Some(2));
}

#[test]
fn insert_a_prefix_then_reverse_and_contract() {
    let mut tree = Tree::default();
    reconcile(&mut tree, (0..1024).map(|key| (key, Button)));
    let original: Vec<_> = (0..1024).map(|key| tree.id(key)).collect();
    reconcile(&mut tree, (0..2048).rev().map(|key| (key, Button)));
    for (key, &id) in original.iter().enumerate() {
        assert_eq!(tree.index(id), Some(2047 - key));
    }
    reconcile(&mut tree, [(9, Button)].into_iter());
    for (key, &id) in original.iter().enumerate() {
        assert_eq!(tree.index(id), (key == 9).then_some(0));
    }
}
