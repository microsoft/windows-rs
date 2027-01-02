//! Reads source labels through XAML Diagnostics, as DevTools does.

use super::*;
use std::ffi::c_void;
use windows_core::*;

static SITE: Mutex<Option<Site>> = Mutex::new(None);

struct Site(native::IXamlDiagnostics);

// SAFETY: only the UI thread uses the interface.
unsafe impl Send for Site {}

/// Asks WinUI to load this executable as its diagnostics module. The connection arrives later.
pub(super) fn connect() -> Result<()> {
    type Initialize =
        unsafe extern "system" fn(PCWSTR, u32, PCWSTR, PCWSTR, GUID, PCWSTR) -> HRESULT;

    let executable = HSTRING::from(std::env::current_exe().unwrap().as_os_str());
    // SAFETY: the signature is the one that xamlOM.h declares.
    unsafe {
        let library = native::LoadLibraryW(w!("Microsoft.Internal.FrameworkUdk.dll"));
        let initialize: Option<Initialize> = std::mem::transmute(native::GetProcAddress(
            library,
            s!("InitializeXamlDiagnosticsEx"),
        ));
        initialize.unwrap()(
            w!("WinUIVisualDiagConnection1"),
            std::process::id(),
            w!(""),
            PCWSTR(executable.as_ptr()),
            GUID::zeroed(),
            PCWSTR::null(),
        )
        .ok()
    }
}

/// Returns "none" for a control without a label.
pub(super) fn label(object: &native::DependencyObject) -> String {
    let site = SITE.lock().unwrap();
    let diagnostics = &site.as_ref().unwrap().0;
    let service: native::IVisualTreeService = diagnostics.cast().unwrap();
    let (mut sources, mut source_count) = (std::ptr::null_mut(), 0);
    let (mut values, mut value_count) = (std::ptr::null_mut(), 0);
    // SAFETY: a successful call returns `value_count` values, which this test process never frees.
    let values = unsafe {
        service
            .GetPropertyValuesChain(
                diagnostics.GetHandleFromIInspectable(object).unwrap(),
                &mut source_count,
                &mut sources,
                &mut value_count,
                &mut values,
            )
            .unwrap();
        std::slice::from_raw_parts(values, value_count as usize)
    };
    // The value in effect comes before the default.
    values
        .iter()
        .find(|value| String::from_utf16_lossy(&value.PropertyName).ends_with(".ReactorSource"))
        .map_or("none".into(), |value| {
            String::from_utf16_lossy(&value.Value)
        })
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllGetClassObject(
    _: *const GUID,
    iid: *const GUID,
    object: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: the caller provides the interface ID and the output pointer.
    unsafe { native::IClassFactory::from(Tap).query(iid, object) }
}

/// Receives the connection.
#[implement(native::IClassFactory, native::IObjectWithSite)]
struct Tap;

impl native::IClassFactory_Impl for Tap_Impl {
    fn CreateInstance(
        &self,
        _: Ref<IUnknown>,
        iid: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        // SAFETY: the caller provides the interface ID and the output pointer.
        unsafe { self.to_interface::<IUnknown>().query(iid, object).ok() }
    }

    fn LockServer(&self, _: BOOL) -> HRESULT {
        HRESULT(0)
    }
}

impl native::IObjectWithSite_Impl for Tap_Impl {
    fn SetSite(&self, site: Ref<IUnknown>) -> HRESULT {
        *SITE.lock().unwrap() = site.as_ref().map(|site| Site(site.cast().unwrap()));
        HRESULT(0)
    }

    fn GetSite(&self, _: *const GUID, _: *mut *mut c_void) -> Result<()> {
        unimplemented!()
    }
}
