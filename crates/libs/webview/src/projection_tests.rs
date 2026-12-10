use super::*;

// This test double has the native navigation-completed ABI, including the unselected error slot.
#[interface("30d68b7d-20d9-4752-a9ca-ec8448fbb5c1")]
unsafe trait FailedNavigation: IUnknown {
    fn is_success(&self, value: *mut BOOL) -> HRESULT;
    fn web_error_status(&self, value: *mut i32) -> HRESULT;
    fn navigation_id(&self, value: *mut u64) -> HRESULT;
}

#[implement(FailedNavigation)]
struct Failure;

impl FailedNavigation_Impl for Failure_Impl {
    unsafe fn is_success(&self, _: *mut BOOL) -> HRESULT {
        HRESULT(0x80070005_u32 as i32)
    }

    unsafe fn web_error_status(&self, _: *mut i32) -> HRESULT {
        HRESULT(0x80070005_u32 as i32)
    }

    unsafe fn navigation_id(&self, _: *mut u64) -> HRESULT {
        HRESULT(0x80070005_u32 as i32)
    }
}

#[test]
fn native_getter_errors_are_not_values() {
    let native: FailedNavigation = Failure.into();
    let args = NavigationCompletedArgs(native.cast().unwrap());
    let denied = HRESULT(0x80070005_u32 as i32);
    assert_eq!(args.is_success().unwrap_err().code(), denied);
    assert_eq!(args.navigation_id().unwrap_err().code(), denied);
}

#[test]
fn unknown_enum_values_are_not_defaults() {
    assert_eq!(PermissionState::from_raw(71), PermissionState::Other(71));
    assert_eq!(DownloadState::from_raw(-17), DownloadState::Other(-17));
    assert_eq!(PermissionState::Other(71).to_raw(), 71);
    assert_eq!(PermissionKind::from_raw(9999), PermissionKind::Other(9999));
}

#[interface("79110ad3-cd5d-4373-8bc3-c60658f17a5f")]
unsafe trait BaseProfile: IUnknown {
    fn name(&self, value: *mut PWSTR) -> HRESULT;
    fn private(&self, value: *mut BOOL) -> HRESULT;
    fn path(&self, value: *mut PWSTR) -> HRESULT;
    fn folder(&self, value: *mut PWSTR) -> HRESULT;
    fn set_folder(&self, value: PCWSTR) -> HRESULT;
    fn scheme(&self, value: *mut i32) -> HRESULT;
    fn set_scheme(&self, value: i32) -> HRESULT;
}

#[implement(BaseProfile)]
struct ProfileValues(std::sync::atomic::AtomicI32);

impl BaseProfile_Impl for ProfileValues_Impl {
    unsafe fn name(&self, _: *mut PWSTR) -> HRESULT {
        HRESULT(0x80070005_u32 as i32)
    }
    unsafe fn private(&self, value: *mut BOOL) -> HRESULT {
        unsafe { *value = BOOL(1) };
        HRESULT(0)
    }
    unsafe fn path(&self, value: *mut PWSTR) -> HRESULT {
        unsafe { *value = string::allocate("") };
        HRESULT(0)
    }
    unsafe fn folder(&self, value: *mut PWSTR) -> HRESULT {
        unsafe { *value = string::allocate("\u{03bb}\u{1f600}") };
        HRESULT(0)
    }
    unsafe fn set_folder(&self, value: PCWSTR) -> HRESULT {
        assert_eq!(unsafe { value.to_string().unwrap() }, "\u{03bb}\u{1f600}");
        HRESULT(0)
    }
    unsafe fn scheme(&self, value: *mut i32) -> HRESULT {
        unsafe { *value = self.0.load(std::sync::atomic::Ordering::Relaxed) };
        HRESULT(0)
    }
    unsafe fn set_scheme(&self, value: i32) -> HRESULT {
        self.0.store(value, std::sync::atomic::Ordering::Relaxed);
        HRESULT(0)
    }
}

#[test]
fn base_interface_stays_usable_without_newer_versions() {
    let native: BaseProfile = ProfileValues(std::sync::atomic::AtomicI32::new(0)).into();
    let profile = Profile(native.cast().unwrap());
    assert_eq!(
        profile.name().unwrap_err().code(),
        HRESULT(0x80070005_u32 as i32)
    );
    assert_eq!(profile.path().unwrap(), "");
    assert!(profile.is_in_private_mode().unwrap());
    assert_eq!(
        profile.default_download_folder_path().unwrap(),
        "\u{03bb}\u{1f600}"
    );
    profile
        .set_default_download_folder_path("\u{03bb}\u{1f600}")
        .unwrap();
    profile
        .set_preferred_color_scheme(PreferredColorScheme::Other(97))
        .unwrap();
    assert_eq!(
        profile.preferred_color_scheme().unwrap(),
        PreferredColorScheme::Other(97)
    );
    assert_eq!(
        profile
            .clear_browsing_data_all(|_| panic!("unexpected completion"))
            .unwrap_err()
            .code(),
        imp::E_NOINTERFACE
    );
    assert!(profile.is_in_private_mode().unwrap());
}
