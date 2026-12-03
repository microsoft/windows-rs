use std::path::{Path, PathBuf};
use windows_metadata::{HasAttributes, Type, TypeAttributes, Value, reader, writer};

fn output(name: &str) -> PathBuf {
    Path::new(env!("OUT_DIR")).join(format!("guid-{name}"))
}

fn guid(ty: reader::TypeDef<'_>) -> Option<Vec<(String, Value)>> {
    ty.find_attribute("GuidAttribute").map(|attr| attr.value())
}

#[test]
fn automatic_guids_roundtrip_as_explicit_identities() {
    for (fixture, name, authored, literal) in [
        (
            "interface",
            "IInterface",
            "0x4cac7376_063c_5868_a2a0_c4a63a058e81",
            "0x9a30c5cb_0ca0_52df_b834_40d68bb7aa05",
        ),
        (
            "interface_generic",
            "IVector",
            "0x85d1b6f2_043b_585c_b11d_7af01b1f0183",
            "0x85d1b6f2_043b_585c_b11d_7af01b1f0183",
        ),
        (
            "delegate",
            "Handler",
            "0x383d681f_3a02_577c_b363_1fa05a52f086",
            "0xfc928781_81f1_538a_b767_69be84c5f33d",
        ),
        (
            "delegate_generic",
            "TypedHandler",
            "0x9da88cbe_f2e7_5cd4_ba2f_3a931a52632e",
            "0x9da88cbe_f2e7_5cd4_ba2f_3a931a52632e",
        ),
    ] {
        let source = std::fs::read_to_string(format!("input/{fixture}.rdl")).unwrap();
        assert!(source.contains(authored));
        let source = source.replace(authored, literal);
        let explicit = output(&format!("{fixture}-explicit.winmd"));
        let automatic = output(&format!("{fixture}-automatic.winmd"));
        for (source, path) in [
            (source.clone(), &explicit),
            (source.replace(literal, "auto"), &automatic),
        ] {
            windows_rdl::reader()
                .input_text(&source)
                .output(path)
                .write()
                .unwrap();
        }
        let before = reader::Index::read(explicit).unwrap();
        let after = reader::Index::read(&automatic).unwrap();
        let expected = guid(before.expect("Test", name)).unwrap();
        assert_eq!(guid(after.expect("Test", name)), Some(expected.clone()));
        let rdl = automatic.with_extension("rdl");
        windows_rdl::writer()
            .input(&automatic)
            .output(&rdl)
            .write()
            .unwrap();
        let text = std::fs::read_to_string(&rdl).unwrap();
        assert!(text.contains(&format!("#[guid({literal})]")));
        assert!(!text.contains("guid(auto)"));
        let roundtrip = output(&format!("{fixture}-roundtrip.winmd"));
        windows_rdl::reader()
            .input(&rdl)
            .output(&roundtrip)
            .write()
            .unwrap();
        let index = reader::Index::read(roundtrip).unwrap();
        assert_eq!(guid(index.expect("Test", name)), Some(expected));
    }
}

fn guid_value(ty: reader::TypeDef<'_>) -> u128 {
    guid(ty).unwrap().into_iter().fold(0, |result, (_, value)| {
        let (value, bits) = match value {
            Value::U32(value) => (u128::from(value), 32),
            Value::U16(value) => (u128::from(value), 16),
            Value::U8(value) => (u128::from(value), 8),
            _ => panic!("invalid GUID attribute"),
        };
        (result << bits) | value
    })
}

#[test]
fn automatic_guids_match_native_signatures() {
    for (fixture, expected) in [
        (
            "midl3_auto",
            &[
                ("IScalars", 0xdfb3c990_8568_5b3b_bd03_1e64e9c5e2f0),
                ("IArrays", 0xbdd0367c_b53c_51e3_aeb6_877a6398bd95),
                ("IValues", 0x98fae100_0ebc_590a_bd08_8293fa6c0c1c),
                ("IGenerics", 0xd8ca8ee9_35eb_5415_8f7c_cac964490473),
                ("INames", 0xb9c8d45a_8d28_5d67_a51c_0554deaaa2c4),
                ("Handler", 0xa524b71d_1fc5_530a_8c0f_31db0f4f106a),
                ("ArrayHandler", 0x0a3c9090_bf34_56e5_9f4b_c12bf32ef9f7),
            ][..],
        ),
        (
            "midl3_auto_requires",
            &[
                ("IBase", 0x24234b99_7466_5b0b_b2b3_ef8a9d91c78f),
                ("IRequired", 0xf16ab1e2_bf6b_5cd8_b963_f60d83092569),
            ][..],
        ),
        (
            "midl3_auto_references",
            &[
                ("IWidget", 0x268355f5_0e66_5841_bd56_98d0532fff04),
                ("IReferences", 0x5c7cf84e_0584_51bf_bbc1_3ecd751aa37a),
            ][..],
        ),
    ] {
        let path = output(&format!("{fixture}.winmd"));
        windows_rdl::reader()
            .reference_default()
            .input(format!("native/{fixture}/api.rdl"))
            .output(&path)
            .write()
            .unwrap();
        let index = reader::Index::read(&path).unwrap();
        for &(name, expected) in expected {
            assert_eq!(guid_value(index.expect("Test", name)), expected, "{name}");
        }
    }
}

#[test]
fn automatic_guids_distinguish_event_accessors_from_ordinary_methods() {
    let source = std::fs::read_to_string("native/midl3_class/api.rdl").unwrap();
    let explicit = source.replace(
        "event Changed: Windows::Foundation::EventHandler<i32>;",
        r#"
        #[special]
        fn add_Changed(&self, #[in] handler: Windows::Foundation::EventHandler<i32>)
            -> Windows::Foundation::EventRegistrationToken;
        #[special]
        fn remove_Changed(&self, #[in] token: Windows::Foundation::EventRegistrationToken);
        "#,
    );
    for (name, source, expected) in [
        ("shorthand", source, true),
        ("explicit", explicit.clone(), true),
        ("ordinary", explicit.replace("#[special]", ""), false),
    ] {
        let path = output(&format!("event-{name}.winmd"));
        windows_rdl::reader()
            .reference_default()
            .input_text(&source)
            .output(&path)
            .write()
            .unwrap();
        let index = reader::Index::read(&path).unwrap();
        assert_eq!(
            guid_value(index.expect("Test", "IWidget")) == 0x45653e91_a3c1_5276_a17c_777b2d57c021,
            expected,
            "{name}"
        );
    }
}

#[test]
fn automatic_guids_ignore_required_interfaces() {
    let source = std::fs::read_to_string("native/midl3_auto_requires/api.rdl").unwrap();
    for (name, source) in [
        (
            "without",
            source.replace(
                ": IBase + IVector<i32> + IIterable<i32> + IIterable<String>",
                "",
            ),
        ),
        (
            "reordered",
            source.replace(
                ": IBase + IVector<i32> + IIterable<i32> + IIterable<String>",
                ": IIterable<String> + IIterable<i32> + IVector<i32> + IBase",
            ),
        ),
    ] {
        let path = output(&format!("requires-{name}.winmd"));
        windows_rdl::reader()
            .reference_default()
            .input_text(&source)
            .output(&path)
            .write()
            .unwrap();
        let index = reader::Index::read(&path).unwrap();
        assert_eq!(
            guid_value(index.expect("Test", "IRequired")),
            0xf16ab1e2_bf6b_5cd8_b963_f60d83092569
        );
    }
}

#[test]
fn automatic_guids_reject_source_dependent_and_unsupported_types() {
    for declaration in [
        "interface I { fn Accept(&self, #[in] input: GUID); }",
        "interface I { Id: GUID; }",
        "delegate fn Handler(#[in] input: GUID);",
        "interface I { fn Accept(&self, #[in] input: *mut i32); }",
        "interface I { fn Accept(&self, #[in] input: isize); }",
    ] {
        let source = format!("#[winrt] mod Test {{ #[guid(auto)] {declaration} }}");
        let error = windows_rdl::reader()
            .input_text(&source)
            .output(output("unsupported.winmd"))
            .write()
            .unwrap_err();
        assert!(error.message.contains("use an explicit GUID"), "{error}");
        windows_rdl::reader()
            .input_text(&source.replace("guid(auto)", "guid(1)"))
            .output(output("explicit-unsupported.winmd"))
            .write()
            .unwrap();
    }
}

#[test]
fn native_guid_absence_is_not_zero_or_inherited() {
    let first = output("native.winmd");
    let second = output("native-roundtrip.winmd");
    let rdl = output("native.rdl");
    windows_rdl::reader()
        .input_text(
            r#"
            #[win32] mod Test {
                #[guid(1)] interface Base {}
                interface Absent: Base {}
                #[guid(0)] interface Zero {}
                #[guid(auto)] interface Automatic {}
                type Callback = extern "C" fn();
            }
            "#,
        )
        .output(&first)
        .write()
        .unwrap();
    windows_rdl::writer()
        .input(&first)
        .output(&rdl)
        .write()
        .unwrap();
    let text = std::fs::read_to_string(&rdl).unwrap();
    assert!(!text.contains("no_guid"));
    assert!(!text.contains("guid(auto)"));
    assert!(text.contains("interface Absent: Base"));
    windows_rdl::reader()
        .input(&rdl)
        .output(&second)
        .write()
        .unwrap();
    for path in [first, second] {
        let index = reader::Index::read(path).unwrap();
        assert!(guid(index.expect("Test", "Absent")).is_none());
        assert!(guid(index.expect("Test", "Callback")).is_none());
        assert!(guid(index.expect("Test", "Base")).is_some());
        assert!(guid(index.expect("Test", "Automatic")).is_some());
        let zero = guid(index.expect("Test", "Zero")).unwrap();
        assert_eq!(zero.len(), 11);
        assert!(
            zero.iter()
                .all(|(_, value)| matches!(value, Value::U32(0) | Value::U16(0) | Value::U8(0)))
        );
    }
}

#[test]
fn invalid_guid_declarations_are_rejected() {
    for declaration in [
        "interface I {}",
        "interface I<T> {}",
        "delegate fn Handler();",
        "delegate fn Handler<T>();",
    ] {
        let error = windows_rdl::reader()
            .input_text(&format!("#[winrt] mod Test {{ {declaration} }}"))
            .output(output("missing.winmd"))
            .write()
            .unwrap_err();
        assert!(
            error
                .message
                .contains("require `#[guid(...)]` or `#[guid(auto)]`")
        );
        assert_eq!(error.line, 1);
    }
    let full = "#[Windows::Foundation::Metadata::Guid(1u32, 0u16, 0u16, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8)]";
    for attrs in [
        "#[guid(auto)] #[guid(auto)]".to_string(),
        "#[guid(1)] #[guid(2)]".to_string(),
        "#[guid(auto)] #[guid(1)]".to_string(),
        format!("{full} #[guid(auto)]"),
        format!("#[guid(1)] {full}"),
        format!("{full} {full}"),
    ] {
        let error = windows_rdl::reader()
            .input_text(&format!("#[win32] mod Test {{ {attrs} interface I {{}} }}"))
            .reference_default()
            .output(output("duplicate.winmd"))
            .write()
            .unwrap_err();
        assert_eq!(error.message, "duplicate GUID attribute", "{error}");
    }
    for attrs in [
        "#[no_guid]",
        "#[no_guid] #[guid(1)]",
        "#[guid(1)] #[no_guid]",
    ] {
        let error = windows_rdl::reader()
            .input_text(&format!("#[win32] mod Test {{ {attrs} interface I {{}} }}"))
            .output(output("obsolete.winmd"))
            .write()
            .unwrap_err();
        assert!(error.message.contains("`#[no_guid]` is not supported"));
    }
    for (attrs, expected) in [
        ("#[guid]", "`#[guid]` requires a u128 literal or `auto`"),
        (
            "#[guid(other)]",
            "`#[guid]` requires a u128 literal or `auto`",
        ),
        (
            "#[guid(auto, 1)]",
            "`#[guid]` requires a u128 literal or `auto`",
        ),
        ("#[guid(-1)]", "invalid u128 literal in `#[guid]`"),
    ] {
        let error = windows_rdl::reader()
            .input_text(&format!("#[win32] mod Test {{ {attrs} interface I {{}} }}"))
            .output(output("malformed.winmd"))
            .write()
            .unwrap_err();
        assert_eq!(error.message, expected, "{error}");
    }
    for (item, expected) in [
        (
            "#[guid(auto)] const VALUE: GUID = 0;",
            "GUID constants specify their GUID in the initializer",
        ),
        (
            "struct PROPERTYKEY { fmtid: GUID, pid: u32 } #[guid(auto)] const KEY: PROPERTYKEY = 1;",
            "`#[guid(auto)]` requires an interface or delegate",
        ),
        ("#[guid(auto)] struct Record {}", "attribute type not found"),
    ] {
        let error = windows_rdl::reader()
            .input_text(&format!("#[win32] mod Test {{ {item} }}"))
            .output(output("owner.winmd"))
            .write()
            .unwrap_err();
        assert_eq!(error.message, expected, "{error}");
    }
}

#[test]
fn writer_rejects_ambiguous_or_missing_winrt_identity() {
    for (name, flags, count, expected) in [
        (
            "Duplicate",
            TypeAttributes::Interface,
            2,
            "duplicate GUID attributes",
        ),
        (
            "Missing",
            TypeAttributes::Interface | TypeAttributes::WindowsRuntime,
            0,
            "has no GUID",
        ),
    ] {
        let mut file = writer::File::new("guid");
        let ty = file.TypeDef(
            "Test",
            name,
            Default::default(),
            flags | TypeAttributes::Public,
        );
        let attribute = file.TypeRef("Windows.Foundation.Metadata", "GuidAttribute");
        let constructor = file.MemberRef(
            ".ctor",
            &windows_metadata::Signature {
                flags: windows_metadata::MethodCallAttributes::HASTHIS,
                return_type: Type::Void,
                types: vec![
                    Type::U32,
                    Type::U16,
                    Type::U16,
                    Type::U8,
                    Type::U8,
                    Type::U8,
                    Type::U8,
                    Type::U8,
                    Type::U8,
                    Type::U8,
                    Type::U8,
                ],
            },
            writer::MemberRefParent::TypeRef(attribute),
        );
        let values = [
            Value::U32(1),
            Value::U16(0),
            Value::U16(0),
            Value::U8(0),
            Value::U8(0),
            Value::U8(0),
            Value::U8(0),
            Value::U8(0),
            Value::U8(0),
            Value::U8(0),
            Value::U8(0),
        ]
        .map(|value| (String::new(), value));
        for _ in 0..count {
            file.Attribute(
                writer::HasAttribute::TypeDef(ty),
                writer::AttributeType::MemberRef(constructor),
                &values,
            );
        }
        let error = windows_rdl::writer()
            .input_bytes(&file.into_stream())
            .output(output(&format!("{name}.rdl")))
            .write()
            .unwrap_err();
        assert!(error.message.contains(expected), "{error}");
    }
}
