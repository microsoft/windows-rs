use super::*;

/// Creates a window that presents a [`Component`].
pub struct Application {
    pub(crate) title: String,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl Application {
    /// Creates an application window description with the given title.
    pub fn new(title: &str) -> Self {
        Self {
            title: title.to_string(),
            width: 800.0,
            height: 600.0,
        }
    }

    /// Sets the initial client size in device-independent pixels. Negative, NaN, and infinite
    /// values are treated as zero.
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.width = extent(width);
        self.height = extent(height);
        self
    }

    /// Shows the window and runs the message loop until it is closed.
    pub fn run<C: Component>(self, component: C) -> Result<()> {
        run(self, component)
    }
}
