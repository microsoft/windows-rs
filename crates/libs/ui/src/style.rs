use super::*;

/// What to draw instead of a custom color in high contrast, on a window background.
/// System colors replace all four components, including alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contrast {
    /// Window text, for marks such as a graph line.
    Text,
    /// System highlight, for a distinct mark such as a graph's grid.
    Highlight,
    /// No mark, for optional shading.
    Transparent,
}

/// A fixed color, a color with a high contrast fallback, or a role in the current theme.
///
/// Roles are resolved when a frame is painted, so elements that use them follow the system light
/// or dark mode without being declared again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    /// A fixed color with red, green, blue, and alpha components. Fixed colors are drawn as given,
    /// even in high contrast, so prefer roles for text and outlines.
    Rgba(u8, u8, u8, u8),
    /// Red, green, blue and alpha with a fallback for system high contrast.
    Adaptive(u8, u8, u8, u8, Contrast),
    /// The window background.
    Background,
    Text,
    TextSecondary,
    /// The text of a hovered control, distinct from [Color::Text] only in high contrast.
    TextHover,
    TextDisabled,
    /// Text and glyphs drawn over the accent color.
    TextOnAccent,
    /// Text on a disabled accent button.
    TextOnAccentDisabled,
    Accent,
    AccentHover,
    AccentPressed,
    AccentDisabled,
    /// Accent-colored text, such as links.
    AccentText,
    AccentTextHover,
    AccentTextPressed,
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
    /// The outline of a hovered raised control, distinct from [Color::ControlStroke] only in high
    /// contrast.
    ControlStrokeHover,
    /// The outline of a disabled raised control.
    ControlStrokeDisabled,
    /// The heavier bottom edge of raised controls.
    ControlStrokeBottom,
    /// The outline of recessed controls.
    ControlStrongStroke,
    ControlStrongStrokeDisabled,
    /// The fill of a text field.
    FieldFill,
    FieldFillHover,
    FieldFillFocused,
    /// The outer and inner strokes of the keyboard focus ring.
    FocusStrokeOuter,
    FocusStrokeInner,
    /// A selection in a text field without focus, and the text over it.
    SelectionInactive,
    SelectionInactiveText,
    /// The fill of transparent items, such as menu items and list rows, while hovered.
    SubtleFillHover,
    SubtleFillPressed,
    /// The fill of a selected list row.
    SubtleFillSelected,
    SubtleFillSelectedHover,
    ScrollbarThumb,
    /// The background of popups and menus.
    Surface,
    SurfaceStroke,
    /// Dims the window behind a modal overlay.
    Smoke,
    /// The shadows a raised stack casts: a soft one offset below it and a sharp one around it.
    ShadowKey,
    ShadowAmbient,
    /// Status colors for icons and marks, such as the glyph of an info bar, and the backgrounds
    /// behind them. In high contrast they are the window text and window colors. They are roles
    /// rather than application colors because [`Color::Rgba`] does not follow dark mode or high
    /// contrast.
    Attention,
    AttentionBackground,
    Success,
    SuccessBackground,
    Caution,
    CautionBackground,
    Critical,
    CriticalBackground,
}

impl Color {
    /// A fixed opaque color.
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self::Rgba(red, green, blue, 0xFF)
    }
}

/// A resolved color with components from 0 to 1 and straight alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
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

    pub const TRANSPARENT: Self = Self::from_rgba8(0, 0, 0, 0);

    /// Mixes toward `to` by `t` from 0 to 1. Mixing premultiplied components keeps a fade to or
    /// from transparent at one hue rather than passing through black.
    pub(crate) fn mix(self, to: Self, t: f32) -> Self {
        let a = self.a + (to.a - self.a) * t;
        if a <= 0.0 {
            return Self { a: 0.0, ..to };
        }
        let mix = |x: f32, y: f32| (x * self.a + (y * to.a - x * self.a) * t) / a;
        Self {
            r: mix(self.r, to.r),
            g: mix(self.g, to.g),
            b: mix(self.b, to.b),
            a,
        }
    }
}

/// Includes the system override in paint and retained canvas comparisons, not in app themes.
/// Dereferencing gives access to the role fields; only the active palette resolves colors.
#[derive(Clone, PartialEq)]
pub(crate) struct ActivePalette {
    pub colors: Palette,
    pub high_contrast: bool,
}

impl std::ops::Deref for ActivePalette {
    type Target = Palette;

    fn deref(&self) -> &Palette {
        &self.colors
    }
}

impl ActivePalette {
    /// Resolves a color partway through a transition, where a missing color is transparent.
    pub(crate) fn blend(&self, from: Option<Color>, to: Option<Color>, t: f32) -> Option<Rgba> {
        if from == to {
            return to.map(|color| self.resolve(color));
        }
        let resolve = |color: Option<Color>| color.map_or(Rgba::TRANSPARENT, |c| self.resolve(c));
        Some(resolve(from).mix(resolve(to), t))
    }

    pub fn resolve(&self, color: Color) -> Rgba {
        match color {
            Color::Adaptive(_, _, _, _, fallback) if self.high_contrast => match fallback {
                Contrast::Text => self.text,
                Contrast::Highlight => self.accent,
                Contrast::Transparent => Rgba::TRANSPARENT,
            },
            Color::Rgba(r, g, b, a) | Color::Adaptive(r, g, b, a, _) => {
                Rgba::from_rgba8(r, g, b, a)
            }
            Color::Background => self.background,
            Color::Text => self.text,
            Color::TextSecondary => self.text_secondary,
            Color::TextHover => self.text_hover,
            Color::TextDisabled => self.text_disabled,
            Color::TextOnAccent => self.text_on_accent,
            Color::TextOnAccentDisabled => self.text_on_accent_disabled,
            Color::Accent => self.accent,
            Color::AccentHover => self.accent_hover,
            Color::AccentPressed => self.accent_pressed,
            Color::AccentDisabled => self.accent_disabled,
            Color::AccentText => self.accent_text,
            Color::AccentTextHover => self.accent_text_hover,
            Color::AccentTextPressed => self.accent_text_pressed,
            Color::ControlFill => self.control_fill,
            Color::ControlFillHover => self.control_fill_hover,
            Color::ControlFillPressed => self.control_fill_pressed,
            Color::ControlFillDisabled => self.control_fill_disabled,
            Color::ControlAltFill => self.control_alt_fill,
            Color::ControlAltFillHover => self.control_alt_fill_hover,
            Color::ControlAltFillPressed => self.control_alt_fill_pressed,
            Color::ControlStroke => self.control_stroke,
            Color::ControlStrokeHover => self.control_stroke_hover,
            Color::ControlStrokeDisabled => self.control_stroke_disabled,
            Color::ControlStrokeBottom => self.control_stroke_bottom,
            Color::ControlStrongStroke => self.control_strong_stroke,
            Color::ControlStrongStrokeDisabled => self.control_strong_stroke_disabled,
            Color::FieldFill => self.field_fill,
            Color::FieldFillHover => self.field_fill_hover,
            Color::FieldFillFocused => self.field_fill_focused,
            Color::FocusStrokeOuter => self.focus_stroke_outer,
            Color::FocusStrokeInner => self.focus_stroke_inner,
            Color::SelectionInactive => self.selection_inactive,
            Color::SelectionInactiveText => self.selection_inactive_text,
            Color::SubtleFillHover => self.subtle_fill_hover,
            Color::SubtleFillPressed => self.subtle_fill_pressed,
            Color::SubtleFillSelected => self.subtle_fill_selected,
            Color::SubtleFillSelectedHover => self.subtle_fill_selected_hover,
            Color::ScrollbarThumb => self.scrollbar_thumb,
            Color::Surface => self.surface,
            Color::SurfaceStroke => self.surface_stroke,
            Color::Smoke => self.smoke,
            Color::ShadowKey => self.shadow_key,
            Color::ShadowAmbient => self.shadow_ambient,
            Color::Attention => self.attention,
            Color::AttentionBackground => self.attention_background,
            Color::Success => self.success,
            Color::SuccessBackground => self.success_background,
            Color::Caution => self.caution,
            Color::CautionBackground => self.caution_background,
            Color::Critical => self.critical,
            Color::CriticalBackground => self.critical_background,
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

/// The interaction state used to choose a stack's or a text field's style. A stack with a click
/// handler has its own state; other stacks take the state of the nearest such ancestor, so the
/// parts of a control respond together. Only text fields are `Focused`; a stack shows focus with
/// a ring.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Interaction {
    #[default]
    Rest,
    Hover,
    Pressed,
    Focused,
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
            Interaction::Focused => self.rest,
            Interaction::Disabled => self.disabled.over(self.rest),
        }
    }
}

/// A list's row chrome: the styles of unselected and of selected rows, at rest and hovered, and
/// the color of the selected row's indicator.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct RowStyles {
    pub row: Styles,
    pub selected: Styles,
    pub indicator: Option<Color>,
}

/// A text field's styles: a stack's, without pressing, and one while it has focus.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct FieldStyles {
    pub styles: Styles,
    pub focused: Style,
}

impl FieldStyles {
    pub fn resolve(&self, interaction: Interaction) -> Style {
        match interaction {
            Interaction::Focused => self.focused.over(self.styles.rest),
            _ => self.styles.resolve(interaction),
        }
    }
}

/// A stack's change from one interaction style to the next. Only the state changed from is
/// stored, not its colors, so both ends follow a theme change during the fade.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Fade {
    /// The state painted last, or `None` before the first frame.
    shown: Option<Interaction>,
    from: Interaction,
    /// When the change started, or `None` when there is none.
    start: Option<Instant>,
    /// The frame `shown` was painted in.
    frame: u64,
}

impl Fade {
    /// The length of control color changes, as in Fluent's fast control animations.
    pub const DURATION: Duration = Duration::from_millis(83);

    /// Records the state painted at `now` in `frame`, starting a change if it differs from the
    /// state painted in the previous frame. Returns the state changing from and the progress
    /// toward `to`, from 0 to 1. A stack that was out of view shows its state without a change,
    /// as WinUI's state animations run while an element is not drawn.
    pub fn step(
        &mut self,
        to: Interaction,
        now: Instant,
        animate: bool,
        frame: u64,
    ) -> (Interaction, f32) {
        if self.frame + 1 != frame {
            self.shown = None;
            self.start = None;
        }
        self.frame = frame;
        if self.shown != Some(to) {
            if let Some(shown) = self.shown {
                self.from = shown;
                self.start = Some(now);
            }
            self.shown = Some(to);
        }
        let Some(start) = self.start else {
            return (to, 1.0);
        };
        let t = (now - start).as_secs_f32() / Self::DURATION.as_secs_f32();
        if t >= 1.0 || !animate {
            self.start = None;
            return (to, 1.0);
        }
        (self.from, t)
    }
}
