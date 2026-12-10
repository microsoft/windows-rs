use super::*;

impl Environment {
    /// Starts creating the default WebView2 environment.
    ///
    /// Requires a COM STA with a message loop. `handler` receives the creation result at most once
    /// on the calling thread and may run before this method returns. Errors can also return directly.
    pub fn create<F: FnOnce(Result<Self>) + 'static>(handler: F) -> Result<()> {
        create_environment(handler)
    }

    /// Starts creating a WebView2 environment configured by `options`.
    ///
    /// Threading and error delivery follow [`Self::create`].
    pub fn create_with_options<F: FnOnce(Result<Self>) + 'static>(
        options: &EnvironmentOptions,
        handler: F,
    ) -> Result<()> {
        options.create_environment(handler)
    }

    /// Starts creating a [`Controller`] hosted in a raw window handle.
    ///
    /// `parent` must be a valid window handle owned by the calling thread. Keep it valid through
    /// completion and for the lifetime of the controller.
    pub fn create_controller_for_hwnd<F: FnOnce(Result<Controller>) + 'static>(
        &self,
        parent: *mut core::ffi::c_void,
        handler: F,
    ) -> Result<()> {
        validate_parent(parent)?;
        let handler = handler::ControllerCompleted::create(handler);
        unsafe { self.0.CreateCoreWebView2Controller(parent.cast(), &handler) }.ok()
    }

    /// Starts creating an option-configured [`Controller`] hosted in a raw window handle.
    ///
    /// `parent` must be a valid window handle owned by the calling thread. Keep it valid through
    /// completion and for the lifetime of the controller.
    pub fn create_controller_with_options_for_hwnd<F: FnOnce(Result<Controller>) + 'static>(
        &self,
        parent: *mut core::ffi::c_void,
        options: &ControllerOptions,
        handler: F,
    ) -> Result<()> {
        validate_parent(parent)?;
        options.create_controller(&self.0, parent.cast(), handler)
    }
}

impl Environment {
    /// Returns the version of the WebView2 runtime that a default [`Environment`] would use,
    /// without creating one. Fails when no compatible runtime is installed.
    pub fn available_browser_version() -> Result<String> {
        let mut version = PWSTR::null();
        unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version).ok()? };
        Ok(unsafe { string::take(version) })
    }
}

fn create_environment<F: FnOnce(Result<Environment>) + 'static>(handler: F) -> Result<()> {
    let handler = handler::EnvironmentCompleted::create(handler);
    unsafe { CreateCoreWebView2Environment(Interface::as_raw(&handler)).ok() }
}

pub(crate) fn validate_parent(parent: *mut core::ffi::c_void) -> Result<()> {
    if parent.is_null() {
        Err(Error::new(
            E_INVALIDARG,
            "WebView2 parent HWND must not be null",
        ))
    } else {
        Ok(())
    }
}
