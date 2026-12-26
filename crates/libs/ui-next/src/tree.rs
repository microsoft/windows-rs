use super::{Key, Kind, Node};
use std::collections::HashMap;
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Id(u64);

type Children = HashMap<Key, (Id, Kind)>;

#[derive(Default)]
pub(crate) struct Tree {
    #[cfg(test)]
    pub(crate) matched: usize,
    #[cfg(test)]
    pub(crate) indexed: usize,
    children: HashMap<Id, Children>,
    order: Vec<Id>,
    positions: HashMap<Id, usize>,
    last: u64,
}

pub(crate) struct Walk<'a> {
    tree: &'a mut Tree,
    old: HashMap<Id, Children>,
    parents: Vec<(Id, usize)>,
    range: Range<usize>,
    rows: Vec<Id>,
}

impl Tree {
    // Replace all children of one parent. Depth is relative to that parent.
    pub(crate) fn begin(&mut self, parent: Id, range: Range<usize>) -> Walk<'_> {
        let mut old = HashMap::new();
        self.detach(parent, &mut old);
        Walk {
            old,
            parents: vec![(parent, 0)],
            range,
            rows: Vec::new(),
            tree: self,
        }
    }

    fn detach(&mut self, parent: Id, old: &mut HashMap<Id, Children>) {
        if let Some(children) = self.children.remove(&parent) {
            for &(id, kind) in children.values() {
                if !matches!(kind, Kind::Row(_)) {
                    self.detach(id, old);
                }
            }
            old.insert(parent, children);
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.order.len()
    }

    pub(crate) fn index(&self, id: Id) -> Option<usize> {
        self.positions.get(&id).copied()
    }

    pub(crate) fn id(&self, index: usize) -> Id {
        self.order[index]
    }
}

impl Walk<'_> {
    // Match a parent before requesting its children.
    pub(crate) fn push(&mut self, (depth, key, kind): Node) -> Id {
        self.parents.truncate(depth + 1);
        let (parent, next) = &mut self.parents[depth];
        let key = key.unwrap_or(Key::Position(*next));
        *next += 1;
        let tree = &mut self.tree;
        #[cfg(test)]
        {
            tree.matched += 1;
        }
        let id = match self.old.get(parent).and_then(|siblings| siblings.get(&key)) {
            Some(&(id, prior)) if prior == kind => id,
            _ => {
                tree.last = tree.last.checked_add(1).unwrap();
                Id(tree.last)
            }
        };
        assert!(
            tree.children
                .entry(*parent)
                .or_default()
                .insert(key, (id, kind))
                .is_none(),
            "duplicate sibling key"
        );
        if matches!(kind, Kind::Row(_)) {
            self.rows.push(id);
        } else {
            self.parents.push((id, 0));
        }
        id
    }

    pub(crate) fn finish(self) {
        let start = self.range.start;
        let tree = self.tree;
        let shifted = self.rows.len() != self.range.len();
        let end = self.range.end;
        for id in tree.order.splice(self.range, self.rows) {
            tree.positions.remove(&id);
        }
        let end = if shifted { tree.order.len() } else { end };
        for i in start..end {
            #[cfg(test)]
            {
                tree.indexed += 1;
            }
            tree.positions.insert(tree.order[i], i);
        }
    }
}
