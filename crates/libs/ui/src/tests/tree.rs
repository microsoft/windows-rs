//! The window tree's id lookups, which input uses instead of searching the tree, and the sizes of
//! declarations and nodes, which every view copies and every frame walks.

use super::*;

#[test]
fn declarations_and_nodes_do_not_grow() {
    assert!(
        size_of::<StackProps>() <= 112,
        "{}",
        size_of::<StackProps>()
    );
    assert!(size_of::<Element>() <= 320, "{}", size_of::<Element>());
    assert!(size_of::<NodeKind>() <= 248, "{}", size_of::<NodeKind>());
    assert!(size_of::<Node>() <= 496, "{}", size_of::<Node>());
}

fn ids(path: Option<Vec<&Node>>) -> Option<Vec<NodeId>> {
    path.map(|path| path.iter().map(|node| node.id).collect())
}

fn every_id(node: &Node) -> Vec<NodeId> {
    let mut ids = Vec::new();
    node.visit(&mut |node| ids.push(node.id));
    ids
}

fn rows(count: usize, cells: usize) -> Element {
    let mut rows = column();
    for r in 0..count {
        let mut cells_row = row();
        for c in 0..cells {
            cells_row = cells_row.child(row().child(label(format!("{r} {c}"))));
        }
        rows = rows.child(cells_row);
    }
    rows.into()
}

#[test]
fn unkeyed_children_reuse_storage_but_only_matching_kinds_keep_state() {
    let mut ids = Ids::default();
    let old = reconcile_children(
        Vec::new(),
        vec![label("first").into(), label("second").into()],
        &mut ids,
        Scope::DEFAULT,
    );
    let storage = old.as_ptr();
    let (first, second) = (old[0].id, old[1].id);
    let new = reconcile_children(
        old,
        vec![column().into(), label("updated").into()],
        &mut ids,
        Scope::DEFAULT,
    );
    assert_ne!(new[0].id, first);
    assert_eq!(new[1].id, second);
    // Guard the allocation saving. Vec can collect in place but does not promise to.
    assert_eq!(new.as_ptr(), storage);
}

#[test]
fn lookups_find_every_node_and_its_path_and_follow_changes() {
    let mut ids_source = Ids::default();
    let node = reconcile(None, rows(3, 4), &mut ids_source, Scope::DEFAULT);
    let mut tree = Tree::new(node, false);

    let all = every_id(&tree);
    assert_eq!(all.len(), 1 + 3 * (1 + 4 * 2));
    for &id in &all {
        assert_eq!(tree.find(id).map(|node| node.id), Some(id));
        assert_eq!(ids(tree.path(id)), ids(tree.root().path(id)));
    }
    let missing = NodeId(all.iter().map(|id| id.0).max().unwrap() + 1);
    assert!(tree.find(missing).is_none());
    assert!(tree.path(missing).is_none());

    // Removing a row and its cells, then building new ones, is seen by the next lookup.
    let removed = every_id(&tree.children[1]);
    tree.children.remove(1);
    for &id in &removed {
        assert!(tree.find(id).is_none());
        assert!(tree.path(id).is_none());
    }
    let first = tree.children[0].id;
    assert_eq!(ids(tree.path(first)), Some(vec![tree.id, first]));
    let last = tree.children[1].children[3].children[0].id;
    assert_eq!(
        ids(tree.path(last)),
        Some(vec![
            tree.id,
            tree.children[1].id,
            tree.children[1].children[3].id,
            last
        ])
    );

    let node = reconcile(
        Some(tree.into_root()),
        rows(4, 4),
        &mut ids_source,
        Scope::DEFAULT,
    );
    let tree = Tree::new(node, false);
    for id in every_id(&tree) {
        assert_eq!(ids(tree.path(id)), ids(tree.root().path(id)));
    }
}
