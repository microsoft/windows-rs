use super::*;

/// Runs a root [`Component`] and its windows.
pub struct Application {
    pub(crate) title: String,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) placement: Option<Placement>,
    pub(crate) keep_alive: bool,
    pub(crate) software_rendering: bool,
}

/// Where a window is on the screen, for saving when it closes (see [`Window::on_close`]) and
/// restoring with [`Application::placement`].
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
            keep_alive: false,
            software_rendering: false,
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

    /// Keeps the root component and its tasks running when [`windows`] is empty, even at
    /// startup. By default an empty declaration ends the application.
    ///
    /// Handle [`Window::on_close`] by removing the window from the view. A task can then
    /// send a message to open another window. An unhandled close still exits, as does
    /// [`Context::exit`].
    pub fn keep_alive(mut self, keep_alive: bool) -> Self {
        self.keep_alive = keep_alive;
        self
    }

    /// Draws all windows with the Windows software rasterizer (WARP) instead of the default
    /// hardware adapter. The choice also applies when the device is recreated.
    ///
    /// This can reduce startup time and memory use for a small utility. Scrolling and
    /// animation can use more CPU. Windows still handles presentation and composition.
    pub fn software_rendering(mut self) -> Self {
        self.software_rendering = true;
        self
    }

    /// Shows the component's windows and runs the message loop until the application exits.
    /// See [`Window::on_close`] to handle a close request without exiting.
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
