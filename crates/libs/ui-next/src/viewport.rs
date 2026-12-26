use std::ops::Range;

pub(crate) struct Viewport {
    stride: u64,
    height: u64,
    extent: u64,
    offset: u64,
}

impl Viewport {
    pub(crate) fn new(count: usize, stride: i32, height: i32, previous: Option<&Self>) -> Self {
        let stride = u64::try_from(stride).unwrap();
        let height = u64::try_from(height).unwrap();
        let extent = stride.checked_mul(count as u64).unwrap();
        let offset = previous
            .map_or(0, |old| old.offset)
            .min(extent.saturating_sub(height));
        Self {
            stride,
            height,
            extent,
            offset,
        }
    }

    pub(crate) fn scroll(&mut self, delta: i32) {
        self.offset = self.destination(delta);
    }

    pub(crate) fn can_scroll(&self, delta: i32) -> bool {
        self.destination(delta) != self.offset
    }

    fn destination(&self, delta: i32) -> u64 {
        self.offset
            .saturating_add_signed(i64::from(delta))
            .min(self.extent.saturating_sub(self.height))
    }

    pub(crate) fn visible(&self) -> Range<usize> {
        let end = (self.offset + self.height).min(self.extent);
        (self.offset / self.stride) as usize..end.div_ceil(self.stride) as usize
    }

    pub(crate) fn skip(&self) -> i32 {
        (self.offset % self.stride) as i32
    }
}
