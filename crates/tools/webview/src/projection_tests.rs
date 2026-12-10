use super::projection::*;
use windows_metadata::reader::{File, Index};

const RDL: &str = r#"
#[win32]
mod WebView2 {
    #[repr(i32)]
    enum COREWEBVIEW2_MODE {
        COREWEBVIEW2_MODE_FIRST = 17,
        COREWEBVIEW2_MODE_SECOND = -4,
    }
    struct EventRegistrationToken { value: i64 }
    #[guid(0x00000000_0000_0000_0000_000000000001)]
    interface ICoreWebView2Thing: IUnknown {
        fn get_Name(&self, #[out] #[retval] value: *mut LPWSTR) -> HRESULT;
        #[special]
        fn get_Enabled(&self, #[out] #[retval] value: *mut BOOL) -> HRESULT;
        #[special]
        fn put_Enabled(&self, #[in] value: BOOL) -> HRESULT;
        fn ReadMode(&self, #[out] #[retval] value: *mut COREWEBVIEW2_MODE) -> HRESULT;
        fn ReadName(&self, #[out] #[retval] value: *mut LPWSTR) -> HRESULT;
        fn Configure(&self, #[in] enabled: BOOL, #[in] mode: COREWEBVIEW2_MODE,
            #[in] text: LPCWSTR, #[in] count: UINT64) -> HRESULT;
        fn add_Changed(&self, #[in] handler: ICoreWebView2ChangedEventHandler,
            #[out] token: *mut EventRegistrationToken) -> HRESULT;
        fn remove_Changed(&self, #[in] token: EventRegistrationToken) -> HRESULT;
        fn GetObject(&self, #[out] #[retval] value: *mut ICoreWebView2Thing) -> HRESULT;
        fn UseObject(&self, #[in] value: ICoreWebView2Thing) -> HRESULT;
    }
    #[guid(0x00000000_0000_0000_0000_000000000002)]
    interface ICoreWebView2Thing2: ICoreWebView2Thing {
        fn add_Deleted(&self, #[in] handler: ICoreWebView2ChangedEventHandler,
            #[out] token: *mut EventRegistrationToken) -> HRESULT;
        fn remove_Deleted(&self, #[in] token: EventRegistrationToken) -> HRESULT;
        fn Save(&self, #[in] value: LPCWSTR, #[in] handler: ICoreWebView2SaveCompletedHandler) -> HRESULT;
    }
    #[guid(0x00000000_0000_0000_0000_000000000003)]
    interface ICoreWebView2ChangedEventHandler: IUnknown {
        fn Invoke(&self, #[in] sender: ICoreWebView2Thing, #[in] args: IUnknown) -> HRESULT;
    }
    #[guid(0x00000000_0000_0000_0000_000000000004)]
    interface ICoreWebView2SaveCompletedHandler: IUnknown {
        fn Invoke(&self, #[in] error: HRESULT) -> HRESULT;
    }
}
"#;

const SCHEMA: &str = r#"
[objects.Thing]
native = "ICoreWebView2Thing"
doc = "A fixture."
[objects.Thing.docs]
get_Name = "Read a property."
ReadName = "Read an ordinary result."
Configure = "Compose inputs."
add_Changed = "Retain the sender."
GetObject = "Return a required object."
Save = "Complete on the STA."
[objects.Thing.required]
GetObject = true
[enums.COREWEBVIEW2_MODE]
doc = "Native modes."
[enums.COREWEBVIEW2_MODE.docs]
First = "First."
Second = "Second."
"#;

fn index(rdl: &str) -> Index {
    Index::new(vec![File::new(metadata(rdl)).unwrap()])
}

fn schema(text: &str) -> Schema {
    toml::from_str(text).unwrap()
}

fn fails(schema: &Schema, index: &Index) -> bool {
    std::panic::catch_unwind(|| resolve(schema, index)).is_err()
}

struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new() -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..\\..\\..\\target\\webview")
            .join(format!(
                "test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn metadata(rdl: &str) -> Vec<u8> {
    let scratch = Scratch::new();
    let path = scratch.0.join("input.winmd");
    let mut rdl = rdl.to_string();
    for name in ["IUnknown", "LPWSTR", "LPCWSTR", "BOOL", "UINT64", "HRESULT"] {
        rdl = rdl.replace(name, &format!("Windows::Win32::{name}"));
    }
    windows_rdl::reader()
        .input_text(&rdl)
        .reference_default()
        .output(&path)
        .write()
        .unwrap();
    std::fs::read(path).unwrap()
}

#[test]
fn calls_compose_types_instead_of_member_templates() {
    let projected = resolve(&schema(SCHEMA), &index(RDL));
    for code in [
        "pub fn read_name(&self) -> Result<String>",
        "pub fn name(&self) -> Result<String>",
        "pub fn enabled(&self) -> Result<bool>",
        "pub fn set_enabled(&self, value: bool) -> Result<()>",
        "pub fn read_mode(&self) -> Result<Mode>",
        "source.Configure(enabled, mode.to_raw(), &text, count)",
        "let source: ICoreWebView2Thing2 = self.0.cast()?",
        "source.Save(&value, &handler)",
        "COREWEBVIEW2_MODE_FIRST => Self::First",
        "Self::Other(value) => value",
    ] {
        assert!(projected.code.contains(code), "{code}");
    }
    assert!(
        projected
            .filters
            .contains("WebView2.ICoreWebView2Thing::remove_Changed")
    );
    assert!(
        projected
            .implement
            .contains("WebView2.ICoreWebView2SaveCompletedHandler")
    );
    assert!(
        projected
            .handlers
            .contains("sender ICoreWebView2Thing => Thing")
    );
    assert!(projected.skipped.is_empty());
}

#[test]
fn new_members_and_families_need_no_schema_or_emitter_change() {
    let rdl = RDL.replace("Thing", "Other").replace(
        "fn Save(",
        "fn get_Count(&self, #[out] #[retval] count: *mut UINT64) -> HRESULT;\nfn ShowPrintUI(&self) -> HRESULT;\nfn get_HTTPStatus(&self, #[out] #[retval] value: *mut UINT64) -> HRESULT;\nfn get_WebViewCount(&self, #[out] #[retval] value: *mut UINT64) -> HRESULT;\nfn Save(",
    );
    let projected = resolve(&schema(&SCHEMA.replace("Thing", "Other")), &index(&rdl));
    assert!(
        projected
            .code
            .contains("pub struct Other(pub(crate) ICoreWebView2Other)")
    );
    assert!(
        projected
            .code
            .contains("pub fn count(&self) -> Result<u64>")
    );
    assert!(
        projected
            .code
            .contains("pub fn show_print_ui(&self) -> Result<()>")
    );
    assert!(
        projected
            .code
            .contains("pub fn http_status(&self) -> Result<u64>")
    );
    assert!(
        projected
            .code
            .contains("pub fn webview_count(&self) -> Result<u64>")
    );
    assert!(
        projected
            .filters
            .contains("WebView2.ICoreWebView2Other2::get_Count")
    );
}

#[test]
fn typed_event_args_use_their_object() {
    let rdl = RDL.replace("#[in] args: IUnknown", "#[in] args: ICoreWebView2Thing");
    let projected = resolve(&schema(SCHEMA), &index(&rdl));
    assert!(
        projected
            .handlers
            .contains("ICoreWebView2Thing, ICoreWebView2Thing => Thing")
    );
    assert!(
        projected
            .code
            .contains("pub fn on_changed<F: FnMut(Thing) + 'static>")
    );
}

// Unsupported shapes are reported rather than guessed, and fail when the schema makes a claim about
// them.
#[test]
fn unsupported_shapes_are_skipped_unless_claimed() {
    for (rdl, member) in [
        (
            RDL.replace("#[in] text: LPCWSTR", "#[in] #[opt] text: LPCWSTR"),
            "Configure",
        ),
        (
            RDL.replace("#[in] text: LPCWSTR", "#[in] text: *const u8"),
            "Configure",
        ),
        (
            RDL.replace(
                "fn get_Name(&self, #[out] #[retval] value",
                "fn get_Name(&self, #[out] value",
            ),
            "get_Name",
        ),
        (
            RDL.replace(
                "fn remove_Changed(&self, #[in] token: EventRegistrationToken)",
                "fn remove_Changed(&self, #[in] token: UINT64)",
            ),
            "add_Changed",
        ),
        (
            RDL.replace(
                "#[in] sender: ICoreWebView2Thing,",
                "#[in] sender: ICoreWebView2Thing2,",
            ),
            "add_Changed",
        ),
        (
            RDL.replace("#[in] args: IUnknown", "#[in] args: ICoreWebView2Thing2"),
            "add_Changed",
        ),
    ] {
        let index = index(&rdl);
        assert!(fails(&schema(SCHEMA), &index), "{member}");
        let unclaimed = SCHEMA
            .lines()
            .filter(|line| !line.starts_with(&format!("{member} =")))
            .collect::<Vec<_>>()
            .join("\n");
        let projected = resolve(&schema(&unclaimed), &index);
        assert!(
            projected
                .skipped
                .iter()
                .any(|s| s.starts_with(&format!("Thing::{member}: unsupported"))),
            "{member}: {:?}",
            projected.skipped
        );
        assert!(
            !projected
                .filters
                .contains(&format!("WebView2.ICoreWebView2Thing::{member}"))
        );
        let renamed = format!("{unclaimed}\n[objects.Thing.rename]\n{member} = \"renamed\"\n");
        assert!(fails(&schema(&renamed), &index), "{member}");
    }
}

#[test]
fn exclusions_bound_the_family_and_stale_entries_fail() {
    let index = index(RDL);
    for (table, entry) in [
        ("[objects.Thing.docs]", "Missing = \"x\""),
        ("[objects.Thing.rename]", "Missing = \"missing\""),
        ("[objects.Thing.required]", "Missing = true"),
        ("[enums.COREWEBVIEW2_MISSING]", "doc = \"x\""),
    ] {
        // TOML rejects duplicate tables, so add to an existing table where there is one.
        let text = if SCHEMA.contains(table) {
            SCHEMA.replace(table, &format!("{table}\n{entry}"))
        } else {
            format!("{SCHEMA}{table}\n{entry}\n")
        };
        assert!(fails(&schema(&text), &index), "{table}");
    }
    let excluded = SCHEMA
        .replace("ReadName = \"Read an ordinary result.\"\n", "")
        .replace(
            "doc = \"A fixture.\"",
            "doc = \"A fixture.\"\nexclude = [\"ReadName\", \"Missing\"]",
        );
    assert!(fails(&schema(&excluded), &index));
    let excluded = excluded.replace(", \"Missing\"", "");
    let projected = resolve(&schema(&excluded), &index);
    assert!(!projected.code.contains("pub fn read_name"));
    assert!(
        !projected
            .filters
            .contains("WebView2.ICoreWebView2Thing::ReadName")
    );
    // An excluded member cannot also carry contracts.
    assert!(fails(
        &schema(&excluded.replace("exclude = [\"ReadName\"]", "exclude = [\"get_Name\"]")),
        &index
    ));
    // A new unsupported member is reported without changing the supported projection.
    let rdl = RDL.replace(
        "fn ReadName(",
        "fn Unselected(&self, #[in] opaque: *const u8) -> HRESULT;\nfn ReadName(",
    );
    let expanded = resolve(&schema(&excluded), &self::index(&rdl));
    assert_eq!(projected.code, expanded.code);
    assert_eq!(projected.filters, expanded.filters);
    assert_eq!(expanded.skipped, ["Thing::Unselected: unsupported input"]);
}

#[test]
fn enums_are_derived_from_metadata() {
    let index = index(RDL);
    let projected = resolve(&schema(SCHEMA), &index);
    assert!(projected.code.contains("pub enum Mode {"));
    assert!(
        projected
            .code
            .contains("Self::Second => COREWEBVIEW2_MODE_SECOND")
    );
    assert!(
        projected
            .filters
            .contains("WebView2.COREWEBVIEW2_MODE_SECOND")
    );
    // Schema entries are optional and every native value is projected.
    let bare = SCHEMA.split("[enums.").next().unwrap();
    let projected = resolve(&schema(bare), &index);
    assert!(projected.code.contains("pub enum Mode {"));
    assert!(
        projected
            .code
            .contains("COREWEBVIEW2_MODE_SECOND => Self::Second")
    );
    let named = format!("{bare}[enums.COREWEBVIEW2_MODE]\nname = \"Kind\"\n");
    assert!(
        resolve(&schema(&named), &index)
            .code
            .contains("pub fn read_mode(&self) -> Result<Kind>")
    );
    // A native value named `Other` would collide with the fallback variant.
    let rdl = RDL.replace("COREWEBVIEW2_MODE_SECOND", "COREWEBVIEW2_MODE_OTHER");
    let index = self::index(&rdl);
    assert!(fails(&schema(bare), &index));
    let renamed = format!("{bare}[enums.COREWEBVIEW2_MODE.rename]\nOther = \"Another\"\n");
    assert!(
        resolve(&schema(&renamed), &index)
            .code
            .contains("COREWEBVIEW2_MODE_OTHER => Self::Another")
    );
}

#[test]
fn objects_without_supported_members_fail() {
    let rdl = RDL.replace(
        "#[guid(0x00000000_0000_0000_0000_000000000003)]",
        "#[guid(0x00000000_0000_0000_0000_000000000007)]\n\
         interface ICoreWebView2Empty: IUnknown {\n\
         fn Opaque(&self, #[in] value: *const u8) -> HRESULT;\n}\n\
         #[guid(0x00000000_0000_0000_0000_000000000003)]",
    );
    let text = format!("{SCHEMA}[objects.Empty]\nnative = \"ICoreWebView2Empty\"\ndoc = \"\"\n");
    assert!(fails(&schema(&text), &index(&rdl)));
}

#[test]
fn versioned_events_retain_the_base_sender() {
    let projected = resolve(&schema(SCHEMA), &index(RDL));
    let deleted = projected
        .code
        .split("pub fn on_deleted")
        .nth(1)
        .unwrap()
        .split("pub fn")
        .next()
        .unwrap();
    assert!(deleted.contains("let source: ICoreWebView2Thing2 = self.0.cast()?"));
    assert!(!deleted.contains("source.clone()"));
    assert!(
        projected
            .handlers
            .contains("sender ICoreWebView2Thing => Thing")
    );
}

#[test]
fn empty_docs_still_link_to_native_contracts() {
    let mut schema: toml::Value = toml::from_str(SCHEMA).unwrap();
    schema["objects"]["Thing"]["doc"] = "".into();
    schema["objects"]["Thing"]
        .as_table_mut()
        .unwrap()
        .remove("docs");
    schema["enums"]["COREWEBVIEW2_MODE"]
        .as_table_mut()
        .unwrap()
        .clear();
    let projected = resolve(&schema.try_into().unwrap(), &index(RDL));
    for link in [
        "reference/win32/icorewebview2thing)",
        "reference/win32/icorewebview2thing#get_name)",
        "reference/win32/icorewebview2thing2#save)",
        "reference/win32/webview2-idl#corewebview2_mode)",
    ] {
        assert!(projected.code.contains(link), "{link}");
    }
    assert!(projected.code.contains("[COREWEBVIEW2_MODE_FIRST]"));
}

#[test]
fn generated_projection_runs_with_native_bindings() {
    let scratch = Scratch::new();
    let rdl = RDL
        .replace("enabled: BOOL", "source: BOOL")
        .replace("count: UINT64", "source_: UINT64")
        .replace(
            "#[in] value: LPCWSTR, #[in] handler:",
            "#[in] handler: LPCWSTR, #[in] completed:",
        );
    let (mut rdl, mut schema) = with_completions(&rdl, SCHEMA);
    rdl.push_str(
        r#"
#[win32]
mod WebView2 {
    #[guid(0x00000000_0000_0000_0000_000000000007)]
    interface ICoreWebView2ObjectResult: IUnknown {
        fn get_Optional(&self, #[out] #[retval] value: *mut ICoreWebView2ObjectResult) -> HRESULT;
        fn get_Required(&self, #[out] #[retval] value: *mut ICoreWebView2ObjectResult) -> HRESULT;
        fn Find(&self, #[in] handler: ICoreWebView2OptionalObjectCompletedHandler) -> HRESULT;
        fn Fetch(&self, #[in] handler: ICoreWebView2RequiredObjectCompletedHandler) -> HRESULT;
    }
    #[guid(0x00000000_0000_0000_0000_000000000008)]
    interface ICoreWebView2OptionalObjectCompletedHandler: IUnknown {
        fn Invoke(&self, #[in] error: HRESULT, #[in] value: ICoreWebView2ObjectResult) -> HRESULT;
    }
    #[guid(0x00000000_0000_0000_0000_000000000009)]
    interface ICoreWebView2RequiredObjectCompletedHandler: IUnknown {
        fn Invoke(&self, #[in] error: HRESULT, #[in] value: ICoreWebView2ObjectResult) -> HRESULT;
    }
}
"#,
    );
    schema.push_str(
        r#"
[objects.ObjectResult]
native = "ICoreWebView2ObjectResult"
doc = ""
[objects.ObjectResult.required]
get_Required = true
Fetch = true
"#,
    );
    let bytes = metadata(&rdl);
    let projected = resolve(
        &self::schema(&schema),
        &Index::new(vec![File::new(bytes.clone()).unwrap()]),
    );
    windows_bindgen::builder()
        .input_bytes(&bytes)
        .input_default()
        .filters(&projected.filters)
        .implements(&projected.implement)
        .filter("CoTaskMemFree")
        .filter("CoTaskMemAlloc")
        .output(scratch.0.join("bindings.rs"))
        .write();
    std::fs::write(scratch.0.join("generated.rs"), projected.code).unwrap();
    std::fs::write(scratch.0.join("generated_handlers.rs"), projected.handlers).unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..\\..\\..");
    std::fs::write(
        scratch.0.join("handler.rs"),
        format!(
            "use super::*;\nuse std::cell::{{Cell, RefCell}};\n\
             include!({:?});\ninclude!(\"generated_handlers.rs\");\n",
            root.join("crates\\libs\\webview\\src\\handler_macros.rs")
                .canonicalize()
                .unwrap()
        ),
    )
    .unwrap();
    for file in ["registration.rs", "string.rs"] {
        std::fs::copy(
            root.join("crates\\libs\\webview\\src").join(file),
            scratch.0.join(file),
        )
        .unwrap();
    }
    std::fs::write(
        scratch.0.join("lib.rs"),
        r#"
    #![allow(dead_code, nonstandard_style)]
    use windows_core::*;
    mod bindings;
    use bindings::*;
    mod generated;
    use generated::*;
    mod handler;
    mod registration;
    use registration::EventRegistration;
    mod string;

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::cell::RefCell;
        use std::rc::Rc;
        use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

        const DENIED: HRESULT = HRESULT(0x80070005_u32 as i32);

        #[interface("00000000-0000-0000-0000-000000000007")]
        unsafe trait NativeResult: IUnknown {
            fn optional(&self, value: *mut *mut core::ffi::c_void) -> HRESULT;
            fn required(&self, value: *mut *mut core::ffi::c_void) -> HRESULT;
            fn find(&self, handler: *mut core::ffi::c_void) -> HRESULT;
            fn fetch(&self, handler: *mut core::ffi::c_void) -> HRESULT;
        }

        implement_decl_sta! {
            impl Native as Native_Impl: [NativeResult]
        }
        struct Native {
            status: HRESULT,
            value: Option<NativeResult>,
            drops: Arc<AtomicUsize>,
        }

        // Only non-agile interfaces escape; each test owns the STA through final release.
        unsafe impl Send for Native {}
        unsafe impl Sync for Native {}

        impl Drop for Native {
            fn drop(&mut self) {
                self.drops.fetch_add(1, Ordering::Relaxed);
            }
        }

        impl NativeResult_Impl for Native_Impl {
            unsafe fn optional(&self, value: *mut *mut core::ffi::c_void) -> HRESULT {
                unsafe {
                    *value = self.value.as_ref().map_or(core::ptr::null_mut(), |v| v.clone().into_raw());
                }
                self.status
            }
            unsafe fn required(&self, value: *mut *mut core::ffi::c_void) -> HRESULT {
                unsafe { self.optional(value) }
            }
            unsafe fn find(&self, handler: *mut core::ffi::c_void) -> HRESULT {
                let handler = unsafe { ICoreWebView2OptionalObjectCompletedHandler::from_raw_borrowed(&handler) }.unwrap();
                let value = self.value.as_ref().map_or(core::ptr::null_mut(), Interface::as_raw);
                unsafe { (handler.vtable().Invoke)(handler.as_raw(), self.status, value) }
            }
            unsafe fn fetch(&self, handler: *mut core::ffi::c_void) -> HRESULT {
                let handler = unsafe { ICoreWebView2RequiredObjectCompletedHandler::from_raw_borrowed(&handler) }.unwrap();
                let value = self.value.as_ref().map_or(core::ptr::null_mut(), Interface::as_raw);
                unsafe { (handler.vtable().Invoke)(handler.as_raw(), self.status, value) }
            }
        }

        fn native(status: HRESULT, value: Option<NativeResult>, drops: &Arc<AtomicUsize>) -> NativeResult {
            Native { status, value, drops: drops.clone() }.into()
        }

        fn wrap(value: NativeResult) -> ObjectResult {
            ObjectResult(value.cast().unwrap())
        }

        #[test]
        fn object_getters_preserve_null_values_errors_and_ownership() {
            let _apartment = init_sta().unwrap();
            for status in [HRESULT(0), HRESULT(1), DENIED] {
                let drops = Arc::new(AtomicUsize::new(0));
                let source = native(status, None, &drops);
                let source = wrap(source);
                if status.is_ok() {
                    assert!(source.optional().unwrap().is_none());
                } else {
                    assert_eq!(source.optional().err().unwrap().code(), status);
                }
                let error = source.required().err().unwrap();
                if status.is_err() {
                    assert_eq!(error.code(), DENIED);
                }
            }

            let drops = Arc::new(AtomicUsize::new(0));
            let value = native(HRESULT(0), None, &drops);
            let source = native(HRESULT(0), Some(value.clone()), &Arc::default());
            let source = wrap(source);
            let optional = source.optional().unwrap().unwrap();
            let required = source.required().unwrap();
            assert_eq!(optional.0.as_raw(), value.as_raw());
            assert_eq!(required.0.as_raw(), value.as_raw());
            drop(source);
            drop(value);
            assert_eq!(drops.load(Ordering::Relaxed), 0);
            drop(optional);
            assert_eq!(drops.load(Ordering::Relaxed), 0);
            drop(required);
            assert_eq!(drops.load(Ordering::Relaxed), 1);
        }

        #[test]
        fn object_completions_preserve_null_values_errors_and_ownership() {
            let _apartment = init_sta().unwrap();
            for required in [false, true] {
                for status in [HRESULT(0), DENIED] {
                    for present in [false, true] {
                        let drops = Arc::new(AtomicUsize::new(0));
                        let value = present.then(|| native(HRESULT(0), None, &drops));
                        let source = native(status, value, &Arc::default());
                        let source = wrap(source);
                        let slot = Rc::new(RefCell::new(None));
                        let sink = slot.clone();
                        if required {
                            source.fetch(move |result| *sink.borrow_mut() = Some(result.map(Some))).unwrap();
                        } else {
                            source.find(move |result| *sink.borrow_mut() = Some(result)).unwrap();
                        }
                        drop(source);
                        let result = slot.borrow_mut().take().unwrap();
                        if status.is_err() {
                            assert_eq!(result.err().unwrap().code(), status);
                        } else if required && !present {
                            assert!(result.is_err());
                        } else {
                            let result = result.unwrap();
                            assert_eq!(result.is_some(), present);
                            assert_eq!(drops.load(Ordering::Relaxed), 0);
                            if let Some(value) = &result {
                                assert!(value.optional().unwrap().is_none());
                            }
                            drop(result);
                        }
                        assert_eq!(drops.load(Ordering::Relaxed), usize::from(present));
                    }
                }
            }
        }
    }
    "#,
    )
    .unwrap();
    std::fs::write(scratch.0.join("Cargo.toml"), format!(
            "[package]\nname = \"projection-fixture\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
             [lib]\npath = \"lib.rs\"\n[workspace]\n[dependencies]\nwindows-core = {{ path = {:?}, features = [\"proc-macros\"] }}\n",
            root.join("crates\\libs\\core").canonicalize().unwrap()
        )).unwrap();
    let output = std::process::Command::new(env!("CARGO"))
        .args(["test", "--offline", "--quiet", "--manifest-path"])
        .arg(scratch.0.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(scratch.0.join("target"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn formatted_unchanged_outputs_preserve_timestamps() {
    let scratch = Scratch::new();
    let projected = resolve(&schema(SCHEMA), &index(RDL));
    for (name, code) in [
        ("generated.rs", projected.code),
        ("handlers.rs", projected.handlers),
    ] {
        let path = scratch.0.join(name);
        assert!(write_generated(&path, &code));
        let formatted = std::fs::read_to_string(&path).unwrap();
        assert_ne!(formatted, code);
        for contents in [formatted.clone(), formatted.replace('\n', "\r\n")] {
            std::fs::write(&path, &contents).unwrap();
            let modified = std::time::UNIX_EPOCH + std::time::Duration::from_secs(946_684_800);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_times(std::fs::FileTimes::new().set_modified(modified))
                .unwrap();
            let before = std::fs::metadata(&path).unwrap().modified().unwrap();
            assert!(!write_generated(&path, &code));
            assert_eq!(
                std::fs::metadata(&path).unwrap().modified().unwrap(),
                before
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), contents);
        }
        assert!(write_generated(&path, &format!("{code}\n// Changed.\n")));
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("// Changed.")
        );
    }
}

// Adds string and object completion results. `GetObject` and `Find` without contracts are optional.
fn with_completions(rdl: &str, schema: &str) -> (String, String) {
    let rdl = rdl
        .replace(
            "fn UseObject(",
            "fn Load(&self, #[in] handler: ICoreWebView2LoadCompletedHandler) -> HRESULT;\n\
             fn Find(&self, #[in] handler: ICoreWebView2FindCompletedHandler) -> HRESULT;\n\
             fn Fetch(&self, #[in] handler: ICoreWebView2FindCompletedHandler) -> HRESULT;\n\
             fn UseObject(",
        )
        .replace(
            "#[guid(0x00000000_0000_0000_0000_000000000004)]",
            "#[guid(0x00000000_0000_0000_0000_000000000005)]\n\
             interface ICoreWebView2LoadCompletedHandler: IUnknown {\n\
             fn Invoke(&self, #[in] error: HRESULT, #[in] text: LPCWSTR) -> HRESULT;\n}\n\
             #[guid(0x00000000_0000_0000_0000_000000000006)]\n\
             interface ICoreWebView2FindCompletedHandler: IUnknown {\n\
             fn Invoke(&self, #[in] error: HRESULT, #[in] found: ICoreWebView2Thing) -> HRESULT;\n}\n\
             #[guid(0x00000000_0000_0000_0000_000000000004)]",
        );
    let schema = schema.replace("GetObject = true", "Find = true\nFetch = true");
    (rdl, schema)
}

#[test]
fn object_results_are_optional_unless_required() {
    let (rdl, text) = with_completions(RDL, SCHEMA);
    let index = index(&rdl);
    let projected = resolve(&schema(&text), &index);
    for code in [
        "pub fn load<F: FnOnce(Result<String>) + 'static>(&self, handler: F) -> Result<()>",
        "pub fn find<F: FnOnce(Result<Thing>) + 'static>",
        "pub fn fetch<F: FnOnce(Result<Thing>) + 'static>",
        "pub fn get_object(&self) -> Result<Option<Thing>>",
        "Err(error) if error.code().is_ok() => Ok(None)",
    ] {
        assert!(projected.code.contains(code), "{code}");
    }
    for handler in [
        "value: &PCWSTR => String, Ok(unsafe { string::borrow(value) })",
        "value: Ref<ICoreWebView2Thing> => Thing, Ok(Thing(value.ok()?.clone()))",
    ] {
        assert!(projected.handlers.contains(handler), "{handler}");
    }
    let optional = text.replace("Find = true\nFetch = true", "");
    let projected = resolve(&schema(&optional), &index);
    assert!(
        projected
            .code
            .contains("pub fn find<F: FnOnce(Result<Option<Thing>>) + 'static>")
    );
    assert!(projected.handlers.contains(
        "value: Ref<ICoreWebView2Thing> => Option<Thing>, Ok(value.as_ref().cloned().map(Thing))"
    ));
    // Members sharing a native handler must agree on its contract, and contracts on non-object
    // results are stale.
    for invalid in [
        text.replace("Find = true\n", ""),
        text.replace("Fetch = true", "Fetch = true\nLoad = true"),
    ] {
        assert!(fails(&schema(&invalid), &index), "{invalid}");
    }
}
