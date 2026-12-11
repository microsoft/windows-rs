use super::*;

#[derive(Clone, Copy)]
pub(super) struct FunctionImport<'a> {
    library: &'a str,
    name: &'a str,
    written: TypeId,
}

pub(super) fn write_guid(value: u128) -> TokenStream {
    format!(
        "0x{:08x}_{:04x}_{:04x}_{:04x}_{:012x}",
        value >> 96,
        (value >> 80) & 0xffff,
        (value >> 64) & 0xffff,
        (value >> 48) & 0xffff,
        value & 0xffffffffffff
    )
    .parse()
    .unwrap()
}

pub(super) type Constants<'a> =
    HashMap<std::borrow::Cow<'a, str>, (&'a TypeKind, Option<Layout>, ConstantValue)>;

pub(super) fn check_constant<'a>(
    constants: &mut Constants<'a>,
    target: Target,
    name: impl Into<std::borrow::Cow<'a, str>>,
    ty: &'a Type,
    value: ConstantValue,
) -> Result<(), Error> {
    let name = name.into();
    let native = (&ty.kind, ty.layout, value);
    if constants
        .get(name.as_ref())
        .is_some_and(|old| old != &native)
    {
        return Err(Error(format!(
            "conflicting native definitions for constant `{name}` on {target:?}"
        )));
    }
    constants.insert(name, native);
    Ok(())
}

impl Projector<'_, '_> {
    pub(super) fn import<'a>(
        &self,
        snapshot: usize,
        observation: &'a ValueObservation,
        name: &'a str,
        imports: &'a Imports,
    ) -> Result<Option<FunctionImport<'a>>, Error> {
        let ValueKind::Function {
            alias,
            mangling,
            stdcall_candidate,
            ..
        } = &observation.kind
        else {
            return Ok(None);
        };
        let native_name = alias.as_ref().map_or(name, |alias| alias.name.as_str());
        let target = self.resolution.snapshots[snapshot].target;
        let native_import = imports
            .functions
            .get(native_name)
            .or_else(|| imports.symbols.get(&target)?.get(mangling));
        let alternative = stdcall_candidate.as_ref().and_then(|candidate| {
            Some((
                imports
                    .default_stdcall
                    .get(&target)?
                    .get(&candidate.mangling)?,
                candidate.written,
            ))
        });
        let fallback = native_import
            .map(|import| (import, observation.written))
            .or(alternative);
        let annotation = resolve::import_library(&observation.attributes);
        if annotation.is_none() && fallback.is_none() {
            return Ok(None);
        }
        let library = annotation
            .map(|value| value.library.as_str())
            .or_else(|| fallback.map(|(import, _)| import.library.as_str()))
            .unwrap();
        let export = annotation
            .and_then(|value| value.name.as_deref())
            .or_else(|| {
                fallback
                    .filter(|(import, _)| import.library.eq_ignore_ascii_case(library))
                    .and_then(|(import, _)| import.name.as_deref())
            })
            .unwrap_or(public_name(native_name));
        let written = fallback.map_or(observation.written, |(_, written)| written);
        if alias.is_some()
            && annotation.is_none()
            && imports.functions.get(name).is_some_and(|explicit| {
                !explicit.library.eq_ignore_ascii_case(library)
                    || explicit.name.as_deref().unwrap_or(public_name(name)) != export
            })
        {
            return Err(Error(format!(
                "function alias `{name}` changes native import ownership"
            )));
        }
        if library.is_empty() || export.is_empty() {
            return Err(Error(format!("empty DLL/export ownership for `{name}`")));
        }
        windows_metadata::import_ordinal(export)
            .map_err(|error| Error(format!("function `{name}`: {error}")))?;
        Ok(Some(FunctionImport {
            library,
            name: export,
            written,
        }))
    }

    // Without an import, a function body checks contracts but cannot be published.
    pub(super) fn value(
        &self,
        snapshot: usize,
        observation: &ValueObservation,
        name: &str,
        import: Option<FunctionImport<'_>>,
        definition: Option<&ConstantValue>,
    ) -> Result<Body, Error> {
        match &observation.kind {
            ValueKind::Function {
                language,
                convention_origin,
                ..
            } => {
                if *language != LanguageLinkage::C {
                    return Err(Error(format!(
                        "function `{name}` requires C language linkage"
                    )));
                }
                if observation.attributes.iter().any(|attribute| {
                    !matches!(
                        attribute.kind,
                        AttributeKind::DllImport
                            | AttributeKind::DllExport
                            | AttributeKind::SetLastError
                            | AttributeKind::PreserveResult
                            | AttributeKind::ImportLibrary(_)
                            | AttributeKind::AssociatedEnum(_)
                            | AttributeKind::Sal(_)
                            | AttributeKind::Deprecated(_)
                            | AttributeKind::NoThrow
                            | AttributeKind::Cxx11NoReturn
                            | AttributeKind::MSAllocator
                    )
                }) {
                    return Err(Error(format!(
                        "unsupported function attributes on `{name}`"
                    )));
                }
                let library = import.map(|resolved| {
                    let library = resolved.library;
                    let export = resolved.name;
                    let import_name =
                        (export != public_name(name)).then(|| quote! { , import = #export });
                    let last_error = observation
                        .attributes
                        .iter()
                        .any(|attribute| attribute.kind == AttributeKind::SetLastError)
                        .then(|| quote! { , last_error });
                    quote! { #[library(#library #import_name #last_error)] }
                });
                let (parameters, result, native) = self.callable(snapshot, observation, true)?;
                let written = import.map_or(observation.written, |resolved| resolved.written);
                let function = written_function(self.resolution.snapshots[snapshot], written)?;
                let mut abi = callable_abi(function);
                abi.inferred &= *convention_origin == CallingConventionOrigin::Default;
                let name = ident(public_name(name))?;
                let contracts = annotations::function(function.prototype, &observation.attributes);
                Ok(Body {
                    abi: Some(abi),
                    attributes: quote! { #native #contracts #library },
                    declaration: quote! { fn #name(#(#parameters),*) #result; },
                })
            }
            ValueKind::Constant { value, .. } => {
                checked_storage_type(self.resolution.snapshots[snapshot], observation.canonical)?;
                self.check_opaque_storage(snapshot, observation.canonical)?;
                let value = value.as_ref().or(definition).ok_or_else(|| {
                    Error(format!("constant `{name}` has no captured definition"))
                })?;
                if observation.attributes.iter().any(|attribute| {
                    !matches!(
                        attribute.kind,
                        AttributeKind::Sal(_)
                            | AttributeKind::Deprecated(_)
                            | AttributeKind::SelectAny
                    )
                }) {
                    return Err(Error(format!(
                        "attributed constant `{name}` is unsupported"
                    )));
                }
                if let ConstantValue::String { value, wide } = value {
                    let encoding = if *wide { "utf-16" } else { "ansi" };
                    let name = ident(public_name(name))?;
                    let native = annotations::write(&observation.attributes)?;
                    return Ok(Body {
                        abi: None,
                        attributes: quote! { #native #[encoding(#encoding)] },
                        declaration: quote! { const #name: String = #value; },
                    });
                }
                if let ConstantValue::Guid(guid) | ConstantValue::PropertyKey { format: guid, .. } =
                    value
                {
                    let ty = self.ty(snapshot, observation.canonical)?;
                    let expected: &[&str] = if matches!(value, ConstantValue::Guid(_)) {
                        &["GUID"]
                    } else {
                        &["PROPERTYKEY", "DEVPROPKEY"]
                    };
                    if !matches!(&ty, MetadataType::ValueName(name) if expected.contains(&name.name.as_str()))
                    {
                        return Err(Error(format!(
                            "aggregate constant `{name}` requires canonical {} metadata",
                            expected.join(" or ")
                        )));
                    }
                    let ty = write_type(self.namespace, &ty);
                    let guid = write_guid(*guid);
                    let name = ident(public_name(name))?;
                    let native = annotations::write(&observation.attributes)?;
                    return Ok(match value {
                        ConstantValue::Guid(_) => Body {
                            abi: None,
                            attributes: native,
                            declaration: quote! { const #name: #ty = #guid; },
                        },
                        ConstantValue::PropertyKey { id, .. } => {
                            let id =
                                write_value(self.namespace, &windows_metadata::Value::U32(*id));
                            Body {
                                abi: None,
                                attributes: quote! { #native #[guid(#guid)] },
                                declaration: quote! { const #name: #ty = #id; },
                            }
                        }
                        _ => unreachable!(),
                    });
                }
                if matches!(value, ConstantValue::Pointer(_))
                    && !matches!(
                        self.ty(snapshot, observation.canonical)?,
                        MetadataType::PtrMut(..) | MetadataType::PtrConst(..)
                    )
                {
                    return Err(Error(
                        "numeric pointer constant requires a native data-pointer representation"
                            .into(),
                    ));
                }
                let ty = write_type(
                    self.namespace,
                    &self.written_ty(snapshot, observation.written, observation.canonical)?,
                );
                self.constant_body(observation, name, value, ty)
            }
        }
    }

    fn constant_body(
        &self,
        observation: &ValueObservation,
        name: &str,
        value: &ConstantValue,
        ty: TokenStream,
    ) -> Result<Body, Error> {
        let value = match *value {
            ConstantValue::Pointer(value) => windows_metadata::Value::I64(value),
            ConstantValue::Integer(EnumValue::Signed(value)) => windows_metadata::Value::I64(value),
            ConstantValue::Integer(EnumValue::Unsigned(value)) => {
                windows_metadata::Value::U64(value)
            }
            ConstantValue::Boolean(value) => windows_metadata::Value::Bool(value),
            ConstantValue::Float32(bits) => windows_metadata::Value::F32(f32::from_bits(bits)),
            ConstantValue::Float64(bits) => windows_metadata::Value::F64(f64::from_bits(bits)),
            ConstantValue::Guid(_)
            | ConstantValue::PropertyKey { .. }
            | ConstantValue::String { .. } => unreachable!(),
        };
        let value = write_value(self.namespace, &value);
        let name = ident(public_name(name))?;
        Ok(Body {
            abi: None,
            attributes: annotations::write(&observation.attributes)?,
            declaration: quote! { const #name: #ty = #value; },
        })
    }

    pub(super) fn agree_constants(
        &self,
        value: &ValueGroup,
        target: Target,
        definition: Option<&ConstantValue>,
        bodies: &mut Vec<Body>,
    ) -> Result<(), Error> {
        let Err(conflict) = agree(&value.name, target, bodies) else {
            return Ok(());
        };
        let mut canonical = Vec::with_capacity(bodies.len());
        for reference in &value.observations {
            let snapshot = self.resolution.snapshots[reference.snapshot];
            let observation =
                &snapshot.values[reference.value.0].observations[reference.observation];
            if !matches!(
                snapshot.types[observation.canonical.0].kind,
                TypeKind::Scalar(_)
            ) || !self.unannotated_value(reference.snapshot, observation.written)
            {
                return Err(conflict);
            }
            let ValueKind::Constant { value: number, .. } = &observation.kind else {
                return Err(Error("expected a constant observation".into()));
            };
            let ty = write_type(
                self.namespace,
                &self.ty(reference.snapshot, observation.canonical)?,
            );
            canonical.push(self.constant_body(
                observation,
                &value.name,
                number.as_ref().or(definition).unwrap(),
                ty,
            )?);
        }
        if agree(&value.name, target, &mut canonical).is_err() {
            return Err(conflict);
        }
        *bodies = canonical;
        Ok(())
    }

    fn unannotated_value(&self, snapshot: usize, written: TypeId) -> bool {
        let mut pending = vec![(snapshot, written)];
        let mut seen = HashSet::new();
        while let Some((snapshot, ty)) = pending.pop() {
            if !seen.insert((snapshot, ty)) {
                continue;
            }
            let source = self.resolution.snapshots[snapshot];
            match source.types[ty.0].kind {
                TypeKind::Void | TypeKind::Scalar(_) | TypeKind::Enum(_) => {}
                TypeKind::Record(record) if !self.interface_record(snapshot, record) => {}
                TypeKind::Pointer(inner)
                | TypeKind::Pointer64(inner)
                | TypeKind::LValueReference(inner)
                | TypeKind::Array { element: inner, .. } => pending.push((snapshot, inner)),
                TypeKind::Alias(id) => {
                    let name = &source.aliases[id.0].name;
                    if self.external.aliases.contains_key(name) {
                        return false;
                    }
                    let index = self
                        .resolution
                        .aliases
                        .binary_search_by(|group| group.name.cmp(name))
                        .unwrap();
                    // Contracts may come from another TU with no use of this value.
                    for reference in &self.resolution.aliases[index].observations {
                        let alias = &self.resolution.snapshots[reference.snapshot].aliases
                            [reference.alias.0]
                            .observations[reference.observation];
                        if !alias.attributes.is_empty() {
                            return false;
                        }
                        pending.push((reference.snapshot, alias.underlying));
                    }
                }
                _ => return false,
            }
        }
        true
    }

    fn comparison_type(&self, ty: MetadataType) -> Result<MetadataType, Error> {
        Ok(match ty {
            MetadataType::ValueName(ref name) if name.namespace == self.namespace => {
                let Ok(index) = self
                    .resolution
                    .aliases
                    .binary_search_by(|alias| alias.name.cmp(&name.name))
                else {
                    return Ok(ty);
                };
                let alias = &self.resolution.aliases[index];
                let Some(reference) = alias_source(self.resolution, alias) else {
                    return Ok(ty);
                };
                for reference in &alias.observations {
                    let observation = &self.resolution.snapshots[reference.snapshot].aliases
                        [reference.alias.0]
                        .observations[reference.observation];
                    if !observation.attributes.is_empty()
                        || !self.unannotated_value(reference.snapshot, observation.underlying)
                    {
                        return Ok(ty);
                    }
                }
                let observation = &self.resolution.snapshots[reference.snapshot].aliases
                    [reference.alias.0]
                    .observations[reference.observation];
                self.ty(reference.snapshot, observation.canonical)?
            }
            MetadataType::PtrMut(inner, count) => {
                MetadataType::PtrMut(Box::new(self.comparison_type(*inner)?), count)
            }
            MetadataType::PtrConst(inner, count) => {
                MetadataType::PtrConst(Box::new(self.comparison_type(*inner)?), count)
            }
            MetadataType::Ptr64(inner, constant) => {
                MetadataType::Ptr64(Box::new(self.comparison_type(*inner)?), constant)
            }
            MetadataType::RefMut(inner) => {
                MetadataType::RefMut(Box::new(self.comparison_type(*inner)?))
            }
            MetadataType::RefConst(inner) => {
                MetadataType::RefConst(Box::new(self.comparison_type(*inner)?))
            }
            MetadataType::ArrayFixed(inner, length) => {
                MetadataType::ArrayFixed(Box::new(self.comparison_type(*inner)?), length)
            }
            _ => ty,
        })
    }

    fn callable(
        &self,
        snapshot_id: usize,
        observation: &ValueObservation,
        named: bool,
    ) -> Result<(Vec<TokenStream>, TokenStream, TokenStream), Error> {
        let snapshot = self.resolution.snapshots[snapshot_id];
        let function = written_function(snapshot, observation.canonical)?.prototype;
        let written = written_function(snapshot, observation.written)?;
        self.check_function_abi(snapshot_id, function, Some(written.prototype))?;
        if function.variadic
            && (function.convention != CallingConvention::C
                || written.prototype.convention != CallingConvention::C)
        {
            return Err(Error(
                "variadic imports require the native C convention".into(),
            ));
        }
        let ValueKind::Function { parameters, .. } = &observation.kind else {
            return Err(Error("expected a callable observation".into()));
        };
        let attributes = annotations::write_callable(&observation.attributes)?;
        let mut parameters = self.parameter_list(
            snapshot_id,
            function,
            parameters,
            named,
            annotations::nonnegative_success(
                self.resolution,
                snapshot,
                written.prototype.result,
                function.result,
                &observation.attributes,
            )?,
            None,
        )?;
        if function.variadic {
            parameters.push(quote! { ... });
        }
        let result = self.result_ty(snapshot_id, written.prototype.result, function.result)?;
        let result = if named {
            result
        } else {
            self.comparison_type(result)?
        };
        let association = self.associated_enum(
            snapshot_id,
            &observation.attributes,
            written.prototype.result,
        )?;
        let result = if result == MetadataType::Void {
            TokenStream::new()
        } else {
            let result = write_type(self.namespace, &result);
            quote! { -> #association #result }
        };
        Ok((parameters, result, attributes))
    }

    pub(super) fn parameters(
        &self,
        snapshot_id: usize,
        function: &Function,
        parameters: &[Parameter],
        names: Option<&[String]>,
    ) -> Result<Vec<TokenStream>, Error> {
        self.parameter_list(snapshot_id, function, parameters, true, false, names)
    }

    fn parameter_list(
        &self,
        snapshot_id: usize,
        function: &Function,
        parameters: &[Parameter],
        named: bool,
        nonnegative_success: bool,
        names_override: Option<&[String]>,
    ) -> Result<Vec<TokenStream>, Error> {
        if parameters.len() != function.parameters.len() {
            return Err(Error(
                "parameter declarations and prototype arity differ".into(),
            ));
        }
        let mut names = HashSet::new();
        let extent_names =
            names_override.map_or_else(|| parameter_names(parameters, named), <[String]>::to_vec);
        let extent_names: Vec<_> = extent_names.iter().map(String::as_str).collect();
        parameters
            .iter()
            .zip(&function.parameters)
            .enumerate()
            .map(|(index, (parameter, &canonical))| {
                let name = if let Some(names) = names_override {
                    names[index].clone()
                } else if parameter.name.is_empty() {
                    format!("param{index}")
                } else {
                    parameter.name.clone()
                };
                if !names.insert(name.clone()) {
                    return Err(Error(format!("duplicate projected parameter `{name}`")));
                }
                let name = if named {
                    ident(&name)?
                } else {
                    ident(&format!("param{index}"))?
                };
                let ty = self
                    .parameter_ty(snapshot_id, parameter.written, canonical)
                    .map_err(|error| Error(format!("parameter `{name}`: {error}")))?;
                let ty = self.inline_type(ty, parameter.callback.as_ref())?;
                let ty = if named { ty } else { self.comparison_type(ty)? };
                let snapshot = self.resolution.snapshots[snapshot_id];
                let buffer_ty = self.parameter_ty(snapshot_id, canonical, canonical)?;
                let size = annotations::buffer(
                    snapshot,
                    function,
                    parameters,
                    index,
                    (&ty, &buffer_ty),
                    &extent_names,
                )
                .map_err(|error| Error(format!("parameter `{name}`: {error}")))?;
                let attributes = annotations::parameter(
                    snapshot,
                    function,
                    parameter,
                    parameters,
                    &buffer_ty,
                    nonnegative_success,
                    size.incomplete,
                )?;
                let size = size.attributes;
                let association =
                    self.associated_enum(snapshot_id, &parameter.attributes, parameter.written)?;
                let ty = write_type(self.namespace, &ty);
                Ok(quote! { #attributes #size #association #name: #ty })
            })
            .collect()
    }

    pub(super) fn agree_functions(
        &self,
        value: &ValueGroup,
        target: Target,
        bodies: &mut [Body],
    ) -> Result<(), Error> {
        let Err(conflict) = agree(&value.name, target, bodies) else {
            return Ok(());
        };
        let mut contracts = Vec::with_capacity(bodies.len());
        let mut preferred = None;
        for (index, (reference, body)) in value.observations.iter().zip(bodies.iter()).enumerate() {
            let snapshot = self.resolution.snapshots[reference.snapshot];
            let observation =
                &snapshot.values[reference.value.0].observations[reference.observation];
            let ValueKind::Function { parameters, .. } = &observation.kind else {
                return Err(Error("expected a callable observation".into()));
            };
            let named = parameters
                .iter()
                .filter(|parameter| !parameter.name.is_empty())
                .count();
            let preference = (std::cmp::Reverse(named), body.key());
            if preferred
                .as_ref()
                .is_none_or(|(_, previous)| &preference < previous)
            {
                preferred = Some((index, preference));
            }
            // SAL still binds against the original names; only comparison labels are positional.
            let (parameters, result, _) = self.callable(reference.snapshot, observation, false)?;
            contracts.push(Body {
                abi: body.abi,
                attributes: body.attributes.clone(),
                declaration: quote! { fn(#(#parameters),*) #result; },
            });
        }
        if agree(&value.name, target, &mut contracts).is_err() {
            return Err(conflict);
        }
        bodies.swap(0, preferred.unwrap().0);
        bodies[0].retain_abi(&contracts[0]);
        Ok(())
    }

    pub(super) fn uuid_tag(&self, group: &Group) -> Option<u128> {
        let first = group.records[0];
        let record = &self.resolution.snapshots[first.snapshot].records[first.record.0];
        if group.definition.is_some() || record.owner.is_some() || record.kind == RecordKind::Union
        {
            return None;
        }
        group.records.iter().find_map(|reference| {
            let snapshot = self.resolution.snapshots[reference.snapshot];
            snapshot.records[reference.record.0]
                .observations
                .iter()
                .find_map(|id| resolve::uuid(&snapshot.observations[id.0].attributes))
        })
    }

    /// The interface's `uuid` attribute, or else the value of its global `IID_<name>` constant.
    pub(super) fn interface_uuid(
        &self,
        snapshot: usize,
        observation: &RecordObservation,
    ) -> Option<u128> {
        resolve::uuid(&observation.attributes).or_else(|| {
            let record = &self.resolution.snapshots[snapshot].records[observation.record.0];
            if record.owner.is_some() {
                return None;
            }
            self.interface_ids.get(record.name.as_str()).copied()
        })
    }

    pub(super) fn interface_record(&self, snapshot: usize, record: RecordId) -> bool {
        if self.native_object_record(snapshot, record) {
            return false;
        }
        if let Some(definition) = self
            .external
            .records
            .get(&self.plan.family(snapshot, record))
        {
            return matches!(
                definition.category(),
                windows_metadata::reader::TypeCategory::Interface
                    | windows_metadata::reader::TypeCategory::Delegate
            );
        }
        let group = self.resolution.group(RecordRef { snapshot, record });
        group.definition.is_some_and(|reference| {
            let observation = &self.resolution.snapshots[reference.snapshot].observations
                [reference.observation.0];
            let definition = observation.definition.as_ref().unwrap();
            !definition.methods.is_empty()
                || definition
                    .bases
                    .iter()
                    .any(|base| self.interface_record(reference.snapshot, base.record))
        })
    }

    pub(super) fn interface(
        &self,
        snapshot_id: usize,
        observation: &RecordObservation,
        name: &TokenStream,
    ) -> Result<Body, Error> {
        let snapshot = self.resolution.snapshots[snapshot_id];
        let definition = observation.definition.as_ref().unwrap();
        let uuid = self.interface_uuid(snapshot_id, observation);
        let size = if snapshot.target == Target::X86 { 4 } else { 8 };
        if !definition.fields.is_empty()
            || definition.bases.len() > 1
            || snapshot.records[observation.record.0].owner.is_some()
        {
            return Err(Error(format!(
                "interface `{name}` requires one vptr, no data, and at most one base"
            )));
        }
        if observation.attributes.iter().any(|attribute| {
            !matches!(
                attribute.kind,
                AttributeKind::Uuid(_)
                    | AttributeKind::NoVTable
                    | AttributeKind::DefaultTypeVisibility
                    | AttributeKind::MaxFieldAlignment { .. }
                    | AttributeKind::Sal(_)
                    | AttributeKind::Deprecated(_)
            )
        }) {
            return Err(Error(format!(
                "unsupported interface attributes on `{name}`"
            )));
        }
        let mut first_slot = 0;
        let mut inherited_methods = BTreeMap::new();
        let mut base_alignment = None;
        let base = if let Some(&base) = definition.bases.first() {
            if base.offset_bits != 0 || !self.interface_record(snapshot_id, base.record) {
                return Err(Error(format!(
                    "interface `{name}` base is not an interface"
                )));
            }
            let (mut base_snapshot, mut record) = (snapshot_id, base.record);
            loop {
                let group = self.resolution.group(RecordRef {
                    snapshot: base_snapshot,
                    record,
                });
                let reference = group.definition.as_ref().unwrap();
                let inherited = &self.resolution.snapshots[reference.snapshot].observations
                    [reference.observation.0];
                let inherited_definition = inherited.definition.as_ref().unwrap();
                base_alignment.get_or_insert(inherited_definition.layout.alignment);
                if self.resolution.snapshots[reference.snapshot].records[inherited.record.0]
                    .external
                {
                    let family = self.plan.family(reference.snapshot, inherited.record);
                    let metadata = self.external.records.get(&family).ok_or_else(|| {
                        Error(format!(
                            "externally owned interface `{}` requires authoritative metadata",
                            self.resolution.name(group)
                        ))
                    })?;
                    let methods = references::native_methods(*metadata)?;
                    first_slot += methods.len() as u64;
                    for (slot, name) in methods.into_iter().enumerate() {
                        inherited_methods.entry(slot as u64).or_insert(name);
                    }
                    break;
                }
                let inherited = inherited_definition;
                for method in &inherited.methods {
                    inherited_methods
                        .entry(method.slot)
                        .or_insert(method.name.as_str());
                    if !method.overrides {
                        first_slot += 1;
                    }
                }
                let Some(base) = inherited.bases.first() else {
                    break;
                };
                base_snapshot = reference.snapshot;
                record = base.record;
            }
            let base = write_type(
                self.namespace,
                &self.interface_type(snapshot_id, base.record),
            );
            quote! { : #base }
        } else {
            TokenStream::new()
        };
        let mut alignment = base_alignment.unwrap_or(size);
        if let Some(bits) = resolve::packing(&observation.attributes).1 {
            alignment = alignment.min(u64::from(bits / 8));
        }
        if definition.layout != (Layout { size, alignment }) {
            return Err(Error(format!(
                "interface `{name}` requires one vptr, no data, and at most one base"
            )));
        }
        let mut methods = Vec::new();
        let mut names = HashSet::new();
        let mut overloads = HashMap::new();
        let mut next_slot = first_slot;
        let mut slots = HashSet::new();
        for method in &definition.methods {
            let valid_slot = slots.insert(method.slot)
                && if method.overrides {
                    method.slot < first_slot
                        && inherited_methods
                            .get(&method.slot)
                            .is_some_and(|inherited| *inherited == method.name)
                } else {
                    method.slot == next_slot
                };
            if !valid_slot {
                return Err(Error(format!(
                    "non-contiguous virtual method slots on `{name}`"
                )));
            }
            let override_slot = if method.overrides {
                let slot = u32::try_from(method.slot).map_err(|_| {
                    Error(format!("virtual method slot exceeds metadata on `{name}`"))
                })?;
                let slot = proc_macro2::Literal::u32_unsuffixed(slot);
                quote! { #[override_slot(#slot)] }
            } else {
                next_slot += 1;
                TokenStream::new()
            };
            if !annotations::callable(&method.observation.attributes) {
                return Err(Error(format!(
                    "attributed interface method `{name}.{}`",
                    method.name
                )));
            }
            let count = overloads.entry(&method.name).or_insert(0_u32);
            *count += 1;
            let projected = if *count == 1 {
                method.name.clone()
            } else {
                format!("{}{count}", method.name)
            };
            if !names.insert(projected.clone()) {
                return Err(Error(format!(
                    "interface method name collision `{name}.{projected}`"
                )));
            }
            let function = written_function(snapshot, method.observation.canonical)?.prototype;
            if function.variadic {
                return Err(Error(format!(
                    "variadic interface method `{name}.{}` is unsupported",
                    method.name
                )));
            }
            if function.method_qualifiers.volatile || function.method_qualifiers.restrict {
                return Err(Error(format!(
                    "unsupported volatile/restrict method `{name}.{}`",
                    method.name
                )));
            }
            let convention = if snapshot.target == Target::X86 {
                CallingConvention::Stdcall
            } else {
                CallingConvention::C
            };
            if function.convention != convention {
                return Err(Error(format!(
                    "interface method `{name}.{}` does not use the platform COM convention",
                    method.name
                )));
            }
            let (parameters, result, attributes) = self
                .callable(snapshot_id, &method.observation, true)
                .map_err(|error| {
                    Error(format!(
                        "interface method `{name}.{}`: {error}",
                        method.name
                    ))
                })?;
            let method_name = ident(&method.name)?;
            let contracts = annotations::function(
                written_function(snapshot, method.observation.written)?.prototype,
                &method.observation.attributes,
            );
            let special = resolve::midl_property(method).then(|| quote! { #[special] });
            methods.push(
                quote! { #override_slot #special #attributes #contracts fn #method_name(&self #(, #parameters)*) #result; },
            );
        }
        let identity = if let Some(uuid) = uuid {
            let uuid = write_guid(uuid);
            quote! { #[guid(#uuid)] }
        } else {
            quote! {}
        };
        let native = annotations::write(&observation.attributes)?;
        Ok(Body {
            abi: None,
            attributes: quote! { #native #identity },
            declaration: quote! { interface #name #base { #(#methods)* } },
        })
    }
}
