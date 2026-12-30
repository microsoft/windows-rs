use super::*;
use app_shim::{create_application, install_xaml_controls_resources};
use bindings::IElementFactory;
use transient_menu::TransientMenuHost;
use windows_collections::*;
use windows_core::{
    ComObject, Event as WinEvent, HRESULT, HSTRING, IInspectable, IUnknownImpl, Interface, Ref,
    implement_decl,
};

#[expect(
    clippy::upper_case_acronyms,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals
)]
// Only source labels, which release builds leave out, use some of these bindings.
#[cfg_attr(not(debug_assertions), allow(dead_code))]
mod bindings;

mod app;
mod app_shim;
mod bootstrap;
mod local;
mod notifyicon;
#[cfg(debug_assertions)]
mod source;
#[cfg(not(debug_assertions))]
#[path = "source_off.rs"]
mod source;
mod transient_menu;
mod winui;

pub use app::*;
pub(crate) use source::*;
pub use winui::*;

struct PhysicalCoordinates(bindings::DPI_AWARENESS_CONTEXT);

impl PhysicalCoordinates {
    fn enter() -> windows_core::Result<Self> {
        let previous = unsafe {
            bindings::SetThreadDpiAwarenessContext(
                bindings::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            )
        };
        if previous.is_null() {
            return Err(windows_core::Error::from_thread());
        }
        Ok(Self(previous))
    }
}

impl Drop for PhysicalCoordinates {
    fn drop(&mut self) {
        unsafe {
            _ = bindings::SetThreadDpiAwarenessContext(self.0);
        }
    }
}
