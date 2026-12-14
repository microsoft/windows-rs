use super::*;

pub struct Strings {
    map: Interner,
    stream: Vec<u8>,
    offsets: Vec<u32>,
}

impl Default for Strings {
    fn default() -> Self {
        Self {
            map: Default::default(),
            stream: vec![0], // the empty string
            offsets: vec![0],
        }
    }
}

impl Strings {
    pub fn get(&self, id: StringId) -> &str {
        let bytes = &self.stream[self.offsets[id.0 as usize] as usize..];
        let len = bytes.iter().position(|byte| *byte == 0).unwrap();
        std::str::from_utf8(&bytes[..len]).unwrap()
    }

    pub fn insert(&mut self, value: &str) -> StringId {
        if value.is_empty() {
            return StringId(0);
        }

        let value = value.as_bytes();
        let hash = Interner::hash(value);
        let matches = |id: u32| self.entry(id as usize) == value;

        if let Some(id) = self.map.get(hash, matches) {
            return StringId(id);
        }

        let id = self.offsets.len().try_into().unwrap();
        self.offsets.push(self.stream.len().try_into().unwrap());
        self.map.insert(hash, id);
        self.stream.extend_from_slice(value);
        self.stream.push(0);
        StringId(id)
    }

    /// Returns the bytes of an entry, excluding its null terminator.
    fn entry(&self, id: usize) -> &[u8] {
        let start = self.offsets[id] as usize;
        let end = self
            .offsets
            .get(id + 1)
            .map_or(self.stream.len(), |end| *end as usize);
        &self.stream[start..end - 1]
    }

    pub fn into_stream(mut self) -> (Vec<u8>, Vec<u32>) {
        // Sort reversed copies so that comparisons are plain slice comparisons. Reverse-byte order
        // groups suffixes, with each containing string first.
        let mut reversed = Vec::with_capacity(self.stream.len());
        let mut strings: Vec<_> = (1..self.offsets.len())
            .map(|id| {
                let begin = reversed.len();
                reversed.extend(self.entry(id).iter().rev());
                Suffix {
                    begin: begin as u32,
                    end: reversed.len() as u32,
                    id: id as u32,
                }
            })
            .collect();
        sort_descending(&mut strings, &reversed, 0);

        let mut stream = vec![0];
        let mut previous: &[u8] = &[];
        for suffix in strings {
            let name = suffix.bytes(&reversed);
            if !previous.starts_with(name) {
                stream.extend(name.iter().rev());
                stream.push(0);
                previous = name;
            }
            self.offsets[suffix.id as usize] = (stream.len() - name.len() - 1).try_into().unwrap();
        }
        (stream.into_stream(), self.offsets)
    }
}

/// A reversed string within a shared buffer.
#[derive(Clone, Copy)]
struct Suffix {
    begin: u32,
    end: u32,
    id: u32,
}

impl Suffix {
    fn bytes(self, buffer: &[u8]) -> &[u8] {
        &buffer[self.begin as usize..self.end as usize]
    }

    /// Returns the byte at `depth` offset by one, or zero past the end, so that a string sorts
    /// below every string it prefixes.
    fn key(self, buffer: &[u8], depth: usize) -> u16 {
        let position = self.begin as usize + depth;
        if position < self.end as usize {
            buffer[position] as u16 + 1
        } else {
            0
        }
    }
}

/// Sorts distinct strings in descending order, given that they share their first `depth` bytes.
///
/// This is a multikey quicksort: it partitions on one byte at a time, so strings sharing long
/// prefixes are not compared from the start on each comparison.
fn sort_descending(mut items: &mut [Suffix], buffer: &[u8], mut depth: usize) {
    loop {
        if items.len() < 16 {
            items.sort_unstable_by(|left, right| {
                right.bytes(buffer)[depth..].cmp(&left.bytes(buffer)[depth..])
            });
            return;
        }

        let pivot = {
            let mut keys =
                [0, items.len() / 2, items.len() - 1].map(|i| items[i].key(buffer, depth));
            keys.sort_unstable();
            keys[1]
        };

        // Three-way partition into greater, equal, and lesser keys.
        let mut greater = 0;
        let mut index = 0;
        let mut lesser = items.len();
        while index < lesser {
            let key = items[index].key(buffer, depth);
            if key > pivot {
                items.swap(greater, index);
                greater += 1;
                index += 1;
            } else if key < pivot {
                lesser -= 1;
                items.swap(index, lesser);
            } else {
                index += 1;
            }
        }

        let (head, rest) = items.split_at_mut(greater);
        let (equal, tail) = rest.split_at_mut(lesser - greater);

        // Equal keys of zero are strings that end here; distinct strings leave at most one.
        let equal_depth = if pivot == 0 { None } else { Some(depth + 1) };
        let mut parts = [
            (head, Some(depth)),
            (equal, equal_depth),
            (tail, Some(depth)),
        ];

        // Recurse into the two smaller parts and loop on the largest to bound the stack depth.
        parts.sort_unstable_by_key(|(part, _)| part.len());
        let [first, second, (largest, largest_depth)] = parts;
        for (part, part_depth) in [first, second] {
            if let Some(part_depth) = part_depth {
                sort_descending(part, buffer, part_depth);
            }
        }
        let Some(largest_depth) = largest_depth else {
            return;
        };
        items = largest;
        depth = largest_depth;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_suffixes() {
        let mut strings = Strings::default();
        let names = [
            "",
            "Name",
            "LongName",
            "OtherLongName",
            "XLongName",
            "Long",
            "é",
            "Pré",
        ];
        let ids: Vec<_> = names.iter().map(|name| strings.insert(name)).collect();
        for (name, id) in names.into_iter().zip(&ids) {
            assert_eq!(strings.insert(name), *id);
            assert_eq!(strings.get(*id), name);
        }

        let (stream, offsets) = strings.into_stream();
        assert_eq!(offsets[0], 0);
        for (name, id) in names.into_iter().zip(ids) {
            let bytes = &stream[offsets[id.0 as usize] as usize..];
            let len = bytes.iter().position(|byte| *byte == 0).unwrap();
            assert_eq!(name.as_bytes(), &bytes[..len]);
        }
        let size = 1 + ["OtherLongName", "XLongName", "Long", "Pré"]
            .iter()
            .map(|name| name.len() + 1)
            .sum::<usize>();
        assert_eq!(stream.len(), (size + 3) & !3);
    }

    #[test]
    fn many_shared_suffixes() {
        let mut names = vec![];
        for prefix in ["", "A", "BA", "Get", "Set", "IUnknown", "\u{e9}"] {
            for stem in ["", "Value", "alue", "Name", "LongName", "Flags", "_FLAGS"] {
                for suffix in ["", "A", "W", "Ex", "ExW", "2", "\u{e9}"] {
                    names.push(format!("{prefix}{stem}{suffix}"));
                }
            }
        }

        let mut strings = Strings::default();
        let ids: Vec<_> = names.iter().map(|name| strings.insert(name)).collect();
        let (stream, offsets) = strings.into_stream();

        let mut reversed: Vec<Vec<u8>> = names
            .iter()
            .filter(|name| !name.is_empty())
            .map(|name| name.bytes().rev().collect())
            .collect();
        reversed.sort_unstable_by(|left, right| right.cmp(left));
        reversed.dedup();
        let mut expected = vec![0];
        let mut previous: &[u8] = &[];
        for name in &reversed {
            if !previous.starts_with(name) {
                expected.extend(name.iter().rev());
                expected.push(0);
                previous = name;
            }
        }
        assert_eq!(stream, expected.into_stream());

        for (name, id) in names.iter().zip(ids) {
            let bytes = &stream[offsets[id.0 as usize] as usize..];
            let len = bytes.iter().position(|byte| *byte == 0).unwrap();
            assert_eq!(name.as_bytes(), &bytes[..len]);
        }
    }

    #[test]
    fn embedded_nulls() {
        let mut strings = Strings::default();
        let ids: Vec<_> = ["a\0b", "a", "b", "a\0"]
            .iter()
            .map(|name| strings.insert(name))
            .collect();
        for (index, id) in ids.iter().enumerate() {
            assert!(!ids[..index].contains(id));
        }
    }

    #[test]
    fn insertion_order() {
        let names = ["Name", "LongName", "OtherLongName", "XLongName", "Long"];
        let mut forward = Strings::default();
        let mut reverse = Strings::default();
        for name in names {
            forward.insert(name);
        }
        for name in names.into_iter().rev() {
            reverse.insert(name);
        }
        assert_eq!(forward.into_stream().0, reverse.into_stream().0);
    }
}
