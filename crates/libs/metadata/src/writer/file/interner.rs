use super::*;

/// Finds ids of values stored elsewhere by their hash, avoiding owned copies of the values.
#[derive(Default)]
pub struct Interner {
    first: FxHashMap<u64, u32>,
    // Further ids whose values share a hash; rare in practice.
    rest: FxHashMap<u64, Vec<u32>>,
}

impl Interner {
    pub fn hash(value: &[u8]) -> u64 {
        let mut hasher = FxHasher::default();
        std::hash::Hasher::write(&mut hasher, value);
        std::hash::Hasher::finish(&hasher)
    }

    /// Returns the id with the given hash for which `matches` returns true.
    pub fn get(&self, hash: u64, matches: impl Fn(u32) -> bool) -> Option<u32> {
        let first = *self.first.get(&hash)?;
        if matches(first) {
            return Some(first);
        }
        self.rest
            .get(&hash)?
            .iter()
            .copied()
            .find(|id| matches(*id))
    }

    /// Adds an id that `get` did not find.
    pub fn insert(&mut self, hash: u64, id: u32) {
        if let hash_map::Entry::Vacant(entry) = self.first.entry(hash) {
            entry.insert(id);
        } else {
            self.rest.entry(hash).or_default().push(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interner_collisions() {
        let mut interner = Interner::default();
        for id in 1..=3 {
            assert_eq!(interner.get(7, |existing| existing == id), None);
            interner.insert(7, id);
        }
        for id in 1..=3 {
            assert_eq!(interner.get(7, |existing| existing == id), Some(id));
        }
        assert_eq!(interner.get(7, |existing| existing == 4), None);
        assert_eq!(interner.get(8, |_| true), None);
    }
}
