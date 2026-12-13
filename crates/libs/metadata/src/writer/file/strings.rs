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
                (begin..reversed.len(), id)
            })
            .collect();
        strings.sort_unstable_by(|(left, _), (right, _)| {
            reversed[right.clone()].cmp(&reversed[left.clone()])
        });

        let mut stream = vec![0];
        let mut previous: &[u8] = &[];
        for (range, id) in strings {
            let name = &reversed[range];
            if !previous.starts_with(name) {
                stream.extend(name.iter().rev());
                stream.push(0);
                previous = name;
            }
            self.offsets[id] = (stream.len() - name.len() - 1).try_into().unwrap();
        }
        (stream.into_stream(), self.offsets)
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
