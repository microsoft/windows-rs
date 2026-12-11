//! Each `input/fixtures/<name>.h` is captured for every target and projected into namespace
//! `Fixture`, with all functions imported from `fixture.dll`. The projection is written to
//! `<name>.rdl` and must round-trip through metadata.

use std::path::Path;
use windows_clang::*;

const TARGETS: [Target; 3] = [Target::X86, Target::X64, Target::Arm64];
const NAMESPACE: &str = "Fixture";

include!(concat!(env!("OUT_DIR"), "/fixture_tests.rs"));

#[test]
fn inline_callback_ownership() {
    use windows_metadata::reader::HasAttributes;
    use windows_metadata::{ParamAttributes, Type};

    helpers::ensure_libclang();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let snapshots = capture(
        &[Input {
            name: "callbacks.h".into(),
            source: format!(
                "{}\nstruct Callbacks_0 {{ int sentinel; }};",
                include_str!("../input/fixtures/inline_callback_contracts.h")
            ),
            arguments: arguments(&root),
            ..Default::default()
        }],
        &TARGETS,
    )
    .unwrap();
    for snapshot in &snapshots {
        let fields = &snapshot
            .observations
            .iter()
            .filter(|value| snapshot.records[value.record.0].name == "Callbacks")
            .find_map(|value| value.definition.as_ref())
            .unwrap()
            .fields;
        // All four declarations share one ABI. Their contracts must not share an owner.
        assert!(
            fields
                .iter()
                .all(|field| field.canonical == fields[0].canonical)
        );
        assert!(
            fields
                .iter()
                .all(|field| field.callback.as_ref().unwrap().len() == 1)
        );
    }
    let resolution = merge(&snapshots).unwrap();
    let output = projection::project(&resolution, NAMESPACE).unwrap();
    let text: String = output
        .partitions
        .values()
        .map(|value| value.rdl.as_str())
        .collect();
    let scratch = root.join("target/test-clang-inline-callbacks");
    std::fs::create_dir_all(&scratch).unwrap();
    let path = scratch.join("contracts.winmd");
    windows_rdl::reader()
        .input(root.join("metadata/metadata.rdl"))
        .input_text(&text)
        .output(&path)
        .write()
        .unwrap();
    let metadata = windows_metadata::reader::Index::read(&path).unwrap();
    let fields = metadata
        .expect(NAMESPACE, "Callbacks")
        .fields()
        .collect::<Vec<_>>();
    let mut names = std::collections::BTreeSet::new();
    for (field, input, output, optional) in [
        (fields[0], true, false, false),
        (fields[1], false, true, false),
        (fields[2], true, false, true),
    ] {
        let Type::ClassName(name) = field.ty() else {
            panic!("annotated inline callback lost its metadata owner");
        };
        assert!(names.insert(name.name.clone()));
        let callback = metadata.expect(&name.namespace, &name.name);
        let method = callback
            .methods()
            .find(|method| method.name() == "Invoke")
            .unwrap();
        let parameters = method.params_by_sequence(1).unwrap();
        let parameter = parameters.params()[0].unwrap();
        assert_eq!(parameter.flags().contains(ParamAttributes::In), input);
        assert_eq!(parameter.flags().contains(ParamAttributes::Out), output);
        assert_eq!(
            parameter.flags().contains(ParamAttributes::Optional),
            optional
        );
        assert_eq!(parameter.has_attribute("ReadOnlyAttribute"), input);
    }
    assert!(matches!(fields[3].ty(), Type::FnPtr(_)));
    assert_eq!(
        names,
        ["Callbacks_1", "Callbacks_2", "Callbacks_3"]
            .map(String::from)
            .into()
    );
    let references = projection::References::new(&metadata);
    let reused = projection::project_with_options(
        &resolution,
        NAMESPACE,
        &projection::Options {
            references: Some(&references),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(reused.partitions.is_empty(), "{reused:?}");

    let renamed = names.iter().fold(text.clone(), |text, name| {
        text.replace(name, &format!("Reference{name}"))
    });
    let swapped = names
        .iter()
        .zip(names.iter().rev())
        .fold(renamed.clone(), |text, (old, new)| {
            text.replace(&format!("Reference{old}"), new)
        });
    for text in [renamed, swapped] {
        windows_rdl::reader()
            .input(root.join("metadata/metadata.rdl"))
            .input_text(&text)
            .output(&path)
            .write()
            .unwrap();
        let metadata = windows_metadata::reader::Index::read(&path).unwrap();
        let references = projection::References::new(&metadata);
        let reused = projection::project_with_options(
            &resolution,
            NAMESPACE,
            &projection::Options {
                references: Some(&references),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(reused.partitions.is_empty(), "{reused:?}");
    }

    // A reference with matching ABI but a different nested contract must not own this declaration.
    windows_rdl::reader()
        .input(root.join("metadata/metadata.rdl"))
        .input_text(&text.replace("#[out]", "#[in]"))
        .output(&path)
        .write()
        .unwrap();
    let metadata = windows_metadata::reader::Index::read(&path).unwrap();
    let references = projection::References::new(&metadata);
    let error = projection::project_with_options(
        &resolution,
        NAMESPACE,
        &projection::Options {
            references: Some(&references),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("declaration differs from metadata"),
        "{error}"
    );
}

#[test]
fn inherited_inline_callback_references() {
    helpers::ensure_libclang();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let snapshots = capture(
        &[Input {
            name: "inherited.h".into(),
            source: "typedef void (*Base)(void (*callback)(_In_ int* value));
                     typedef Base Intermediate;
                     typedef Intermediate Owner;"
                .into(),
            arguments: arguments(&root),
            ..Default::default()
        }],
        &TARGETS,
    )
    .unwrap();
    let scratch = root.join("target/test-clang-inherited-inline-references");
    std::fs::create_dir_all(&scratch).unwrap();
    let path = scratch.join("reference.winmd");
    for (attributes, compatible) in [("#[out]", false), ("#[in] #[read_only]", true)] {
        windows_rdl::reader()
            .input(root.join("metadata/metadata.rdl"))
            .input_text(&format!(
                "#[win32] mod Fixture {{
                    extern \"C\" fn Owner(callback: ReferenceCallback);
                    extern \"C\" fn ReferenceCallback({attributes} renamed: *mut i32);
                }}"
            ))
            .output(&path)
            .write()
            .unwrap();
        let metadata = windows_metadata::reader::Index::read(&path).unwrap();
        let references = projection::References::new(&metadata);
        let result = projection::project_with_options(
            &merge(&snapshots).unwrap(),
            NAMESPACE,
            &projection::Options {
                references: Some(&references),
                ..Default::default()
            },
        );
        if compatible {
            let output = result.unwrap();
            let text: String = output
                .partitions
                .values()
                .map(|value| value.rdl.as_str())
                .collect();
            assert!(text.contains("callback: ReferenceCallback"), "{text}");
            assert!(!text.contains("fn ReferenceCallback("), "{text}");
        } else {
            let error = result.unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("declaration differs from metadata"),
                "{error}"
            );
        }
    }
}

#[test]
fn inline_callback_unrelated_references() {
    helpers::ensure_libclang();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let scratch = root.join("target/test-clang-inline-unrelated");
    std::fs::create_dir_all(&scratch).unwrap();
    let mut unexpected = Vec::new();
    for (namespace, declaration, owner, function, expected) in [
        (
            "Other",
            "struct Owner_0 { value: i32, }",
            "Owner",
            false,
            "Owner_0",
        ),
        (
            "Other",
            "extern \"C\" fn Owner_0(#[in] #[read_only] value: *mut i32);",
            "Owner",
            false,
            "Owner_0",
        ),
        (
            "Fixture",
            "struct Owner_0 { value: i32, }",
            "Owner",
            false,
            "Owner_1",
        ),
        (
            "Fixture",
            "#[arch(X86)] struct Owner_0 { value: i32, }",
            "Owner",
            false,
            "Owner_1",
        ),
        (
            "Fixture",
            "extern \"C\" fn Owner_0(#[in] #[read_only] value: *mut i32);",
            "Owner",
            false,
            "Owner_1",
        ),
        (
            "Fixture",
            "struct Host { struct Child_0 { value: i32, } child: Host::Child_0, }",
            "Host_Child",
            false,
            "Host_Child_1",
        ),
        (
            "Fixture",
            "struct Owner { leading: i32, nested: struct { value: i32, }, }",
            "Owner",
            true,
            "Owner_1",
        ),
    ] {
        let input = Input {
            name: "local.h".into(),
            source: if function {
                format!("extern \"C\" void {owner}(void (*callback)(_In_ int* value));")
            } else {
                format!("struct {owner} {{ void (*callback)(_In_ int* value); }};")
            },
            arguments: arguments(&root),
            ..Default::default()
        };
        let reference_text = format!("#[win32] mod {namespace} {{ {declaration} }}");
        let path = scratch.join("reference.winmd");
        windows_rdl::reader()
            .input(root.join("metadata/metadata.rdl"))
            .input_text(&reference_text)
            .output(&path)
            .write()
            .unwrap();
        let metadata = windows_metadata::reader::Index::read(&path).unwrap();
        let references = projection::References::new(&metadata);
        let imports = projection::Imports::from_iter([(
            owner.into(),
            projection::Import {
                library: "fixture.dll".into(),
                name: None,
            },
        )]);
        let options = projection::Options {
            references: Some(&references),
            imports: Some(&imports),
        };
        let snapshots = capture(std::slice::from_ref(&input), &TARGETS).unwrap();
        let result =
            projection::project_with_options(&merge(&snapshots).unwrap(), NAMESPACE, &options);
        let partial = projection::project_partial_with_options(
            capture_partial(&[input], &TARGETS).unwrap(),
            NAMESPACE,
            &options,
        )
        .unwrap();
        if !partial.omissions.is_empty() {
            unexpected.push(format!(
                "{namespace} {declaration}: partial omissions {:?}",
                partial.omissions
            ));
        }
        let output = match result {
            Ok(output) => output,
            Err(error) => {
                unexpected.push(format!("{namespace} {declaration}: {error}"));
                continue;
            }
        };
        let text: String = output
            .partitions
            .values()
            .map(|value| value.rdl.as_str())
            .collect();
        if output.aliases != 1
            || !text.contains(&format!("fn {expected}("))
            || !text.contains(&format!("callback: {expected}"))
        {
            unexpected.push(format!("{namespace} {declaration}: {text}"));
            continue;
        }
        assert_eq!(partial.output, output);
        // Include reference-only nested types when bindgen validates flattened names.
        let combined = scratch.join("combined.winmd");
        windows_rdl::reader()
            .input(root.join("metadata/metadata.rdl"))
            .input_text(&reference_text)
            .input_text(&text)
            .output(&combined)
            .write()
            .unwrap();
        windows_bindgen::bindgen([
            "--in",
            combined.to_str().unwrap(),
            "--out",
            scratch.join("bindings.rs").to_str().unwrap(),
            "--filter",
            NAMESPACE,
            "--sys",
        ]);
    }
    assert!(
        unexpected.is_empty(),
        "unrelated references claimed callback ownership: {unexpected:#?}"
    );
}

#[test]
fn inline_callback_name_collisions() {
    use windows_metadata::reader::Item;
    use windows_metadata::{ParamAttributes, Type};

    helpers::ensure_libclang();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let mut inputs = ["left.h", "right.h"].map(|name| Input {
        name: name.into(),
        source: format!(
            "{}\n
            struct Shared {{ void (*callback)(INPUT int* value); }};
            extern \"C\" void Shared(void (*callback)(OUTPUT int* value));",
            include_str!("../input/fixtures/inline_callback_names.h")
        ),
        arguments: arguments(&root),
        ..Default::default()
    });
    let imports = projection::Imports::from_iter([(
        "Shared".into(),
        projection::Import {
            library: "fixture.dll".into(),
            name: None,
        },
    )]);
    let project = |inputs: &[Input], targets: &[Target]| {
        let snapshots = capture(inputs, targets).unwrap();
        projection::project_with_imports(&merge(&snapshots).unwrap(), NAMESPACE, &imports).unwrap()
    };
    let output = project(&inputs, &TARGETS);
    inputs.reverse();
    assert_eq!(
        project(&inputs, &[Target::Arm64, Target::X64, Target::X86]),
        output
    );
    let text: String = output
        .partitions
        .values()
        .map(|value| value.rdl.as_str())
        .collect();
    let scratch = root.join("target/test-clang-inline-names");
    std::fs::create_dir_all(&scratch).unwrap();
    let winmd = scratch.join("names.winmd");
    windows_rdl::reader()
        .input(root.join("metadata/metadata.rdl"))
        .input_text(&text)
        .output(&winmd)
        .write()
        .unwrap();
    let metadata = windows_metadata::reader::Index::read(&winmd).unwrap();
    let callback = |owner: &str| {
        let field = metadata
            .expect(NAMESPACE, owner)
            .fields()
            .find(|field| field.name() == "callback")
            .unwrap();
        let Type::ClassName(name) = field.ty() else {
            panic!("missing callback owner")
        };
        name
    };
    // Both target-only reservations apply to the callback on every architecture.
    assert_eq!(metadata.get(NAMESPACE, "Across").count(), 1);
    assert_eq!(callback("Across").name, "Across_2");
    // Anonymous sibling ordinals are 0 and 1, despite native field positions 1 and 3.
    assert_eq!(callback("Container").name, "Container_2");
    assert_eq!(callback("Named_Child").name, "Named_Child_1");
    let shifted: std::collections::BTreeSet<_> = metadata
        .get(NAMESPACE, "Shifted")
        .map(|owner| {
            let nested = metadata.nested(owner).next().unwrap();
            let Type::ClassName(name) = nested.fields().next().unwrap().ty() else {
                panic!()
            };
            name.name
        })
        .collect();
    assert_eq!(shifted, ["Shifted_0_0".to_string()].into());
    let record_callback = callback("Shared");
    let function = metadata
        .get_item(NAMESPACE, "Shared")
        .find_map(|item| {
            if let Item::Fn(function) = item {
                Some(function)
            } else {
                None
            }
        })
        .unwrap();
    let Type::ClassName(function_callback) = &function.signature(&[]).types[0] else {
        panic!()
    };
    assert_ne!(&record_callback, function_callback);
    for (name, output) in [(&record_callback, false), (function_callback, true)] {
        let method = metadata
            .expect(&name.namespace, &name.name)
            .methods()
            .find(|method| method.name() == "Invoke")
            .unwrap();
        assert_eq!(
            method.params_by_sequence(1).unwrap().params()[0]
                .unwrap()
                .flags()
                .contains(ParamAttributes::Out),
            output
        );
    }

    // Bindgen checks collisions after flattening nested metadata names into Rust names.
    let bindings = scratch.join("names.rs");
    windows_bindgen::bindgen([
        "--in",
        winmd.to_str().unwrap(),
        "--out",
        bindings.to_str().unwrap(),
        "--filter",
        NAMESPACE,
        "--sys",
    ]);
    let bindings = std::fs::read_to_string(bindings).unwrap();
    for name in ["Container_0", "Container_1", "Named_Child_0"] {
        assert!(
            bindings.contains(&format!("pub struct {name} {{")),
            "{bindings}"
        );
    }
    for name in ["Container_2", "Container_1_0", "Named_Child_1", "Across_2"] {
        assert!(
            bindings.contains(&format!("pub type {name} =")),
            "{bindings}"
        );
    }
}

#[test]
fn inline_callback_reconciliation_and_pruning() {
    helpers::ensure_libclang();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let input = |name: &str, source: String| Input {
        name: name.into(),
        source,
        arguments: arguments(&root),
        ..Default::default()
    };
    for declaration in [
        "struct Owner { void (*callback)(_In_ int* value, Bad* bad); };",
        "typedef void (*Owner)(void (*callback)(_In_ int* value, Bad* bad));",
        "extern \"C\" void Owner(void (*callback)(_In_ int* value, Bad* bad));",
    ] {
        let left = format!(
            "struct Bad {{ int& value; }}; {declaration}
            extern \"C\" void Omitted(Bad* bad, Owner* owner);"
        );
        // A function's address is not a type. It still has its own independent root.
        let left = if declaration.starts_with("extern") {
            format!("struct Bad {{ int& value; }}; {declaration}")
        } else {
            left
        };
        let right = left.replace("_In_", "_Out_");
        let error = capture_partial(&[input("left.h", left), input("right.h", right)], &TARGETS)
            .unwrap_err();
        assert!(error.to_string().contains("differ"), "{error}");
    }
    let captured = capture_partial(
        &[input(
            "pruned.h",
            "
        struct Bad { int& value; };
        struct Removed { void (*callback)(_In_ Bad* value); };
        struct Kept { void (*callback)(_Out_ int* value); };
        "
            .into(),
        )],
        &TARGETS,
    )
    .unwrap();
    let result = projection::project_partial(captured, NAMESPACE).unwrap();
    let text: String = result
        .output
        .partitions
        .values()
        .map(|value| value.rdl.as_str())
        .collect();
    assert!(text.contains("struct Kept"));
    assert!(text.contains("#[out] value"));
    assert!(!text.contains("Removed"));
    assert!(
        result
            .omissions
            .iter()
            .any(|value| value.contains("Removed")),
        "{result:?}"
    );
}

#[test]
fn inherited_inline_callback_contracts_before_pruning() {
    helpers::ensure_libclang();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let input = |name: &str, alias: &str, direction: &str| Input {
        name: name.into(),
        source: format!(
            "struct Bad {{ int& value; }};
            typedef void (*{alias})(void (*cb)({direction} int*), Bad*);
            typedef {alias} Owner;"
        ),
        arguments: arguments(&root),
        ..Default::default()
    };
    let mut hidden = Vec::new();
    for (direction, conflicting) in [("_In_", false), ("_Out_", true)] {
        let mut inputs = [
            input("left.h", "First", "_In_"),
            input("right.h", "Second", direction),
        ];
        for reversed in [false, true] {
            let result = projection::generate_partial(&inputs, NAMESPACE);
            if conflicting {
                match result {
                    Ok(output) => hidden.push(format!("reversed={reversed}: {output:?}")),
                    Err(error) => {
                        assert!(error.to_string().contains("Owner"), "{error}");
                        assert!(
                            error
                                .to_string()
                                .contains("callback parameter annotations differ"),
                            "{error}"
                        );
                    }
                }
            } else {
                let output = result.unwrap();
                assert!(output.output.partitions.is_empty(), "{output:?}");
                for name in ["Bad", "First", "Second", "Owner"] {
                    assert!(
                        output
                            .omissions
                            .iter()
                            .any(|message| message.contains(name)),
                        "{name}: {output:?}"
                    );
                }
            }
            inputs.reverse();
        }
    }
    assert!(
        hidden.is_empty(),
        "pruning hid inherited callback conflicts: {hidden:#?}"
    );
}

#[test]
fn inline_callback_parameter_names() {
    helpers::ensure_libclang();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let source =
        "struct Counted { void (*read)(_In_reads_(count) const int* data, unsigned count); };";
    let mut inputs = [
        Input {
            name: "left.h".into(),
            source: source.into(),
            arguments: arguments(&root),
            ..Default::default()
        },
        Input {
            name: "right.h".into(),
            source: source.replace("data", "values").replace("count", "length"),
            arguments: arguments(&root),
            ..Default::default()
        },
    ];
    let output = projection::generate(&inputs, NAMESPACE).unwrap();
    inputs.reverse();
    assert_eq!(projection::generate(&inputs, NAMESPACE).unwrap(), output);
    let text: String = output
        .partitions
        .values()
        .map(|value| value.rdl.as_str())
        .collect();
    assert!(text.contains("#[buffer(count)]"), "{text}");
    assert!(text.contains("data: *const i32, count: u32"), "{text}");
}

#[test]
fn supported_nested_parameter_contract_owners() {
    helpers::ensure_libclang();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    for source in [
        "typedef void (*Nested)(void (*callback)(OUT int* value));",
        "typedef void (*Nested)(void (*callback)(int (OUT *value)));",
        "typedef void (*Nested)(void (*callback)(_Out_ int* value));",
        "typedef void (*Nested)(void (*callback)(/* [iid_is][retval][out] */ void** value));",
        "struct Storage { void (*callback)(OUT int* value); };",
        "struct Storage { void (*callback)(/* [out] */ int* value); };",
    ] {
        let output = projection::generate(
            &[Input {
                name: "supported.h".into(),
                source: format!("#define IN\n#define OUT\n#define OPTIONAL\n{source}"),
                arguments: arguments(&root),
                ..Default::default()
            }],
            NAMESPACE,
        )
        .unwrap();
        let text: String = output
            .partitions
            .values()
            .map(|value| value.rdl.as_str())
            .collect();
        assert!(text.contains("#[out]"), "{source}: {text}");
    }
}

#[test]
fn read_only_contracts() {
    helpers::ensure_libclang();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let input = Input {
        name: "read_only.h".into(),
        source: std::fs::read_to_string(test_clang::input_dir().join("fixtures/read_only.h"))
            .unwrap(),
        arguments: arguments(&root),
        ..Default::default()
    };
    let output = projection::generate(&[input], NAMESPACE).unwrap();
    let text: String = output
        .partitions
        .values()
        .map(|part| part.rdl.as_str())
        .collect();
    for name in [
        "ReadOnlyDirect",
        "ReadOnlyAlias",
        "ReadOnlyText",
        "ReadOnlyPointers",
        "ReadOnlyOptional",
        "ReadOnlyVolatile",
    ] {
        let line = text
            .lines()
            .find(|line| line.contains(&format!("fn {name}(")))
            .unwrap();
        assert!(line.contains("#[read_only]"), "{line}");
    }

    for name in [
        "DirectionClassic",
        "DirectionRpc",
        "DirectionMidl",
        "Writable",
        "Conditional",
        "PointerConst",
        "PointeeConst",
        "Scalar",
    ] {
        let line = text
            .lines()
            .find(|line| line.contains(&format!("fn {name}(")))
            .unwrap();
        assert!(!line.contains("#[read_only]"), "{line}");
    }
    assert!(text.contains("type MutableInt = *mut i32;"));
    assert!(text.contains("fn ReadOnlyDirect(#[in] #[read_only] value: *mut i32)"));
    assert!(text.contains("fn PointerConst(value: MutableInt)"));
    assert!(text.contains("fn PointeeConst(value: *const i32)"));
}

#[test]
fn read_only_reference_contracts() {
    helpers::ensure_libclang();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let snapshots = capture(
        &[Input {
            name: "read_only_reference.h".into(),
            source: "extern \"C\" void __stdcall ReadValue(_In_ int* value, _Out_opt_ int* other);"
                .into(),
            arguments: arguments(&root),
            ..Default::default()
        }],
        &[Target::X86, Target::X64, Target::Arm64],
    )
    .unwrap();
    let imports = projection::Imports::from_iter([(
        "ReadValue".into(),
        projection::Import {
            library: "fixture.dll".into(),
            name: None,
        },
    )]);
    let resolution = merge(&snapshots).unwrap();
    let output = projection::project_with_imports(&resolution, NAMESPACE, &imports).unwrap();
    let text: String = output
        .partitions
        .values()
        .map(|part| part.rdl.as_str())
        .collect();
    assert!(text.contains("#[in] #[read_only] value"));
    let scratch = root.join("target/test-clang-read-only-reference");
    std::fs::create_dir_all(&scratch).unwrap();
    let path = scratch.join("reference.winmd");
    for (text, matches) in [
        (text.clone(), true),
        (text.replace("#[read_only] ", ""), false),
        (
            text.replace("#[read_only] ", "")
                .replace("#[out]", "#[read_only] #[out]"),
            false,
        ),
    ] {
        windows_rdl::reader()
            .input(root.join("metadata/metadata.rdl"))
            .input_text(&text)
            .output(&path)
            .write()
            .unwrap();
        let metadata = windows_metadata::reader::Index::read(&path).unwrap();
        let references = projection::References::new(&metadata);
        let options = projection::Options {
            references: Some(&references),
            imports: Some(&imports),
        };
        let result = projection::project_with_options(&resolution, NAMESPACE, &options);
        assert_eq!(result.is_ok(), matches, "{result:?}");
        if matches {
            assert_eq!(result.unwrap().functions, 0);
        }
    }
}

#[test]
fn classic_marker_contracts() {
    helpers::ensure_libclang();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let input = Input {
        name: "classic_markers.h".into(),
        source: std::fs::read_to_string(test_clang::input_dir().join("fixtures/classic_markers.h"))
            .unwrap(),
        arguments: arguments(&root),
        ..Default::default()
    };
    let output = projection::generate(std::slice::from_ref(&input), NAMESPACE).unwrap();
    let text: String = output
        .partitions
        .values()
        .map(|partition| partition.rdl.as_str())
        .collect();
    for expected in [
        "fn ClassicInput(#[in] value: *mut i32)",
        "fn ClassicKernel(#[in] value: *mut i32)",
        "fn ClassicOutput(#[out] value: *mut i32)",
        "fn ClassicInputOutput(#[in] #[opt] #[out] value: *mut i32)",
        "fn ClassicOptional(#[opt] value: *mut i32)",
        "fn ClassicUnspecified(value: *mut i32)",
        "fn ClassicMixed(#[buffer(count)] #[in] #[opt] #[read_only] values: *mut i32, count: u32)",
        "fn ClassicDefault(#[in] #[opt] value: *mut i32)",
        "fn ClassicDefaultExpression(value: *mut i32)",
        "fn ClassicPlainMacro(value: *mut i32)",
        "fn ClassicMacroParameters(#[in] input: *mut i32, #[out] output: *mut i32)",
        "fn ClassicGrouped(#[in] value: *mut i32)",
        "fn ClassicGroupedTwice(#[in] value: *mut i32)",
        "fn ClassicArrayBound(value: *mut i32)",
        "fn ClassicAfterSal(#[in] value: i32)",
        "fn ClassicConditional(flag: i32, #[in] #[incomplete] value: *mut i32)",
        "fn ClassicRedefined(#[in] input: *mut i32, #[opt] #[out] output: *mut i32)",
        "fn ClassicComment(value: *mut i32)",
        "fn ClassicNonempty(value: *const i32)",
    ] {
        assert!(text.contains(expected), "missing {expected}:\n{text}");
    }
    let unnamed = text
        .lines()
        .find(|line| line.contains("fn ClassicGroupedUnnamed("))
        .unwrap();
    assert!(unnamed.contains("#[in]"), "{unnamed}");
    let compatible = Input {
        name: "compatible.h".into(),
        source: input.source.replace("IN _In_reads_", "_In_reads_"),
        arguments: input.arguments.clone(),
        ..Default::default()
    };
    let mut snapshots = capture(std::slice::from_ref(&input), &TARGETS).unwrap();
    snapshots.extend(capture(&[compatible], &TARGETS).unwrap());
    projection::project(&merge(&snapshots).unwrap(), NAMESPACE).unwrap();
    let conflicting = Input {
        name: "conflicting.h".into(),
        source: input.source.replace(
            "(*ClassicInput)(IN int* value)",
            "(*ClassicInput)(OUT int* value)",
        ),
        arguments: input.arguments.clone(),
        ..Default::default()
    };
    assert!(projection::generate(&[input, conflicting], NAMESPACE).is_err());
}

#[test]
fn unsupported_parameter_contract_owners() {
    helpers::ensure_libclang();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    for source in [
        "extern \"C\" void (*GetCallback())(_Out_ int* value);",
        "struct Factory { void (*(*make)(int tag))(_Out_ int* value); };",
        "#define PARAMETER(T) IN T\n typedef void (*Wrapped)(PARAMETER(int* value));",
        "#define PARAMETER(T) T\n typedef void (*Wrapped)(PARAMETER(IN int* value));",
        "#define MARKER IN\n typedef void (*Wrapped)(MARKER int* value);",
        "#define MARKER(T) T\n typedef void (*Wrapped)(MARKER(IN) int* value);",
        "#define PARAMETERS int* first, int* second\n typedef void (*Wrapped)(IN PARAMETERS);",
        "#define PARAMETERS O##UT int* first, int* second\n typedef void (*Wrapped)(PARAMETERS);",
        "#define PARAMETER O##UT int* value\n typedef void (*Wrapped)(PARAMETER);",
    ] {
        let input = Input {
            name: "unsupported.h".into(),
            source: format!("#define IN\n#define OUT\n#define OPTIONAL\n{source}"),
            arguments: arguments(&root),
            ..Default::default()
        };
        let error = capture(&[input], &TARGETS)
            .err()
            .unwrap_or_else(|| panic!("silently accepted unsupported contract: {source}"));
        let error = error.to_string();
        assert!(
            error.contains("attributed callback parameter is unsupported")
                || error.contains("macro-generated parameter annotations are unsupported")
                || error.contains("token-pasted parameter annotations are unsupported")
                || error.contains("parameter annotation ownership is unavailable"),
            "{source}: {error}",
        );
    }
}

/// SDK headers and the SAL transport used by `tool-win32`, so fixtures use the real SAL macros.
fn arguments(root: &Path) -> Vec<String> {
    let win32 = root.join("crates/tools/win32/src");
    let version = helpers::read_str_const(win32.join("main.rs"), "SDK_VERSION");
    let include = helpers::nuget_package("microsoft.windows.sdk.cpp", &version)
        .join("c/Include")
        .join(helpers::marketing_dir(&version));
    let mut arguments = vec![
        "-fms-extensions".into(),
        "-include".into(),
        std::fs::canonicalize(win32.join("sal.h"))
            .unwrap()
            .display()
            .to_string(),
        "-resource-dir".into(),
        helpers::clang_resource_dir(),
    ];
    for directory in ["ucrt", "um", "shared"] {
        arguments.extend([
            "-isystem".into(),
            include.join(directory).display().to_string(),
        ]);
    }
    arguments
}

fn run(name: &str) {
    helpers::ensure_libclang();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let dir = test_clang::input_dir().join("fixtures");
    let file = format!("{name}.h");
    let input = Input {
        source: std::fs::read_to_string(dir.join(&file)).unwrap(),
        name: file,
        arguments: arguments(&root),
        ..Default::default()
    };
    let snapshots = capture(&[input], &TARGETS).unwrap();
    let imports = snapshots
        .iter()
        .flat_map(|snapshot| &snapshot.values)
        .map(|value| {
            (
                value.name.clone(),
                projection::Import {
                    library: "fixture.dll".into(),
                    name: None,
                },
            )
        })
        .collect();
    let output =
        projection::project_with_imports(&merge(&snapshots).unwrap(), NAMESPACE, &imports).unwrap();
    let text: String = output
        .partitions
        .values()
        .map(|part| part.rdl.as_str())
        .collect();

    // Written unconditionally; CI rejects any resulting `git diff`.
    std::fs::write(dir.join(format!("{name}.rdl")), &text).unwrap();

    let metadata = root.join("metadata/metadata.rdl");
    let scratch = Path::new(env!("OUT_DIR"));
    let winmd = scratch.join(format!("{name}.winmd"));
    let rdl = scratch.join(format!("{name}.rdl"));
    windows_rdl::reader()
        .input(&metadata)
        .input_text(&text)
        .output(&winmd)
        .write()
        .unwrap();
    windows_rdl::writer()
        .input(&winmd)
        .filter(NAMESPACE)
        .output(&rdl)
        .write()
        .unwrap();
    assert_eq!(std::fs::read_to_string(&rdl).unwrap(), text, "{name}");
    windows_rdl::reader()
        .input(&metadata)
        .input(&rdl)
        .output(&winmd)
        .write()
        .unwrap();
}
