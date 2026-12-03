use super::*;
use metadata::reader::HasAttributes;
use metadata::writer;
use metadata::{MethodAttributes, MethodCallAttributes, Signature, Type, TypeName, Value};

/// How an interface contributes members to a runtime class.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MemberKind {
    Instance { protected: bool, overridable: bool },
    Static,
    Constructor { composable: bool, protected: bool },
}

struct MemberVersion {
    number: u32,
    scope: Vec<Value>,
}

impl MemberVersion {
    fn precedes(&self, other: &Self) -> bool {
        self.scope == other.scope && self.number < other.number
    }
}

struct ClassSource<'a> {
    name: TypeName,
    kind: MemberKind,
    interface: metadata::reader::TypeDef<'a>,
    version: Option<MemberVersion>,
}

#[derive(Default)]
struct Members {
    constructor_arities: std::collections::BTreeSet<usize>,
    collisions: std::collections::BTreeSet<(String, usize)>,
    properties: BTreeMap<(String, Signature), writer::Property>,
    first_property: Option<writer::Property>,
    first_event: Option<writer::Event>,
}

impl Encoder<'_> {
    /// Emits the runtime class members that MIDL derives from the class's interfaces and its
    /// `Activatable`, `Composable`, and `Static` attributes.
    pub(super) fn encode_class_members(
        &mut self,
        item: &Class,
        class: writer::TypeDef,
        metadata: &ClassMetadata,
    ) -> Result<(), Error> {
        let definition = metadata
            .local
            .get(self.namespace, self.name)
            .find(|def| def.name() == self.name)
            .unwrap();
        let mut sources = Vec::new();
        let mut default_constructors = Vec::new();

        for attribute in definition.attributes() {
            if attribute.namespace() != "Windows.Foundation.Metadata" {
                continue;
            }
            let values = attribute.value();
            let kind = match attribute.name() {
                "ActivatableAttribute" => {
                    if !matches!(values.first(), Some((_, Value::TypeName(_)))) {
                        default_constructors.push(attribute);
                        continue;
                    }
                    MemberKind::Constructor {
                        composable: false,
                        protected: false,
                    }
                }
                "ComposableAttribute" => MemberKind::Constructor {
                    composable: true,
                    protected: matches!(
                        values.get(1),
                        Some((_, Value::EnumValue(_, value))) if **value == Value::I32(1)
                    ),
                },
                "StaticAttribute" => MemberKind::Static,
                _ => continue,
            };
            let Some((_, Value::TypeName(name))) = values.first() else {
                return self.err(
                    &item.name,
                    &format!("`{}` must name an interface", attribute.name()),
                );
            };
            let version_index = if matches!(
                kind,
                MemberKind::Constructor {
                    composable: true,
                    ..
                }
            ) {
                2
            } else {
                1
            };
            let Some((_, Value::U32(number))) = values.get(version_index) else {
                return self.err(
                    &item.name,
                    &format!("`{}` requires an interface version", attribute.name()),
                );
            };
            let version = MemberVersion {
                number: *number,
                scope: values
                    .iter()
                    .skip(version_index + 1)
                    .map(|(_, value)| value.clone())
                    .collect(),
            };
            sources.push((name.clone(), kind, Some(version)));
        }

        for implementation in definition.interface_impls() {
            let Type::ClassName(name) = implementation.interface(&[]) else {
                return self.err(
                    &item.name,
                    "implemented interface must be a named interface",
                );
            };
            let overridable = implementation.has_attribute("OverridableAttribute");
            let version = implementation
                .find_attribute("ContractVersionAttribute")
                .or_else(|| definition.find_attribute("ContractVersionAttribute"))
                .map(|attribute| self.class_interface_version(item, attribute))
                .transpose()?;
            sources.push((
                name,
                MemberKind::Instance {
                    protected: overridable || implementation.has_attribute("ProtectedAttribute"),
                    overridable,
                },
                version,
            ));
        }

        let mut members = Members::default();

        if !default_constructors.is_empty() {
            let signature = Signature {
                flags: MethodCallAttributes::HASTHIS,
                ..Default::default()
            };
            let constructor = self.class_method(
                item,
                &mut members,
                "Activatable",
                ".ctor",
                &signature,
                constructor_flags(false),
            )?;
            for attribute in default_constructors {
                if let [(_, Value::U32(version)), (_, Value::Utf8(contract))] =
                    attribute.value().as_slice()
                {
                    self.class_contract_version(
                        writer::HasAttribute::MethodDef(constructor),
                        contract,
                        *version,
                    );
                }
            }
        }

        let mut seen = std::collections::BTreeSet::new();
        let mut resolved = Vec::new();
        for (name, kind, version) in sources {
            if !seen.insert((name.clone(), kind)) {
                continue;
            }
            let interface = metadata
                .local
                .get(&name.namespace, metadata::trim_tick(&name.name))
                .chain(
                    metadata
                        .reference
                        .get(&name.namespace, metadata::trim_tick(&name.name)),
                )
                .find(|interface| interface.name() == name.name);
            // Every local interface is in `metadata.local`, so a missing type is a local
            // non-interface type; earlier path resolution reports unknown types.
            let interface = interface.filter(|interface| {
                interface.category() == metadata::reader::TypeCategory::Interface
            });
            let Some(interface) = interface else {
                return self.err(
                    &item.name,
                    &format!("`{}.{}` must be an interface", name.namespace, name.name),
                );
            };
            resolved.push(ClassSource {
                name,
                kind,
                interface,
                version,
            });
        }

        // Overload resolution uses projected input arity and DefaultOverload, not parameter types
        // or the ABI name in Overload. Resolve all sources before choosing which members to qualify.
        let mut names = BTreeMap::new();
        let mut static_names = BTreeMap::new();
        let mut overloads = BTreeMap::new();
        for ClassSource {
            name,
            kind,
            interface,
            version,
        } in &resolved
        {
            if matches!(kind, MemberKind::Constructor { .. }) {
                continue;
            }
            for method in interface.methods() {
                let is_static = *kind == MemberKind::Static;
                if let Some(previous) = names.insert(method.name(), is_static)
                    && previous != is_static
                {
                    return self.err(
                        &item.name,
                        &format!(
                            "static class member `{}` conflicts with another member",
                            method.name()
                        ),
                    );
                }
                if is_static {
                    static_names
                        .entry(method.name())
                        .or_insert_with(Vec::new)
                        .push((
                            method.has_attribute("OverloadAttribute"),
                            version.as_ref().unwrap(),
                        ));
                }
                let group = overloads
                    .entry(class_overload_key(method, &name.generics))
                    .or_insert((is_static, 0, 0));
                group.1 += 1;
                group.2 += usize::from(method.has_attribute("DefaultOverloadAttribute"));
            }
        }
        for (name, group) in static_names {
            if group.len() <= 1 {
                continue;
            }
            let originals: Vec<_> = group.iter().filter(|(overload, _)| !overload).collect();
            // A bare static method can gain overloads in later versions of the same contract.
            // ABI names do not establish this ordering, nor do versions from unrelated contracts.
            if !originals.is_empty()
                && (originals.len() != 1
                    || group
                        .iter()
                        .filter(|(overload, _)| *overload)
                        .any(|(_, version)| !originals[0].1.precedes(version)))
            {
                return self.err(
                    &item.name,
                    &format!("static class member `{name}` conflicts with another member"),
                );
            }
        }
        for (key, (is_static, count, defaults)) in overloads {
            if defaults > 1 {
                return self.err(
                    &item.name,
                    &format!(
                        "class overload `{}` has more than one default overload",
                        key.0
                    ),
                );
            }
            if count > 1 && defaults == 0 {
                if is_static {
                    return self.err(
                        &item.name,
                        &format!(
                            "static class member `{}` conflicts with another member",
                            key.0
                        ),
                    );
                }
                members.collisions.insert(key);
            }
        }
        for source in resolved {
            self.encode_class_interface(item, class, &source, &mut members)?;
        }

        if let Some(property) = members.first_property {
            self.output.PropertyMap(class, property);
        }
        if let Some(event) = members.first_event {
            self.output.EventMap(class, event);
        }
        Ok(())
    }

    fn encode_class_interface(
        &mut self,
        item: &Class,
        class: writer::TypeDef,
        source: &ClassSource,
        members: &mut Members,
    ) -> Result<(), Error> {
        let ClassSource {
            name,
            kind,
            interface,
            version,
        } = source;
        let kind = *kind;
        let interface = *interface;
        let source = class_interface_name(name).ok_or_else(|| {
            self.error(&item.name, "unsupported runtime-class interface argument")
        })?;
        let generics: Vec<_> = interface
            .generic_params()
            .map(|param| Type::Generic(param.name().to_string(), param.sequence()))
            .collect();
        let constructor = matches!(kind, MemberKind::Constructor { .. });
        let mut methods = BTreeMap::new();
        let mut qualified: std::collections::BTreeSet<_> = interface
            .methods()
            .filter(|method| {
                members
                    .collisions
                    .contains(&class_overload_key(*method, &name.generics))
            })
            .collect();
        // An ambiguous accessor qualifies the entire property or event, not just that accessor.
        for accessors in interface
            .properties()
            .map(|property| property.semantics().collect::<Vec<_>>())
            .chain(interface.events().map(|event| event.semantics().collect()))
        {
            if accessors
                .iter()
                .any(|accessor| qualified.contains(&accessor.method()))
            {
                qualified.extend(accessors.iter().map(|accessor| accessor.method()));
            }
        }

        for method in interface.methods() {
            let mut signature = method.signature(&name.generics);
            let mut flags = method.flags() & !MethodAttributes::Abstract;
            match kind {
                MemberKind::Constructor {
                    composable,
                    protected,
                } => {
                    let params =
                        method
                            .params_by_sequence(signature.types.len())
                            .map_err(|error| {
                                self.error(
                                    &item.name,
                                    &format!("invalid factory parameters: {error}"),
                                )
                            })?;
                    // Composable factories end with the outer and inner objects.
                    if composable {
                        if method.attributes().any(is_overload_attribute) {
                            return self.err(
                                &item.name,
                                &format!("composable factory method `{source}.{}` cannot have overload attributes", method.name()),
                            );
                        }
                        let Some(count) = signature.types.len().checked_sub(2) else {
                            return self.err(
                                &item.name,
                                &format!(
                                    "composable factory method `{source}.{}` requires outer and inner parameters",
                                    method.name()
                                ),
                            );
                        };
                        if signature.types[count..]
                            != [Type::Object, Type::RefMut(Box::new(Type::Object))]
                            || params.params()[count]
                                .is_none_or(|param| param.flags() != metadata::ParamAttributes::In)
                            || params.params()[count + 1]
                                .is_none_or(|param| param.flags() != metadata::ParamAttributes::Out)
                        {
                            return self.err(
                                &item.name,
                                &format!("composable factory method `{source}.{}` requires an input Object and an output Object reference", method.name()),
                            );
                        }
                        signature.types.truncate(count);
                    }
                    let direction = metadata::ParamAttributes::In | metadata::ParamAttributes::Out;
                    if params
                        .params()
                        .iter()
                        .take(signature.types.len())
                        .any(|param| {
                            param.is_none_or(|param| {
                                param.flags() & direction != metadata::ParamAttributes::In
                            })
                        })
                    {
                        return self.err(
                            &item.name,
                            &format!("factory method `{source}.{}` requires input-only constructor parameters", method.name()),
                        );
                    }
                    if signature.return_type != Type::class_named(self.namespace, self.name) {
                        return self.err(
                            &item.name,
                            &format!(
                                "factory method `{source}.{}` must return the runtime class",
                                method.name()
                            ),
                        );
                    }
                    signature.return_type = Type::Void;
                    flags = constructor_flags(protected);
                }
                MemberKind::Static => {
                    signature.flags &= !MethodCallAttributes::HASTHIS;
                    flags &= !(MethodAttributes::Virtual | MethodAttributes::NewSlot);
                    flags |= MethodAttributes::Static;
                }
                MemberKind::Instance {
                    protected,
                    overridable,
                } => {
                    if protected {
                        flags = (flags & !MethodAttributes::Public) | MethodAttributes::Family;
                    }
                    if !overridable {
                        flags |= MethodAttributes::Final;
                    }
                }
            }

            let method_name = if constructor {
                ".ctor".to_string()
            } else if qualified.contains(&method) {
                flags = (flags & !MethodAttributes(0x7)) | MethodAttributes::Private;
                format!("{source}.{}", method.name())
            } else {
                method.name().to_string()
            };
            let body =
                self.class_method(item, members, &source, &method_name, &signature, flags)?;

            for param in method.params() {
                let sequence = usize::from(param.sequence());
                if constructor && (sequence == 0 || sequence > signature.types.len()) {
                    continue;
                }
                let row = self
                    .output
                    .Param(param.name(), param.sequence(), param.flags());
                self.copy_attributes(writer::HasAttribute::Param(row), param);
            }

            // Factory overload annotations do not describe the projected constructor.
            for attribute in method.attributes() {
                if !constructor || !is_overload_attribute(attribute) {
                    self.copy_attribute(writer::HasAttribute::MethodDef(body), attribute);
                }
            }
            if !method.has_attribute("ExperimentalAttribute")
                && let Some(attribute) = interface.find_attribute("ExperimentalAttribute")
            {
                self.copy_attribute(writer::HasAttribute::MethodDef(body), attribute);
            }
            if !method.has_attribute("ContractVersionAttribute")
                && let Some(version) = version
                && let [Value::Utf8(contract)] = version.scope.as_slice()
            {
                self.class_contract_version(
                    writer::HasAttribute::MethodDef(body),
                    contract,
                    version.number,
                );
            }

            if matches!(kind, MemberKind::Instance { .. }) {
                let parent = if name.generics.is_empty() {
                    writer::MemberRefParent::TypeRef(
                        self.output.TypeRef(&name.namespace, &name.name),
                    )
                } else {
                    writer::MemberRefParent::TypeSpec(self.output.TypeSpec(
                        &name.namespace,
                        &name.name,
                        &name.generics,
                    ))
                };
                let declaration =
                    self.output
                        .MemberRef(method.name(), &method.signature(&generics), parent);
                self.output.MethodImpl(
                    class,
                    writer::MethodDefOrRef::MethodDef(body),
                    writer::MethodDefOrRef::MemberRef(declaration),
                );
            }

            methods.insert(method, body);
        }

        if constructor {
            return Ok(());
        }

        let is_static = kind == MemberKind::Static;

        for property in interface.properties() {
            let ty = property.ty(&name.generics);
            let property_name = if property
                .semantics()
                .any(|accessor| qualified.contains(&accessor.method()))
            {
                format!("{source}.{}", property.name())
            } else {
                property.name().to_string()
            };
            let key = (
                property_name.clone(),
                Signature {
                    flags: if is_static {
                        MethodCallAttributes::default()
                    } else {
                        MethodCallAttributes::HASTHIS
                    },
                    return_type: ty.clone(),
                    ..Default::default()
                },
            );
            // Interface versions can contribute different accessors to the same class property;
            // the interface that introduces the property supplies its explicit attributes.
            let target = if let Some(target) = members.properties.get(&key) {
                *target
            } else {
                let target = if is_static {
                    self.output.StaticProperty(&property_name, &ty)
                } else {
                    self.output.Property(&property_name, &ty)
                };
                self.copy_attributes(writer::HasAttribute::Property(target), property);
                if let Some(version) = version
                    && let [Value::Utf8(contract)] = version.scope.as_slice()
                {
                    if !property.has_attribute("ContractVersionAttribute") {
                        self.class_contract_version(
                            writer::HasAttribute::Property(target),
                            contract,
                            version.number,
                        );
                    }
                } else if is_static {
                    if !property.has_attribute("VersionAttribute") {
                        let version = version.as_ref().unwrap();
                        self.encode_named_attribute(
                            writer::HasAttribute::Property(target),
                            &attribute_ref::AttributeRef {
                                type_name: TypeName::named(
                                    "Windows.Foundation.Metadata",
                                    "VersionAttribute",
                                ),
                                args: std::iter::once(Value::U32(version.number))
                                    .chain(version.scope.iter().cloned())
                                    .map(|value| (String::new(), value))
                                    .collect(),
                            },
                        );
                    }
                } else if !property.has_attribute("VersionAttribute")
                    && let Some(attribute) = self
                        .classes
                        .and_then(|metadata| {
                            metadata
                                .local
                                .get(self.namespace, self.name)
                                .find(|def| def.name() == self.name)
                                .and_then(|def| def.find_attribute("VersionAttribute"))
                        })
                        .or_else(|| interface.find_attribute("VersionAttribute"))
                {
                    self.copy_attribute(writer::HasAttribute::Property(target), attribute);
                }
                members.first_property.get_or_insert(target);
                members.properties.insert(key, target);
                target
            };
            for semantics in property.semantics() {
                self.output.MethodSemantics(
                    semantics.semantics().0,
                    methods[&semantics.method()],
                    writer::HasSemantics::Property(target),
                );
            }
        }

        for event in interface.events() {
            let event_name = if event
                .semantics()
                .any(|accessor| qualified.contains(&accessor.method()))
            {
                format!("{source}.{}", event.name())
            } else {
                event.name().to_string()
            };
            let target = self.output.Event(&event_name, &event.ty(&name.generics));
            self.copy_attributes(writer::HasAttribute::Event(target), event);
            members.first_event.get_or_insert(target);
            for semantics in event.semantics() {
                self.output.MethodSemantics(
                    semantics.semantics().0,
                    methods[&semantics.method()],
                    writer::HasSemantics::Event(target),
                );
            }
        }

        Ok(())
    }

    /// Adds a class method, rejecting duplicate constructor parameter counts.
    fn class_method(
        &mut self,
        item: &Class,
        members: &mut Members,
        source: &str,
        name: &str,
        signature: &Signature,
        flags: MethodAttributes,
    ) -> Result<writer::MethodDef, Error> {
        if name == ".ctor" && !members.constructor_arities.insert(signature.types.len()) {
            return self.err(
                &item.name,
                &format!(
                    "class constructor from `{source}` conflicts with another constructor of arity {}",
                    signature.types.len()
                ),
            );
        }
        Ok(self.output.MethodDef(
            name,
            signature,
            flags,
            metadata::MethodImplAttributes::Runtime,
        ))
    }

    fn class_interface_version(
        &self,
        item: &Class,
        attribute: metadata::reader::Attribute,
    ) -> Result<MemberVersion, Error> {
        let values = attribute.value();
        let contract = match values.first() {
            Some((_, Value::TypeName(name))) => {
                if name.namespace.is_empty() {
                    name.name.clone()
                } else {
                    format!("{}.{}", name.namespace, name.name)
                }
            }
            Some((_, Value::Utf8(name))) => name.clone(),
            _ => {
                return self.err(
                    &item.name,
                    "interface availability requires a contract name",
                );
            }
        };
        let Some((_, Value::U32(number))) = values.get(1) else {
            return self.err(
                &item.name,
                "interface availability requires a contract version",
            );
        };
        Ok(MemberVersion {
            number: *number,
            scope: vec![Value::Utf8(contract)],
        })
    }

    fn class_contract_version(
        &mut self,
        target: writer::HasAttribute,
        contract: &str,
        version: u32,
    ) {
        let (namespace, name) = contract.rsplit_once('.').unwrap_or(("", contract));
        let parent = self
            .output
            .TypeRef("Windows.Foundation.Metadata", "ContractVersionAttribute");
        let constructor = self.output.MemberRef(
            ".ctor",
            &Signature {
                flags: MethodCallAttributes::HASTHIS,
                return_type: Type::Void,
                types: vec![Type::class_named("System", "Type"), Type::U32],
            },
            writer::MemberRefParent::TypeRef(parent),
        );
        self.output.Attribute(
            target,
            writer::AttributeType::MemberRef(constructor),
            &[
                (
                    String::new(),
                    Value::TypeName(TypeName {
                        namespace: namespace.to_string(),
                        name: name.to_string(),
                        generics: Vec::new(),
                    }),
                ),
                (String::new(), Value::U32(version)),
            ],
        );
    }

    fn copy_attributes<'a>(
        &mut self,
        parent: writer::HasAttribute,
        source: impl HasAttributes<'a>,
    ) {
        for attribute in source.attributes() {
            self.copy_attribute(parent, attribute);
        }
    }

    fn copy_attribute(
        &mut self,
        parent: writer::HasAttribute,
        attribute: metadata::reader::Attribute,
    ) {
        let constructor = attribute.ctor();
        let ty = constructor.parent();
        let ty = writer::MemberRefParent::TypeRef(self.output.TypeRef(ty.namespace(), ty.name()));
        let constructor = self
            .output
            .MemberRef(".ctor", &constructor.signature(&[]), ty);
        self.output.Attribute(
            parent,
            writer::AttributeType::MemberRef(constructor),
            &attribute.value(),
        );
    }
}

fn class_overload_key(method: metadata::reader::MethodDef, generics: &[Type]) -> (String, usize) {
    let signature = method.signature(generics);
    let arity = method
        .params()
        .filter(|param| {
            param.sequence() != 0
                && (param.flags().contains(metadata::ParamAttributes::In)
                    // A fill array contributes its caller-supplied buffer to overload resolution.
                    || matches!(
                        signature.types.get(usize::from(param.sequence()) - 1),
                        Some(Type::Array(_))
                    ))
        })
        .count();
    (method.name().to_string(), arity)
}

fn is_overload_attribute(attribute: metadata::reader::Attribute) -> bool {
    attribute.namespace() == "Windows.Foundation.Metadata"
        && matches!(
            attribute.name(),
            "OverloadAttribute" | "DefaultOverloadAttribute"
        )
}

// MIDL uses WinRT primitive names and closed, comma-separated metadata type names in qualified
// members. These are not Rust names or System.Type's primitive spellings (Byte and Char differ).
fn class_interface_name(name: &TypeName) -> Option<String> {
    let mut result = format!("{}.{}", name.namespace, name.name);
    if !name.generics.is_empty() {
        let arguments = name
            .generics
            .iter()
            .map(|ty| {
                let primitive = match ty {
                    Type::ClassName(name) | Type::ValueName(name) => {
                        return class_interface_name(name);
                    }
                    Type::Bool => "Boolean",
                    Type::Char => "Char16",
                    Type::U8 => "UInt8",
                    Type::I16 => "Int16",
                    Type::U16 => "UInt16",
                    Type::I32 => "Int32",
                    Type::U32 => "UInt32",
                    Type::I64 => "Int64",
                    Type::U64 => "UInt64",
                    Type::F32 => "Single",
                    Type::F64 => "Double",
                    Type::String => "String",
                    Type::Object => "Object",
                    _ => return None,
                };
                Some(primitive.to_string())
            })
            .collect::<Option<Vec<_>>>()?;
        result.push('<');
        result.push_str(&arguments.join(","));
        result.push('>');
    }
    Some(result)
}

fn constructor_flags(protected: bool) -> MethodAttributes {
    let visibility = if protected {
        MethodAttributes::Family
    } else {
        MethodAttributes::Public
    };
    visibility
        | MethodAttributes::HideBySig
        | MethodAttributes::SpecialName
        | MethodAttributes::RTSpecialName
}
