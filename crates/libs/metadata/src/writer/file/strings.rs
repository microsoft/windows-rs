use super::*;

pub struct Strings {
    map: HashMap<String, StringId>,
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

        if let Some(pos) = self.map.get(value) {
            return *pos;
        }

        let pos = StringId(self.offsets.len().try_into().unwrap());
        self.offsets.push(self.stream.len().try_into().unwrap());
        self.map.insert(value.to_string(), pos);
        self.stream.extend_from_slice(value.as_bytes());
        self.stream.push(0);
        pos
    }

    pub fn into_stream(mut self) -> (Vec<u8>, Vec<u32>) {
        let mut strings: Vec<_> = self.map.into_iter().collect();
        // Reverse-byte order groups suffixes, with each containing string first.
        strings
            .sort_unstable_by(|(left, _), (right, _)| right.bytes().rev().cmp(left.bytes().rev()));

        self.stream.clear();
        self.stream.push(0);
        let mut previous = "";
        for (name, id) in &strings {
            if !previous.ends_with(name.as_str()) {
                self.stream.extend_from_slice(name.as_bytes());
                self.stream.push(0);
                previous = name;
            }
            self.offsets[id.0 as usize] = (self.stream.len() - name.len() - 1).try_into().unwrap();
        }
        (self.stream.into_stream(), self.offsets)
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
