use windows_metadata::reader::{Index, MemberRefParent, MethodDef, MethodDefOrRef, TypeDef};
use windows_metadata::*;

fn read(name: &str, rdl: &str) -> Index {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.winmd"));
    windows_rdl::reader()
        .reference_default()
        .input_text(rdl)
        .output(&path)
        .write()
        .unwrap();
    Index::read(&path).unwrap()
}

fn method<'a>(class: TypeDef<'a>, name: &str) -> MethodDef<'a> {
    class
        .methods()
        .find(|method| method.name() == name)
        .unwrap()
}

fn access(method: MethodDef) -> MethodAttributes {
    method.flags() & MethodAttributes(0x7)
}

#[test]
fn property_versions() {
    let source = include_str!("../native/property_versions/api.rdl");
    for (name, source, versions) in [
        ("class", source.to_string(), [131072, 131072, 327680]),
        (
            "interface",
            source.replace("#[Version(131072)]", ""),
            [65536, 196608, 327680],
        ),
    ] {
        let index = read(&format!("property_versions_{name}"), &source);
        let properties: Vec<_> = index.expect("Test", "Widget").properties().collect();
        assert_eq!(properties.len(), 3);
        for (property_name, version) in ["First", "Later", "Static"].into_iter().zip(versions) {
            let property = properties
                .iter()
                .find(|property| property.name() == property_name)
                .unwrap();
            assert_eq!(
                property.find_attribute("VersionAttribute").unwrap().value(),
                [(String::new(), Value::U32(version))],
                "{name}: {}",
                property.name()
            );
        }
        let properties: Vec<_> = index
            .expect("Test", "ContractWidget")
            .properties()
            .collect();
        assert_eq!(properties.len(), 2);
        for property in properties {
            let version = match property.name() {
                "Instance" => 65536,
                "Static" => 131072,
                _ => panic!(),
            };
            assert_eq!(
                property
                    .find_attribute("ContractVersionAttribute")
                    .unwrap()
                    .value(),
                [
                    (
                        String::new(),
                        Value::TypeName(TypeName::named("Test", "TestContract"))
                    ),
                    (String::new(), Value::U32(version))
                ]
            );
            assert!(!property.has_attribute("VersionAttribute"));
        }
    }
}

const CONSTRUCTOR: MethodAttributes = MethodAttributes(
    MethodAttributes::HideBySig.0
        | MethodAttributes::SpecialName.0
        | MethodAttributes::RTSpecialName.0,
);

// XAML requires a public default constructor and class-level properties (#5142).
#[test]
fn activatable_class() {
    let index = read(
        "class_members_activatable",
        r#"
use Windows::Foundation::Metadata::*;
#[winrt]
mod Test {
    #[Activatable(1)]
    class Widget {
        IWidget,
    }
    #[guid(auto)]
    #[ExclusiveTo(Widget)]
    interface IWidget {
        Name: String;
    }
}
"#,
    );
    let class = index.expect("Test", "Widget");
    let names: Vec<_> = class.methods().map(|method| method.name()).collect();
    assert_eq!(names, [".ctor", "get_Name", "put_Name"]);

    let constructor = method(class, ".ctor");
    assert_eq!(constructor.flags(), MethodAttributes::Public | CONSTRUCTOR);
    assert_eq!(
        constructor.signature(&[]),
        Signature {
            flags: MethodCallAttributes::HASTHIS,
            ..Default::default()
        }
    );

    for method in class.methods() {
        assert_eq!(method.impl_flags(), MethodImplAttributes::Runtime);
        assert!(!method.flags().contains(MethodAttributes::Abstract));
    }
    for name in ["get_Name", "put_Name"] {
        let flags = method(class, name).flags();
        assert_eq!(flags & MethodAttributes::Public, MethodAttributes::Public);
        assert!(flags.contains(MethodAttributes::Virtual | MethodAttributes::Final));
    }

    let property = class.properties().next().unwrap();
    assert_eq!(class.properties().len(), 1);
    assert_eq!(property.name(), "Name");
    assert_eq!(property.ty(&[]), Type::String);
    assert_eq!(property.getter().unwrap().name(), "get_Name");
    assert_eq!(property.setter().unwrap().name(), "put_Name");

    assert_eq!(class.method_impls().len(), 2);
    for mapping in class.method_impls() {
        let MethodDefOrRef::MethodDef(body) = mapping.body() else {
            panic!();
        };
        let MethodDefOrRef::MemberRef(declaration) = mapping.declaration() else {
            panic!();
        };
        assert_eq!(body.name(), declaration.name());
        assert_eq!(body.signature(&[]), declaration.signature(&[]));
        assert_eq!(declaration.parent().name(), "IWidget");
    }
}

#[test]
fn factory_constructors() {
    let index = read(
        "class_members_factory",
        r#"
use Windows::Foundation::Metadata::*;
#[winrt]
mod Test {
    #[Activatable(1)]
    #[Activatable(IWidgetFactory, 1)]
    class Widget {
        IWidget,
    }
    #[guid(auto)]
    interface IWidget {}
    #[guid(auto)]
    interface IWidgetFactory {
        fn WithName(&self, #[in] name: String) -> Widget;
    }
}
"#,
    );
    let class = index.expect("Test", "Widget");
    let signatures: Vec<_> = class
        .methods()
        .map(|method| (method.name(), method.signature(&[]).types))
        .collect();
    assert_eq!(
        signatures,
        [(".ctor", vec![]), (".ctor", vec![Type::String])]
    );
    let constructor = class.methods().nth(1).unwrap();
    assert_eq!(constructor.flags(), MethodAttributes::Public | CONSTRUCTOR);
    assert_eq!(constructor.signature(&[]).return_type, Type::Void);
    let params: Vec<_> = constructor
        .params()
        .map(|param| param.name().to_string())
        .collect();
    assert_eq!(params, ["name"]);
    assert_eq!(class.method_impls().len(), 0);
}

#[test]
fn composable_class() {
    let index = read(
        "class_members_composable",
        r#"
use Windows::Foundation::Metadata::*;
#[winrt]
mod Test {
    #[unsealed]
    #[Composable(IBaseFactory, Protected, 1)]
    #[Static(IBaseStatics, 1)]
    class Base {
        IBase,
        #[Overridable]
        IBaseOverrides,
        #[Protected]
        IBaseProtected,
    }
    #[guid(auto)]
    interface IBase {
        #[get]
        Value: i32;
        fn Describe(&self) -> String;
    }
    #[guid(auto)]
    interface IBaseOverrides {
        fn Name(&self) -> String;
    }
    #[guid(auto)]
    interface IBaseProtected {
        fn Doubled(&self) -> i32;
    }
    #[guid(auto)]
    interface IBaseFactory {
        fn CreateInstance(&self, #[in] outer: Object, #[out] inner: &mut Object) -> Base;
        fn WithValue(&self, #[in] value: i32, #[in] outer: Object, #[out] inner: &mut Object) -> Base;
    }
    #[guid(auto)]
    interface IBaseStatics {
        #[get]
        Instances: i32;
    }
}
"#,
    );
    let class = index.expect("Test", "Base");

    let constructors: Vec<_> = class
        .methods()
        .filter(|method| method.name() == ".ctor")
        .collect();
    assert_eq!(constructors.len(), 2);
    for (constructor, types) in constructors.into_iter().zip([vec![], vec![Type::I32]]) {
        assert_eq!(constructor.flags(), MethodAttributes::Family | CONSTRUCTOR);
        let signature = constructor.signature(&[]);
        assert_eq!(signature.types, types);
        assert_eq!(signature.return_type, Type::Void);
        assert_eq!(constructor.params().count(), types.len());
    }

    for (name, access_flags, overridable) in [
        ("Describe", MethodAttributes::Public, false),
        ("Name", MethodAttributes::Family, true),
        ("Doubled", MethodAttributes::Family, false),
    ] {
        let method = method(class, name);
        assert_eq!(access(method), access_flags, "{name}");
        assert_eq!(
            method.flags().contains(MethodAttributes::Final),
            !overridable,
            "{name}"
        );
    }

    let statics = method(class, "get_Instances");
    assert!(statics.flags().contains(MethodAttributes::Static));
    assert!(!statics.flags().contains(MethodAttributes::Virtual));
    assert!(
        !statics
            .signature(&[])
            .flags
            .contains(MethodCallAttributes::HASTHIS)
    );

    let properties: Vec<_> = class
        .properties()
        .map(|property| (property.name(), property.signature(&[]).flags))
        .collect();
    assert_eq!(
        properties,
        [
            ("Instances", MethodCallAttributes(0x08)),
            ("Value", MethodCallAttributes(0x28)),
        ]
    );

    // Only instance members implement interface methods.
    assert_eq!(class.method_impls().len(), 4);
}

#[test]
fn generic_interface() {
    let index = read(
        "class_members_generic",
        r#"
#[winrt]
mod Test {
    class Box {
        Windows::Foundation::IReference<i32>,
    }
}
"#,
    );
    let class = index.expect("Test", "Box");
    assert_eq!(class.properties().next().unwrap().ty(&[]), Type::I32);
    assert_eq!(
        method(class, "get_Value").signature(&[]).return_type,
        Type::I32
    );

    let MethodDefOrRef::MemberRef(declaration) = class.method_impls().next().unwrap().declaration()
    else {
        panic!();
    };
    let MemberRefParent::TypeSpec(parent) = declaration.parent() else {
        panic!();
    };
    let Type::ClassName(parent) = parent.ty(&[]) else {
        panic!();
    };
    assert_eq!(parent.generics, [Type::I32]);
    assert_eq!(declaration.signature(&[Type::I32]).return_type, Type::I32);
}

// Interface versions can contribute different accessors to the same class property.
#[test]
fn split_property() {
    let index = read(
        "class_members_split_property",
        r#"
use Windows::Foundation::Metadata::*;
#[winrt]
mod Test {
    class Control { IGet, ISet }
    #[Static(IGet, 1)]
    #[Static(ISet, 1)]
    class Statics {}
    #[guid(auto)]
    interface IGet {
        #[get]
        Value: String;
    }
    #[guid(auto)]
    interface ISet {
        #[set]
        Value: String;
    }
}
"#,
    );
    for name in ["Control", "Statics"] {
        let class = index.expect("Test", name);
        assert_eq!(class.properties().len(), 1);
        let property = class.properties().next().unwrap();
        assert_eq!(property.getter().unwrap().name(), "get_Value");
        assert_eq!(property.setter().unwrap().name(), "put_Value");
    }
}

#[test]
fn experimental_interface() {
    let index = read(
        "class_members_experimental",
        r#"
use Windows::Foundation::Metadata::*;
#[winrt]
mod Test {
    class Control { IControl, IPreview }
    #[guid(auto)]
    interface IControl {
        fn Stable(&self);
    }

    #[guid(auto)]
    #[Experimental]
    interface IPreview {
        fn Preview(&self);
        #[Experimental]
        fn Explicit(&self);
    }
}
"#,
    );
    let class = index.expect("Test", "Control");
    for (name, expected) in [("Stable", 0), ("Preview", 1), ("Explicit", 1)] {
        let count = method(class, name)
            .attributes()
            .filter(|attribute| attribute.name() == "ExperimentalAttribute")
            .count();
        assert_eq!(count, expected, "{name}");
    }
}

#[test]
fn ambiguous_interface_members() {
    for (name, source) in [
        ("collisions", include_str!("../native/collisions/api.rdl")),
        (
            "event_collision",
            include_str!("../native/event_collision/api.rdl"),
        ),
    ] {
        let index = read(&format!("class_members_{name}"), source);
        let class = index.expect("Test", "Widget");
        for method in class.methods() {
            if method.name() == "Unique" {
                assert_eq!(access(method), MethodAttributes::Public);
                assert!(method.has_attribute("DeprecatedAttribute"));
                continue;
            }
            assert!(method.name().starts_with("Test.IA.") || method.name().starts_with("Test.IB."));
            assert_eq!(method.flags().0 & 7, MethodAttributes::Private.0);
        }
        assert_eq!(class.method_impls().len(), class.methods().len());
        for mapping in class.method_impls() {
            let MethodDefOrRef::MethodDef(body) = mapping.body() else {
                panic!()
            };
            let MethodDefOrRef::MemberRef(declaration) = mapping.declaration() else {
                panic!()
            };
            if body.name() != "Unique" {
                assert_eq!(
                    body.name(),
                    format!(
                        "Test.{}.{}",
                        declaration.parent().name(),
                        declaration.name()
                    )
                );
            }
            assert_eq!(body.signature(&[]), declaration.signature(&[]));
        }
        for property in class.properties() {
            let (owner, _) = property.name().rsplit_once('.').unwrap();
            for semantics in property.semantics() {
                assert!(semantics.method().name().starts_with(&format!("{owner}.")));
            }
        }
        for event in class.events() {
            let (owner, _) = event.name().rsplit_once('.').unwrap();
            for semantics in event.semantics() {
                assert!(semantics.method().name().starts_with(&format!("{owner}.")));
            }
        }
    }
}

#[test]
fn closed_generic_collisions() {
    let index = read(
        "class_members_closed_generics",
        include_str!("../native/generic_collisions/api.rdl"),
    );
    let class = index.expect("Test", "Map");
    for argument in ["String", "Object"] {
        let name = format!("Windows.Foundation.Collections.IKeyValuePair`2<Int32,{argument}>");
        assert_eq!(
            method(class, &format!("{name}.get_Key")).flags().0 & 7,
            MethodAttributes::Private.0
        );
        assert!(
            class
                .properties()
                .any(|property| property.name() == format!("{name}.Key"))
        );
    }

    // Keep the reviewed IVector reproduction, independently of its required IIterable interfaces.
    let index = read(
        "class_members_vector_collisions",
        r#"
#[winrt]
mod Test {
    class Widget {
        Windows::Foundation::Collections::IVector<i32>,
        Windows::Foundation::Collections::IVector<String>,
    }
}
"#,
    );
    let class = index.expect("Test", "Widget");
    for argument in ["Int32", "String"] {
        let name = format!("Windows.Foundation.Collections.IVector`1<{argument}>");
        for member in ["get_Size", "Clear"] {
            assert_eq!(
                method(class, &format!("{name}.{member}")).flags().0 & 7,
                MethodAttributes::Private.0
            );
        }
        assert!(
            class
                .properties()
                .any(|property| property.name() == format!("{name}.Size"))
        );
    }
    assert_eq!(class.method_impls().len(), class.methods().len());
}

#[test]
fn factory_input_arrays() {
    for (name, source) in [
        (
            "activation_arrays",
            include_str!("../native/activation/api.rdl"),
        ),
        (
            "composition_arrays",
            include_str!("../native/composition/api.rdl"),
        ),
    ] {
        let index = read(name, source);
        let class = index.expect("Test", "Widget");
        let constructor = class
            .methods()
            .find(|method| {
                method.name() == ".ctor"
                    && method.signature(&[]).types == [Type::I32, Type::Array(Box::new(Type::I32))]
            })
            .unwrap();
        let params: Vec<_> = constructor.params().collect();
        assert_eq!(params.len(), 2);
        assert!(
            params
                .iter()
                .all(|param| param.flags() == ParamAttributes::In)
        );
    }
}

#[test]
fn constructor_overload_annotations() {
    let index = read(
        "class_members_constructor_overloads",
        include_str!("../native/activation/api.rdl"),
    );
    let factory = index.expect("Test", "IFactory");
    let mut methods = factory.methods();
    let with_name = methods.next().unwrap();
    assert_eq!(with_name.name(), "Create");
    assert!(with_name.has_attribute("DefaultOverloadAttribute"));
    assert!(with_name.has_attribute("OverloadAttribute"));
    let with_pass = methods.next().unwrap();
    assert_eq!(with_pass.name(), "Create");
    assert!(with_pass.has_attribute("OverloadAttribute"));
    for constructor in index
        .expect("Test", "Widget")
        .methods()
        .filter(|method| method.name() == ".ctor")
    {
        assert!(!constructor.has_attribute("DefaultOverloadAttribute"));
        assert!(!constructor.has_attribute("OverloadAttribute"));
    }

    let source = include_str!("../native/invalid_composition_overload/api.rdl")
        .replace("#[Overload(\"Create\")]", "#[DefaultOverload]");
    let error = windows_rdl::reader()
        .reference_default()
        .input_text(&source)
        .output(std::path::Path::new(env!("OUT_DIR")).join("composition_default_overload.winmd"))
        .write()
        .unwrap_err();
    assert!(
        error.message.contains("cannot have overload attributes"),
        "{error}"
    );
}

#[test]
fn class_overloads() {
    let index = read(
        "class_members_overloads",
        include_str!("../native/overloads/api.rdl"),
    );
    let class = index.expect("Overloads", "Widget");
    for (name, count) in [
        (".ctor", 1),
        ("Sum", 4),
        ("Format", 2),
        ("Pick", 2),
        ("Count", 3),
        ("StaticFormat", 2),
    ] {
        let methods: Vec<_> = class
            .methods()
            .filter(|method| method.name() == name)
            .collect();
        assert_eq!(methods.len(), count, "{name}");
        for method in methods {
            assert_eq!(access(method), MethodAttributes::Public, "{name}");
            assert_eq!(
                method.flags().contains(MethodAttributes::Static),
                matches!(name, "Count" | "StaticFormat"),
            );
        }
    }
    assert_eq!(class.method_impls().len(), 8);
    for mapping in class.method_impls() {
        let MethodDefOrRef::MethodDef(body) = mapping.body() else {
            panic!();
        };
        let MethodDefOrRef::MemberRef(declaration) = mapping.declaration() else {
            panic!();
        };
        assert_eq!(body.name(), declaration.name());
        assert_eq!(body.signature(&[]), declaration.signature(&[]));
        assert!(body.has_attribute("OverloadAttribute"));
    }
    assert_eq!(
        class
            .methods()
            .filter(|method| method.has_attribute("DefaultOverloadAttribute"))
            .count(),
        3
    );
}

#[test]
fn overload_ambiguities() {
    for (name, source, public, private) in [
        (
            "ambiguity",
            include_str!("../native/overload_ambiguity/api.rdl"),
            vec!["IdenticalDefault", "IdenticalDefault", "SameArity"],
            vec![
                "Test.IA.Identical",
                "Test.IA.SameArity",
                "Test.IB.Identical",
                "Test.IB.SameArity",
            ],
        ),
        (
            "mixed",
            include_str!("../native/overload_mixed/api.rdl"),
            vec!["Fill", "Fill", "Mixed", "Mixed", "Plain", "Plain"],
            vec!["Test.IA.Output", "Test.IB.Output"],
        ),
    ] {
        let index = read(&format!("class_members_overload_{name}"), source);
        let class = index.expect("Test", "Widget");
        for (accessibility, expected) in [
            (MethodAttributes::Public, public),
            (MethodAttributes::Private, private),
        ] {
            let mut actual: Vec<_> = class
                .methods()
                .filter(|method| access(*method) == accessibility)
                .map(|method| method.name())
                .collect();
            actual.sort();
            assert_eq!(actual, expected, "{name}");
        }
        assert_eq!(class.methods().len(), class.method_impls().len());
    }
}

#[test]
fn versioned_static_overloads() {
    let source = include_str!("../native/static_mixed_overloads/api.rdl");
    let reordered = source.replace(
        "#[Static(IA, 65536)]\n    #[Static(IB, 131072)]",
        "#[Static(IB, 131072)]\n    #[Static(IA, 65536)]",
    );
    assert_ne!(source, reordered);
    for (name, source) in [("ordered", source), ("reordered", reordered.as_str())] {
        let index = read(&format!("class_static_versions_{name}"), source);
        let class = index.expect("Test", "Widget");
        assert_eq!(class.methods().len(), 4);
        for method in class.methods() {
            assert_eq!(access(method), MethodAttributes::Public);
            assert!(method.flags().contains(MethodAttributes::Static));
            assert_eq!(
                method.has_attribute("OverloadAttribute"),
                !method.signature(&[]).types.is_empty()
            );
        }
    }

    let index = read(
        "class_static_contract_versions",
        include_str!("../native/static_contract_overloads/api.rdl"),
    );
    let class = index.expect("Test", "Widget");
    assert_eq!(class.methods().len(), 6);
    for method in class.methods() {
        let version = if method.name() == "Ping"
            || (method.name() == "ShowShareUI" && method.signature(&[]).types.is_empty())
        {
            65536
        } else {
            131072
        };
        let attribute = method.find_attribute("ContractVersionAttribute").unwrap();
        assert_eq!(
            attribute.value()[0].1,
            Value::TypeName(TypeName {
                namespace: "Test".to_string(),
                name: "TestContract".to_string(),
                generics: vec![],
            }),
        );
        assert_eq!(
            attribute.value()[1].1,
            Value::U32(version),
            "{}",
            method.name()
        );
    }
}

#[test]
fn invalid_class_sources() {
    for (name, source, expected) in [
        (
            "activation",
            include_str!("../native/invalid_activation/api.rdl"),
            "must return the runtime class",
        ),
        (
            "composition",
            include_str!("../native/invalid_composition/api.rdl"),
            "requires an input Object and an output Object reference",
        ),
        (
            "composition_direction",
            include_str!("../native/invalid_composition_direction/api.rdl"),
            "requires an input Object and an output Object reference",
        ),
        (
            "statics",
            include_str!("../native/invalid_statics/api.rdl"),
            "static class member `Close` conflicts with another member",
        ),
        (
            "static_instance",
            include_str!("../native/invalid_static_instance/api.rdl"),
            "static class member `Close` conflicts with another member",
        ),
        (
            "static_mixed",
            include_str!("../native/invalid_static_mixed/api.rdl"),
            "static class member `Close` conflicts with another member",
        ),
        (
            "static_same_version",
            include_str!("../native/invalid_static_same_version/api.rdl"),
            "static class member `ShowShareUI` conflicts with another member",
        ),
        (
            "method_defaults",
            include_str!("../native/invalid_method_defaults/api.rdl"),
            "has more than one default overload",
        ),
        (
            "activation_output",
            include_str!("../native/invalid_activation_output/api.rdl"),
            "requires input-only constructor parameters",
        ),
        (
            "composition_output",
            include_str!("../native/invalid_composition_output/api.rdl"),
            "requires input-only constructor parameters",
        ),
        (
            "activation_fill",
            include_str!("../native/invalid_activation_fill/api.rdl"),
            "requires input-only constructor parameters",
        ),
        (
            "composition_fill",
            include_str!("../native/invalid_composition_fill/api.rdl"),
            "requires input-only constructor parameters",
        ),
        (
            "constructor_arity",
            include_str!("../native/invalid_constructor_arity/api.rdl"),
            "conflicts with another constructor of arity 1",
        ),
        (
            "constructor_default",
            include_str!("../native/invalid_constructor_default/api.rdl"),
            "conflicts with another constructor of arity 1",
        ),
        (
            "constructor_defaults",
            include_str!("../native/invalid_constructor_defaults/api.rdl"),
            "conflicts with another constructor of arity 1",
        ),
        (
            "constructor_overloads",
            include_str!("../native/invalid_constructor_overloads/api.rdl"),
            "conflicts with another constructor of arity 1",
        ),
        (
            "composition_arity",
            include_str!("../native/invalid_composition_arity/api.rdl"),
            "conflicts with another constructor of arity 1",
        ),
        (
            "composition_overload",
            include_str!("../native/invalid_composition_overload/api.rdl"),
            "cannot have overload attributes",
        ),
    ] {
        let path = std::path::Path::new(env!("OUT_DIR")).join(format!("invalid_{name}.winmd"));
        let error = windows_rdl::reader()
            .reference_default()
            .input_text(source)
            .output(path)
            .write()
            .unwrap_err();
        assert!(error.message.contains(expected), "{error}");
    }
}
