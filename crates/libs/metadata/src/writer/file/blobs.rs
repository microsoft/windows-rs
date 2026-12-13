use super::*;

pub struct Blobs {
    map: Interner,
    stream: Vec<u8>,
}

impl Default for Blobs {
    fn default() -> Self {
        Self {
            map: Default::default(),
            stream: vec![0], // the empty blob
        }
    }
}

impl Blobs {
    pub fn get(&self, id: BlobId) -> &[u8] {
        let bytes = &self.stream[id.0 as usize..];
        let (len, prefix) = if bytes[0] & 0x80 == 0 {
            (bytes[0] as usize, 1)
        } else if bytes[0] & 0xC0 == 0x80 {
            (((bytes[0] & 0x3F) as usize) << 8 | bytes[1] as usize, 2)
        } else {
            (
                ((bytes[0] & 0x1F) as usize) << 24
                    | (bytes[1] as usize) << 16
                    | (bytes[2] as usize) << 8
                    | bytes[3] as usize,
                4,
            )
        };
        &bytes[prefix..prefix + len]
    }

    pub fn insert(&mut self, value: &[u8]) -> BlobId {
        if value.is_empty() {
            return BlobId(0);
        }

        let hash = Interner::hash(value);
        if let Some(id) = self.map.get(hash, |id| self.get(BlobId(id)) == value) {
            return BlobId(id);
        }

        let pos = BlobId(self.stream.len().try_into().unwrap());
        self.map.insert(hash, pos.0);
        let len = value.len();

        match len {
            0..=0x7F => self.stream.push(len as u8),
            0x80..=0x3FFF => {
                self.stream.push((0x80 | (len >> 8)) as u8);
                self.stream.push((0xFF & len) as u8);
            }
            _ => {
                self.stream.push((0xC0 | (len >> 24)) as u8);
                self.stream.push((0xFF & (len >> 16)) as u8);
                self.stream.push((0xFF & (len >> 8)) as u8);
                self.stream.push((0xFF & len) as u8);
            }
        }

        self.stream.extend_from_slice(value);
        pos
    }

    pub fn into_stream(self) -> Vec<u8> {
        self.stream.into_stream()
    }
}
