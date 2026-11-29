//! Each `input/fixtures/<name>.h` is captured for every target and projected into namespace
//! `Fixture`, with all functions imported from `fixture.dll`. The projection is written to
//! `<name>.rdl` and must round-trip through metadata.

use std::path::Path;
use windows_clang::*;

const TARGETS: [Target; 3] = [Target::X86, Target::X64, Target::Arm64];
const NAMESPACE: &str = "Fixture";

include!(concat!(env!("OUT_DIR"), "/fixture_tests.rs"));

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
        "typedef void (*Nested)(void (*callback)(OUT int* value));",
        "typedef void (*Nested)(void (*callback)(int (OUT *value)));",
        "typedef void (*Nested)(void (*callback)(_Out_ int* value));",
        "typedef void (*Nested)(void (*callback)(/* [iid_is][retval][out] */ void** value));",
        "struct Storage { void (*callback)(OUT int* value); };",
        "struct Storage { void (*callback)(/* [out] */ int* value); };",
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
