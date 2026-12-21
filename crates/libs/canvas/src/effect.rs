use super::*;

/// A Direct2D image effect.
pub struct Effect(pub(crate) ID2D1Effect);

/// A Gaussian drop shadow for [`DrawingSession::draw_shadow`], reusable for any number of shadows
/// on the device that created it.
pub struct RectShadow {
    pub(crate) effect: ID2D1Effect,
    pub(crate) brush: ID2D1SolidColorBrush,
}
