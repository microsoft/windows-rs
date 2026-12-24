use super::*;

/// An active Direct2D draw pass.
///
/// Drawing coordinates and stroke widths use device-independent pixels (DIPs). Dropping an owned
/// session ends its draw pass and records its result for the owning target or swap chain.
pub struct DrawingSession<'a> {
    context: &'a ID2D1DeviceContext,
    mode: Mode<'a>,
}

enum Mode<'a> {
    /// This session owns the `BeginDraw`/`EndDraw` bracket.
    Owned { end_draw_result: &'a Cell<HRESULT> },
    /// This borrowed context is already bracketed by its owner.
    Borrowed { offset: Matrix3x2 },
}

impl<'a> DrawingSession<'a> {
    pub(crate) fn new(
        context: &'a ID2D1DeviceContext,
        end_draw_result: &'a Cell<HRESULT>,
    ) -> Result<Self> {
        unsafe { context.BeginDraw() };
        Ok(Self {
            context,
            mode: Mode::Owned { end_draw_result },
        })
    }

    /// Wraps a context that is already inside a caller-owned `BeginDraw`/`EndDraw` bracket.
    ///
    /// `context` is an `ID2D1DeviceContext` from any bindings, such as the `windows` crate; other
    /// interfaces fail to build. `offset` maps surface-local coordinates into a shared atlas while
    /// keeping caller-visible transforms relative to `(0, 0)`.
    pub fn from_borrowed_context<T: Interface>(context: &'a T, offset: Matrix3x2) -> Self {
        let context = context.as_interface::<ID2D1DeviceContext>();
        debug_assert!(
            offset.m11 == 1.0 && offset.m12 == 0.0 && offset.m21 == 0.0 && offset.m22 == 1.0,
            "offset must be a pure translation: get_transform decomposes it by negating m31/m32"
        );
        unsafe { context.SetTransform(&offset) };
        Self {
            context,
            mode: Mode::Borrowed { offset },
        }
    }

    /// Wraps a borrowed context whose coordinates are device-independent pixels at `dpi`.
    ///
    /// See [`from_borrowed_context`](Self::from_borrowed_context).
    pub fn from_borrowed_context_with_dpi<T: Interface>(
        context: &'a T,
        offset: Matrix3x2,
        dpi: f32,
    ) -> Self {
        let context = context.as_interface::<ID2D1DeviceContext>();
        unsafe { context.SetDpi(dpi, dpi) };
        Self::from_borrowed_context(context, offset)
    }

    /// Clears the current target to `color`.
    pub fn clear(&self, color: ColorF) {
        let c: D2D1_COLOR_F = color.into();
        unsafe { self.context.Clear(Some(&c)) };
    }

    /// Draws a line with the given DIP stroke width.
    pub fn draw_line(&self, p0: Vector2, p1: Vector2, brush: &impl Paint, width: f32) {
        unsafe {
            self.context
                .DrawLine(p0, p1, brush.as_raw_brush(), width, None);
        }
    }

    /// Draws a styled line with the given DIP stroke width.
    pub fn draw_line_styled(
        &self,
        p0: Vector2,
        p1: Vector2,
        brush: &impl Paint,
        width: f32,
        style: &StrokeStyle,
    ) {
        unsafe {
            self.context
                .DrawLine(p0, p1, brush.as_raw_brush(), width, &style.0);
        }
    }

    /// Draws a rectangle outline with the given DIP stroke width.
    pub fn draw_rect(&self, rect: &Rect, brush: &impl Paint, width: f32) {
        unsafe {
            self.context
                .DrawRectangle(&rect.to_abi(), brush.as_raw_brush(), width, None);
        }
    }

    /// Draws a styled rectangle outline with the given DIP stroke width.
    pub fn draw_rect_styled(
        &self,
        rect: &Rect,
        brush: &impl Paint,
        width: f32,
        style: &StrokeStyle,
    ) {
        unsafe {
            self.context
                .DrawRectangle(&rect.to_abi(), brush.as_raw_brush(), width, &style.0);
        }
    }

    /// Fills a rectangle.
    pub fn fill_rect(&self, rect: &Rect, brush: &impl Paint) {
        unsafe {
            self.context
                .FillRectangle(&rect.to_abi(), brush.as_raw_brush());
        }
    }

    /// Draws a rounded rectangle outline with the given DIP stroke width.
    pub fn draw_rounded_rect(&self, rect: &RoundedRect, brush: &impl Paint, width: f32) {
        unsafe {
            self.context
                .DrawRoundedRectangle(&rect.to_abi(), brush.as_raw_brush(), width, None);
        }
    }

    /// Draws a styled rounded rectangle outline with the given DIP stroke width.
    pub fn draw_rounded_rect_styled(
        &self,
        rect: &RoundedRect,
        brush: &impl Paint,
        width: f32,
        style: &StrokeStyle,
    ) {
        unsafe {
            self.context.DrawRoundedRectangle(
                &rect.to_abi(),
                brush.as_raw_brush(),
                width,
                &style.0,
            );
        }
    }

    /// Fills a rounded rectangle.
    pub fn fill_rounded_rect(&self, rect: &RoundedRect, brush: &impl Paint) {
        unsafe {
            self.context
                .FillRoundedRectangle(&rect.to_abi(), brush.as_raw_brush());
        }
    }

    /// Draws an ellipse outline with the given DIP stroke width.
    pub fn draw_ellipse(&self, ellipse: &Ellipse, brush: &impl Paint, width: f32) {
        unsafe {
            self.context
                .DrawEllipse(&ellipse.to_abi(), brush.as_raw_brush(), width, None);
        }
    }

    /// Draws a styled ellipse outline with the given DIP stroke width.
    pub fn draw_ellipse_styled(
        &self,
        ellipse: &Ellipse,
        brush: &impl Paint,
        width: f32,
        style: &StrokeStyle,
    ) {
        unsafe {
            self.context
                .DrawEllipse(&ellipse.to_abi(), brush.as_raw_brush(), width, &style.0);
        }
    }

    /// Fills an ellipse.
    pub fn fill_ellipse(&self, ellipse: &Ellipse, brush: &impl Paint) {
        unsafe {
            self.context
                .FillEllipse(&ellipse.to_abi(), brush.as_raw_brush());
        }
    }

    /// Creates a solid-color brush for this device context.
    pub fn create_solid_brush(&self, color: ColorF) -> Result<Brush> {
        let c: D2D1_COLOR_F = color.into();
        unsafe { self.context.CreateSolidColorBrush(&c, None).map(Brush) }
    }

    /// Stops define colors at positions 0.0-1.0 along the axis from `start` to `end`.
    pub fn create_linear_gradient(
        &self,
        start: Vector2,
        end: Vector2,
        stops: &[GradientStop],
    ) -> Result<LinearGradient> {
        let collection = self.gradient_stops(stops)?;
        unsafe {
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: start,
                endPoint: end,
            };
            self.context
                .CreateLinearGradientBrush(&props, None, &collection)
                .map(LinearGradient)
        }
    }

    /// Stops define colors at positions 0.0 (center) to 1.0 (edge).
    pub fn create_radial_gradient(
        &self,
        center: Vector2,
        radius_x: f32,
        radius_y: f32,
        stops: &[GradientStop],
    ) -> Result<RadialGradient> {
        let collection = self.gradient_stops(stops)?;
        unsafe {
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center,
                gradientOriginOffset: Vector2::new(0.0, 0.0),
                radiusX: radius_x,
                radiusY: radius_y,
            };
            self.context
                .CreateRadialGradientBrush(&props, None, &collection)
                .map(RadialGradient)
        }
    }

    fn gradient_stops(&self, stops: &[GradientStop]) -> Result<ID2D1GradientStopCollection> {
        let stops = GradientStop::as_abi(stops);
        unsafe {
            self.context.CreateGradientStopCollection(
                stops.as_ptr(),
                stops.len().try_into().unwrap(),
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )
        }
    }

    /// Draws text into a layout rectangle measured in DIPs. Color glyphs, such as emoji, draw in
    /// their own colors.
    pub fn draw_text(&self, text: &str, format: &TextFormat, rect: &Rect, brush: &impl Paint) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.context.DrawText(
                wide.as_ptr(),
                wide.len().try_into().unwrap(),
                format.as_interface::<IDWriteTextFormat1>(),
                &rect.to_abi(),
                brush.as_raw_brush(),
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                0,
            );
        }
    }

    /// Draws a pre-shaped [`TextLayout`] with its top-left at `origin`. Color glyphs, such as
    /// emoji, draw in their own colors.
    ///
    /// Prefer this over [`draw_text`](Self::draw_text) when the same text is
    /// drawn across frames: the layout is shaped once and reused.
    pub fn draw_text_layout(&self, origin: Vector2, layout: &TextLayout, brush: &impl Paint) {
        unsafe {
            self.context.DrawTextLayout(
                origin,
                layout.as_interface::<IDWriteTextLayout>(),
                brush.as_raw_brush(),
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        }
    }

    /// Draws a [`TextLayout`] like [`draw_text_layout`](Self::draw_text_layout), with each range
    /// of UTF-8 byte offsets in `ranges` drawn with its own brush instead of `brush`. A later
    /// range overrides an earlier one where they overlap.
    pub fn draw_text_layout_ranges(
        &self,
        origin: Vector2,
        layout: &TextLayout,
        brush: &impl Paint,
        ranges: &[(core::ops::Range<usize>, &dyn Paint)],
    ) {
        let effects: Vec<(_, &IUnknown)> = ranges
            .iter()
            .map(|(range, paint)| (range.clone(), paint.as_raw_brush().into()))
            .collect();
        layout.with_drawing_effects(&effects, || self.draw_text_layout(origin, layout, brush));
    }

    /// Draws a path outline with the given DIP stroke width.
    pub fn draw_path(&self, path: &Path, brush: &impl Paint, width: f32) {
        unsafe {
            self.context
                .DrawGeometry(&path.raw, brush.as_raw_brush(), width, None);
        }
    }

    /// Draws a styled path outline with the given DIP stroke width.
    pub fn draw_path_styled(
        &self,
        path: &Path,
        brush: &impl Paint,
        width: f32,
        style: &StrokeStyle,
    ) {
        unsafe {
            self.context
                .DrawGeometry(&path.raw, brush.as_raw_brush(), width, &style.0);
        }
    }

    /// Fills a path.
    pub fn fill_path(&self, path: &Path, brush: &impl Paint) {
        unsafe {
            self.context
                .FillGeometry(&path.raw, brush.as_raw_brush(), None);
        }
    }

    /// Draws a bitmap into the DIP rectangle `dest` using linear interpolation.
    pub fn draw_bitmap(&self, bitmap: &Bitmap, dest: &Rect, opacity: f32) {
        unsafe {
            self.context.DrawBitmap(
                &bitmap.0,
                Some(&dest.to_abi()),
                opacity,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
    }

    /// Loads a bitmap from a file into this device context.
    pub fn load_bitmap(&self, path: impl AsRef<std::path::Path>) -> Result<Bitmap> {
        Bitmap::load_from_file(self.context, path.as_ref())
    }

    /// The largest width or height, in pixels, of a bitmap the device can create.
    pub fn maximum_bitmap_size(&self) -> u32 {
        unsafe { self.context.GetMaximumBitmapSize() }
    }

    /// Creates a bitmap from tightly packed 32-bit premultiplied BGRA pixels.
    pub fn create_bitmap(&self, pixels: &[u8], width: u32, height: u32) -> Result<Bitmap> {
        Bitmap::from_bytes(
            self.context,
            pixels,
            width,
            height,
            AlphaMode::Premultiplied,
        )
    }

    /// Creates a bitmap from tightly packed 32-bit BGRA pixels with an explicit [`AlphaMode`].
    pub fn create_bitmap_with_alpha(
        &self,
        pixels: &[u8],
        width: u32,
        height: u32,
        alpha: AlphaMode,
    ) -> Result<Bitmap> {
        Bitmap::from_bytes(self.context, pixels, width, height, alpha)
    }

    /// Sets the transform used by subsequent drawing operations.
    pub fn set_transform(&self, transform: &Matrix3x2) {
        let m = match &self.mode {
            Mode::Borrowed { offset } => *transform * *offset,
            Mode::Owned { .. } => *transform,
        };
        unsafe { self.context.SetTransform(&m) };
    }

    /// Returns the caller-visible drawing transform.
    pub fn transform(&self) -> Matrix3x2 {
        let mut transform = Matrix3x2::default();
        unsafe { self.context.GetTransform(&mut transform) };
        match &self.mode {
            Mode::Borrowed { offset } => {
                transform * Matrix3x2::translation(-offset.m31, -offset.m32)
            }
            Mode::Owned { .. } => transform,
        }
    }

    /// Applies a transform for the duration of the closure, then restores the previous one.
    pub fn with_transform(&self, transform: &Matrix3x2, f: impl FnOnce()) {
        let prev = self.transform();
        self.set_transform(transform);
        f();
        self.set_transform(&prev);
    }

    /// Clips drawing for the duration of the closure, then restores the previous clip.
    ///
    /// `rect` is in DIPs under the current transform. Direct2D uses its axis-aligned bounding
    /// box in target space, with aliased edges. Nested clips intersect.
    pub fn with_clip(&self, rect: &Rect, f: impl FnOnce()) {
        struct PopClip<'a>(&'a ID2D1DeviceContext);
        impl Drop for PopClip<'_> {
            fn drop(&mut self) {
                unsafe { self.0.PopAxisAlignedClip() };
            }
        }
        unsafe {
            self.context
                .PushAxisAlignedClip(&rect.to_abi(), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let _clip = PopClip(self.context);
        f();
    }

    /// Borrows the underlying `ID2D1DeviceContext` as `T` without a `QueryInterface` call.
    ///
    /// `T` is `ID2D1DeviceContext` from other bindings, such as the `windows` crate; other
    /// interfaces fail to build. Use [`to_interface`](Self::to_interface) to query for other
    /// interfaces.
    pub fn as_interface<T: Interface>(&self) -> &T {
        self.context.as_interface()
    }

    /// Casts the underlying `ID2D1DeviceContext` to `T`.
    pub fn to_interface<T: Interface>(&self) -> Result<T> {
        self.context.cast()
    }

    /// Creates a bitmap target with the current target's pixel size and the session's DPI.
    pub fn create_bitmap_target(&self) -> Result<Bitmap> {
        let size = unsafe { self.context.GetPixelSize() };
        self.bitmap_target(size.width, size.height)
    }

    /// Creates a bitmap target `width` by `height` pixels at the session's DPI.
    /// Both dimensions must be nonzero.
    ///
    /// Use [`Self::with_target`] to draw into it. For example, draw a strip wider than the
    /// viewport once, then scroll it with [`Self::draw_bitmap`].
    pub fn create_bitmap_target_with_size(&self, width: u32, height: u32) -> Result<Bitmap> {
        if width == 0 || height == 0 {
            return Err(Error::from_hresult(E_INVALIDARG));
        }
        self.bitmap_target(width, height)
    }

    fn bitmap_target(&self, width: u32, height: u32) -> Result<Bitmap> {
        let mut dpi_x = 0.0;
        let mut dpi_y = 0.0;
        unsafe { self.context.GetDpi(&mut dpi_x, &mut dpi_y) };
        RenderTarget::create_target(self.context, width, height, dpi_x, dpi_y).map(Bitmap)
    }

    /// Creates a shadow effect whose input is `source`.
    pub fn create_shadow(&self, source: &Bitmap) -> Result<Effect> {
        unsafe {
            let effect = self.context.CreateEffect(&CLSID_D2D1Shadow)?;
            effect.SetInput(0, &source.0, true);
            Ok(Effect(effect))
        }
    }

    /// Creates a rectangle shadow for [`draw_shadow`](Self::draw_shadow).
    pub fn create_rect_shadow(&self) -> Result<RectShadow> {
        let black: D2D1_COLOR_F = ColorF::BLACK.into();
        unsafe {
            Ok(RectShadow {
                effect: self.context.CreateEffect(&CLSID_D2D1Shadow)?,
                brush: self.context.CreateSolidColorBrush(&black, None)?,
            })
        }
    }

    /// Draws the soft shadow `rect` casts with `shadow`: the rectangle in `color`, blurred with a
    /// Gaussian of standard deviation `deviation` in DIPs. Draw it before the shape that casts it.
    pub fn draw_shadow(
        &self,
        shadow: &RectShadow,
        rect: &RoundedRect,
        deviation: f32,
        color: ColorF,
    ) -> Result<()> {
        unsafe {
            let list = self.context.CreateCommandList()?;
            let mut target = None;
            self.context.GetTarget(&mut target);
            // The list is drawn under the current transform, so it is recorded without one.
            let mut transform = Matrix3x2::default();
            self.context.GetTransform(&mut transform);
            self.context.SetTransform(&Matrix3x2::identity());
            self.context.SetTarget(&list);
            self.context
                .FillRoundedRectangle(&rect.to_abi(), &shadow.brush);
            self.context.SetTarget(target.as_ref());
            self.context.SetTransform(&transform);
            list.Close().ok()?;
            let effect = &shadow.effect;
            effect.SetInput(0, &list, true);
            let color = [color.r, color.g, color.b, color.a];
            effect
                .SetValue(
                    D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION as u32,
                    D2D1_PROPERTY_TYPE_UNKNOWN,
                    (&deviation as *const f32).cast(),
                    4,
                )
                .ok()?;
            effect
                .SetValue(
                    D2D1_SHADOW_PROP_COLOR as u32,
                    D2D1_PROPERTY_TYPE_UNKNOWN,
                    color.as_ptr().cast(),
                    16,
                )
                .ok()?;
            self.draw_image_effect(effect);
            // The effect is reused, so it does not keep this shadow's shape alive.
            effect.SetInput(0, None, true);
        }
        Ok(())
    }

    /// Redirect drawing to a bitmap target for the duration of the closure.
    pub fn with_target(&self, bitmap: &Bitmap, f: impl FnOnce()) {
        unsafe {
            let mut previous = None;
            self.context.GetTarget(&mut previous);
            self.context.SetTarget(&bitmap.0);
            f();
            self.context.SetTarget(previous.as_ref());
        }
    }

    /// Draws a bitmap image at its natural position and size.
    pub fn draw_image(&self, bitmap: &Bitmap) {
        unsafe {
            self.context.DrawImage(
                &bitmap.0,
                None,
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                0, // D2D1_COMPOSITE_MODE_SOURCE_OVER
            );
        }
    }

    /// Draws the output of a Direct2D effect.
    pub fn draw_effect(&self, effect: &Effect) {
        self.draw_image_effect(&effect.0);
    }

    fn draw_image_effect(&self, effect: &ID2D1Effect) {
        let mut output = None;
        unsafe { effect.GetOutput(&mut output) };
        if let Some(output) = output {
            unsafe {
                self.context.DrawImage(
                    &output,
                    None,
                    None,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    0, // D2D1_COMPOSITE_MODE_SOURCE_OVER
                );
            }
        }
    }
}

impl Drop for DrawingSession<'_> {
    fn drop(&mut self) {
        let Mode::Owned { end_draw_result } = self.mode else {
            return;
        };
        end_draw_result.set(unsafe { self.context.EndDraw(None, None) });
    }
}
