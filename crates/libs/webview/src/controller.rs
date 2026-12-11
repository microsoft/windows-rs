use super::*;

/// A 32-bit RGBA color, used for the browser's
/// [default background](Controller::set_default_background_color).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    /// A fully transparent color, letting the host window show through where the
    /// page has not painted.
    pub const TRANSPARENT: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };

    fn from_raw(value: COREWEBVIEW2_COLOR) -> Self {
        Self {
            r: value.R,
            g: value.G,
            b: value.B,
            a: value.A,
        }
    }

    fn to_raw(self) -> COREWEBVIEW2_COLOR {
        COREWEBVIEW2_COLOR {
            A: self.a,
            R: self.r,
            G: self.g,
            B: self.b,
        }
    }
}

/// Configures a [`Controller`] at creation time - its profile, whether it runs
/// in private mode, and the color painted before content loads. Build one with
/// the fluent setters and pass it when creating a controller.
#[derive(Clone, Debug, Default)]
pub struct ControllerOptions {
    profile_name: Option<String>,
    is_in_private_mode: bool,
    default_background_color: Option<Color>,
}

impl ControllerOptions {
    /// Creates options with all WebView2 defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the name of the profile the controller uses, isolating its cookies,
    /// storage, and cache from other profiles in the same user-data folder.
    pub fn profile_name(mut self, value: impl Into<String>) -> Self {
        self.profile_name = Some(value.into());
        self
    }

    /// Runs the controller in private (incognito) mode, leaving no profile data
    /// on disk.
    pub fn in_private_mode(mut self, value: bool) -> Self {
        self.is_in_private_mode = value;
        self
    }

    /// Sets the color painted behind the page before content loads. Use
    /// [`Color::TRANSPARENT`] for a transparent browser from the first frame.
    pub fn default_background_color(mut self, color: Color) -> Self {
        self.default_background_color = Some(color);
        self
    }

    pub(crate) fn create_controller<F: FnOnce(Result<Controller>) + 'static>(
        &self,
        environment: &ICoreWebView2Environment,
        parent: HWND,
        handler: F,
    ) -> Result<()> {
        let environment: ICoreWebView2Environment10 = environment.cast()?;
        let options = unsafe { environment.CreateCoreWebView2ControllerOptions()? };

        if let Some(profile_name) = &self.profile_name {
            let profile_name = HSTRING::from(profile_name);
            unsafe { options.SetProfileName(&profile_name).ok()? };
        }
        unsafe {
            options
                .SetIsInPrivateModeEnabled(self.is_in_private_mode)
                .ok()?;
        };
        if let Some(color) = self.default_background_color {
            let options: ICoreWebView2ControllerOptions3 = options.cast()?;
            unsafe { options.SetDefaultBackgroundColor(color.to_raw()).ok()? };
        }

        let handler = handler::ControllerCompleted::create(handler);
        unsafe { environment.CreateCoreWebView2ControllerWithOptions(parent, &options, &handler) }
            .ok()
    }
}

impl Controller {
    /// Returns the bounds of the browser within the parent window as `(left, top, right, bottom)`
    /// pixels.
    pub fn bounds(&self) -> Result<(i32, i32, i32, i32)> {
        let rect = unsafe { self.0.Bounds()? };
        Ok((rect.left, rect.top, rect.right, rect.bottom))
    }

    /// Sets the bounds of the browser within the parent window, in pixels.
    pub fn set_bounds(&self, left: i32, top: i32, right: i32, bottom: i32) -> Result<()> {
        unsafe {
            self.0
                .SetBounds(RECT {
                    left,
                    top,
                    right,
                    bottom,
                })
                .ok()
        }
    }

    /// Returns the color painted behind the page before content loads and
    /// wherever the page is transparent.
    pub fn default_background_color(&self) -> Result<Color> {
        let source: ICoreWebView2Controller2 = self.0.cast()?;
        Ok(Color::from_raw(unsafe { source.DefaultBackgroundColor()? }))
    }

    /// Sets the color painted behind the page before content loads and wherever
    /// the page is transparent. Use [`Color::TRANSPARENT`] to let the host window
    /// show through; only fully opaque (`a = 255`) and fully transparent
    /// (`a = 0`) colors are supported.
    pub fn set_default_background_color(&self, color: Color) -> Result<()> {
        let source: ICoreWebView2Controller2 = self.0.cast()?;
        unsafe { source.SetDefaultBackgroundColor(color.to_raw()) }.ok()
    }
}
