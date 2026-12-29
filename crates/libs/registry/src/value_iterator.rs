use super::*;

/// An iterator of registry values.
pub struct ValueIterator<'a> {
    key: &'a Key,
    range: core::ops::Range<usize>,
    name: Vec<u16>,
    data: Data,
}

impl<'a> ValueIterator<'a> {
    pub(crate) fn new(key: &'a Key) -> Result<Self> {
        let mut count = 0;
        let mut name_max_len = 0;
        let mut value_max_len = 0;

        let result = unsafe {
            RegQueryInfoKeyW(
                key.0,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut count,
                &mut name_max_len,
                &mut value_max_len,
                null_mut(),
                null_mut(),
            )
        };

        win32_error(result)?;

        Ok(Self {
            key,
            range: 0..count as usize,
            name: vec![0; name_max_len as usize + 1],
            // A null buffer asks for the size only, even if the value has since grown.
            data: Data::new(value_max_len.max(1) as usize),
        })
    }

    /// Reads the next value, reporting errors that [`Iterator::next`] treats as exhaustion.
    /// Enumeration is not a snapshot: concurrent changes can move, skip or repeat values.
    pub fn try_next(&mut self) -> Result<Option<(String, Value)>> {
        let Some(index) = self.range.next() else {
            return Ok(None);
        };
        loop {
            let mut ty = 0;
            let mut name_len = self.name.len() as u32;
            let mut data_len = self.data.len() as u32;

            let result = unsafe {
                RegEnumValueW(
                    self.key.0,
                    index as u32,
                    self.name.as_mut_ptr(),
                    &mut name_len,
                    null_mut(),
                    &mut ty,
                    self.data.as_mut_ptr(),
                    &mut data_len,
                )
            };

            if result == ERROR_NO_MORE_ITEMS {
                return Ok(None);
            }
            if result == ERROR_MORE_DATA {
                // Either buffer can be short. RegEnumValueW need not report the name size.
                let larger = Self::new(self.key)?;
                if larger.name.len() > self.name.len() || larger.data.len() > self.data.len() {
                    if larger.name.len() > self.name.len() {
                        self.name = larger.name;
                    }
                    if larger.data.len() > self.data.len() {
                        self.data = larger.data;
                    }
                    continue;
                }
            }
            win32_error(result)?;
            return Ok(Some((
                String::from_utf16_lossy(&self.name[..name_len as usize]),
                Value {
                    data: Data::from_slice(&self.data[..data_len as usize]),
                    ty: ty.into(),
                },
            )));
        }
    }
}

impl Iterator for ValueIterator<'_> {
    type Item = (String, Value);

    fn next(&mut self) -> Option<Self::Item> {
        self.try_next().ok().flatten()
    }
}
