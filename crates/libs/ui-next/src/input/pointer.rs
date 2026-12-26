use super::Id;

#[derive(Default)]
pub(crate) struct Pointer(Option<Id>);

impl Pointer {
    pub(crate) fn pressed(&self, id: Id) -> bool {
        self.0 == Some(id)
    }

    pub(crate) fn down(&mut self, eligible_hit: Option<Id>) {
        self.0 = eligible_hit;
    }

    pub(crate) fn retain(&mut self, eligible: impl FnOnce(Id) -> bool) {
        self.0 = self.0.filter(|id| eligible(*id));
    }

    pub(crate) fn up(&mut self, hit: Option<Id>) -> Option<Id> {
        self.0.take().filter(|id| Some(*id) == hit)
    }
}
