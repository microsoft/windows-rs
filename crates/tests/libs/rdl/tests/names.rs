use windows_metadata::{HasAttributes, Value, reader::Index};

#[test]
fn generic_keyword_names_preserve_declarations_and_references() {
    use windows_metadata::{Type, TypeName};

    let path = std::path::Path::new(env!("OUT_DIR")).join("generic-keyword-names.winmd");
    let rdl = path.with_extension("rdl");
    windows_rdl::reader()
        .input("input/generic_keyword_names.rdl")
        .output(&path)
        .write()
        .unwrap();
    for _ in 0..2 {
        let index = Index::read(&path).unwrap();
        let generics = [Type::Generic("T".into(), 0), Type::Generic("U".into(), 1)];
        for (name, count) in [("type", 1), ("match", 2)] {
            let definition = index.expect("Test", name);
            assert_eq!(definition.name(), format!("{name}`{count}"));
            let method = definition.methods().last().unwrap();
            assert_eq!(method.signature(&generics).types, generics[..count]);
        }
        let expected = Type::ClassName(TypeName {
            namespace: "Test".into(),
            name: "type`1".into(),
            generics: vec![Type::ClassName(TypeName {
                namespace: "Test".into(),
                name: "match`2".into(),
                generics: vec![Type::I32, Type::String],
            })],
        });
        for namespace in ["Test", "Test.Child"] {
            let method = index.expect(namespace, "Use").methods().next().unwrap();
            assert_eq!(method.signature(&[]).types, std::slice::from_ref(&expected));
        }
        windows_rdl::writer()
            .input(&path)
            .output(&rdl)
            .write()
            .unwrap();
        windows_rdl::reader()
            .input(&rdl)
            .output(&path)
            .write()
            .unwrap();
    }
}

#[test]
fn type_arity_selects_the_correct_category() {
    use windows_metadata::{Type, TypeName};

    let root = std::path::Path::new(env!("OUT_DIR"));
    let reference = root.join("type-arity-reference.winmd");
    let source = "#[win32] mod Test { struct r#Value { data: u32 } }
        #[winrt] mod Test {
            #[guid(auto)] interface Value<T> { fn Get(&self, #[in] value: T); }
        }";
    windows_rdl::reader()
        .input_text(source)
        .output(&reference)
        .write()
        .unwrap();
    for local in [true, false] {
        let path = root.join(format!("type-arity-{local}.winmd"));
        let mut reader = windows_rdl::reader();
        if local {
            reader.input_text(source);
        } else {
            reader.reference(&reference);
        }
        reader
            .input_text(
                "#[win32] mod Test { struct Holder { generic: Value<u32>, plain: Value } }
                #[winrt] mod Test {
                    #[guid(auto)] interface Consumer { fn Get(&self, #[in] value: Value<u32>); }
                }",
            )
            .output(&path)
            .write()
            .unwrap();
        for roundtrip in [false, true] {
            if roundtrip {
                let rdl = path.with_extension("rdl");
                windows_rdl::writer()
                    .input(&path)
                    .reference(&reference)
                    .output(&rdl)
                    .write()
                    .unwrap();
                windows_rdl::reader()
                    .input(&rdl)
                    .reference(&reference)
                    .output(&path)
                    .write()
                    .unwrap();
            }
            let index = Index::read(&path).unwrap();
            assert_eq!(
                index
                    .expect("Test", "Holder")
                    .fields()
                    .map(|field| field.ty())
                    .collect::<Vec<_>>(),
                [
                    Type::ClassName(TypeName {
                        namespace: "Test".into(),
                        name: "Value`1".into(),
                        generics: vec![Type::U32],
                    }),
                    Type::value_named("Test", "Value"),
                ],
                "local={local}, roundtrip={roundtrip}"
            );
        }
    }
}

#[test]
fn class_and_generic_interface_can_share_a_name() {
    let path = std::path::Path::new(env!("OUT_DIR")).join("class-generic-name.winmd");
    windows_rdl::reader()
        .input_text(
            "#[winrt] mod Test {
                class r#Value { Value<i32> }
                #[guid(auto)] interface Value<T> { #[get] Current: T; }
            }",
        )
        .output(&path)
        .write()
        .unwrap();
    for roundtrip in [false, true] {
        if roundtrip {
            let rdl = path.with_extension("rdl");
            windows_rdl::writer()
                .input(&path)
                .output(&rdl)
                .write()
                .unwrap();
            windows_rdl::reader()
                .input(&rdl)
                .output(&path)
                .write()
                .unwrap();
        }
        let index = Index::read(&path).unwrap();
        let class = index
            .get("Test", "Value")
            .find(|ty| ty.name() == "Value")
            .unwrap();
        assert_eq!(
            class.methods().next().unwrap().signature(&[]).return_type,
            windows_metadata::Type::I32
        );
    }
}

#[test]
fn attribute_schema_does_not_capture_application_generics() {
    let path = std::path::Path::new(env!("OUT_DIR")).join("attribute-generic-scope.winmd");
    windows_rdl::reader()
        .input_text(
            "#[win32] mod Test {
                #[repr(i32)] enum r#u32 { Value = 7 }
                attribute TagAttribute { fn(value: r#u32); Named: r#u32, }
                interface I<u32> {
                    #[Tag(Value, Named = Value)]
                    fn M(&self);
                }
            }",
        )
        .output(&path)
        .write()
        .unwrap();
    let index = Index::read(path).unwrap();
    let method = index.expect("Test", "I").methods().next().unwrap();
    let expected = Value::EnumValue(
        windows_metadata::TypeName::named("Test", "u32"),
        Box::new(Value::I32(7)),
    );
    assert_eq!(
        method.attributes().next().unwrap().value(),
        [
            (String::new(), expected.clone()),
            ("Named".into(), expected)
        ]
    );
}

#[test]
fn attribute_schema_and_arguments_use_their_own_files() {
    let path = std::path::Path::new(env!("OUT_DIR")).join("attribute-file-scope.winmd");
    windows_rdl::reader()
        .input_text(
            "use Declaration::*;
            #[win32] mod Declaration {
                #[repr(i32)] enum Choice { Only = 7 }
                struct Target { value: u64 }
            }
            #[win32] mod Schema {
                attribute TagAttribute { fn(value: Choice); Target: Type, }
            }",
        )
        .input_text(
            "#[win32] mod Application {
                struct Target { value: u32 }
                interface I<Choice> {
                    #[Schema::Tag(Only, Target = Target)]
                    fn M(&self);
                }
            }",
        )
        .output(&path)
        .write()
        .unwrap();
    let index = Index::read(path).unwrap();
    let method = index.expect("Application", "I").methods().next().unwrap();
    assert_eq!(
        method.attributes().next().unwrap().value(),
        [
            (
                String::new(),
                Value::EnumValue(
                    windows_metadata::TypeName::named("Declaration", "Choice"),
                    Box::new(Value::I32(7)),
                ),
            ),
            (
                "Target".into(),
                Value::TypeName(windows_metadata::TypeName::named("Application", "Target")),
            ),
        ]
    );
}

#[test]
fn attribute_builtins_are_not_rebound_in_the_declaration_namespace() {
    let path = std::path::Path::new(env!("OUT_DIR")).join("attribute-builtin-name.winmd");
    windows_rdl::reader()
        .input_text(
            "#[win32] mod Definition {
                #[repr(i32)] enum r#u32 { Value = 7 }
                attribute NumberAttribute {
                    fn(value: u32);
                    Named: r#u32,
                }
            }
            #[win32] mod Test {
                #[Definition::Number(1, Named = Value)]
                struct Record { value: u32 }
            }",
        )
        .output(&path)
        .write()
        .unwrap();
    let index = Index::read(path).unwrap();
    let attribute = index.expect("Test", "Record").attributes().next().unwrap();
    assert_eq!(
        attribute.value(),
        [
            (String::new(), Value::U32(1)),
            (
                "Named".into(),
                Value::EnumValue(
                    windows_metadata::TypeName::named("Definition", "u32"),
                    Box::new(Value::I32(7)),
                ),
            ),
        ]
    );
}

#[test]
fn named_types_do_not_roundtrip_as_builtins() {
    use windows_metadata::Type;

    for name in [
        "bool", "i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64", "f32", "f64", "isize",
        "usize", "void", "String", "Object", "Char16", "ptr64",
    ] {
        let path =
            std::path::Path::new(env!("OUT_DIR")).join(format!("named-builtin-{name}.winmd"));
        let rdl = path.with_extension("rdl");
        windows_rdl::reader()
            .input_text(&format!(
                "#[win32] mod Test {{
                    struct r#{name} {{ value: u64 }}
                    struct Holder {{
                        named: r#{name},
                        pointer: *mut r#{name},
                        primitive: u32,
                    }}
                    interface Generic<r#{name}> {{
                        fn Get(&self, value: r#{name}, primitive: u32);
                    }}
                    mod Child {{
                        struct Holder {{ named: super::r#{name} }}
                    }}
                }}"
            ))
            .output(&path)
            .write()
            .unwrap();
        for _ in 0..2 {
            let index = Index::read(&path).unwrap();
            let named = Type::value_named("Test", name);
            assert_eq!(
                index
                    .expect("Test", "Holder")
                    .fields()
                    .map(|field| field.ty())
                    .collect::<Vec<_>>(),
                [
                    named.clone(),
                    Type::PtrMut(Box::new(named.clone()), 1),
                    Type::U32
                ],
                "{name}"
            );
            let generic = Type::Generic(name.into(), 0);
            assert_eq!(
                index
                    .expect("Test", "Generic")
                    .methods()
                    .next()
                    .unwrap()
                    .signature(std::slice::from_ref(&generic))
                    .types,
                [generic, Type::U32],
                "{name}"
            );
            assert_eq!(
                index
                    .expect("Test.Child", "Holder")
                    .fields()
                    .next()
                    .unwrap()
                    .ty(),
                named,
                "{name}"
            );
            windows_rdl::writer()
                .input(&path)
                .output(&rdl)
                .write()
                .unwrap();
            windows_rdl::reader()
                .input(&rdl)
                .output(&path)
                .write()
                .unwrap();
        }
    }
}

#[test]
fn raw_identifiers_resolve_and_roundtrip() {
    let path = std::path::Path::new(env!("OUT_DIR")).join("raw-identities.winmd");
    let rdl = path.with_extension("rdl");
    windows_rdl::reader()
        .input_text(
            r#"
            use r#mod::*;
            #[win32] mod r#mod {
                struct r#type {
                    r#match: u32,
                    struct r#loop { value: u32 }
                }
                union r#union { value: u32 }
                type r#enum = u32;
                attribute r#ValueAttribute { fn(); r#type: u32, }
                interface Generic<r#type> { fn r#fn(&self, value: r#type); }
            }
            #[win32] mod Test {
                #[r#mod::r#Value(r#type = 1)]
                struct Record {
                    value: r#type,
                    nested: r#mod::r#type::r#loop,
                    union_value: r#mod::r#union,
                    alias: r#mod::r#enum,
                }
            }
            "#,
        )
        .output(&path)
        .write()
        .unwrap();
    for _ in 0..2 {
        let index = Index::read(&path).unwrap();
        let fields: Vec<_> = index
            .expect("Test", "Record")
            .fields()
            .map(|field| field.ty())
            .collect();
        assert_eq!(
            fields,
            ["type", "type/loop", "union", "enum"]
                .map(|name| windows_metadata::Type::value_named("mod", name))
        );
        let attribute = index.expect("Test", "Record").attributes().next().unwrap();
        assert_eq!(attribute.value(), [("type".into(), Value::U32(1))]);
        let method = index.expect("mod", "Generic").methods().next().unwrap();
        assert_eq!(method.name(), "fn");
        assert_eq!(
            method
                .signature(&[windows_metadata::Type::Generic("type".into(), 0)])
                .types,
            [windows_metadata::Type::Generic("type".into(), 0)]
        );
        windows_rdl::writer()
            .input(&path)
            .output(&rdl)
            .write()
            .unwrap();
        windows_rdl::reader()
            .input(&rdl)
            .output(&path)
            .write()
            .unwrap();
    }
}

#[test]
fn architecture_masks_do_not_allow_duplicate_attributes_or_classes() {
    let path = std::path::Path::new(env!("OUT_DIR")).join("attribute-class-arches.winmd");
    for (name, declaration) in [
        ("ValueAttribute", "attribute ValueAttribute { fn(); }"),
        ("Value", "class Value {}"),
    ] {
        let error = windows_rdl::reader()
            .input_text(&format!(
                "#[winrt] mod Test {{
                    #[arch(X86)] {declaration}
                    #[arch(X64)] {declaration}
                }}"
            ))
            .output(&path)
            .write()
            .unwrap_err();
        assert_eq!(error.message, format!("duplicate declaration `{name}`"));
    }
}

#[test]
fn raw_architecture_declarations() {
    for (name, schema, value) in [
        ("integer", "", "i32"),
        (
            "enum",
            "#[repr(i32)] enum Architecture { X86 = 1, X64 = 2, Arm64 = 4 }",
            "Architecture",
        ),
    ] {
        let schema = format!(
            "#[win32] mod Windows {{ mod Win32 {{ mod Metadata {{
                {schema}
                attribute SupportedArchitectureAttribute {{ fn(value: {value}); }}
            }} }} }}"
        );
        for (second, valid) in [(2, true), (3, false), (0, false)] {
            let path = std::path::Path::new(env!("OUT_DIR"))
                .join(format!("raw-arch-{name}-{second}.winmd"));
            let result = windows_rdl::reader()
                .input_text(&schema)
                .input_text(&format!(
                    "#[win32] mod Test {{
                        #[Windows::Win32::Metadata::SupportedArchitecture(1)]
                        struct Value {{ field: u32 }}
                        #[Windows::Win32::Metadata::SupportedArchitecture({second})]
                        struct Value {{ field: u64 }}
                    }}"
                ))
                .output(&path)
                .write();
            if valid {
                result.unwrap();
                let index = Index::read(&path).unwrap();
                assert_eq!(
                    index
                        .get("Test", "Value")
                        .map(|ty| ty.arches())
                        .collect::<Vec<_>>(),
                    [1, 2]
                );
            } else {
                assert_eq!(result.unwrap_err().message, "duplicate declaration `Value`");
            }
        }
    }
}

#[test]
fn generic_arity_is_part_of_type_identity() {
    let path = std::path::Path::new(env!("OUT_DIR")).join("generic-type-names.winmd");
    windows_rdl::reader()
        .input_text(
            "#[win32] mod Test {
                interface Value { fn Get(&self); }
                interface Value<T> { fn Get(&self, value: T); }
                interface Value<T, U> { fn Get(&self, first: T, second: U); }
            }",
        )
        .output(&path)
        .write()
        .unwrap();
    let index = Index::read(path).unwrap();
    assert_eq!(
        index.types().map(|ty| ty.name()).collect::<Vec<_>>(),
        ["Value", "Value`1", "Value`2"]
    );
}

#[test]
fn duplicate_native_names() {
    let path = std::path::Path::new(env!("OUT_DIR")).join("duplicate-native-names.winmd");
    let rdl = path.with_extension("rdl");
    windows_rdl::reader()
        .input("input/duplicate_arch_names.rdl")
        .output(&path)
        .write()
        .unwrap();
    for _ in 0..2 {
        let index = Index::read(&path).unwrap();
        assert_eq!(index.get("Test", "Value").count(), 2);
        assert_eq!(index.get_item("Test", "VALUE").count(), 2);
        assert_eq!(index.get_item("Test", "Method").count(), 2);
        let methods: Vec<_> = index
            .expect("Test", "ITest")
            .methods()
            .map(|method| method.name())
            .collect();
        assert_eq!(methods, ["Method", "Method"]);
        windows_rdl::writer()
            .input(&path)
            .output(&rdl)
            .write()
            .unwrap();
        windows_rdl::reader()
            .input(&rdl)
            .output(&path)
            .write()
            .unwrap();
    }
}

#[test]
fn module_name_includes_output_extension() {
    let path = std::path::Path::new(env!("OUT_DIR")).join("XamlApp.Test.winmd");
    windows_rdl::reader()
        .input_text("#[winrt] mod XamlApp { mod Test { struct Value { value: i32, } } }")
        .output(&path)
        .write()
        .unwrap();

    let file = windows_metadata::reader::File::read(&path).unwrap();
    assert_eq!(file.assembly_name(), Some("XamlApp.Test"));
    assert_eq!(file.module_name(), Some("XamlApp.Test.winmd"));
}

#[test]
fn enum_member_names_roundtrip_without_collisions() {
    let dir = std::path::Path::new(env!("OUT_DIR"));
    let names = ["Self", "Self_", "self", "self_", "_", "unused", "type"];
    for mode in ["winrt", "win32"] {
        let path = dir.join(format!("enum-names-{mode}.winmd"));
        let rdl = path.with_extension("rdl");
        let source = format!(
            r#"
#[{mode}]
mod Test {{
    #[repr(i32)]
    enum Names {{
        Self = 1,
        Self_ = 2,
        self = 3,
        self_ = 4,
        _ = 5,
        unused = 6,
        r#type = 7,
    }}
    attribute ChoiceAttribute {{ fn(value: Names); }}
    #[Choice(Self)]
    struct First {{ value: i32, }}
    #[Choice(Self_)]
    struct Second {{ value: i32, }}
    #[Choice(5)]
    struct Underscore {{ value: i32, }}
    #[Choice(r#type)]
    struct Keyword {{ value: i32, }}
    #[flags]
    #[repr(u32)]
    enum Bits {{ Self = 1, r#type = 2, _ = 4, }}
    attribute MaskAttribute {{ fn(value: Bits); }}
    #[Mask(Self | r#type)]
    struct Combined {{ value: i32, }}
    #[Mask(5)]
    struct Numeric {{ value: i32, }}
}}
"#
        );
        windows_rdl::reader()
            .input_text(&source)
            .output(&path)
            .write()
            .unwrap();
        for _ in 0..2 {
            let index = Index::read(&path).unwrap();
            let fields: Vec<_> = index
                .expect("Test", "Names")
                .fields()
                .filter_map(|field| {
                    field
                        .constant()
                        .map(|constant| (field.name(), constant.value()))
                })
                .collect();
            let expected: Vec<_> = names
                .iter()
                .enumerate()
                .map(|(i, name)| (*name, Value::I32(i as i32 + 1)))
                .collect();
            assert_eq!(fields, expected);
            for (name, attribute, value) in [
                ("First", "ChoiceAttribute", 1),
                ("Second", "ChoiceAttribute", 2),
                ("Underscore", "ChoiceAttribute", 5),
                ("Keyword", "ChoiceAttribute", 7),
                ("Combined", "MaskAttribute", 3),
                ("Numeric", "MaskAttribute", 5),
            ] {
                let attribute = index
                    .expect("Test", name)
                    .find_attribute(attribute)
                    .unwrap();
                let Value::EnumValue(_, actual) = &attribute.value()[0].1 else {
                    panic!("expected enum value");
                };
                assert_eq!(**actual, Value::I32(value));
            }
            windows_rdl::writer()
                .input(&path)
                .output(&rdl)
                .write()
                .unwrap();
            windows_rdl::reader()
                .input(&rdl)
                .output(&path)
                .write()
                .unwrap();
        }
    }
}

#[test]
fn function_names_do_not_require_attribute_encoding() {
    let path = std::path::Path::new(env!("OUT_DIR")).join("function-names.rdl");
    std::fs::write(
        &path,
        r#"
        #[win32] mod Test {
            #[Unknown] #[library("test.dll")] extern fn Function(value: MissingType);
            extern fn Callback();
            struct Record { value: i32, }
            mod Other { #[library("test.dll")] extern fn Nested(); }
        }
        "#,
    )
    .unwrap();
    assert_eq!(
        windows_rdl::function_names(&path, "Test").unwrap(),
        ["Function"]
    );
    assert_eq!(
        windows_rdl::function_names(&path, "Test.Other").unwrap(),
        ["Nested"]
    );
    std::fs::remove_file(path).unwrap();
}

#[test]
fn enum_members_are_separate_from_items() {
    let path = std::path::Path::new(env!("OUT_DIR")).join("names.rdl");
    std::fs::write(
        &path,
        r#"
        #[win32]
        mod Test {
            #[arch(X86)]
            #[repr(i32)]
            enum Plain { VALUE = 1, FIRST = 0 }
            #[arch(X64 | Arm64)]
            #[repr(i32)]
            enum Plain { VALUE = 1, SECOND = 2 }
            #[scoped]
            #[repr(i32)]
            enum Scoped { VALUE = 2, r#type = 3 }
            const IGNORED: u32 = 5;
            mod Other {
                #[repr(i32)]
                enum Different { OUTSIDE = 4 }
            }
        }
    "#,
    )
    .unwrap();
    assert_eq!(
        windows_rdl::item_names(&path, "Test").unwrap(),
        ["Plain", "Scoped", "IGNORED"]
    );
    assert_eq!(
        windows_rdl::enum_member_names(&path, "Test").unwrap(),
        ["FIRST", "SECOND", "VALUE", "type"]
    );
    assert_eq!(
        windows_rdl::enum_member_names(&path, "Test.Other").unwrap(),
        ["OUTSIDE"]
    );
    assert!(
        windows_rdl::enum_member_names(&path, "Absent")
            .unwrap()
            .is_empty()
    );
    std::fs::write(&path, "#[win32] mod Test { enum Broken {").unwrap();
    assert!(windows_rdl::enum_member_names(&path, "Test").is_err());
    std::fs::remove_file(&path).unwrap();
    assert!(windows_rdl::enum_member_names(&path, "Test").is_err());
}

#[test]
fn partition_map_prefers_earlier_files() {
    let dir = std::path::Path::new(env!("OUT_DIR")).join("partition_map");
    std::fs::create_dir_all(&dir).unwrap();
    let first = dir.join("first.rdl");
    let second = dir.join("second.rdl");
    std::fs::write(
        &first,
        "#[win32] mod Test { struct Shared { a: u8 } extern fn Call(); }",
    )
    .unwrap();
    std::fs::write(
        &second,
        "#[win32] mod Test { struct Shared { a: u8 } const VALUE: u32 = 1; }",
    )
    .unwrap();

    let map = windows_rdl::partition_map(&[first, second], "Test").unwrap();
    let mut map: Vec<_> = map.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    map.sort();
    assert_eq!(
        map,
        [("Call", "first"), ("Shared", "first"), ("VALUE", "second")]
    );
}
