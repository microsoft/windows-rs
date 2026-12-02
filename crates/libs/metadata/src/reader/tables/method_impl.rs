use super::*;

impl<'a> MethodImpl<'a> {
    pub fn body(&self) -> MethodDefOrRef<'a> {
        self.decode(1)
    }

    pub fn declaration(&self) -> MethodDefOrRef<'a> {
        self.decode(2)
    }
}
