use super::*;

/// Creates a window that presents a [`Component`].
pub struct Application {
    pub(crate) title: String,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) placement: Option<Placement>,
}

/// A window's restore frame and maximized state. Save it with [`Window::on_save_placement`] and
/// pass it to [`Application::placement`] or [`Window::placement`] when creating the window.
///
/// On Windows the frame uses `WINDOWPLACEMENT` workspace coordinates, not screen coordinates.
/// Keep negative positions (a monitor can be left of the primary one) and do not convert the
/// frame to the device-independent client size used by [`Window::size`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Placement {
    /// The left edge of the window's restored (not maximized or minimized) frame, in physical
    /// pixels in the coordinates the platform restores windows in.
    pub x: i32,
    /// The top edge of the restored frame.
    pub y: i32,
    /// The width of the restored frame, in physical pixels.
    pub width: i32,
    /// The height of the restored frame, in physical pixels.
    pub height: i32,
    /// Whether the window is maximized. A minimized window reports the state it restores to.
    pub maximized: bool,
}

impl Application {
    /// Creates an application window description with the given title.
    pub fn new(title: &str) -> Self {
        Self {
            title: title.to_string(),
            width: 800.0,
            height: 600.0,
            placement: None,
        }
    }

    /// Places the window where a [`Placement`] says it was, instead of at the [size](Self::size)
    /// chosen for its content. The platform moves a window that would be off screen, such as
    /// one placed on a monitor that is no longer connected.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = Some(placement);
        self
    }

    /// Sets the initial client size in device-independent pixels. Negative, NaN, and infinite
    /// values are treated as zero.
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.width = extent(width);
        self.height = extent(height);
        self
    }

    /// Shows the window and runs the message loop until it is closed.
    ///
    /// Returns an error only if startup fails, such as creating the message window. Once running,
    /// a native failure other than device loss, or a canvas error, panics; device loss recovers.
    ///
    /// A panic while it runs, in the component or in the library, aborts the process. Unwinding
    /// could not cross the native callbacks that deliver input, and would skip closing the
    /// windows. The `testing` feature's `Harness` unwinds instead, so tests can expect panics.
    pub fn run<C: Component>(self, component: C) -> Result<()> {
        struct Abort;

        impl Drop for Abort {
            fn drop(&mut self) {
                std::process::abort();
            }
        }

        let abort = Abort;
        let result = run(self, component);
        core::mem::forget(abort);
        result
    }
}
