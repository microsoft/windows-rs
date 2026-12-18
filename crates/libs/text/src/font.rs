use super::*;
use std::hash::{Hash, Hasher};

/// Font weight on the OpenType scale from 1 to 999.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FontWeight(pub u16);

impl FontWeight {
    /// Thin weight, 100.
    pub const THIN: Self = Self(100);
    /// Extra-light weight, 200.
    pub const EXTRA_LIGHT: Self = Self(200);
    /// Light weight, 300.
    pub const LIGHT: Self = Self(300);
    /// Semi-light weight, 350.
    pub const SEMI_LIGHT: Self = Self(350);
    /// Normal (regular) weight, 400.
    pub const NORMAL: Self = Self(400);
    /// Medium weight, 500.
    pub const MEDIUM: Self = Self(500);
    /// Semi-bold weight, 600.
    pub const SEMI_BOLD: Self = Self(600);
    /// Bold weight, 700.
    pub const BOLD: Self = Self(700);
    /// Extra-bold weight, 800.
    pub const EXTRA_BOLD: Self = Self(800);
    /// Black (heavy) weight, 900.
    pub const BLACK: Self = Self(900);
    /// Extra-black weight, 950.
    pub const EXTRA_BLACK: Self = Self(950);
}

impl Default for FontWeight {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// The slant of a font.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FontStyle {
    /// Upright.
    #[default]
    Normal,
    /// Slanted version of the upright design.
    Oblique,
    /// Cursive design, usually slanted.
    Italic,
}

impl FontStyle {
    pub(crate) fn to_abi(self) -> DWRITE_FONT_STYLE {
        match self {
            Self::Normal => DWRITE_FONT_STYLE_NORMAL,
            Self::Oblique => DWRITE_FONT_STYLE_OBLIQUE,
            Self::Italic => DWRITE_FONT_STYLE_ITALIC,
        }
    }

    fn from_abi(style: DWRITE_FONT_STYLE) -> Self {
        match style {
            DWRITE_FONT_STYLE_OBLIQUE => Self::Oblique,
            DWRITE_FONT_STYLE_ITALIC => Self::Italic,
            _ => Self::Normal,
        }
    }
}

/// A set of font families: the fonts installed on the system, or fonts loaded from memory.
///
/// Cloning is cheap and clones share the same collection.
#[derive(Clone)]
pub struct FontCollection(IDWriteFontCollection1);

// A DirectWrite font collection cannot change after creation and is not tied to a thread.
unsafe impl Send for FontCollection {}
unsafe impl Sync for FontCollection {}

impl FontCollection {
    /// Returns the fonts installed on the system.
    pub fn system() -> Self {
        let mut collection = None;
        unsafe {
            factory()
                .GetSystemFontCollection(false, &mut collection, false)
                .unwrap();
        }
        Self(collection.unwrap())
    }

    /// Creates a collection from font file data, such as the contents of `.ttf`, `.otf`, or
    /// `.ttc` files. Fails if any font is invalid.
    ///
    /// The data is copied and kept until the process exits, so load each font once and reuse the
    /// collection.
    pub fn from_data<'a>(fonts: impl IntoIterator<Item = &'a [u8]>) -> Result<Self> {
        Self::build(None, fonts)
    }

    /// Creates a collection with this collection's fonts and the fonts in `fonts`, as
    /// [`from_data`](Self::from_data) does. This collection's fonts are shared, not copied.
    pub fn with_data<'a>(&self, fonts: impl IntoIterator<Item = &'a [u8]>) -> Result<Self> {
        Self::build(Some(self), fonts)
    }

    fn build<'a>(
        existing: Option<&Self>,
        fonts: impl IntoIterator<Item = &'a [u8]>,
    ) -> Result<Self> {
        unsafe {
            let builder = factory().CreateFontSetBuilder()?;

            if let Some(existing) = existing {
                builder.AddFontSet(&existing.0.GetFontSet()?).ok()?;
            }

            for data in fonts {
                let file = memory_loader().CreateInMemoryFontFileReference(
                    factory(),
                    data.as_ptr().cast(),
                    data.len().try_into().unwrap(),
                    None,
                )?;
                builder.AddFontFile(&file).ok()?;
            }

            let set = builder.CreateFontSet()?;
            factory().CreateFontCollectionFromFontSet(&set).map(Self)
        }
    }

    /// Returns the names that [`find`](Self::find) accepts, in the user's locale where available:
    /// the collection's families followed by typographic family names that are not also family
    /// names.
    pub fn family_names(&self) -> Vec<String> {
        unsafe {
            let mut names: Vec<String> = (0..self.0.GetFontFamilyCount())
                .map(|index| {
                    localized(
                        &self
                            .0
                            .GetFontFamily(index)
                            .unwrap()
                            .GetFamilyNames()
                            .unwrap(),
                    )
                })
                .collect();

            let typographic = self
                .0
                .GetFontSet()
                .unwrap()
                .GetPropertyValues2(
                    DWRITE_FONT_PROPERTY_ID_TYPOGRAPHIC_FAMILY_NAME,
                    user_locale().as_ptr(),
                )
                .unwrap();

            for name in strings(&typographic) {
                if !names.contains(&name) {
                    names.push(name);
                }
            }

            names
        }
    }

    /// Finds the face in `family` that best matches `weight` and `style`. Family names match in
    /// any locale, ignoring case.
    ///
    /// `family` is a family name or a typographic family name. Fonts with design axes other than
    /// weight, stretch, and style, such as optical size, split a typographic family into several
    /// families; a typographic name finds one of them.
    ///
    /// Fails with [`Error::empty`] if the collection has no such family, or with DirectWrite's
    /// error if the font cannot be loaded, such as when an installed font's file has been removed
    /// since the collection was created.
    pub fn find(&self, family: &str, weight: FontWeight, style: FontStyle) -> Result<FontFace> {
        let (index, _) = self.find_family(family).ok_or_else(Error::empty)?;

        unsafe {
            let font = self.0.GetFontFamily(index).unwrap().GetFirstMatchingFont(
                weight.0.into(),
                DWRITE_FONT_STRETCH_NORMAL,
                style.to_abi(),
            )?;

            Ok(FontFace(font.CreateFontFace()?.cast().unwrap()))
        }
    }

    /// Returns the index of `family` and the null-terminated family name that DirectWrite matches
    /// it with, resolving typographic family names.
    pub(crate) fn find_family(&self, family: &str) -> Option<(u32, Vec<u16>)> {
        let name = wide(family);

        if let Some(index) = self.family_index(&name) {
            return Some((index, name));
        }

        unsafe {
            let property = DWRITE_FONT_PROPERTY {
                propertyId: DWRITE_FONT_PROPERTY_ID_TYPOGRAPHIC_FAMILY_NAME,
                propertyValue: name.as_ptr(),
                localeName: std::ptr::null(),
            };

            let families = self
                .0
                .GetFontSet()
                .unwrap()
                .GetMatchingFonts2(&property, 1)
                .unwrap()
                .GetPropertyValues(DWRITE_FONT_PROPERTY_ID_WEIGHT_STRETCH_STYLE_FAMILY_NAME)
                .unwrap();

            let name = wide(&strings(&families).next()?);
            Some((self.family_index(&name)?, name))
        }
    }

    fn family_index(&self, name: &[u16]) -> Option<u32> {
        let mut index = 0;
        let mut exists = BOOL::default();
        unsafe {
            self.0
                .FindFamilyName(name.as_ptr(), &mut index, &mut exists)
                .unwrap();
        }
        exists.as_bool().then_some(index)
    }

    /// Borrows the underlying `IDWriteFontCollection1` as `T` without a `QueryInterface` call.
    ///
    /// `T` is `IDWriteFontCollection1` from other bindings, such as the `windows` crate; other
    /// interfaces fail to build.
    pub fn as_interface<T: Interface>(&self) -> &T {
        self.0.as_interface()
    }

    /// Casts the underlying `IDWriteFontCollection1` to `T`.
    pub fn to_interface<T: Interface>(&self) -> Result<T> {
        self.0.cast()
    }

    pub(crate) fn raw(&self) -> &IDWriteFontCollection1 {
        &self.0
    }
}

/// A single font face: one weight and style of a family.
///
/// Two faces are equal if they wrap the same DirectWrite font face object, so a face can key a
/// glyph or atlas cache. Cloning is cheap.
#[derive(Clone)]
pub struct FontFace(pub(crate) IDWriteFontFace3);

// A DirectWrite font face cannot change after creation and is not tied to a thread.
unsafe impl Send for FontFace {}
unsafe impl Sync for FontFace {}

impl FontFace {
    /// Returns the family name, in the user's locale where available.
    pub fn family_name(&self) -> String {
        unsafe { localized(&self.0.GetFamilyNames().unwrap()) }
    }

    pub fn weight(&self) -> FontWeight {
        FontWeight(unsafe { self.0.GetWeight() }.try_into().unwrap())
    }

    pub fn style(&self) -> FontStyle {
        FontStyle::from_abi(unsafe { self.0.GetStyle() })
    }

    /// Returns `true` if the face has color glyphs, such as emoji.
    pub fn is_color_font(&self) -> bool {
        unsafe { self.0.IsColorFont().as_bool() }
    }

    /// Returns `true` if the face's designers marked it as monospaced.
    pub fn is_monospaced(&self) -> bool {
        unsafe { self.0.IsMonospacedFont().as_bool() }
    }

    /// Returns the face's metrics in design units.
    pub fn metrics(&self) -> FontMetrics {
        let mut m = DWRITE_FONT_METRICS1::default();
        unsafe { self.0.GetMetrics(&mut m) };
        FontMetrics {
            design_units_per_em: m.base.designUnitsPerEm,
            ascent: m.base.ascent,
            descent: m.base.descent,
            line_gap: m.base.lineGap,
            cap_height: m.base.capHeight,
            x_height: m.base.xHeight,
            underline_position: m.base.underlinePosition,
            underline_thickness: m.base.underlineThickness,
            strikethrough_position: m.base.strikethroughPosition,
            strikethrough_thickness: m.base.strikethroughThickness,
            glyph_box_left: m.glyphBoxLeft,
            glyph_box_top: m.glyphBoxTop,
            glyph_box_right: m.glyphBoxRight,
            glyph_box_bottom: m.glyphBoxBottom,
        }
    }

    /// Returns the glyph that the face's character map assigns to `ch`, or `None` if the face
    /// has no glyph for it.
    pub fn glyph_index(&self, ch: char) -> Option<u16> {
        let mut glyph = 0;
        unsafe {
            self.0.GetGlyphIndices(&(ch as u32), 1, &mut glyph).unwrap();
        }
        (glyph != 0).then_some(glyph)
    }

    /// Returns the metrics of `glyph` in design units.
    pub fn glyph_metrics(&self, glyph: u16) -> GlyphMetrics {
        let mut m = DWRITE_GLYPH_METRICS::default();
        unsafe {
            self.0
                .GetDesignGlyphMetrics(&glyph, 1, &mut m, false)
                .unwrap();
        }
        m.into()
    }

    /// Returns the metrics of each of `glyphs` in design units, with one DirectWrite call.
    pub fn glyph_metrics_many(&self, glyphs: &[u16]) -> Vec<GlyphMetrics> {
        let mut m = vec![DWRITE_GLYPH_METRICS::default(); glyphs.len()];
        if !glyphs.is_empty() {
            unsafe {
                self.0
                    .GetDesignGlyphMetrics(
                        glyphs.as_ptr(),
                        glyphs.len().try_into().unwrap(),
                        m.as_mut_ptr(),
                        false,
                    )
                    .unwrap();
            }
        }
        m.into_iter().map(Into::into).collect()
    }

    /// Borrows the underlying `IDWriteFontFace3` as `T` without a `QueryInterface` call.
    ///
    /// `T` is `IDWriteFontFace3` from other bindings, such as the `windows` crate; other
    /// interfaces fail to build. Use this to draw a [`GlyphRun`] with Direct2D.
    pub fn as_interface<T: Interface>(&self) -> &T {
        self.0.as_interface()
    }

    /// Casts the underlying `IDWriteFontFace3` to `T`.
    pub fn to_interface<T: Interface>(&self) -> Result<T> {
        self.0.cast()
    }
}

impl PartialEq for FontFace {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_raw() == other.0.as_raw()
    }
}

impl Eq for FontFace {}

impl Hash for FontFace {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.as_raw().hash(state);
    }
}

impl std::fmt::Debug for FontFace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FontFace")
            .field("family", &self.family_name())
            .field("weight", &self.weight())
            .field("style", &self.style())
            .finish()
    }
}

/// Font-wide metrics in design units. Divide by `design_units_per_em` and multiply by the font
/// size to convert to device-independent pixels.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct FontMetrics {
    /// Design units in one em.
    pub design_units_per_em: u16,
    /// Distance from the baseline to the top of the line.
    pub ascent: u16,
    /// Distance from the baseline to the bottom of the line.
    pub descent: u16,
    /// Recommended extra space between lines.
    pub line_gap: i16,
    /// Height of flat capital letters above the baseline.
    pub cap_height: u16,
    /// Height of flat lowercase letters above the baseline.
    pub x_height: u16,
    /// Position of the underline relative to the baseline; negative is below.
    pub underline_position: i16,
    /// Thickness of the underline.
    pub underline_thickness: u16,
    /// Position of the strikethrough relative to the baseline.
    pub strikethrough_position: i16,
    /// Thickness of the strikethrough.
    pub strikethrough_thickness: u16,
    /// Left edge of the box enclosing all glyphs.
    pub glyph_box_left: i16,
    /// Top edge of the box enclosing all glyphs, above the baseline.
    pub glyph_box_top: i16,
    /// Right edge of the box enclosing all glyphs.
    pub glyph_box_right: i16,
    /// Bottom edge of the box enclosing all glyphs; negative is below the baseline.
    pub glyph_box_bottom: i16,
}

/// Metrics of one glyph in design units.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct GlyphMetrics {
    /// Distance from the horizontal origin to the left edge of the glyph's black box.
    pub left_side_bearing: i32,
    /// Horizontal advance.
    pub advance_width: u32,
    /// Distance from the right edge of the black box to the advance.
    pub right_side_bearing: i32,
    /// Distance from the vertical origin to the top of the black box.
    pub top_side_bearing: i32,
    /// Vertical advance.
    pub advance_height: u32,
    /// Distance from the bottom of the black box to the vertical advance.
    pub bottom_side_bearing: i32,
    /// Vertical origin, measured upward from the baseline.
    pub vertical_origin_y: i32,
}

impl From<DWRITE_GLYPH_METRICS> for GlyphMetrics {
    fn from(m: DWRITE_GLYPH_METRICS) -> Self {
        Self {
            left_side_bearing: m.leftSideBearing,
            advance_width: m.advanceWidth,
            right_side_bearing: m.rightSideBearing,
            top_side_bearing: m.topSideBearing,
            advance_height: m.advanceHeight,
            bottom_side_bearing: m.bottomSideBearing,
            vertical_origin_y: m.verticalOriginY,
        }
    }
}
