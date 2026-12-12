// Negative tests for windows-bindgen. The golden harness only feeds valid
// input, so this exercises the panic path in `src/io.rs::read_file_lines`,
// reached when a command file cannot be opened.

#[test]
fn write_diff_errors() {
    let scratch = std::path::Path::new(env!("OUT_DIR")).join("write-diff-errors");
    std::fs::create_dir_all(&scratch).unwrap();
    let directory = scratch.join("directory");
    let invalid_utf8 = scratch.join("invalid.rs");
    let package = scratch.join("package");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(&invalid_utf8, [0xff]).unwrap();

    for output in [&directory, &invalid_utf8, &package] {
        let error = std::panic::catch_unwind(|| {
            let mut builder = windows_bindgen::builder();
            builder.filter("GetTickCount64").output(output);
            if output == &package {
                builder.package();
            }
            builder.write_diff();
        })
        .unwrap_err();
        let message = error
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| error.downcast_ref::<&str>().copied())
            .unwrap();
        if output == &package {
            assert!(
                message.contains("does not support package output"),
                "{message}"
            );
            assert!(!package.exists());
        } else {
            assert!(message.contains("failed to read output file"), "{message}");
            assert!(message.contains(&output.display().to_string()), "{message}");
        }
    }
    assert!(directory.is_dir());
    assert_eq!(std::fs::read(invalid_utf8).unwrap(), [0xff]);
}

#[test]
fn filter_file_unbalanced_groups() {
    let scratch = std::path::Path::new(env!("OUT_DIR")).join("filter_file_unbalanced_groups");
    std::fs::create_dir_all(&scratch).unwrap();
    let filters = scratch.join("filters.txt");
    let commands = scratch.join("commands.txt");
    for (input, expected) in [
        ("// comment\nType::{\nMethod", ":2: unbalanced `{`"),
        ("// comment\nType::{\nMethod}\n}", ":4: unbalanced `}`"),
    ] {
        std::fs::write(&filters, input).unwrap();
        std::fs::write(&commands, format!("--filter {input}")).unwrap();
        for path in [&filters, &commands] {
            let error = std::panic::catch_unwind(|| {
                if path == &filters {
                    windows_bindgen::builder().filter_file(path);
                } else {
                    windows_bindgen::bindgen(["--etc", path.to_str().unwrap()]);
                }
            })
            .unwrap_err();
            let message = error.downcast::<String>().unwrap();
            assert!(
                message.contains(&format!("{}{expected}", path.display())),
                "{message}"
            );
        }
    }
}

#[test]
fn filter_diagnostics_are_independent_of_input_form() {
    let scratch = std::path::Path::new(env!("OUT_DIR")).join("filter_hints");
    std::fs::create_dir_all(&scratch).unwrap();
    let output = scratch.join("output.rs");
    let filters = scratch.join("filters.txt");
    let commands = scratch.join("commands.txt");
    for (filter, expected) in [
        (
            "Windows.Win32.Foundation.HWND",
            "could not resolve filter entry `Windows::Win32::Foundation::HWND`; try `HWND`",
        ),
        (
            "IStream::Read::Write",
            "chained members in filter `IStream::Read::Write`; try `IStream::{Read, Write}`",
        ),
        (
            "Windows.Storage.Streams.IDataReader::ReadByte::ReadUInt32",
            "chained members in filter `Windows::Storage::Streams::IDataReader::ReadByte::ReadUInt32`; try `Windows::Storage::Streams::IDataReader::{ReadByte, ReadUInt32}`",
        ),
        (
            "IStream::",
            "empty path segment in filter `IStream::`; use `Type::{}` for a name-only shell",
        ),
    ] {
        std::fs::write(&filters, filter).unwrap();
        std::fs::write(&commands, format!("--filter {filter}")).unwrap();

        for form in [
            "builder",
            "builder-filters",
            "cli",
            "filter-file",
            "filter-files",
            "cli-filter-file",
            "command-file",
        ] {
            let error = std::panic::catch_unwind(|| match form {
                "builder" => windows_bindgen::builder()
                    .output(&output)
                    .filter(filter)
                    .write(),
                "builder-filters" => windows_bindgen::builder()
                    .output(&output)
                    .filters([filter])
                    .write(),
                "filter-file" => windows_bindgen::builder()
                    .output(&output)
                    .filter_file(&filters)
                    .write(),
                "filter-files" => windows_bindgen::builder()
                    .output(&output)
                    .filter_files([&filters])
                    .write(),
                "cli" => windows_bindgen::bindgen([
                    "--out",
                    output.to_str().unwrap(),
                    "--filter",
                    filter,
                ]),
                "cli-filter-file" => windows_bindgen::bindgen([
                    "--out",
                    output.to_str().unwrap(),
                    "--filter-file",
                    filters.to_str().unwrap(),
                ]),
                "command-file" => windows_bindgen::bindgen([
                    "--out",
                    output.to_str().unwrap(),
                    "--etc",
                    commands.to_str().unwrap(),
                ]),
                _ => unreachable!(),
            })
            .unwrap_err();
            assert_eq!(*error.downcast::<String>().unwrap(), expected, "{form}");
        }
    }
}

#[test]
fn malformed_metadata_ordinals() {
    use windows_metadata::*;

    let scratch = std::path::Path::new(env!("OUT_DIR")).join("malformed_ordinals");
    std::fs::create_dir_all(&scratch).unwrap();
    for ordinal in ["#", "#0", "#65536", "#-1", "#+1", "#12x"] {
        let mut file = writer::File::new("ordinal");
        let object = writer::TypeDefOrRef::TypeRef(file.TypeRef("System", "Object"));
        file.TypeDef(
            "Test",
            "Apis",
            object,
            TypeAttributes::Public | TypeAttributes::Sealed,
        );
        let method = file.MethodDef(
            "Bad",
            &Signature {
                flags: MethodCallAttributes::default(),
                ..Default::default()
            },
            MethodAttributes::Public | MethodAttributes::Static | MethodAttributes::PInvokeImpl,
            MethodImplAttributes::PreserveSig,
        );
        file.ImplMap(
            method,
            PInvokeAttributes::NoMangle | PInvokeAttributes::CallConvPlatformapi,
            ordinal,
            "example.dll",
        );
        let bytes = file.into_stream();
        let error = std::panic::catch_unwind(|| {
            windows_bindgen::builder()
                .input_bytes(&bytes)
                .filter("Test.Bad")
                .output(scratch.join("output.rs"))
                .write();
        })
        .unwrap_err();
        let message = error
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| error.downcast_ref::<&str>().copied())
            .unwrap();
        assert!(message.contains("import ordinal"), "{message}");
        let error = windows_rdl::writer()
            .input_bytes(&bytes)
            .output(scratch.join("output.rdl"))
            .write()
            .unwrap_err();
        assert!(error.message.contains("import ordinal"), "{error}");
    }
}

#[test]
fn nested_type_name_collisions() {
    let scratch = std::path::Path::new(env!("OUT_DIR")).join("nested_type_name_collisions");
    std::fs::create_dir_all(&scratch).unwrap();
    let winmd = scratch.join("input.winmd");
    for body in [
        "struct Outer { struct Inner { value: i32, } } struct Outer_Inner { value: u32, }",
        "struct Outer { struct A { struct B { value: i32, } } struct A_B { value: u32, } }",
        "struct Outer { value: struct { value: i32, }, } struct Outer_0 { value: u32, }",
    ] {
        windows_rdl::reader()
            .input_text(&format!(
                "#[win32] mod Test {{ struct Safe {{ value: i32, }} {body} }}"
            ))
            .output(&winmd)
            .write()
            .unwrap();
        windows_bindgen::builder()
            .input(&winmd)
            .filter("Test.Safe")
            .output(scratch.join("safe.rs"))
            .write();
        for flat in [false, true] {
            let error = std::panic::catch_unwind(|| {
                let mut builder = windows_bindgen::builder();
                builder
                    .input(&winmd)
                    .filter("Test")
                    .output(scratch.join("output.rs"));
                if !flat {
                    builder.modules();
                }
                builder.write();
            })
            .unwrap_err();
            let message = error
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| error.downcast_ref::<&str>().copied())
                .unwrap();
            assert!(message.contains("nested type name collision"), "{message}");
        }
    }
}

#[test]
#[should_panic(expected = "duplicate anonymous field position")]
fn duplicate_anonymous_positions() {
    let scratch = std::path::Path::new(env!("OUT_DIR")).join("duplicate_anonymous_positions");
    std::fs::create_dir_all(&scratch).unwrap();
    let winmd = scratch.join("input.winmd");
    windows_rdl::reader()
        .input_text(
            "#[win32] mod Test {
                struct Outer {
                    #[anonymous(0)] struct First { value: i32, }
                    #[anonymous(0)] struct Second { value: u32, }
                }
            }",
        )
        .output(&winmd)
        .write()
        .unwrap();
    windows_bindgen::builder()
        .input(&winmd)
        .filter("Test.Outer")
        .output(scratch.join("output.rs"))
        .write();
}

#[test]
#[should_panic(expected = "failed to open file")]
fn missing_command_file_panics() {
    let missing = std::env::temp_dir()
        .join("test_bindgen_missing_response_file.rsp")
        .to_string_lossy()
        .into_owned();

    windows_bindgen::bindgen(["--etc", &missing]);
}

#[test]
fn fixed_pointer_callable_rejection() {
    let scratch = std::path::Path::new(env!("OUT_DIR")).join("fixed_pointer_callable_rejection");
    std::fs::create_dir_all(&scratch).unwrap();
    let winmd = scratch.join("input.winmd");
    for declaration in [
        "extern \"C\" fn Bad(value: ptr64<*mut u8>);",
        "extern \"C\" fn Bad() -> Address;",
        "extern \"C\" fn Bad(value: Storage);",
        "struct Bad { value: extern \"C\" fn(Address), }",
        "struct Bad { value: ptr64<*mut Callback>, }",
    ] {
        windows_rdl::reader()
            .input_text(&format!(
                "#[win32] mod Test {{
                    type Address = ptr64<*mut u8>;
                    struct Storage {{ value: Address, }}
                    extern \"C\" fn Callback();
                    {declaration}
                }}"
            ))
            .output(&winmd)
            .write()
            .unwrap();
        let result = std::panic::catch_unwind(|| {
            windows_bindgen::builder()
                .input(&winmd)
                .filter("Test.Bad")
                .output(scratch.join("output.rs"))
                .write();
        })
        .unwrap_err();
        let message = result
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| result.downcast_ref::<&str>().copied())
            .unwrap();
        assert!(message.contains("fixed-width"), "{declaration}: {message}");
    }
}

#[test]
fn invalid_bitfield_members() {
    let source = include_str!("../input/struct_typed_bitfield.rdl");
    let scratch = std::path::Path::new(env!("OUT_DIR")).join("invalid_bitfield_members");
    std::fs::create_dir_all(&scratch).unwrap();
    let winmd = scratch.join("input.winmd");
    let output = scratch.join("output.rs");
    for (replacement, expected) in [
        ("0, 4, MemberType = f32", "unsupported bitfield member type"),
        ("0, 9, MemberType = i8", "exceeds its member type"),
        ("0, 0, MemberType = i32", "exceeds its backing type"),
        ("15, 4, MemberType = i32", "exceeds its backing type"),
    ] {
        windows_rdl::reader()
            .input_text(&source.replace("0, 4, MemberType = Alias", replacement))
            .output(&winmd)
            .write()
            .unwrap();
        let result = std::panic::catch_unwind(|| {
            windows_bindgen::builder()
                .input(&winmd)
                .filter("Test.Bits")
                .output(&output)
                .write();
        })
        .unwrap_err();
        let message = result
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| result.downcast_ref::<&str>().copied())
            .unwrap();
        assert!(message.contains(expected), "{message}");
    }
    std::fs::remove_file(winmd).unwrap();
}

#[test]
fn invalid_named_bitfield_storage() {
    let source = include_str!("../input/struct_named_bitfield.rdl");
    let scratch = std::path::Path::new(env!("OUT_DIR")).join("invalid_named_bitfield_storage");
    std::fs::create_dir_all(&scratch).unwrap();
    let winmd = scratch.join("input.winmd");
    let output = scratch.join("output.rs");
    for replacement in ["Value: f32", "Value: *mut u8"] {
        windows_rdl::reader()
            .input_text(&source.replace("Value: u8", replacement))
            .output(&winmd)
            .write()
            .unwrap();
        let result = std::panic::catch_unwind(|| {
            windows_bindgen::builder()
                .input(&winmd)
                .filter("Test.Wrapped")
                .output(&output)
                .write();
        })
        .unwrap_err();
        let message = result
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| result.downcast_ref::<&str>().copied())
            .unwrap();
        assert!(
            message.contains("bitfield storage `Test.Wrapped._bitfield` is not an integer"),
            "{message}"
        );
    }
    std::fs::remove_file(winmd).unwrap();
}

#[test]
#[ignore = "requires the x86 MSVC Rust target"]
fn invalid_target_bitfield_width() {
    let source = include_str!("../input/struct_named_bitfield.rdl");
    let scratch = std::path::Path::new(env!("OUT_DIR")).join("invalid_target_bitfield_width");
    std::fs::create_dir_all(&scratch).unwrap();
    let winmd = scratch.join("input.winmd");
    let output = scratch.join("output.rs");
    for (filter, from, to, expected) in [
        (
            "Test.Pointer",
            "High: 28",
            "High: 60",
            "bitfield exceeds target storage width",
        ),
        (
            "Test.PointerMember",
            "16, 32, MemberType = isize",
            "16, 40, MemberType = isize",
            "bitfield exceeds target member width",
        ),
    ] {
        windows_rdl::reader()
            .input_text(&source.replace(from, to))
            .output(&winmd)
            .write()
            .unwrap();
        windows_bindgen::builder()
            .input(&winmd)
            .filter(filter)
            .output(&output)
            .write();
        let result = std::process::Command::new("rustc")
            .args([
                "--crate-type=lib",
                "--edition=2024",
                "--emit=metadata",
                "--target=i686-pc-windows-msvc",
                "-A",
                "nonstandard_style",
            ])
            .arg(&output)
            .arg("-o")
            .arg(scratch.join("output.rmeta"))
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            !result.status.success(),
            "{filter} must reject the target width"
        );
        assert!(stderr.contains(expected), "{stderr}");
    }
    std::fs::remove_file(winmd).unwrap();
}

#[test]
fn implemented_base_rejects_member_filters() {
    let scratch = std::path::Path::new(env!("OUT_DIR")).join("implemented_base_member_filters");
    std::fs::create_dir_all(&scratch).unwrap();
    let winmd = scratch.join("input.winmd");
    windows_rdl::reader()
        .input("input/minimal_interfaces.rdl")
        .output(&winmd)
        .write()
        .unwrap();
    for (base, derived) in [
        ("Test.Native.NativeBase", "Test.Native.NativeDerived"),
        ("Test.Runtime.RuntimeBase", "Test.Runtime.RuntimeDerived"),
    ] {
        for prefix in ["", "!"] {
            let error = std::panic::catch_unwind(|| {
                windows_bindgen::builder()
                    .input(&winmd)
                    .filters([
                        format!("{derived}::{{}}"),
                        format!("{prefix}{base}::BaseValue"),
                    ])
                    .implement(derived)
                    .output(scratch.join("bindings.rs"))
                    .write();
            })
            .unwrap_err();
            let message = error.downcast::<String>().unwrap();
            assert!(
                message.contains(&format!(
                    "method-level filter on `{base}` conflicts with `--implement`"
                )),
                "{message}"
            );
        }
    }
}

#[test]
fn inherited_member_filter_names_declaring_interface() {
    let scratch = std::path::Path::new(env!("OUT_DIR")).join("inherited_member_filter");
    std::fs::create_dir_all(&scratch).unwrap();
    let winmd = scratch.join("input.winmd");
    windows_rdl::reader()
        .input("input/minimal_interfaces.rdl")
        .output(&winmd)
        .write()
        .unwrap();
    for (base, derived) in [
        ("Test.Native.NativeBase", "Test.Native.NativeDerived"),
        ("Test.Runtime.RuntimeBase", "Test.Runtime.RuntimeDerived"),
    ] {
        let error = std::panic::catch_unwind(|| {
            windows_bindgen::builder()
                .input(&winmd)
                .filter(&format!("{derived}::BaseValue"))
                .output(scratch.join("bindings.rs"))
                .write();
        })
        .unwrap_err();
        let message = error.downcast::<String>().unwrap();
        assert!(
            message.contains(&format!(
                "method `BaseValue` not found on `{derived}`; it is declared on `{base}`"
            )),
            "{message}"
        );
    }
}

#[test]
fn unmatched_implement_panics() {
    let scratch = std::path::Path::new(env!("OUT_DIR")).join("unmatched_implement");
    std::fs::create_dir_all(&scratch).unwrap();
    let winmd = scratch.join("input.winmd");
    windows_rdl::reader()
        .input("input/minimal_interfaces.rdl")
        .output(&winmd)
        .write()
        .unwrap();
    for rule in [
        "Test.Native.Nested.NativeDerived",
        "Test.Runtime.RuntimeDerived",
        "Test.Missing",
    ] {
        let error = std::panic::catch_unwind(|| {
            windows_bindgen::builder()
                .input(&winmd)
                .filter("Test.Native.NativeDerived::{}")
                .implement("Test.Native.NativeDerived")
                .implement(rule)
                .output(scratch.join("bindings.rs"))
                .write();
        })
        .unwrap_err();
        let message = error.downcast::<String>().unwrap();
        assert!(
            message.contains(&format!(
                "`--implement` matches no interface in the bindings: `{rule}`"
            )),
            "{message}"
        );
    }
}

#[test]
#[should_panic(expected = "failed to open file")]
fn missing_filter_file_panics() {
    let missing = std::env::temp_dir().join("test_bindgen_missing_filter_file.txt");
    windows_bindgen::builder().filter_file(missing);
}

#[test]
fn union_bitfields_require_unsafe() {
    let scratch = std::path::Path::new(env!("OUT_DIR")).join("union_bitfields_require_unsafe");
    std::fs::create_dir_all(&scratch).unwrap();
    let winmd = scratch.join("input.winmd");
    let output = scratch.join("bindings.rs");
    let probe = scratch.join("probe.rs");
    windows_rdl::reader()
        .input("input/struct_bitfield.rdl")
        .output(&winmd)
        .write()
        .unwrap();
    for style in ["full", "minimal"] {
        let mut builder = windows_bindgen::builder();
        builder.input(&winmd).filter("Test.Partial").output(&output);
        if style == "full" {
            builder.full();
        }
        builder.write();
        for (method, body) in [
            ("Low", "let value = Partial { byte: 7 }; value.Low();"),
            (
                "set_Low",
                "let mut value = Partial { byte: 7 }; value.set_Low(3);",
            ),
        ] {
            std::fs::write(
                &probe,
                format!("include!(\"bindings.rs\");\npub fn probe() {{ {body} }}\n"),
            )
            .unwrap();
            let result = std::process::Command::new("rustc")
                .args([
                    "--crate-type=lib",
                    "--edition=2024",
                    "--emit=metadata",
                    "-A",
                    "nonstandard_style",
                ])
                .arg(&probe)
                .arg("-o")
                .arg(scratch.join("probe.rmeta"))
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&result.stderr);
            assert!(!result.status.success(), "{style}: {method} must be unsafe");
            assert!(
                stderr.contains("error[E0133]")
                    && stderr.contains(&format!("Partial::{method}` is unsafe")),
                "{style}: {stderr}"
            );
        }
    }
}

#[test]
#[should_panic(expected = "invalid option `--unknown`")]
fn invalid_option_panics() {
    windows_bindgen::bindgen(["--unknown"]);
}

#[test]
#[should_panic(expected = "cannot combine `--sys` and `--full`")]
fn conflicting_styles_panic() {
    windows_bindgen::bindgen([
        "--out",
        "unused.rs",
        "--filter",
        "GetTickCount",
        "--sys",
        "--full",
    ]);
}

#[test]
#[should_panic(expected = "`compose` cannot be combined with `--full` or `--sys`")]
fn compose_with_full_panics() {
    windows_bindgen::builder()
        .output("unused.rs")
        .filter("GetTickCount")
        .full()
        .compose("Test.Class")
        .write();
}

#[test]
#[should_panic(expected = "`compose` requires a fully qualified class name")]
fn unqualified_compose_target_panics() {
    windows_bindgen::builder().compose("Class");
}

#[test]
#[should_panic(expected = "`--compose` requires a class name")]
fn missing_compose_target_panics() {
    windows_bindgen::bindgen(["--compose", "--full"]);
}

#[test]
#[should_panic(
    expected = "composition target `Test.Base` has no composable factory method selected by the \
                filter"
)]
fn implemented_factory_does_not_select_composition_factory() {
    let scratch = std::path::Path::new(env!("OUT_DIR")).join("compose_filter");
    std::fs::create_dir_all(&scratch).unwrap();
    let winmd = scratch.join("out.winmd");
    windows_rdl::reader()
        .input("input/minimal_compose_target.rdl")
        .output(&winmd)
        .write()
        .unwrap();

    windows_bindgen::builder()
        .input(winmd)
        .output(scratch.join("out.rs"))
        .filter("Test.Base::{}")
        .filter("Test.IBaseFactory::{}")
        .implement("Test.IBaseFactory")
        .compose("Test.Base")
        .write();
}

fn author_variadic(name: &str) -> (String, String) {
    let scratch = std::path::Path::new(env!("OUT_DIR")).join(name);
    std::fs::create_dir_all(&scratch).unwrap();
    let winmd = scratch.join("out.winmd");
    windows_rdl::reader()
        .input("input/variadic_fn_sys.rdl")
        .output(&winmd)
        .write()
        .unwrap();
    (
        winmd.to_string_lossy().into_owned(),
        scratch.join("out.rs").to_string_lossy().into_owned(),
    )
}

#[test]
#[should_panic(
    expected = "windows-bindgen: selected variadic function `Test.VariadicFunc` cannot be projected \
                by full bindings; use default or `--sys` for its raw declaration"
)]
fn exact_full_variadic_selection_panics() {
    let (winmd, output) = author_variadic("exact_full_variadic");
    windows_bindgen::bindgen([
        "--in",
        &winmd,
        "--out",
        &output,
        "--filter",
        "Test.VariadicFunc",
        "--full",
    ]);
}

#[test]
#[should_panic(
    expected = "windows-bindgen: selected variadic function `Test.VariadicFastcall` uses a calling \
                convention that stable Rust cannot represent for C variadics"
)]
fn exact_fastcall_variadic_selection_panics() {
    let (winmd, output) = author_variadic("exact_fastcall_variadic");
    windows_bindgen::bindgen([
        "--in",
        &winmd,
        "--out",
        &output,
        "--sys",
        "--filter",
        "Test.VariadicFastcall",
    ]);
}

#[test]
#[should_panic(expected = "windows-bindgen: selected variadic function \
                `Windows.Win32.AuthzReportSecurityEvent` cannot be projected by full \
                bindings; use default or `--sys` for its raw declaration")]
fn exact_real_variadic_selection_panics() {
    let output = std::path::Path::new(env!("OUT_DIR")).join("real_variadic.rs");
    windows_bindgen::bindgen([
        "--in",
        "default",
        "--out",
        output.to_str().unwrap(),
        "--filter",
        "Windows.Win32.AuthzReportSecurityEvent",
        "--full",
    ]);
}
