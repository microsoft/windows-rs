use std::path::{Path, PathBuf};
use windows_metadata as metadata;
use windows_metadata::HasAttributes;

const METADATA_NAMESPACE: &str = "Windows.Win32.Metadata";

#[test]
fn preserve_sig_flags_roundtrip() {
    let dir = scratch("preserve_sig");
    let first = dir.join("first.winmd");
    let rdl = dir.join("roundtrip.rdl");
    let second = dir.join("second.winmd");
    windows_rdl::reader()
        .input("input/preserve_sig.rdl")
        .output(&first)
        .write()
        .unwrap();
    windows_rdl::writer()
        .input(&first)
        .output(&rdl)
        .write()
        .unwrap();
    windows_rdl::reader()
        .input(&rdl)
        .output(&second)
        .write()
        .unwrap();
    let merged = dir.join("merged.winmd");
    metadata::merge()
        .input(&first)
        .output(&merged)
        .merge()
        .unwrap();
    for path in [first, second, merged] {
        let index = metadata::reader::Index::read(path).unwrap();
        for name in ["Apis", "Results", "Callback"] {
            let def = index.expect("Test", name);
            assert!(
                def.attributes()
                    .next()
                    .is_none_or(|attr| attr.name() == "UnmanagedFunctionPointerAttribute")
            );
            for method in def.methods() {
                assert_eq!(
                    method
                        .impl_flags()
                        .contains(metadata::MethodImplAttributes::PreserveSig),
                    method.name() != "Unmarked",
                );
                assert!(method.attributes().next().is_none());
                if method.name() == "Read" || method.name() == "Unmarked" {
                    let param = method.params().next().unwrap();
                    assert!(param.flags().contains(metadata::ParamAttributes::Out));
                    assert!(param.has_attribute("RetValAttribute"));
                }
            }
        }
    }
}

#[test]
fn preserve_sig_invalid_owners_and_arguments() {
    let dir = scratch("preserve_sig_invalid");
    for declaration in [
        "#[preserve_sig] struct Record { value: u32 }",
        "struct Record { #[preserve_sig] value: u32 }",
        "struct Record { #[preserve_sig] const Value: u32 = 1; }",
        "#[preserve_sig] const Value: u32 = 1;",
        "#[repr(u32)] #[preserve_sig] enum Values { First = 1 }",
        "#[preserve_sig] type Scalar = u32;",
        "#[preserve_sig] interface I {}",
        "extern fn Callback(#[preserve_sig] value: u32);",
        "extern fn Callback() -> #[preserve_sig] i32;",
        "#[preserve_sig(1)] extern fn Callback();",
        "#[preserve_sig] #[preserve_sig] extern fn Callback();",
        "#[preserve_sig] #[preserve_sig] #[library(\"test.dll\")] extern fn F();",
        "interface I { #[preserve_sig] #[preserve_sig] fn F(&self); }",
    ] {
        let source = format!("#[win32] mod Test {{ {declaration} }}");
        let error = windows_rdl::reader()
            .input_text(&source)
            .output(dir.join("invalid.winmd"))
            .write()
            .unwrap_err();
        assert!(error.to_string().contains("preserve_sig"), "{error}");
    }
    let error = windows_rdl::reader()
        .input_text(
            "#[winrt] mod Test { #[guid(auto)] interface I { #[preserve_sig] fn F(&self); } }",
        )
        .output(dir.join("winrt.winmd"))
        .write()
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("preserve_sig requires a Win32 callable"),
        "{error}"
    );
}

#[test]
fn last_error_import_flags_roundtrip() {
    let dir = scratch("last_error");
    let first = dir.join("first.winmd");
    let rdl = dir.join("roundtrip.rdl");
    let second = dir.join("second.winmd");
    windows_rdl::reader()
        .input_text(
            r##"
#[win32]
mod Test {
    #[library("example.dll")]
    extern fn Plain() -> i32;
    #[library("example.dll", import = "Entry", last_error)]
    extern fn Marked() -> i32;
    #[library("example.dll", last_error, import = "#17")]
    extern "C" fn Ordinal() -> i32;
}
"##,
        )
        .output(&first)
        .write()
        .unwrap();
    windows_rdl::writer()
        .input(&first)
        .output(&rdl)
        .write()
        .unwrap();
    windows_rdl::reader()
        .input(&rdl)
        .output(&second)
        .write()
        .unwrap();
    for path in [first, second] {
        let index = metadata::reader::Index::read(path).unwrap();
        for method in index.expect("Test", "Apis").methods() {
            let map = method.impl_map().unwrap();
            let (entry, flags) = match method.name() {
                "Plain" => ("Plain", metadata::PInvokeAttributes::CallConvPlatformapi),
                "Marked" => (
                    "Entry",
                    metadata::PInvokeAttributes::CallConvPlatformapi
                        | metadata::PInvokeAttributes::SupportsLastError,
                ),
                "Ordinal" => (
                    "#17",
                    metadata::PInvokeAttributes::CallConvCdecl
                        | metadata::PInvokeAttributes::SupportsLastError,
                ),
                _ => panic!("unexpected method"),
            };
            assert_eq!(map.import_scope().name(), "example.dll");
            assert_eq!(map.import_name(), entry);
            assert_eq!(map.flags(), flags | metadata::PInvokeAttributes::NoMangle);
        }
    }
    for options in [
        "last_error, last_error",
        "last_error = true",
        "last_error(1)",
        "last_error, unknown",
    ] {
        let text = format!(
            "#[win32] mod Test {{ #[library(\"example.dll\", {options})] extern fn F(); }}"
        );
        assert!(
            windows_rdl::reader()
                .input_text(&text)
                .output(dir.join("invalid.winmd"))
                .write()
                .is_err(),
            "{options}"
        );
    }
}

#[test]
fn winrt_delegates_have_instance_signatures() {
    let dir = scratch("delegate_instance");
    let first = dir.join("first.winmd");
    let rdl = dir.join("roundtrip.rdl");
    let second = dir.join("second.winmd");
    windows_rdl::reader()
        .input_text(
            r#"
#[winrt]
mod Test {
    #[guid(auto)]
    delegate fn Handler(#[in] value: i32) -> i32;
    #[guid(auto)]
    delegate fn GenericHandler<T>(#[in] value: T) -> T;
}
#[win32]
mod Native {
    type Callback = extern "C" fn(i32) -> i32;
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
    windows_rdl::reader()
        .input(&rdl)
        .output(&second)
        .write()
        .unwrap();

    for path in [first, second] {
        let index = metadata::reader::Index::read(path).unwrap();
        for name in ["Handler", "GenericHandler"] {
            let def = index.expect("Test", name);
            assert_eq!(
                def.methods()
                    .map(|method| method.name())
                    .collect::<Vec<_>>(),
                [".ctor", "Invoke"]
            );
            let constructor = def.methods().next().unwrap();
            assert_eq!(
                constructor.signature(&[]),
                metadata::Signature {
                    flags: metadata::MethodCallAttributes::HASTHIS,
                    types: vec![metadata::Type::Object, metadata::Type::ISize],
                    ..Default::default()
                }
            );
            assert_eq!(
                constructor.flags(),
                metadata::MethodAttributes::Private
                    | metadata::MethodAttributes::HideBySig
                    | metadata::MethodAttributes::SpecialName
                    | metadata::MethodAttributes::RTSpecialName
            );
            assert_eq!(
                constructor.impl_flags(),
                metadata::MethodImplAttributes::Runtime
            );
            let params: Vec<_> = constructor.params().collect();
            assert_eq!(
                params
                    .iter()
                    .map(|param| (param.sequence(), param.name(), param.flags()))
                    .collect::<Vec<_>>(),
                [
                    (1, "object", metadata::ParamAttributes(0)),
                    (2, "method", metadata::ParamAttributes(0))
                ]
            );
            let invoke = def
                .methods()
                .find(|method| method.name() == "Invoke")
                .unwrap();
            let signature = invoke.signature(&[metadata::Type::I32]);
            assert_eq!(
                signature.flags,
                metadata::MethodCallAttributes::HASTHIS,
                "{name}"
            );
            assert_eq!(signature.types, [metadata::Type::I32]);
            assert_eq!(signature.return_type, metadata::Type::I32);
            let params: Vec<_> = invoke.params().map(|param| param.sequence()).collect();
            assert_eq!(params, [1]);
        }
        let callback = index.expect("Native", "Callback");
        let metadata::Type::FnPtr(signature) = callback.fields().next().unwrap().ty() else {
            panic!("expected function pointer");
        };
        assert_eq!(signature.flags, metadata::MethodCallAttributes::C);
    }
}

#[test]
fn winrt_parameter_directions_are_required() {
    for attrs in ["", "#[opt]", "#[in] #[out]"] {
        for (declaration, name) in [
            (
                format!("#[guid(auto)] interface I {{ fn Call(&self, {attrs} value: i32); }}"),
                "Test.I.Call.value",
            ),
            (
                format!("#[guid(auto)] delegate fn Handler<T>({attrs} value: T);"),
                "Test.Handler.Invoke.value",
            ),
        ] {
            let source = format!("#[winrt]\nmod Test {{\n{declaration}\n}}");
            let error = windows_rdl::reader()
                .input_text(&source)
                .output(scratch("winrt_directions").join("invalid.winmd"))
                .write()
                .unwrap_err();
            assert!(error.message.contains(name), "{error}");
            assert!(
                error
                    .message
                    .contains("requires exactly one of #[in] or #[out]"),
                "{error}"
            );
            assert_eq!(error.line, 3, "{error}");
        }
    }
}

#[test]
fn explicit_direction_flags_preserve_parameter_metadata() {
    let types = [
        metadata::Type::I32,
        metadata::Type::PtrMut(Box::new(metadata::Type::I32), 1),
        metadata::Type::PtrConst(Box::new(metadata::Type::I32), 1),
        metadata::Type::RefMut(Box::new(metadata::Type::I32)),
        metadata::Type::RefConst(Box::new(metadata::Type::I32)),
        metadata::Type::ValueName(metadata::TypeName::named("Test", "PointerAlias")),
    ];
    let mut explicit = String::from("#[win32] mod Test { type PointerAlias = *mut i32;");
    let mut compact = explicit.clone();
    for (index, ty) in types.iter().enumerate() {
        for (input, output) in [(false, false), (true, false), (false, true), (true, true)] {
            let direction = windows_rdl::emit::write_param_direction(input, output);
            assert_eq!(direction.is_empty(), !input && !output);
            let ty = windows_rdl::emit::write_type("Test", ty);
            let signature =
                format!("#[library(\"fixture.dll\")] extern fn Case{index}{input}{output}(");
            let parameter = format!("#[opt] value: {ty});");
            explicit.push_str(&format!(
                "{signature}{}{}{parameter}",
                if input { "#[in]" } else { "" },
                if output { "#[out]" } else { "" }
            ));
            compact.push_str(&format!("{signature}{direction}{parameter}"));
        }
    }
    explicit.push('}');
    compact.push('}');
    let scratch = scratch("compact_direction");
    let paths = [
        scratch.join("explicit.winmd"),
        scratch.join("compact.winmd"),
    ];
    for (text, path) in [explicit, compact].iter().zip(&paths) {
        windows_rdl::reader()
            .input_text(text)
            .output(path)
            .write()
            .unwrap();
    }
    let indexes = paths.map(|path| metadata::reader::Index::read(path).unwrap());
    let original = indexes[0].expect("Test", "Apis");
    let compact = indexes[1].expect("Test", "Apis");
    assert_eq!(original.methods().count(), 24);
    assert_eq!(compact.methods().count(), 24);
    for (original, compact) in original.methods().zip(compact.methods()) {
        assert_eq!(original.name(), compact.name());
        assert_eq!(original.signature(&[]), compact.signature(&[]));
        let original = original.params().next().unwrap();
        let compact = compact.params().next().unwrap();
        assert_eq!(original.name(), compact.name());
        assert_eq!(original.flags(), compact.flags());
    }
    let roundtrip = scratch.join("roundtrip.rdl");
    let again = scratch.join("again.winmd");
    windows_rdl::writer()
        .input(scratch.join("compact.winmd"))
        .output(&roundtrip)
        .write()
        .unwrap();
    windows_rdl::reader()
        .input(&roundtrip)
        .output(&again)
        .write()
        .unwrap();
    let index = metadata::reader::Index::read(&again).unwrap();
    for (first, second) in compact
        .methods()
        .zip(index.expect("Test", "Apis").methods())
    {
        let flags = first.params().next().unwrap().flags();
        assert_eq!(flags, second.params().next().unwrap().flags());
        let unspecified = first.name().ends_with("falsefalse");
        assert_eq!(flags == metadata::ParamAttributes::Optional, unspecified);
    }
}

#[test]
fn obsolete_direction_attribute_is_rejected() {
    for attribute in [
        "#[direction]",
        "#[direction(unspecified)]",
        "#[direction(input)]",
        "#[direction(unspecified, output)]",
        "#[direction(unspecified)] #[direction(unspecified)]",
        "#[direction(unspecified)] #[in]",
        "#[out] #[direction(unspecified)]",
    ] {
        let source =
            format!("#[win32] mod Test {{ extern fn Call({attribute} value: *mut i32); }}");
        assert!(
            windows_rdl::reader()
                .input_text(&source)
                .output(scratch("invalid_direction").join("output.winmd"))
                .write()
                .is_err(),
            "{attribute}"
        );
    }
    for source in [
        "#[win32] mod Test { #[direction(unspecified)] extern fn Call(); }",
        "#[win32] mod Test { struct Value { #[direction(unspecified)] value: i32, } }",
        "#[win32] mod Test { extern fn Call() -> #[direction(unspecified)] i32; }",
    ] {
        assert!(
            windows_rdl::reader()
                .input_text(source)
                .output(scratch("invalid_direction").join("owner.winmd"))
                .write()
                .is_err()
        );
    }
}

struct AttributeSpec {
    name: String,
    values: Vec<(String, metadata::Value)>,
}

struct ParamSpec {
    name: String,
    sequence: u16,
    flags: metadata::ParamAttributes,
    attributes: Vec<AttributeSpec>,
}

fn marker(name: &str) -> AttributeSpec {
    AttributeSpec {
        name: name.to_string(),
        values: vec![],
    }
}

fn positional(name: &str, value: metadata::Value) -> AttributeSpec {
    AttributeSpec {
        name: name.to_string(),
        values: vec![(String::new(), value)],
    }
}

fn attribute_ctor(
    file: &mut metadata::writer::File,
    attribute: &AttributeSpec,
) -> metadata::writer::MemberRef {
    let parent = metadata::writer::MemberRefParent::TypeRef(
        file.TypeRef(METADATA_NAMESPACE, &attribute.name),
    );
    let signature = metadata::Signature {
        flags: metadata::MethodCallAttributes::HASTHIS,
        return_type: metadata::Type::Void,
        types: attribute
            .values
            .iter()
            .filter(|(name, _)| name.is_empty())
            .map(|(_, value)| value.ty())
            .collect(),
    };
    file.MemberRef(".ctor", &signature, parent)
}

fn write_method_winmd(
    path: &Path,
    return_type: metadata::Type,
    types: Vec<metadata::Type>,
    rows: &[ParamSpec],
) {
    let mut file = metadata::writer::File::new("test");
    file.TypeDef(
        "Test",
        "I",
        metadata::writer::TypeDefOrRef::default(),
        metadata::TypeAttributes::Public
            | metadata::TypeAttributes::Interface
            | metadata::TypeAttributes::Abstract,
    );
    let signature = metadata::Signature {
        return_type,
        types,
        ..Default::default()
    };
    file.MethodDef(
        "Method",
        &signature,
        metadata::MethodAttributes::Public,
        Default::default(),
    );

    for row in rows {
        let param = file.Param(&row.name, row.sequence, row.flags);
        for attribute in &row.attributes {
            let ctor = attribute_ctor(&mut file, attribute);
            file.Attribute(
                metadata::writer::HasAttribute::Param(param),
                metadata::writer::AttributeType::MemberRef(ctor),
                &attribute.values,
            );
        }
    }

    std::fs::write(path, file.into_stream()).unwrap();
}

fn write_winmd(path: &Path, rows: &[(&str, u16, metadata::ParamAttributes, Option<&str>)]) {
    let rows: Vec<_> = rows
        .iter()
        .map(|(name, sequence, flags, attribute)| ParamSpec {
            name: (*name).to_string(),
            sequence: *sequence,
            flags: *flags,
            attributes: attribute.map(marker).into_iter().collect(),
        })
        .collect();

    write_method_winmd(
        path,
        metadata::Type::I32,
        vec![
            metadata::Type::I32,
            metadata::Type::PtrMut(Box::new(metadata::Type::I32), 1),
            metadata::Type::I64,
        ],
        &rows,
    );
}

fn define_attribute(
    file: &mut metadata::writer::File,
    name: &str,
    ctor_types: &[metadata::Type],
    properties: &[(&str, metadata::Type)],
) {
    let extends = file.TypeRef("System", "Attribute");
    file.TypeDef(
        METADATA_NAMESPACE,
        name,
        metadata::writer::TypeDefOrRef::TypeRef(extends),
        metadata::TypeAttributes::Public | metadata::TypeAttributes::Sealed,
    );
    let signature = metadata::Signature {
        flags: metadata::MethodCallAttributes::HASTHIS,
        return_type: metadata::Type::Void,
        types: ctor_types.to_vec(),
    };
    file.MethodDef(
        ".ctor",
        &signature,
        metadata::MethodAttributes::Public
            | metadata::MethodAttributes::HideBySig
            | metadata::MethodAttributes::SpecialName
            | metadata::MethodAttributes::RTSpecialName,
        Default::default(),
    );
    for (property, ty) in properties {
        file.Field(property, ty, metadata::FieldAttributes::Public);
    }
}

fn write_attribute_definitions(path: &Path) {
    let mut file = metadata::writer::File::new("attributes");
    define_attribute(&mut file, "RetValAttribute", &[], &[]);
    define_attribute(&mut file, "ComOutPtrAttribute", &[], &[]);
    define_attribute(&mut file, "ReservedAttribute", &[], &[]);
    define_attribute(&mut file, "DoesNotReturnAttribute", &[], &[]);
    define_attribute(&mut file, "ScopedEnumAttribute", &[], &[]);
    define_attribute(
        &mut file,
        "EncodingAttribute",
        &[metadata::Type::String],
        &[],
    );
    std::fs::write(path, file.into_stream()).unwrap();
}

fn scratch(name: &str) -> PathBuf {
    let path = Path::new(env!("OUT_DIR")).join(name);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn assert_attribute(
    param: metadata::reader::MethodParam<'_>,
    name: &str,
    values: &[(String, metadata::Value)],
) {
    let attribute = param.find_attribute(name).unwrap();
    assert_eq!(attribute.value(), values);
}

#[test]
fn sparse_out_of_order_params_round_trip_with_flags_and_pseudos() {
    let scratch = scratch("method_params");
    let input = scratch.join("input.winmd");
    let rdl = scratch.join("output.rdl");
    let roundtrip = scratch.join("roundtrip.winmd");

    write_winmd(
        &input,
        &[
            (
                "third",
                3,
                metadata::ParamAttributes::Out,
                Some("RetValAttribute"),
            ),
            (
                "",
                0,
                metadata::ParamAttributes::default(),
                Some("DoesNotReturnAttribute"),
            ),
            (
                "first",
                1,
                metadata::ParamAttributes::In
                    | metadata::ParamAttributes::Out
                    | metadata::ParamAttributes::Optional,
                Some("ReservedAttribute"),
            ),
        ],
    );

    windows_rdl::writer()
        .input(&input)
        .output(&rdl)
        .write()
        .unwrap();

    let source = std::fs::read_to_string(&rdl).unwrap();
    let method = source.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(method.contains("#[in] #[opt] #[out] #[reserved] first: i32"));
    assert!(method.contains("p1: *mut i32"));
    assert!(!method.contains("#[in] p1"));
    assert!(method.contains("#[out] #[retval] third: i64"));
    assert!(method.contains("-> #[noreturn] i32"));

    windows_rdl::reader()
        .input(&rdl)
        .output(&roundtrip)
        .write()
        .unwrap();

    let index = metadata::reader::Index::read(&roundtrip).unwrap();
    let method = index.expect("Test", "I").methods().next().unwrap();
    let params = method.params_by_sequence(3).unwrap();

    let first = params.params()[0].unwrap();
    assert_eq!(first.name(), "first");
    assert!(first.flags().contains(metadata::ParamAttributes::In));
    assert!(first.flags().contains(metadata::ParamAttributes::Out));
    assert!(first.flags().contains(metadata::ParamAttributes::Optional));
    assert!(first.has_attribute("ReservedAttribute"));

    let second = params.params()[1].unwrap();
    assert_eq!(second.name(), "p1");
    assert_eq!(second.flags(), metadata::ParamAttributes::default());

    let third = params.params()[2].unwrap();
    assert_eq!(third.name(), "third");
    assert_eq!(third.flags(), metadata::ParamAttributes::Out);
    assert!(third.has_attribute("RetValAttribute"));

    let return_param = params.return_param().unwrap();
    assert!(return_param.has_attribute("DoesNotReturnAttribute"));
}

#[test]
fn all_supported_param_attributes_and_directions_round_trip() {
    let scratch = scratch("all_method_params");
    let input = scratch.join("input.winmd");
    let attributes = scratch.join("attributes.winmd");
    let rdl = scratch.join("output.rdl");
    let roundtrip = scratch.join("roundtrip.winmd");

    let rows = vec![
        ParamSpec {
            name: "decorated".to_string(),
            sequence: 8,
            flags: metadata::ParamAttributes::In,
            attributes: vec![
                marker("ReservedAttribute"),
                marker("DoesNotReturnAttribute"),
                marker("ScopedEnumAttribute"),
                positional(
                    "EncodingAttribute",
                    metadata::Value::Utf8("utf-16".to_string()),
                ),
            ],
        },
        ParamSpec {
            name: String::new(),
            sequence: 0,
            flags: metadata::ParamAttributes::default(),
            attributes: vec![
                marker("DoesNotReturnAttribute"),
                positional(
                    "EncodingAttribute",
                    metadata::Value::Utf8("ansi".to_string()),
                ),
            ],
        },
        ParamSpec {
            name: "inout_optional".to_string(),
            sequence: 7,
            flags: metadata::ParamAttributes::In
                | metadata::ParamAttributes::Out
                | metadata::ParamAttributes::Optional,
            attributes: vec![marker("RetValAttribute"), marker("ComOutPtrAttribute")],
        },
        ParamSpec {
            name: "implicit_in".to_string(),
            sequence: 3,
            flags: metadata::ParamAttributes::In,
            attributes: vec![],
        },
        ParamSpec {
            name: "scalar_out".to_string(),
            sequence: 4,
            flags: metadata::ParamAttributes::Out,
            attributes: vec![],
        },
        ParamSpec {
            name: "mutable_in".to_string(),
            sequence: 5,
            flags: metadata::ParamAttributes::In,
            attributes: vec![],
        },
        ParamSpec {
            name: "constant_out".to_string(),
            sequence: 6,
            flags: metadata::ParamAttributes::Out,
            attributes: vec![],
        },
    ];

    write_method_winmd(
        &input,
        metadata::Type::I32,
        vec![
            metadata::Type::I32,
            metadata::Type::PtrMut(Box::new(metadata::Type::I32), 1),
            metadata::Type::I32,
            metadata::Type::I32,
            metadata::Type::PtrMut(Box::new(metadata::Type::I32), 1),
            metadata::Type::PtrConst(Box::new(metadata::Type::I32), 1),
            metadata::Type::PtrMut(Box::new(metadata::Type::I32), 2),
            metadata::Type::I32,
        ],
        &rows,
    );
    write_attribute_definitions(&attributes);

    windows_rdl::writer()
        .input(&input)
        .output(&rdl)
        .write()
        .unwrap();

    let source = std::fs::read_to_string(&rdl).unwrap();
    let method = source.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(method.contains("p0: i32"));
    assert!(method.contains("p1: *mut i32"));
    assert!(!method.contains("#[in] p0"));
    assert!(!method.contains("#[out] p1"));
    assert!(method.contains("implicit_in: i32"));
    assert!(method.contains("#[out] scalar_out: i32"));
    assert!(method.contains("#[in] mutable_in: *mut i32"));
    assert!(method.contains("#[out] constant_out: *const i32"));
    assert!(
        method.contains("#[iid_is] #[in] #[opt] #[out] #[retval] inout_optional: *mut *mut i32")
    );
    assert!(method.contains(
        "#[encoding(\"utf-16\")] #[in] #[noreturn] #[reserved] #[scoped] decorated: i32"
    ));
    assert!(method.contains("-> #[encoding(\"ansi\")] #[noreturn] i32"));

    windows_rdl::reader()
        .input(&rdl)
        .reference(&attributes)
        .output(&roundtrip)
        .write()
        .unwrap();

    let index = metadata::reader::Index::read(&roundtrip).unwrap();
    let method = index.expect("Test", "I").methods().next().unwrap();
    let params = method.params_by_sequence(8).unwrap();

    let p0 = params.params()[0].unwrap();
    assert_eq!(p0.name(), "p0");
    assert_eq!(p0.flags(), metadata::ParamAttributes::default());

    let p1 = params.params()[1].unwrap();
    assert_eq!(p1.name(), "p1");
    assert_eq!(p1.flags(), metadata::ParamAttributes::default());

    let implicit_in = params.params()[2].unwrap();
    assert_eq!(implicit_in.flags(), metadata::ParamAttributes::In);

    let scalar_out = params.params()[3].unwrap();
    assert_eq!(scalar_out.flags(), metadata::ParamAttributes::Out);

    let mutable_in = params.params()[4].unwrap();
    assert_eq!(mutable_in.flags(), metadata::ParamAttributes::In);

    let constant_out = params.params()[5].unwrap();
    assert_eq!(constant_out.flags(), metadata::ParamAttributes::Out);

    let inout_optional = params.params()[6].unwrap();
    assert_eq!(
        inout_optional.flags(),
        metadata::ParamAttributes::In
            | metadata::ParamAttributes::Out
            | metadata::ParamAttributes::Optional
    );
    assert_attribute(inout_optional, "RetValAttribute", &[]);
    assert_attribute(inout_optional, "ComOutPtrAttribute", &[]);

    let decorated = params.params()[7].unwrap();
    assert_eq!(decorated.flags(), metadata::ParamAttributes::In);
    assert_attribute(decorated, "ReservedAttribute", &[]);
    assert_attribute(decorated, "DoesNotReturnAttribute", &[]);
    assert_attribute(decorated, "ScopedEnumAttribute", &[]);
    assert_attribute(
        decorated,
        "EncodingAttribute",
        &[(String::new(), metadata::Value::Utf8("utf-16".to_string()))],
    );

    let return_param = params.return_param().unwrap();
    assert_eq!(return_param.flags(), metadata::ParamAttributes::default());
    assert_attribute(return_param, "DoesNotReturnAttribute", &[]);
    assert_attribute(
        return_param,
        "EncodingAttribute",
        &[(String::new(), metadata::Value::Utf8("ansi".to_string()))],
    );
}

#[test]
fn malformed_param_sequence_is_reported() {
    let scratch = scratch("malformed_method_params");
    let input = scratch.join("input.winmd");
    let rdl = scratch.join("output.rdl");
    write_winmd(
        &input,
        &[
            ("first", 1, metadata::ParamAttributes::In, None),
            ("duplicate", 1, metadata::ParamAttributes::Out, None),
        ],
    );

    let error = windows_rdl::writer()
        .input(&input)
        .output(&rdl)
        .write()
        .unwrap_err();

    assert!(
        error
            .to_string()
            .contains("method `Method` has invalid parameter metadata: duplicate Param.Sequence 1")
    );
}
