use super::*;

/// A color, either fixed or a role in the current theme.
///
/// Roles are resolved when a frame is painted, so elements that use them follow the system light
/// or dark mode without being declared again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    /// A fixed color with red, green, blue, and alpha components.
    Rgba(u8, u8, u8, u8),
    Text,
    TextSecondary,
    TextDisabled,
    /// Text and glyphs drawn over the accent color.
    TextOnAccent,
    Accent,
    AccentHover,
    AccentPressed,
    AccentDisabled,
    /// The fill of raised controls such as buttons.
    ControlFill,
    ControlFillHover,
    ControlFillPressed,
    ControlFillDisabled,
    /// The fill of recessed controls such as check boxes and toggle switches.
    ControlAltFill,
    ControlAltFillHover,
    ControlAltFillPressed,
    ControlStroke,
    /// The heavier bottom edge of raised controls.
    ControlStrokeBottom,
    /// The outline of recessed controls.
    ControlStrongStroke,
    ControlStrongStrokeDisabled,
    /// The fill of transparent items, such as menu items, while hovered.
    SubtleFillHover,
    SubtleFillPressed,
    /// The background of popups and menus.
    Surface,
    SurfaceStroke,
}

impl Color {
    /// A fixed opaque color.
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self::Rgba(red, green, blue, 0xFF)
    }
}

/// A resolved color with components from 0 to 1 and straight alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    pub const fn from_rgb8(r: u8, g: u8, b: u8) -> Self {
        Self::from_rgba8(r, g, b, 0xFF)
    }
}

impl theme::Palette {
    pub fn resolve(&self, color: Color) -> Rgba {
        match color {
            Color::Rgba(r, g, b, a) => Rgba::from_rgba8(r, g, b, a),
            Color::Text => self.text,
            Color::TextSecondary => self.text_secondary,
            Color::TextDisabled => self.text_disabled,
            Color::TextOnAccent => self.text_on_accent,
            Color::Accent => self.accent,
            Color::AccentHover => self.accent_hover,
            Color::AccentPressed => self.accent_pressed,
            Color::AccentDisabled => self.accent_disabled,
            Color::ControlFill => self.control_fill,
            Color::ControlFillHover => self.control_fill_hover,
            Color::ControlFillPressed => self.control_fill_pressed,
            Color::ControlFillDisabled => self.control_fill_disabled,
            Color::ControlAltFill => self.control_alt_fill,
            Color::ControlAltFillHover => self.control_alt_fill_hover,
            Color::ControlAltFillPressed => self.control_alt_fill_pressed,
            Color::ControlStroke => self.control_stroke,
            Color::ControlStrokeBottom => self.control_stroke_bottom,
            Color::ControlStrongStroke => self.control_strong_stroke,
            Color::ControlStrongStrokeDisabled => self.control_strong_stroke_disabled,
            Color::SubtleFillHover => self.row_fill_hover,
            Color::SubtleFillPressed => self.row_fill_selected,
            Color::Surface => self.surface,
            Color::SurfaceStroke => self.surface_stroke,
        }
    }
}

/// The appearance of a stack: its background, outline, and the default color of text within it.
///
/// Unset properties are taken from the stack's resting style, so a state style lists only what
/// changes in that state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub(crate) fill: Option<Color>,
    pub(crate) stroke: Option<Color>,
    pub(crate) bottom_stroke: Option<Color>,
    pub(crate) foreground: Option<Color>,
}

impl Style {
    pub const fn new() -> Self {
        Self {
            fill: None,
            stroke: None,
            bottom_stroke: None,
            foreground: None,
        }
    }

    /// Sets the background color.
    pub const fn fill(mut self, color: Color) -> Self {
        self.fill = Some(color);
        self
    }

    /// Sets the color of a one-pixel outline.
    pub const fn stroke(mut self, color: Color) -> Self {
        self.stroke = Some(color);
        self
    }

    /// Sets the color of the outline's bottom edge, drawn over the outline.
    pub const fn bottom_stroke(mut self, color: Color) -> Self {
        self.bottom_stroke = Some(color);
        self
    }

    /// Sets the color of text and glyphs within the stack that do not set their own.
    pub const fn foreground(mut self, color: Color) -> Self {
        self.foreground = Some(color);
        self
    }

    fn over(self, base: Self) -> Self {
        Self {
            fill: self.fill.or(base.fill),
            stroke: self.stroke.or(base.stroke),
            bottom_stroke: self.bottom_stroke.or(base.bottom_stroke),
            foreground: self.foreground.or(base.foreground),
        }
    }
}

/// The interaction state used to choose a stack's style. A stack with a click handler has its
/// own state; other stacks take the state of the nearest such ancestor, so the parts of a control
/// respond together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Interaction {
    Rest,
    Hover,
    Pressed,
    Disabled,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Styles {
    pub rest: Style,
    pub hover: Style,
    pub pressed: Style,
    pub disabled: Style,
    pub corner_radius: f32,
}

impl Styles {
    pub fn resolve(&self, interaction: Interaction) -> Style {
        match interaction {
            Interaction::Rest => self.rest,
            Interaction::Hover => self.hover.over(self.rest),
            Interaction::Pressed => self.pressed.over(self.rest),
            Interaction::Disabled => self.disabled.over(self.rest),
        }
    }
}
