use super::*;

/// Release builds carry no source labels.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Origin;

impl Origin {
    pub fn caller() -> Self {
        Self
    }

    pub(crate) fn build_row<T>(self, build: impl FnOnce() -> T) -> T {
        build()
    }

    pub fn publish<T>(self, _: ObjectType, _: impl FnOnce() -> T) {}
}

pub(crate) fn render_with_owner<C>(component: &C, view: impl FnOnce(&C) -> View) -> View {
    view(component)
}
