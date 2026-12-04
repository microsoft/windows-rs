#[cfg(not(windows))]
compile_error!("the native-midl suite requires Windows and the Windows SDK");

use std::path::{Path, PathBuf};
use std::process::Command;
use windows_metadata::reader::*;

include!(concat!(env!("OUT_DIR"), "/native_tests.rs"));

fn executable(name: &str) -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|path| path.join(name))
        .find(|path| path.is_file())
        .unwrap_or_else(|| {
            panic!(
                "{name} missing; use a Visual Studio developer shell with Windows SDK tools on PATH"
            )
        })
}

fn compile_native(input: &Path, out: &Path, metadata: bool) -> (bool, String) {
    std::fs::create_dir_all(out).unwrap();
    let native_path = out.join("native.winmd");
    if native_path.exists() {
        std::fs::remove_file(&native_path).unwrap();
    }
    let midlrt = executable("midlrt.exe");
    executable("cl.exe");
    let bin = midlrt.parent().unwrap().parent().unwrap();
    let include = bin
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("Include")
        .join(bin.file_name().unwrap());
    assert!(
        include.join("winrt").join("inspectable.idl").is_file(),
        "SDK includes missing: {}",
        include.display()
    );
    let mut command = Command::new(midlrt);
    command.args(["/winrt", "/nomidl"]);
    for directory in ["winrt", "um", "shared"] {
        command.arg("/I").arg(include.join(directory));
    }
    if metadata {
        command.arg("/reference").arg(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("..")
                .join("libs")
                .join("default")
                .join("Windows.winmd"),
        );
    }
    let result = command
        .arg("/metadata_dir")
        .arg(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("..")
                .join("libs")
                .join("default"),
        )
        .arg("/out")
        .arg(out)
        .arg("/winmd")
        .arg(&native_path)
        .arg(input)
        .output()
        .unwrap();
    let diagnostics = format!(
        "exit code: {:?}\n{}\n{}",
        result.status.code(),
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    std::fs::write(out.join("midlrt.txt"), &diagnostics).unwrap();
    (result.status.success(), diagnostics)
}

fn run(name: &str) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("native")
        .join(name);
    let out = Path::new(env!("OUT_DIR")).join("native").join(name);
    let native_path = out.join("native.winmd");
    let rdl_path = out.join("rdl.winmd");
    // A previous successful run must not supply metadata for a failed compiler invocation.
    for path in [
        rdl_path.clone(),
        out.join("native.txt"),
        out.join("rdl.txt"),
        out.join("midlrt.txt"),
    ] {
        if path.exists() {
            std::fs::remove_file(path).unwrap();
        }
    }
    let (success, diagnostics) =
        compile_native(&fixture.join("api.idl"), &out, name.starts_with("midl3_"));
    let rdl = windows_rdl::reader()
        .reference_default()
        .input(fixture.join("api.rdl"))
        .output(&rdl_path)
        .write();
    if name.starts_with("invalid_") {
        assert!(!success, "MIDL accepted invalid fixture {name}");
        let semantic_error = if matches!(
            name,
            "invalid_duplicate_fields" | "invalid_duplicate_enum_members"
        ) {
            diagnostics.contains("error MIDL5029")
        } else if name.starts_with("invalid_duplicate_") {
            diagnostics.contains("error MIDL2003")
        } else {
            diagnostics.contains("error MIDL40") || diagnostics.contains("error MIDL5")
        };
        assert!(
            semantic_error,
            "MIDL did not report a WinRT semantic error: {diagnostics}"
        );
        assert!(
            rdl.is_err(),
            "RDL accepted invalid fixture {name}; MIDL: {diagnostics}"
        );
        std::fs::write(out.join("rdl.txt"), rdl.unwrap_err().to_string()).unwrap();
    } else {
        assert!(success, "{diagnostics}");
        let native = snapshot(&native_path);
        std::fs::write(out.join("native.txt"), native.join("\n")).unwrap();
        rdl.unwrap();
        let rdl = snapshot(&rdl_path);
        std::fs::write(out.join("rdl.txt"), rdl.join("\n")).unwrap();
        assert_eq!(rdl, native, "{name}");
    }
}

#[test]
fn automatic_guid_can_depend_on_native_filename() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("native")
        .join("midl3_auto_guid")
        .join("api.idl");
    let mut identities = Vec::new();
    let mut methods = Vec::new();
    for name in ["original", "renamed"] {
        let out = Path::new(env!("OUT_DIR"))
            .join("native")
            .join("auto_guid_filename")
            .join(name);
        std::fs::create_dir_all(&out).unwrap();
        let input = out.join(format!("{name}.idl"));
        std::fs::copy(&source, &input).unwrap();
        let (success, diagnostics) = compile_native(&input, &out, true);
        assert!(success, "{diagnostics}");
        let index = Index::read(out.join("native.winmd")).unwrap();
        let ty = index.expect("Test", "IGuid");
        identities.push(ty.find_attribute("GuidAttribute").unwrap().value());
        methods.push(ty.methods().map(method_snapshot).collect::<Vec<_>>());
    }
    assert_eq!(methods[0], methods[1]);
    assert_ne!(identities[0], identities[1]);
}

#[test]
fn automatic_guid_ignores_required_interfaces() {
    let source = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("native")
            .join("midl3_auto_requires")
            .join("api.idl"),
    )
    .unwrap();
    let requires = "requires IBase, Windows.Foundation.Collections.IVector<Int32>";
    let mut identities = Vec::new();
    for (name, replacement) in [
        ("original", requires),
        ("absent", ""),
        (
            "reordered",
            "requires Windows.Foundation.Collections.IVector<Int32>, IBase",
        ),
        (
            "different",
            "requires Windows.Foundation.Collections.IVector<String>, IBase",
        ),
    ] {
        let out = Path::new(env!("OUT_DIR"))
            .join("native")
            .join("auto_guid_requires")
            .join(name);
        std::fs::create_dir_all(&out).unwrap();
        let input = out.join("api.idl");
        std::fs::write(&input, source.replace(requires, replacement)).unwrap();
        let (success, diagnostics) = compile_native(&input, &out, true);
        assert!(success, "{diagnostics}");
        let index = Index::read(out.join("native.winmd")).unwrap();
        identities.push(
            index
                .expect("Test", "IRequired")
                .find_attribute("GuidAttribute")
                .unwrap()
                .value(),
        );
    }
    assert!(identities.windows(2).all(|pair| pair[0] == pair[1]));
}

#[test]
fn automatic_guid_can_depend_on_import_representation() {
    let source = r#"
        namespace Test {
            [version(1.0)]
            interface IImported {
                Windows.Foundation.AsyncStatus Status(Windows.Foundation.AsyncStatus input);
                Windows.Foundation.EventRegistrationToken Token(
                    Windows.Foundation.EventRegistrationToken input);
            }
        }
    "#;
    let mut identities = Vec::new();
    let mut methods = Vec::new();
    for metadata in [false, true] {
        let out = Path::new(env!("OUT_DIR"))
            .join("native")
            .join("auto_guid_import")
            .join(if metadata { "metadata" } else { "idl" });
        std::fs::create_dir_all(&out).unwrap();
        let input = out.join("api.idl");
        let source = if metadata {
            source.to_string()
        } else {
            format!("import \"windows.foundation.idl\";\n{source}")
                .replace("Windows.Foundation.AsyncStatus", "AsyncStatus")
                .replace(
                    "Windows.Foundation.EventRegistrationToken",
                    "EventRegistrationToken",
                )
        };
        std::fs::write(&input, source).unwrap();
        let (success, diagnostics) = compile_native(&input, &out, metadata);
        assert!(success, "{diagnostics}");
        let index = Index::read(out.join("native.winmd")).unwrap();
        let ty = index.expect("Test", "IImported");
        identities.push(ty.find_attribute("GuidAttribute").unwrap().value());
        methods.push(ty.methods().map(method_snapshot).collect::<Vec<_>>());
    }
    assert_eq!(methods[0], methods[1]);
    assert_ne!(identities[0], identities[1]);
}

fn sorted(items: impl Iterator<Item = String>) -> Vec<String> {
    let mut items: Vec<_> = items.collect();
    items.sort();
    items
}

fn attributes<'a>(item: impl HasAttributes<'a>) -> Vec<String> {
    sorted(item.attributes().map(|attribute| {
        format!(
            "{}.{} {:?} {:?}",
            attribute.namespace(),
            attribute.name(),
            attribute.ctor().signature(&[]),
            attribute.value()
        )
    }))
}

fn parent(parent: MemberRefParent) -> String {
    match parent {
        MemberRefParent::TypeSpec(ty) => format!("{:?}", ty.ty(&[])),
        parent => format!("{}.{}", parent.namespace(), parent.name()),
    }
}

fn identity(method: MethodDefOrRef) -> String {
    match method {
        MethodDefOrRef::MethodDef(method) => {
            format!("{}::{}", parent(method.parent()), method_snapshot(method))
        }
        MethodDefOrRef::MemberRef(method) => {
            let generics = match method.parent() {
                MemberRefParent::TypeSpec(ty) => match ty.ty(&[]) {
                    windows_metadata::Type::ClassName(name) => name
                        .generics
                        .iter()
                        .enumerate()
                        .map(|(index, _)| {
                            windows_metadata::Type::Generic(
                                String::new(),
                                index.try_into().unwrap(),
                            )
                        })
                        .collect(),
                    _ => panic!(),
                },
                _ => vec![],
            };
            format!(
                "{}::{} {:?}",
                parent(method.parent()),
                method.name(),
                method.signature(&generics)
            )
        }
    }
}

fn semantics<'a>(items: impl Iterator<Item = MethodSemantics<'a>>) -> Vec<String> {
    sorted(items.map(|item| {
        format!(
            "{} {}",
            item.semantics().0,
            identity(MethodDefOrRef::MethodDef(item.method()))
        )
    }))
}

fn mappings<'a>(
    items: impl Iterator<Item = (MethodDefOrRef<'a>, MethodDefOrRef<'a>)>,
) -> Vec<String> {
    sorted(
        items.map(|(body, declaration)| format!("{} -> {}", identity(body), identity(declaration))),
    )
}

#[test]
fn mapping_body_identity() {
    let path = Path::new(env!("OUT_DIR")).join("mapping_body_identity.winmd");
    windows_rdl::reader()
        .reference_default()
        .input_text(include_str!("../native/overload_ambiguity/api.rdl"))
        .output(&path)
        .write()
        .unwrap();
    let index = Index::read(path).unwrap();
    let mut rows: Vec<_> = index
        .expect("Test", "Widget")
        .method_impls()
        .map(|mapping| (mapping.body(), mapping.declaration()))
        .collect();
    let slots: Vec<_> = rows
        .iter()
        .enumerate()
        .filter_map(|(index, (body, _))| match body {
            MethodDefOrRef::MethodDef(method) if method.name() == "IdenticalDefault" => Some(index),
            _ => None,
        })
        .collect();
    assert_eq!(slots.len(), 2);
    let (a, b) = (slots[0], slots[1]);
    let original = mappings(rows.iter().cloned());
    let (first, second) = (rows[a].0.clone(), rows[b].0.clone());
    rows[a].0 = second;
    rows[b].0 = first.clone();
    assert_ne!(original, mappings(rows.iter().cloned()));
    rows[a].0 = first;
    assert_ne!(original, mappings(rows.iter().cloned()));
}

const DECLARATIONS: &str = r#"
#[winrt]
mod Test {
    class Widget { IWidget }
    #[guid(1)]
    interface IWidget {
        fn First(&self);
        fn Second(&self);
    }
    #[guid(2)]
    delegate fn Handler(#[in] value: i32);
    struct Point {
        X: f32,
        Y: f32,
    }
    #[repr(i32)]
    enum Mode {
        First = 0,
        Second = 1,
    }
}
"#;

fn declaration_snapshot(name: &str, source: &str) -> Vec<String> {
    let path = Path::new(env!("OUT_DIR")).join(format!("{name}.winmd"));
    windows_rdl::reader()
        .reference_default()
        .input_text(source)
        .output(&path)
        .write()
        .unwrap();
    snapshot(&path)
}

#[test]
fn interface_iid_identity() {
    assert_ne!(
        declaration_snapshot("iid_original", DECLARATIONS),
        declaration_snapshot(
            "iid_changed",
            &DECLARATIONS.replace("#[guid(1)]", "#[guid(3)]")
        )
    );
}

#[test]
fn interface_method_order() {
    assert_ne!(
        declaration_snapshot("order_original", DECLARATIONS),
        declaration_snapshot(
            "order_changed",
            &DECLARATIONS.replace(
                "fn First(&self);\n        fn Second(&self);",
                "fn Second(&self);\n        fn First(&self);"
            )
        )
    );
}

#[test]
fn delegate_signature_identity() {
    assert_ne!(
        declaration_snapshot("delegate_original", DECLARATIONS),
        declaration_snapshot(
            "delegate_changed",
            &DECLARATIONS.replace("value: i32", "value: String")
        )
    );
}

#[test]
fn struct_field_identity() {
    let original = declaration_snapshot("field_original", DECLARATIONS);
    for (index, (from, to)) in [
        ("X: f32,\n        Y: f32,", "Y: f32,\n        X: f32,"),
        ("X: f32", "X: f64"),
        ("X: f32", "Z: f32"),
    ]
    .into_iter()
    .enumerate()
    {
        assert_ne!(
            original,
            declaration_snapshot(
                &format!("field_changed_{index}"),
                &DECLARATIONS.replace(from, to)
            ),
            "{from} -> {to}"
        );
    }
}

#[test]
fn struct_layout_identity() {
    assert_ne!(
        declaration_snapshot("layout_original", DECLARATIONS),
        declaration_snapshot(
            "layout_changed",
            &DECLARATIONS.replace("struct Point", "#[packed(1)] struct Point")
        )
    );
}

#[test]
fn enum_value_identity() {
    assert_ne!(
        declaration_snapshot("enum_value_original", DECLARATIONS),
        declaration_snapshot(
            "enum_value_changed",
            &DECLARATIONS.replace("Second = 1", "Second = 2")
        )
    );
}

#[test]
fn enum_underlying_type_identity() {
    assert_ne!(
        declaration_snapshot("enum_type_original", DECLARATIONS),
        declaration_snapshot(
            "enum_type_changed",
            &DECLARATIONS.replace("#[repr(i32)]", "#[repr(u32)]")
        )
    );
}

// Compare declarations, not PE bytes or an RDL roundtrip, which omits class-member rows.
// Identities retain signatures and declaring types. Return parameters compare flags and attributes:
// their names and optional, unannotated sequence-zero rows do not change the callable contract.
fn snapshot(path: &Path) -> Vec<String> {
    let index = Index::read(path).unwrap();
    let types: Vec<_> = index
        .iter()
        .filter(|(_, _, ty)| {
            matches!(
                ty.category(),
                TypeCategory::Class
                    | TypeCategory::Interface
                    | TypeCategory::Delegate
                    | TypeCategory::Struct
                    | TypeCategory::Enum
            )
        })
        .collect();
    assert!(
        !types.is_empty(),
        "fixture contains no compared declarations"
    );
    sorted(types.into_iter().map(|(_, _, ty)| type_snapshot(ty)))
}

fn method_snapshot(method: MethodDef) -> String {
    let params = sorted(
        method
            .params()
            .filter(|param| param.sequence() != 0)
            .map(|param| {
                format!(
                    "{} {} {:?} {:?}",
                    param.sequence(),
                    param.name(),
                    param.flags(),
                    attributes(param)
                )
            }),
    );
    let result = method.params().find(|param| param.sequence() == 0);
    let result = (
        result.map_or(0, |param| param.flags().0),
        result.map_or_else(Vec::new, attributes),
    );
    format!(
        "{} {:?} {:?} {:?} {params:?} {result:?} {:?}",
        method.name(),
        method.signature(&[]),
        method.flags(),
        method.impl_flags(),
        attributes(method)
    )
}

fn type_snapshot(ty: TypeDef) -> String {
    let fields: Vec<_> = ty
        .fields()
        .map(|field| {
            format!(
                "{} {:?} {:?} {:?} {:?} {:?}",
                field.name(),
                field.ty(),
                field.flags(),
                field.offset(),
                field.constant().map(|constant| constant.value()),
                attributes(field)
            )
        })
        .collect();
    let layout = ty
        .class_layout()
        .map(|layout| (layout.packing_size(), layout.class_size()));
    let mut methods: Vec<_> = ty.methods().map(method_snapshot).collect();
    if ty.category() == TypeCategory::Class {
        methods.sort();
    }
    let properties = sorted(ty.properties().map(|property| {
        format!(
            "{} {} {:?} {:?} {:?}",
            property.name(),
            property.usize(0),
            property.signature(&[]),
            attributes(property),
            semantics(property.semantics())
        )
    }));
    let events = sorted(ty.events().map(|event| {
        format!(
            "{} {} {:?} {:?} {:?}",
            event.name(),
            event.usize(0),
            event.ty(&[]),
            attributes(event),
            semantics(event.semantics())
        )
    }));
    let mappings = mappings(
        ty.method_impls()
            .map(|mapping| (mapping.body(), mapping.declaration())),
    );
    let interfaces = sorted(ty.interface_impls().map(|implementation| {
        format!(
            "{:?} {:?}",
            implementation.interface(&[]),
            attributes(implementation)
        )
    }));
    format!(
        "{}.{} {:?} {:?} {:?} {interfaces:?}\nlayout: {layout:?}\nfields: {fields:#?}\n\
        methods: {methods:#?}\n\
        properties: {properties:#?}\nevents: {events:#?}\nmappings: {mappings:#?}",
        ty.namespace(),
        ty.name(),
        ty.flags(),
        ty.extends().map(|base| base.ty(&[])),
        attributes(ty)
    )
}
