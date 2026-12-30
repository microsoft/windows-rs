use super::*;

pub const ICON_FONT_FAMILY: &str = "Segoe Fluent Icons";

/// How long the pointer rests over an element before its tooltip shows.
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(400);
pub const TOOLTIP_MAX_WIDTH: f32 = 320.0;

/// The colors and sizes that [`Color`] and [`Metric`] roles resolve to.
///
/// The root component's [`theme`](Component::theme), read after each view, applies to every
/// window. Colors come from `light` or `dark`, as `appearance` chooses, and title bars follow the
/// same choice. In high contrast every role resolves to the system colors instead, whatever the
/// theme, while the metrics still apply. A theme is about 1.6 KB; `Component::theme` returns a
/// reference, so only a switch clones it, and a message that carries one can box it.
///
/// Build a theme from [`FLUENT`](Self::FLUENT) with struct update syntax
/// (`Theme { appearance: Appearance::Dark, ..Theme::FLUENT }`), so fields added later take their
/// Fluent values.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub light: Palette,
    pub dark: Palette,
    pub metrics: Metrics,
    pub appearance: Appearance,
}

impl Theme {
    /// The Fluent colors and standard sizes of WinUI, following the system app mode.
    pub const FLUENT: Self = Self {
        light: Palette::LIGHT,
        dark: Palette::DARK,
        metrics: Metrics::STANDARD,
        appearance: Appearance::System,
    };
}

/// Whether a [`Theme`] uses its light or dark palette.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    /// Follows the system app mode and its changes.
    #[default]
    System,
    Light,
    Dark,
}

impl Default for Theme {
    fn default() -> Self {
        Self::FLUENT
    }
}

/// Sizes in device-independent pixels that [`Metric`] roles and label text resolve to.
///
/// Text fields take their font from the metrics, and [`text_control`](crate::text_control) pads
/// them with the field padding roles; a single-line [`text_field`](crate::text_field) is the
/// control height, or its line and padding if taller. A field shown in another font is shaped
/// again, so a [`TextSession`] released under one theme and shown under another is not drawn in
/// the old font. Indicator and scrollbar geometry is fixed rather than a metric: the focus ring
/// (2 + 1 px), a field's bottom stroke (1, focused 2), the list selection pill (3 by 16), and
/// scrollbars (12 track, 6 thumb, 24 minimum).
#[derive(Clone, Debug, PartialEq)]
pub struct Metrics {
    /// The font of labels that do not set one. A `&'static str`, so labels compare it on every
    /// reconcile without allocating.
    pub font_family: &'static str,
    /// The font size of labels and fields that do not set one. A size that is not positive and
    /// finite is the standard 14, since DirectWrite rejects it.
    pub font_size: f32,
    pub caption_font_size: f32,
    pub body_large_font_size: f32,
    pub subtitle_font_size: f32,
    pub title_font_size: f32,
    pub control_height: f32,
    pub control_padding_x: f32,
    pub control_padding_y: f32,
    pub corner_radius: f32,
    pub overlay_corner_radius: f32,
    /// The space between a text field's left and right edges and its text. Fields have their own
    /// padding because WinUI pads text controls differently from buttons (10 and 6 rather than 11
    /// and 5).
    pub field_padding_x: f32,
    /// The space above and below the text of a multi-line field, and at least that around a
    /// single line.
    pub field_padding_y: f32,
}

impl Metrics {
    /// The sizes of WinUI's standard density.
    pub const STANDARD: Self = Self {
        font_family: "Segoe UI",
        font_size: 14.0,
        caption_font_size: 12.0,
        body_large_font_size: 18.0,
        subtitle_font_size: 20.0,
        title_font_size: 28.0,
        control_height: 32.0,
        control_padding_x: 11.0,
        control_padding_y: 5.0,
        corner_radius: 4.0,
        overlay_corner_radius: 8.0,
        field_padding_x: 10.0,
        field_padding_y: 6.0,
    };

    /// The sizes of WinUI's compact density: shorter controls with the same text.
    pub const COMPACT: Self = Self {
        control_height: 24.0,
        control_padding_y: 2.0,
        field_padding_y: 2.0,
        ..Self::STANDARD
    };

    /// The body font size, or the standard one if it is not positive and finite.
    pub(crate) const fn body_font_size(&self) -> f32 {
        if self.font_size > 0.0 && self.font_size.is_finite() {
            self.font_size
        } else {
            Self::STANDARD.font_size
        }
    }

    /// The font size a role stands for, or the body size if that is not positive.
    pub(crate) fn font_size(&self, metric: Metric) -> f32 {
        Some(self.resolve(metric))
            .filter(|size| *size > 0.0)
            .unwrap_or(self.body_font_size())
    }

    /// The size a role stands for. Negative, NaN, and infinite fixed sizes are zero.
    pub fn resolve(&self, metric: Metric) -> f32 {
        extent(match metric {
            Metric::Fixed(size) => size,
            Metric::ControlHeight => self.control_height,
            Metric::ControlPaddingX => self.control_padding_x,
            Metric::ControlPaddingY => self.control_padding_y,
            Metric::FieldPaddingX => self.field_padding_x,
            Metric::FieldPaddingY => self.field_padding_y,
            Metric::CornerRadius => self.corner_radius,
            Metric::OverlayCornerRadius => self.overlay_corner_radius,
            Metric::CaptionFontSize => self.caption_font_size,
            Metric::BodyLargeFontSize => self.body_large_font_size,
            Metric::SubtitleFontSize => self.subtitle_font_size,
            Metric::TitleFontSize => self.title_font_size,
        })
    }
}

/// A size, either fixed or a role in the current [`Theme`]'s [`Metrics`].
///
/// Roles are resolved when the view is reconciled, so a control declared with them follows the
/// theme the root component declares. Stock controls use them for their heights, padding,
/// corners, and text sizes; a control built outside the crate can do the same. The font sizes
/// are steps of WinUI's type ramp, not ratios of the body size; weight is set per span.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Metric {
    /// A size in device-independent pixels.
    Fixed(f32),
    /// The height of buttons, menu items, and other single-line controls.
    ControlHeight,
    /// The space between a control's left and right edges and its content.
    ControlPaddingX,
    /// The space between a control's top and bottom edges and its content.
    ControlPaddingY,
    /// The space between a text field's left and right edges and its text.
    FieldPaddingX,
    /// The space above and below a text field's text.
    FieldPaddingY,
    /// The corners of controls.
    CornerRadius,
    /// The corners of popups, menus, and dialogs.
    OverlayCornerRadius,
    /// Text smaller than the body, such as table headers and secondary details.
    CaptionFontSize,
    /// Text larger than the body, such as the titles of items in a navigation pane.
    BodyLargeFontSize,
    /// The titles of dialogs and sections.
    SubtitleFontSize,
    /// The titles of pages.
    TitleFontSize,
}

impl From<f32> for Metric {
    fn from(size: f32) -> Self {
        Self::Fixed(size)
    }
}

/// The color of each [`Color`] role, composited over the window background. Each field is the
/// role of the same name.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub background: Rgba,
    pub text: Rgba,
    pub text_secondary: Rgba,
    pub text_hover: Rgba,
    pub text_disabled: Rgba,
    pub control_fill: Rgba,
    pub control_fill_hover: Rgba,
    pub control_fill_pressed: Rgba,
    pub control_fill_disabled: Rgba,
    pub control_stroke: Rgba,
    pub control_stroke_hover: Rgba,
    pub control_stroke_disabled: Rgba,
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
    pub text_on_accent_disabled: Rgba,
    pub focus_stroke_outer: Rgba,
    pub focus_stroke_inner: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_pressed: Rgba,
    pub accent_disabled: Rgba,
    pub accent_text: Rgba,
    pub accent_text_hover: Rgba,
    pub accent_text_pressed: Rgba,
    /// A selection in a text field without focus, and the text over it.
    pub selection_inactive: Rgba,
    pub selection_inactive_text: Rgba,
    pub subtle_fill_hover: Rgba,
    pub subtle_fill_pressed: Rgba,
    pub subtle_fill_selected: Rgba,
    pub subtle_fill_selected_hover: Rgba,
    pub scrollbar_thumb: Rgba,
    pub surface: Rgba,
    pub surface_stroke: Rgba,
    /// Dims the window behind a modal overlay.
    pub smoke: Rgba,
    /// The shadows a raised stack casts: a soft one offset below it and a sharp one around it.
    pub shadow_key: Rgba,
    pub shadow_ambient: Rgba,
    pub attention: Rgba,
    pub attention_background: Rgba,
    pub success: Rgba,
    pub success_background: Rgba,
    pub caution: Rgba,
    pub caution_background: Rgba,
    pub critical: Rgba,
    pub critical_background: Rgba,
}

const LIGHT: Palette = Palette {
    background: Rgba::from_rgb8(0xF3, 0xF3, 0xF3),
    text: Rgba::from_rgb8(0x1A, 0x1A, 0x1A),
    text_secondary: Rgba::from_rgb8(0x5F, 0x5F, 0x5F),
    text_hover: Rgba::from_rgb8(0x1A, 0x1A, 0x1A),
    text_disabled: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x5C),
    control_fill: Rgba::from_rgb8(0xFB, 0xFB, 0xFB),
    control_fill_hover: Rgba::from_rgb8(0xF6, 0xF6, 0xF6),
    control_fill_pressed: Rgba::from_rgb8(0xF5, 0xF5, 0xF5),
    control_fill_disabled: Rgba::from_rgba8(0xF9, 0xF9, 0xF9, 0x4D),
    control_stroke: Rgba::from_rgb8(0xE5, 0xE5, 0xE5),
    control_stroke_hover: Rgba::from_rgb8(0xE5, 0xE5, 0xE5),
    control_stroke_disabled: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x0F),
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
    text_on_accent_disabled: Rgba::from_rgb8(0xFF, 0xFF, 0xFF),
    focus_stroke_outer: Rgba::from_rgb8(0x00, 0x00, 0x00),
    focus_stroke_inner: Rgba::from_rgb8(0xFF, 0xFF, 0xFF),
    accent: Rgba::from_rgb8(0x00, 0x5F, 0xB8),
    accent_hover: Rgba::from_rgba8(0x00, 0x5F, 0xB8, 0xE6),
    accent_pressed: Rgba::from_rgba8(0x00, 0x5F, 0xB8, 0xCC),
    accent_disabled: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x37),
    accent_text: Rgba::from_rgb8(0x00, 0x3E, 0x92),
    accent_text_hover: Rgba::from_rgb8(0x00, 0x1A, 0x68),
    accent_text_pressed: Rgba::from_rgb8(0x00, 0x5F, 0xB8),
    selection_inactive: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x29),
    selection_inactive_text: Rgba::from_rgb8(0x1A, 0x1A, 0x1A),
    subtle_fill_hover: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x09),
    subtle_fill_selected: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x06),
    subtle_fill_pressed: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x06),
    subtle_fill_selected_hover: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x0F),
    scrollbar_thumb: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x72),
    surface: Rgba::from_rgb8(0xF9, 0xF9, 0xF9),
    surface_stroke: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x24),
    smoke: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x4D),
    shadow_key: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x24),
    shadow_ambient: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x1F),
    attention: Rgba::from_rgb8(0x00, 0x5F, 0xB7),
    attention_background: Rgba::from_rgba8(0xF6, 0xF6, 0xF6, 0x80),
    success: Rgba::from_rgb8(0x0F, 0x7B, 0x0F),
    success_background: Rgba::from_rgb8(0xDF, 0xF6, 0xDD),
    caution: Rgba::from_rgb8(0x9D, 0x5D, 0x00),
    caution_background: Rgba::from_rgb8(0xFF, 0xF4, 0xCE),
    critical: Rgba::from_rgb8(0xC4, 0x2B, 0x1C),
    critical_background: Rgba::from_rgb8(0xFD, 0xE7, 0xE9),
};

const DARK: Palette = Palette {
    background: Rgba::from_rgb8(0x20, 0x20, 0x20),
    text: Rgba::from_rgb8(0xFF, 0xFF, 0xFF),
    text_secondary: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0xC5),
    text_hover: Rgba::from_rgb8(0xFF, 0xFF, 0xFF),
    text_disabled: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x5D),
    control_fill: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x0F),
    control_fill_hover: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x15),
    control_fill_pressed: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x08),
    control_fill_disabled: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x0B),
    control_stroke: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x12),
    control_stroke_hover: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x12),
    control_stroke_disabled: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x12),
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
    text_on_accent_disabled: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x87),
    focus_stroke_outer: Rgba::from_rgb8(0xFF, 0xFF, 0xFF),
    focus_stroke_inner: Rgba::from_rgba8(0x00, 0x00, 0x00, 0xB3),
    accent: Rgba::from_rgb8(0x60, 0xCD, 0xFF),
    accent_hover: Rgba::from_rgba8(0x60, 0xCD, 0xFF, 0xE6),
    accent_pressed: Rgba::from_rgba8(0x60, 0xCD, 0xFF, 0xCC),
    accent_disabled: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x28),
    accent_text: Rgba::from_rgb8(0x99, 0xEB, 0xFF),
    accent_text_hover: Rgba::from_rgb8(0x99, 0xEB, 0xFF),
    accent_text_pressed: Rgba::from_rgb8(0x60, 0xCD, 0xFF),
    selection_inactive: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x29),
    selection_inactive_text: Rgba::from_rgb8(0xFF, 0xFF, 0xFF),
    subtle_fill_hover: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x0F),
    subtle_fill_selected: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x0A),
    subtle_fill_pressed: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x0A),
    subtle_fill_selected_hover: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x15),
    scrollbar_thumb: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x8B),
    surface: Rgba::from_rgb8(0x2C, 0x2C, 0x2C),
    surface_stroke: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x18),
    smoke: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x4D),
    shadow_key: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x47),
    shadow_ambient: Rgba::from_rgba8(0x00, 0x00, 0x00, 0x3D),
    attention: Rgba::from_rgb8(0x60, 0xCD, 0xFF),
    attention_background: Rgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x08),
    success: Rgba::from_rgb8(0x6C, 0xCB, 0x5F),
    success_background: Rgba::from_rgb8(0x39, 0x3D, 0x1B),
    caution: Rgba::from_rgb8(0xFC, 0xE1, 0x00),
    caution_background: Rgba::from_rgb8(0x43, 0x35, 0x19),
    critical: Rgba::from_rgb8(0xFF, 0x99, 0xA4),
    critical_background: Rgba::from_rgb8(0x44, 0x27, 0x26),
};

/// The system colors of a high contrast theme. Text in the window text color is legible over the
/// window color, as is highlight text over the highlight color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemColors {
    pub window: Rgba,
    pub window_text: Rgba,
    pub highlight: Rgba,
    pub highlight_text: Rgba,
    pub hotlight: Rgba,
    pub gray_text: Rgba,
}

impl Palette {
    /// Approximate Fluent light colors.
    pub const LIGHT: Self = LIGHT;

    /// Approximate Fluent dark colors.
    pub const DARK: Self = DARK;

    /// A palette of only the system colors. Fills are the window color, so text and glyphs in the
    /// window text color stay legible in every state; outlines are window text, so every control
    /// shows its bounds; checked indicators and selected text use the highlight colors.
    pub(crate) fn high_contrast(colors: SystemColors) -> Self {
        let SystemColors {
            window,
            window_text,
            highlight,
            highlight_text,
            hotlight,
            gray_text,
        } = colors;
        Self {
            background: window,
            text: window_text,
            text_secondary: window_text,
            text_hover: highlight,
            text_disabled: gray_text,
            control_fill: window,
            control_fill_hover: window,
            control_fill_pressed: window,
            control_fill_disabled: window,
            control_stroke: window_text,
            control_stroke_hover: highlight,
            control_stroke_disabled: window_text,
            // The outline beneath is already the window text color, and a hovered outline stays
            // one color.
            control_stroke_bottom: Rgba::TRANSPARENT,
            field_fill: window,
            field_fill_hover: window,
            field_fill_focused: window,
            control_alt_fill: window,
            control_alt_fill_hover: window,
            control_alt_fill_pressed: window,
            control_strong_stroke: window_text,
            control_strong_stroke_disabled: gray_text,
            text_on_accent: highlight_text,
            text_on_accent_disabled: window,
            focus_stroke_outer: window_text,
            focus_stroke_inner: window,
            accent: highlight,
            accent_hover: highlight,
            accent_pressed: highlight,
            accent_disabled: gray_text,
            accent_text: hotlight,
            accent_text_hover: hotlight,
            accent_text_pressed: hotlight,
            // A muted fill could not keep text legible with only the system colors.
            selection_inactive: highlight,
            selection_inactive_text: highlight_text,
            subtle_fill_hover: window,
            subtle_fill_pressed: window,
            subtle_fill_selected: window,
            subtle_fill_selected_hover: window,
            scrollbar_thumb: window_text,
            surface: window,
            surface_stroke: window_text,
            // The overlay's outline sets it apart; dimming would blend the system colors.
            smoke: Rgba::TRANSPARENT,
            // Outlines set raised surfaces apart, as in Windows high contrast.
            shadow_key: Rgba::TRANSPARENT,
            shadow_ambient: Rgba::TRANSPARENT,
            // Status is told by the glyph and text, as WinUI does in high contrast.
            attention: window_text,
            attention_background: window,
            success: window_text,
            success_background: window,
            caution: window_text,
            caution_background: window,
            critical: window_text,
            critical_background: window,
        }
    }
}

pub const SCROLLBAR_WIDTH: f32 = 12.0;
pub const SCROLLBAR_THUMB_WIDTH: f32 = 6.0;
pub const SCROLLBAR_THUMB_MIN: f32 = 24.0;
pub const SELECTION_PILL_WIDTH: f32 = 3.0;
pub const SELECTION_PILL_HEIGHT: f32 = 16.0;
/// The distance a scroll view moves for one wheel line, as in WinUI.
pub const SCROLL_LINE: f32 = 16.0;
/// The lines a multi-line field shows at least.
pub const AREA_LINES: usize = 3;
/// The space between a popup and its anchor.
pub const POPUP_GAP: f32 = 4.0;
pub const FIELD_WIDTH: f32 = 200.0;
