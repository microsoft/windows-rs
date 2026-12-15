use super::*;

pub const FONT_FAMILY: &str = "Segoe UI";
pub const BODY_SIZE: f32 = 14.0;
pub const ICON_FONT_FAMILY: &str = "Segoe Fluent Icons";

/// How long the pointer rests over an element before its tooltip shows.
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(400);
pub const TOOLTIP_MAX_WIDTH: f32 = 320.0;

/// Approximate Fluent colors, composited over the window background.
pub(crate) struct Palette {
    pub background: Rgba,
    pub text: Rgba,
    pub text_secondary: Rgba,
    pub text_disabled: Rgba,
    pub control_fill: Rgba,
    pub control_fill_hover: Rgba,
    pub control_fill_pressed: Rgba,
    pub control_fill_disabled: Rgba,
    pub control_stroke: Rgba,
    pub control_stroke_bottom: Rgba,
    pub field_fill: Rgba,
    pub field_fill_hover: Rgba,
    pub field_fill_focused: Rgba,
    pub control_alt_fill: Rgba,
    pub control_alt_fill_hover: Rgba,
    pub control_alt_fill_pressed: Rgba,
    pub control_strong_stroke: Rgba,
    pub control_strong_stroke_disabled: Rgba,
    pub text_on_accent: Rgba,
    pub focus_outer: Rgba,
    pub focus_inner: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_pressed: Rgba,
    pub accent_disabled: Rgba,
    pub accent_text: Rgba,
    pub accent_text_hover: Rgba,
    pub accent_text_pressed: Rgba,
    pub row_fill_hover: Rgba,
    pub row_fill_selected: Rgba,
    pub row_fill_selected_hover: Rgba,
    pub scrollbar_thumb: Rgba,
    pub surface: Rgba,
    pub surface_stroke: Rgba,
}

pub(crate) const LIGHT: Palette = Palette {
    background: Rgba::from_rgb8(0xF3, 0xF3, 0xF3),
    text: Rgba::from_rgb8(0x1A, 0x1A, 0x1A),
    text_secondary: Rgba::from_rgb8(0x5F, 0x5F, 0x5F),
    text_disabled: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x5C),
    control_fill: Rgba::from_rgb8(0xFB, 0xFB, 0xFB),
    control_fill_hover: Rgba::from_rgb8(0xF6, 0xF6, 0xF6),
    control_fill_pressed: Rgba::from_rgb8(0xF5, 0xF5, 0xF5),
    control_fill_disabled: Rgba::from_rgba8(0xF9, 0xF9, 0xF9, 0x4D),
    control_stroke: Rgba::from_rgb8(0xE5, 0xE5, 0xE5),
    control_stroke_bottom: Rgba::from_rgb8(0xCC, 0xCC, 0xCC),
    field_fill: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0xB3),
    field_fill_hover: Rgba::from_rgba8(0xF9, 0xF9, 0xF9, 0x80),
    field_fill_focused: Rgba::from_rgb8(0xFF, 0xFF, 0xFF),
    control_alt_fill: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x06),
    control_alt_fill_hover: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x0F),
    control_alt_fill_pressed: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x18),
    control_strong_stroke: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x72),
    control_strong_stroke_disabled: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x37),
    text_on_accent: Rgba::from_rgb8(0xFF, 0xFF, 0xFF),
    focus_outer: Rgba::from_rgb8(0x00, 0x00, 0x00),
    focus_inner: Rgba::from_rgb8(0xFF, 0xFF, 0xFF),
    accent: Rgba::from_rgb8(0x00, 0x5F, 0xB8),
    accent_hover: Rgba::from_rgba8(0x00, 0x5F, 0xB8, 0xE6),
    accent_pressed: Rgba::from_rgba8(0x00, 0x5F, 0xB8, 0xCC),
    accent_disabled: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x37),
    accent_text: Rgba::from_rgb8(0x00, 0x3E, 0x92),
    accent_text_hover: Rgba::from_rgb8(0x00, 0x1A, 0x68),
    accent_text_pressed: Rgba::from_rgb8(0x00, 0x5F, 0xB8),
    row_fill_hover: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x09),
    row_fill_selected: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x06),
    row_fill_selected_hover: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x0F),
    scrollbar_thumb: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x72),
    surface: Rgba::from_rgb8(0xF9, 0xF9, 0xF9),
    surface_stroke: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x24),
};

pub(crate) const DARK: Palette = Palette {
    background: Rgba::from_rgb8(0x20, 0x20, 0x20),
    text: Rgba::from_rgb8(0xFF, 0xFF, 0xFF),
    text_secondary: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0xC5),
    text_disabled: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x5D),
    control_fill: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x0F),
    control_fill_hover: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x15),
    control_fill_pressed: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x08),
    control_fill_disabled: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x0B),
    control_stroke: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x12),
    control_stroke_bottom: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x18),
    field_fill: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x0F),
    field_fill_hover: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x15),
    field_fill_focused: Rgba::from_rgba8(0x1E, 0x1E, 0x1E, 0xB3),
    control_alt_fill: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x19),
    control_alt_fill_hover: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x0B),
    control_alt_fill_pressed: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x12),
    control_strong_stroke: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x8B),
    control_strong_stroke_disabled: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x28),
    text_on_accent: Rgba::from_rgb8(0x00, 0x00, 0x00),
    focus_outer: Rgba::from_rgb8(0xFF, 0xFF, 0xFF),
    focus_inner: Rgba::from_rgba8(0x00, 0x00, 0x00, 0xB3),
    accent: Rgba::from_rgb8(0x60, 0xCD, 0xFF),
    accent_hover: Rgba::from_rgba8(0x60, 0xCD, 0xFF, 0xE6),
    accent_pressed: Rgba::from_rgba8(0x60, 0xCD, 0xFF, 0xCC),
    accent_disabled: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x28),
    accent_text: Rgba::from_rgb8(0x99, 0xEB, 0xFF),
    accent_text_hover: Rgba::from_rgb8(0x99, 0xEB, 0xFF),
    accent_text_pressed: Rgba::from_rgb8(0x60, 0xCD, 0xFF),
    row_fill_hover: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x0F),
    row_fill_selected: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x0A),
    row_fill_selected_hover: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x15),
    scrollbar_thumb: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x8B),
    surface: Rgba::from_rgb8(0x2C, 0x2C, 0x2C),
    surface_stroke: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x18),
};

pub const CORNER_RADIUS: f32 = 4.0;
pub const SCROLLBAR_WIDTH: f32 = 12.0;
pub const SCROLLBAR_THUMB_WIDTH: f32 = 6.0;
pub const SCROLLBAR_THUMB_MIN: f32 = 24.0;
pub const SELECTION_PILL_WIDTH: f32 = 3.0;
pub const SELECTION_PILL_HEIGHT: f32 = 16.0;
pub const FIELD_HEIGHT: f32 = 32.0;
/// The distance a scroll view moves for one wheel line, as in WinUI.
pub const SCROLL_LINE: f32 = 16.0;
pub const FIELD_PADDING_X: f32 = 10.0;
/// The space above and below the text of a multi-line field.
pub const FIELD_PADDING_Y: f32 = 6.0;
/// The lines a multi-line field shows at least.
pub const AREA_LINES: usize = 3;
/// The space between a popup and its anchor.
pub const POPUP_GAP: f32 = 4.0;
pub const FIELD_WIDTH: f32 = 200.0;
