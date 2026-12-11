use super::*;
use windows_metadata::reader::{HasAttributes, Item, TypeDef};

/// Occurrence addresses only index this immutable resolution. Public identity comes from the
/// declaration path, never from an interned function type or a synthetic native typedef.
#[derive(Default)]
pub(super) struct InlineCallbacks<'a> {
    names: HashMap<*const Vec<Parameter>, String>,
    entries: Vec<Entry<'a>>,
}

struct Entry<'a> {
    snapshot: usize,
    written: TypeId,
    canonical: TypeId,
    parameters: &'a Vec<Parameter>,
    name: String,
    owner: String,
    order: Vec<usize>,
    headers: BTreeSet<String>,
    key: partial::Key,
}

fn component(value: &str) -> String {
    let encoded = value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() {
                char::from(byte).to_string()
            } else {
                format!("_{byte:02x}")
            }
        })
        .collect::<String>();
    format!("{}_{}", value.len(), encoded)
}

impl<'a> InlineCallbacks<'a> {
    pub(super) fn new(resolution: &'a Resolution<'_>, plan: &Plan) -> Result<Self, Error> {
        let mut result = Self::default();
        for (snapshot_id, snapshot) in resolution.snapshots.iter().enumerate() {
            for observation in &snapshot.observations {
                let Some(definition) = &observation.definition else {
                    continue;
                };
                let family = plan.family(snapshot_id, observation.record);
                let (owner, public_owner) =
                    record_names(snapshot_id, snapshot, plan, observation.record);
                let key = partial::Key::of(snapshot, DeclarationId::Record(observation.record));
                let headers = plan.record_headers(resolution, family)?;
                for (index, field) in definition.fields.iter().enumerate() {
                    result.add(
                        snapshot_id,
                        field.written,
                        field.canonical,
                        field.callback.as_ref(),
                        format!("{owner}_field_{}", component(&field.name)),
                        &public_owner,
                        vec![index],
                        &headers,
                        &key,
                    );
                }
                for method in &definition.methods {
                    if let ValueKind::Function { parameters, .. } = &method.observation.kind {
                        result.parameters(
                            snapshot_id,
                            parameters,
                            &format!("{owner}_method_{}", method.slot),
                            &public_owner,
                            &[usize::MAX, method.slot as usize],
                            &headers,
                            &key,
                        );
                    }
                }
            }
            for alias in &snapshot.aliases {
                for observation in &alias.observations {
                    let headers =
                        BTreeSet::from([snapshot.files[observation.location.file.0].clone()]);
                    result.parameters(
                        snapshot_id,
                        observation.parameters.as_deref().unwrap_or(&[]),
                        &format!("__callback_alias_{}", component(&alias.name)),
                        public_name(&alias.name),
                        &[],
                        &headers,
                        &partial::Key::Alias(alias.name.clone()),
                    );
                }
            }
            for (id, value) in snapshot.values.iter().enumerate() {
                for observation in &value.observations {
                    if let ValueKind::Function { parameters, .. } = &observation.kind {
                        let headers =
                            BTreeSet::from([snapshot.files[observation.location.file.0].clone()]);
                        result.parameters(
                            snapshot_id,
                            parameters,
                            &format!("__callback_function_{}", component(&value.name)),
                            public_name(&value.name),
                            &[],
                            &headers,
                            &partial::Key::of(snapshot, DeclarationId::Value(ValueId(id))),
                        );
                    }
                }
            }
        }
        Ok(result)
    }

    pub(super) fn bind<'m>(
        &self,
        resolution: &Resolution<'_>,
        plan: &Plan,
        references: &References<'m>,
        bindings: &mut references::Bindings<'m>,
    ) -> Result<(), Error> {
        let target = resolution.snapshots[0].target;
        for (snapshot_id, snapshot) in resolution.snapshots.iter().enumerate() {
            for observation in &snapshot.observations {
                let Some(definition) = &observation.definition else {
                    continue;
                };
                let family = plan.family(snapshot_id, observation.record);
                let Some(metadata) = bindings.records.get(&family).copied() else {
                    continue;
                };
                for field in &definition.fields {
                    if let Some(expected) =
                        metadata.fields().find(|value| value.name() == field.name)
                    {
                        self.bind_type(
                            field.callback.as_ref(),
                            expected.ty(),
                            references,
                            target,
                            bindings,
                        )?;
                    }
                }
                for method in &definition.methods {
                    if let ValueKind::Function { parameters, .. } = &method.observation.kind
                        && let Some(expected) =
                            metadata.methods().find(|value| value.name() == method.name)
                    {
                        self.bind_parameters(
                            parameters,
                            &expected.signature(&[]).types,
                            references,
                            target,
                            bindings,
                        )?;
                    }
                }
            }
            for value in &snapshot.values {
                let Some(Item::Fn(metadata)) = bindings.values.get(&value.name).copied() else {
                    continue;
                };
                for observation in &value.observations {
                    if let ValueKind::Function { parameters, .. } = &observation.kind {
                        self.bind_parameters(
                            parameters,
                            &metadata.signature(&[]).types,
                            references,
                            target,
                            bindings,
                        )?;
                    }
                }
            }
            for alias in &snapshot.aliases {
                let Some(metadata) = bindings.aliases.get(&alias.name).copied() else {
                    continue;
                };
                let Some(method) = metadata.methods().find(|method| method.name() == "Invoke")
                else {
                    continue;
                };
                for observation in &alias.observations {
                    self.bind_parameters(
                        callback_parameters(snapshot, observation).unwrap_or(&[]),
                        &method.signature(&[]).types,
                        references,
                        target,
                        bindings,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn bind_parameters<'m>(
        &self,
        parameters: &[Parameter],
        types: &[MetadataType],
        references: &References<'m>,
        target: Target,
        bindings: &mut references::Bindings<'m>,
    ) -> Result<(), Error> {
        for (parameter, ty) in parameters.iter().zip(types) {
            self.bind_type(
                parameter.callback.as_ref(),
                ty.clone(),
                references,
                target,
                bindings,
            )?;
        }
        Ok(())
    }

    fn bind_type<'m>(
        &self,
        parameters: Option<&Vec<Parameter>>,
        mut ty: MetadataType,
        references: &References<'m>,
        target: Target,
        bindings: &mut references::Bindings<'m>,
    ) -> Result<(), Error> {
        let Some(parameters) = parameters else {
            return Ok(());
        };
        let Some(name) = self.names.get(&std::ptr::from_ref(parameters)) else {
            return Ok(());
        };
        while let MetadataType::PtrMut(inner, _)
        | MetadataType::PtrConst(inner, _)
        | MetadataType::ArrayFixed(inner, _) = ty
        {
            ty = *inner;
        }
        let (MetadataType::ClassName(full_name) | MetadataType::ValueName(full_name)) = ty else {
            return Err(Error(format!(
                "external inline callback `{name}` requires a named metadata owner"
            )));
        };
        let bit = match target {
            Target::X86 => 1,
            Target::X64 => 2,
            Target::Arm64 => 4,
        };
        let candidates = references
            .metadata
            .get(&full_name.namespace, &full_name.name)
            .filter(|definition| definition.arches() == 0 || definition.arches() & bit != 0)
            .collect::<Vec<_>>();
        let [metadata] = candidates.as_slice() else {
            return Err(Error(format!(
                "external inline callback `{name}` has no unique metadata owner"
            )));
        };
        if bindings
            .inline_callbacks
            .insert(name.clone(), *metadata)
            .is_some_and(|previous| previous != *metadata)
        {
            return Err(Error(format!(
                "external inline callback `{name}` changes metadata ownership"
            )));
        }
        let signature = reference_values::callback_signature(*metadata)?;
        self.bind_parameters(parameters, &signature.types, references, target, bindings)
    }

    #[allow(clippy::too_many_arguments)]
    fn parameters(
        &mut self,
        snapshot: usize,
        parameters: &'a [Parameter],
        owner: &str,
        public_owner: &str,
        order: &[usize],
        headers: &BTreeSet<String>,
        key: &partial::Key,
    ) {
        for (index, parameter) in parameters.iter().enumerate() {
            self.add(
                snapshot,
                parameter.written,
                parameter.canonical,
                parameter.callback.as_ref(),
                format!("{owner}_parameter_{index}"),
                public_owner,
                order.iter().copied().chain([index]).collect(),
                headers,
                key,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        snapshot: usize,
        written: TypeId,
        canonical: TypeId,
        parameters: Option<&'a Vec<Parameter>>,
        name: String,
        owner: &str,
        order: Vec<usize>,
        headers: &BTreeSet<String>,
        key: &partial::Key,
    ) {
        let Some(parameters) = parameters.filter(|value| resolve::callback_has_contracts(value))
        else {
            return;
        };
        self.names
            .insert(std::ptr::from_ref(parameters), name.clone());
        self.parameters(snapshot, parameters, &name, owner, &order, headers, key);
        self.entries.push(Entry {
            snapshot,
            written,
            canonical,
            parameters,
            name,
            owner: owner.to_string(),
            order,
            headers: headers.clone(),
            key: key.clone(),
        });
    }
}

/// Keeps native ownership separate from bindgen's flattened name and anonymous sibling ordinal.
pub(super) fn record_names(
    snapshot_id: usize,
    snapshot: &Snapshot,
    plan: &Plan,
    record: RecordId,
) -> (String, String) {
    let name = &plan.names[plan.family(snapshot_id, record)];
    let Some(owner) = snapshot.records[record.0].owner else {
        return (
            format!("__callback_record_{}", component(name)),
            public_name(name).to_string(),
        );
    };
    let (identity, parent) = record_names(snapshot_id, snapshot, plan, owner.record);
    if let Some(position) = owner.field {
        let ordinal = plan.children[snapshot_id][owner.record.0]
            .iter()
            .filter_map(|child| {
                snapshot.records[child.0]
                    .owner
                    .and_then(|owner| owner.field)
            })
            .filter(|field| *field < position)
            .count();
        let definition = snapshot.records[owner.record.0]
            .observations
            .iter()
            .find_map(|id| snapshot.observations[id.0].definition.as_ref())
            .unwrap();
        let field = &definition.fields[position].name;
        let identity = if field.is_empty() {
            format!("{identity}_anonymous_{ordinal}")
        } else {
            format!("{identity}_field_{}", component(field))
        };
        (identity, format!("{parent}_{ordinal}"))
    } else {
        let leaf = name.rsplit('/').next().unwrap();
        (
            format!("{identity}_type_{}", component(leaf)),
            format!("{parent}_{leaf}"),
        )
    }
}

/// Allocate once for the complete target set. Identity, ordering, and public spelling stay separate.
pub(super) fn allocate(
    callbacks: &mut BTreeMap<Target, InlineCallbacks<'_>>,
    reserved: HashSet<String>,
) {
    let mut owners = BTreeMap::new();
    for (&target, callbacks) in callbacks.iter() {
        for entry in &callbacks.entries {
            let order = (entry.owner.clone(), target, entry.order.clone());
            owners
                .entry(entry.name.clone())
                .and_modify(|previous| {
                    if order < *previous {
                        *previous = order.clone();
                    }
                })
                .or_insert(order);
        }
    }
    let mut owners: Vec<_> = owners.into_iter().collect();
    owners.sort_by(|(a, x), (b, y)| x.cmp(y).then_with(|| a.cmp(b)));
    let mut used = reserved;
    let mut next = HashMap::new();
    let mut names = HashMap::new();
    for (identity, (owner, _, _)) in owners {
        let ordinal = next.entry(owner.clone()).or_insert(0usize);
        loop {
            let name = format!("{owner}_{ordinal}");
            *ordinal += 1;
            if used.insert(name.clone()) {
                names.insert(identity, name);
                break;
            }
        }
    }
    for callbacks in callbacks.values_mut() {
        for name in callbacks.names.values_mut() {
            *name = names[name].clone();
        }
        for entry in &mut callbacks.entries {
            entry.name = names[&entry.name].clone();
        }
    }
}

fn prototype(snapshot: &Snapshot, mut ty: TypeId) -> Result<WrittenFunction<'_>, Error> {
    loop {
        match snapshot.types[ty.0].kind {
            TypeKind::Array { element, .. } => ty = element,
            TypeKind::Pointer(inner) => ty = inner,
            _ => return written_function(snapshot, ty),
        }
    }
}

impl Projector<'_, '_> {
    pub(super) fn inline_type(
        &self,
        ty: MetadataType,
        parameters: Option<&Vec<Parameter>>,
    ) -> Result<MetadataType, Error> {
        let Some(name) = parameters.and_then(|parameters| {
            self.inline_callbacks
                .names
                .get(&std::ptr::from_ref(parameters))
        }) else {
            return Ok(ty);
        };
        fn replace(ty: MetadataType, callback: &MetadataType) -> Result<MetadataType, Error> {
            Ok(match ty {
                MetadataType::FnPtr(_) | MetadataType::ClassName(_) => callback.clone(),
                MetadataType::PtrMut(inner, count) => {
                    MetadataType::PtrMut(Box::new(replace(*inner, callback)?), count)
                }
                MetadataType::PtrConst(inner, count) => {
                    MetadataType::PtrConst(Box::new(replace(*inner, callback)?), count)
                }
                MetadataType::ArrayFixed(inner, count) => {
                    MetadataType::ArrayFixed(Box::new(replace(*inner, callback)?), count)
                }
                _ => {
                    return Err(Error(
                        "inline callback has no metadata prototype owner".into(),
                    ));
                }
            })
        }
        let callback = self.external.inline_callbacks.get(name).map_or_else(
            || MetadataType::class_named(self.namespace, name),
            |definition| references::metadata_type(*definition),
        );
        replace(ty, &callback)
    }

    pub(super) fn publish_inline_callbacks(
        &self,
        target: Target,
        declarations: &mut BTreeMap<PublicName, Declaration>,
        rejected: &mut Option<&mut partial::Issues>,
    ) -> Result<(), Error> {
        for entry in &self.inline_callbacks.entries {
            let result = (|| {
                let snapshot = self.resolution.snapshots[entry.snapshot];
                let written = prototype(snapshot, entry.written)?;
                let function = prototype(snapshot, entry.canonical)?.prototype;
                let external = self.external.inline_callbacks.get(&entry.name).copied();
                let names = if let Some(metadata) = external {
                    let method = metadata
                        .methods()
                        .find(|method| method.name() == "Invoke")
                        .ok_or_else(|| {
                            Error("external inline callback has no Invoke method".into())
                        })?;
                    let parameters = method
                        .params_by_sequence(entry.parameters.len())
                        .map_err(|error| Error(error.to_string()))?;
                    parameters
                        .params()
                        .iter()
                        .enumerate()
                        .map(|(index, parameter)| {
                            parameter.map_or_else(
                                || format!("param{index}"),
                                |parameter| parameter.name().to_string(),
                            )
                        })
                        .collect::<Vec<_>>()
                } else {
                    self.inline_callbacks
                        .entries
                        .iter()
                        .filter(|other| other.name == entry.name)
                        .map(|other| parameter_names(other.parameters, true))
                        .min()
                        .unwrap()
                };
                let mut body = self.callback(
                    entry.snapshot,
                    function,
                    written,
                    external.map_or(entry.name.as_str(), |value| value.name()),
                    Some(CallbackDeclaration {
                        parameters: entry.parameters,
                        names: Some(&names),
                    }),
                    annotations::function(written.prototype, &[]),
                )?;
                if let Some(metadata) = external {
                    self.validate_inline_callback(target, metadata, &mut body)?;
                }
                Ok(body)
            })();
            match result {
                Ok(_) if self.external.inline_callbacks.contains_key(&entry.name) => {}
                Ok(body) => publish(
                    declarations,
                    target,
                    &entry.name,
                    body,
                    entry.headers.clone(),
                    vec![entry.key.clone()],
                    PublishedKind::Alias,
                )?,
                Err(error) => reject(rejected, [entry.key.clone()], error)?,
            }
        }
        Ok(())
    }

    fn validate_inline_callback(
        &self,
        target: Target,
        metadata: TypeDef<'_>,
        body: &mut Body,
    ) -> Result<(), Error> {
        let signature = reference_values::callback_signature(metadata)?;
        let convention = match signature.flags {
            windows_metadata::MethodCallAttributes::C => CallingConvention::C,
            windows_metadata::MethodCallAttributes::STDCALL => CallingConvention::Stdcall,
            _ => return Err(Error("unsupported external inline callback ABI".into())),
        };
        body.canonicalize_abi(target, convention);
        let rendered = windows_rdl::emit::write_item(self.namespace, Item::Type(metadata))
            .map_err(|error| Error(error.to_string()))?;
        let [(_, expected)] = rendered.as_slice() else {
            return Err(Error(
                "external inline callback has no unique declaration".into(),
            ));
        };
        if reference_values::declaration_key(body.tokens())
            != reference_values::declaration_key(expected.clone())
        {
            return Err(Error(format!(
                "external inline callback `{}` declaration differs from metadata",
                metadata.name()
            )));
        }
        Ok(())
    }
}
