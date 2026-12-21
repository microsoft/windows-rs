use super::*;

/// Configures a Windows dialog that selects one filesystem file.
#[derive(Clone, Debug, Default)]
pub struct OpenFilePicker {
    title: Option<String>,
    commit_label: Option<String>,
    filters: Vec<FileFilter>,
    initial_filter: Option<usize>,
    settings: DialogSettings,
}

impl OpenFilePicker {
    /// Creates a picker with the native dialog defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the dialog title.
    pub fn title(mut self, value: impl Into<String>) -> Self {
        self.title = Some(value.into());
        self
    }

    /// Sets the label of the button that confirms the selection.
    pub fn commit_label(mut self, value: impl Into<String>) -> Self {
        self.commit_label = Some(value.into());
        self
    }

    /// Adds a file-type filter from extensions such as `"rs"` or `".rs"`.
    pub fn filter_extensions<I, S>(mut self, name: impl Into<String>, extensions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.filters.push(FileFilter::extensions(name, extensions));
        self
    }

    /// Adds a file-type filter from native wildcard patterns such as `"*.jpg"`.
    pub fn filter_patterns<I, S>(mut self, name: impl Into<String>, patterns: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.filters.push(FileFilter::patterns(name, patterns));
        self
    }

    /// Adds an unrestricted "All files" filter.
    pub fn filter_all(mut self) -> Self {
        self.filters.push(FileFilter::all());
        self
    }

    /// Selects the initially active file filter by zero-based index.
    pub fn initial_filter(mut self, index: usize) -> Self {
        self.initial_filter = Some(index);
        self
    }

    /// Sets the folder used when the dialog has no persisted location.
    pub fn default_folder(mut self, value: impl Into<PathBuf>) -> Self {
        self.settings.set_default(value);
        self
    }

    /// Sets the folder initially displayed by the dialog.
    pub fn folder(mut self, value: impl Into<PathBuf>) -> Self {
        self.settings.set_folder(value);
        self
    }

    /// Sets the known folder used when the dialog has no persisted location.
    pub fn default_location(mut self, value: PickerLocation) -> Self {
        self.settings.set_default_location(value);
        self
    }

    /// Sets the known folder initially displayed by the dialog.
    pub fn location(mut self, value: PickerLocation) -> Self {
        self.settings.set_location(value);
        self
    }

    /// Closes the picker when `token` is cancelled; see [`PickerCancel`].
    pub fn cancellation(mut self, token: &PickerCancel) -> Self {
        self.settings.set_cancel(token);
        self
    }

    /// Sets the stable identifier used by the Shell to persist dialog state.
    pub fn client_id(mut self, value: GUID) -> Self {
        self.settings.set_client_id(value);
        self
    }

    /// Shows the picker owned by the given window.
    #[cfg(feature = "system")]
    pub fn show(self, owner: &windows_window::Window) -> Result<Option<PathBuf>> {
        self.show_for_hwnd(owner.hwnd())
    }

    /// Shows the picker owned by a raw window handle, or unowned if `owner` is null.
    ///
    /// The calling thread must be a COM single-threaded apartment (STA).
    pub fn show_for_hwnd(self, owner: *mut core::ffi::c_void) -> Result<Option<PathBuf>> {
        let (dialog, prepared, _filters) = self.prepare(FOS_FORCEFILESYSTEM as u32)?;
        show_dialog(&dialog, &prepared, owner)
    }

    /// Shows the picker with multiple selection enabled.
    ///
    /// An empty vector means the user cancelled.
    #[cfg(feature = "system")]
    pub fn show_multiple(self, owner: &windows_window::Window) -> Result<Vec<PathBuf>> {
        self.show_multiple_for_hwnd(owner.hwnd())
    }

    /// Shows the picker with multiple selection enabled and owned by a raw window handle, or
    /// unowned if `owner` is null.
    ///
    /// An empty vector means the user cancelled. The calling thread must be a COM single-threaded
    /// apartment (STA).
    pub fn show_multiple_for_hwnd(self, owner: *mut core::ffi::c_void) -> Result<Vec<PathBuf>> {
        let (dialog, prepared, _filters) =
            self.prepare((FOS_FORCEFILESYSTEM | FOS_ALLOWMULTISELECT) as u32)?;
        show_dialog_multiple(&dialog, &prepared, owner)
    }

    fn prepare(
        self,
        required_options: FILEOPENDIALOGOPTIONS,
    ) -> Result<(IFileOpenDialog, PreparedDialog, PreparedFilters)> {
        let filters = PreparedFilters::new(&self.filters, self.initial_filter)?;
        let dialog: IFileOpenDialog = create_instance(&FileOpenDialog)?;
        let prepared = PreparedDialog::new(
            &dialog,
            DialogConfig {
                title: self.title.as_deref(),
                commit_label: self.commit_label.as_deref(),
                set_options: required_options,
                clear_options: 0,
                settings: &self.settings,
            },
        )?;
        filters.apply(&dialog)?;

        Ok((dialog, prepared, filters))
    }
}
