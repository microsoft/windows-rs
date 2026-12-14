use super::*;
use std::path::{Path, PathBuf};

/// An error encountered while reading, combining, or writing metadata.
pub struct Error(String);

impl Error {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl std::error::Error for Error {}

impl std::fmt::Debug for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "\nerror: {}", self.0)
    }
}

/// A builder for combining winmd files.
#[derive(Default)]
pub struct Merger {
    input: Vec<PathBuf>,
    /// `(path, arch_bits)` where bits are 1=X86, 2=X64, 4=Arm64.
    arch_inputs: Vec<(PathBuf, i32)>,
    output: PathBuf,
    assembly_name: Option<String>,
    union_enums: bool,
}

impl Merger {
    /// Creates an empty merge configuration.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an input winmd file.
    pub fn input(&mut self, input: impl AsRef<Path>) -> &mut Self {
        self.input.push(input.as_ref().to_path_buf());
        self
    }

    /// Adds input winmd files.
    pub fn inputs<I, S>(&mut self, inputs: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<Path>,
    {
        for input in inputs {
            self.input(input);
        }
        self
    }

    /// Adds an architecture-tagged input winmd file.
    pub fn arch_input(&mut self, path: impl AsRef<Path>, arch: i32) -> &mut Self {
        self.arch_inputs.push((path.as_ref().to_path_buf(), arch));
        self
    }

    /// Unions same-named enums across inputs into a single enum, deduplicating members.
    ///
    /// Without this, two inputs that each define an enum with the same namespace and name
    /// produce two `TypeDef` rows. `tool-win32` uses this to reconcile a value type an `um`
    /// header truncates (for example `FILE_INFORMATION_CLASS`) with the complete `km`
    /// definition, yielding one enum carrying every member.
    pub fn union_enums(&mut self) -> &mut Self {
        self.union_enums = true;
        self
    }

    /// Sets the output winmd path.
    pub fn output(&mut self, output: impl AsRef<Path>) -> &mut Self {
        self.output = output.as_ref().to_path_buf();
        self
    }

    /// Sets the assembly name independently of the output file name.
    pub fn assembly_name(&mut self, name: impl Into<String>) -> &mut Self {
        self.assembly_name = Some(name.into());
        self
    }

    /// Combines the configured inputs and writes the output winmd.
    ///
    /// Returns an error when the output is missing, an input cannot be read, or the metadata
    /// cannot be merged.
    pub fn merge(&self) -> Result<(), Error> {
        if self.output.as_os_str().is_empty() {
            return Err(Error::new("output is required"));
        }

        let name = if let Some(name) = &self.assembly_name {
            name.as_str()
        } else {
            self.output
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(|| {
                    Error::new(format!("invalid output path `{}`", self.output.display()))
                })?
        };

        let files = read_inputs(&self.input)?;
        let index = reader::Index::new(files);

        let mut file = Output::new(name);
        let module_name = self
            .output
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| {
                Error::new(format!("invalid output path `{}`", self.output.display()))
            })?;
        file.set_module_name(module_name);

        if self.union_enums {
            let mut groups: BTreeMap<(String, String), Vec<reader::TypeDef<'_>>> = BTreeMap::new();
            for ty in index.types() {
                groups
                    .entry((ty.namespace().to_string(), ty.name().to_string()))
                    .or_default()
                    .push(ty);
            }

            for copies in groups.values() {
                // The per-namespace `Apis` container is defined by both the `um` and `km` inputs;
                // union its fields and methods so both function/constant surfaces survive. Each
                // member keeps its own arch tag, so no arch sub-grouping applies here.
                if copies
                    .iter()
                    .all(|ty| ty.category() == reader::TypeCategory::Class)
                {
                    write_class_union(&mut file, &index, copies);
                    continue;
                }

                // Sub-group by architecture so arch-specific variants (an enum whose members
                // differ per arch, like `INTERLOCKED_RESULT`) are never unioned across arches;
                // each arch keeps its own copy, tagged as the inputs had it.
                let mut by_arch: BTreeMap<i32, Vec<reader::TypeDef<'_>>> = BTreeMap::new();
                for copy in copies {
                    by_arch
                        .entry(type_arch_bits(*copy))
                        .or_default()
                        .push(*copy);
                }

                for arch_copies in by_arch.values() {
                    if arch_copies
                        .iter()
                        .all(|ty| ty.category() == reader::TypeCategory::Enum)
                    {
                        write_enum_union(&mut file, arch_copies)?;
                    } else {
                        // Remaining non-enum collisions are not expected within one arch (the `km`
                        // scrape excludes reference types other than extended enums); keep the
                        // first deterministically.
                        write_type(&mut file, &index, arch_copies[0], None, None, None);
                    }
                }
            }
        } else {
            let mut types: Vec<reader::TypeDef<'_>> = index.types().collect();
            types.sort_by_cached_key(|ty| (ty.namespace(), ty.name()));

            for ty in types {
                write_type(&mut file, &index, ty, None, None, None);
            }
        }

        if !self.arch_inputs.is_empty() {
            let all_arches_mask: i32 = self.arch_inputs.iter().fold(0, |acc, (_, arch)| acc | arch);

            let mut arch_groups: Vec<(reader::Index, i32)> =
                Vec::with_capacity(self.arch_inputs.len());
            for (path, arch_bits) in &self.arch_inputs {
                let files = read_inputs(std::slice::from_ref(path))?;
                arch_groups.push((reader::Index::new(files), *arch_bits));
            }

            let mut groups: BTreeMap<
                (String, String),
                Vec<(&reader::Index, reader::TypeDef<'_>, i32)>,
            > = BTreeMap::new();
            for (idx, arch_bits) in &arch_groups {
                for ty in idx.types() {
                    groups
                        .entry((ty.namespace().to_string(), ty.name().to_string()))
                        .or_default()
                        .push((idx, ty, *arch_bits));
                }
            }

            for copies in groups.values() {
                let (idx, ty, _) = copies[0];
                if ty.category() == reader::TypeCategory::Class {
                    // Apis members can diverge by arch; union them instead of taking one copy.
                    write_type_arch_merged(&mut file, idx, ty, copies, all_arches_mask);
                } else if let Some(signature) = merge_native_sized_callback(copies) {
                    let bits = copies.iter().fold(0, |acc, (_, _, bits)| acc | bits);
                    let arch = if bits == all_arches_mask { 0 } else { bits };
                    write_type(&mut file, idx, ty, None, Some(arch), Some(&signature));
                } else {
                    // Split value types by shape so arch-specific layouts are not lost.
                    let mut by_sig: Vec<(String, &reader::Index, reader::TypeDef, i32)> = vec![];
                    for (cidx, c, bits) in copies {
                        let sig = type_sig(cidx, *c);
                        if let Some(entry) = by_sig.iter_mut().find(|(s, ..)| *s == sig) {
                            entry.3 |= *bits;
                        } else {
                            by_sig.push((sig, cidx, *c, *bits));
                        }
                    }
                    for (_, cidx, c, bits) in &by_sig {
                        let arch = if *bits == all_arches_mask { 0 } else { *bits };
                        write_type(&mut file, cidx, *c, None, Some(arch), None);
                    }
                }
            }
        }

        let bytes = file.file.into_stream();
        std::fs::write(&self.output, bytes)
            .map_err(|e| Error::new(format!("failed to write `{}`: {e}", self.output.display())))
    }
}

/// The output file along with lookups that span the merged types.
struct Output {
    file: writer::File,
    // Maps an input attribute constructor, keyed by its index address and row, to its output
    // `MemberRef` and signature. Every input index outlives the output.
    ctors: FxHashMap<(usize, usize, usize, usize), (writer::MemberRef, Signature)>,
    // Maps an input field or method signature, keyed by its index address and blob, to its output
    // blob. Input files share identical signature blobs, so this avoids decoding and re-encoding
    // each repeat.
    signatures: FxHashMap<SignatureKey, writer::BlobId>,
    // Maps an input attribute value, keyed by its constructor key and blob, to its output blob.
    values: FxHashMap<(usize, usize, usize, usize), writer::BlobId>,
}

type SignatureKey = (usize, usize, usize, bool);

impl Output {
    fn new(name: &str) -> Self {
        Self {
            file: writer::File::new(name),
            ctors: Default::default(),
            signatures: Default::default(),
            values: Default::default(),
        }
    }

    fn signature_key<'a, R: AsRow<'a>>(row: R, column: usize, method: bool) -> SignatureKey {
        let raw = row.to_row();
        (
            std::ptr::from_ref(raw.index) as usize,
            raw.file,
            row.usize(column),
            method,
        )
    }

    fn field_signature(&mut self, field: reader::Field) -> writer::BlobId {
        let key = Self::signature_key(field, 2, false);
        if let Some(signature) = self.signatures.get(&key) {
            return *signature;
        }
        let signature = self.file.FieldSig(&field.ty());
        self.signatures.insert(key, signature);
        signature
    }

    fn method_signature(&mut self, method: reader::MethodDef, generics: &[Type]) -> writer::BlobId {
        // Generic parameters are substituted while decoding, so only cache non-generic contexts.
        if !generics.is_empty() {
            return self.file.MethodDefSig(&method.signature(generics));
        }
        let key = Self::signature_key(method, 4, true);
        if let Some(signature) = self.signatures.get(&key) {
            return *signature;
        }
        let signature = self.file.MethodDefSig(&method.signature(&[]));
        self.signatures.insert(key, signature);
        signature
    }

    /// Copies an input attribute, converting its constructor once per input row.
    fn attribute(&mut self, parent: writer::HasAttribute, attribute: reader::Attribute) {
        let ctor = attribute.ctor();
        let row = match ctor {
            reader::AttributeType::MethodDef(row) => row.to_row(),
            reader::AttributeType::MemberRef(row) => row.to_row(),
        };
        let key = (
            std::ptr::from_ref(row.index) as usize,
            ctor.encode(),
            row.file,
            row.pos,
        );

        let (ctor_ref, signature) = match self.ctors.entry(key) {
            hash_map::Entry::Occupied(entry) => entry.into_mut(),
            hash_map::Entry::Vacant(entry) => {
                let ty = ctor.parent();
                let parent =
                    writer::MemberRefParent::TypeRef(self.file.TypeRef(ty.namespace(), ty.name()));
                let signature = ctor.signature(&[]);
                let ctor_ref = self.file.MemberRef(".ctor", &signature, parent);
                entry.insert((ctor_ref, signature))
            }
        };
        let ctor_ref = writer::AttributeType::MemberRef(*ctor_ref);

        // The value encoding depends only on the constructor and the input blob.
        let value_key = (key.0, key.1, key.2, attribute.usize(2));
        let value = match self.values.entry(value_key) {
            hash_map::Entry::Occupied(entry) => *entry.get(),
            hash_map::Entry::Vacant(entry) => {
                *entry.insert(self.file.AttributeValue(&attribute.value_with(signature)))
            }
        };

        self.file.AttributeRow(parent, ctor_ref, value);
    }
}

impl std::ops::Deref for Output {
    type Target = writer::File;

    fn deref(&self) -> &Self::Target {
        &self.file
    }
}

impl std::ops::DerefMut for Output {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.file
    }
}

fn read_inputs(inputs: &[PathBuf]) -> Result<Vec<reader::File>, Error> {
    let mut result = vec![];

    for input in inputs {
        if input.is_dir() {
            let prev_len = result.len();

            let entries = std::fs::read_dir(input).map_err(|e| {
                Error::new(format!(
                    "failed to read directory `{}`: {e}",
                    input.display()
                ))
            })?;

            for entry in entries.flatten() {
                let entry_path = entry.path();

                if entry_path.is_file()
                    && entry_path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("winmd"))
                {
                    let file = reader::File::read(&entry_path).ok_or_else(|| {
                        Error::new(format!("failed to read `{}`", entry_path.display()))
                    })?;
                    result.push(file);
                }
            }

            if result.len() == prev_len {
                return Err(Error::new(format!(
                    "no .winmd files found in directory `{}`",
                    input.display()
                )));
            }
        } else {
            let file = reader::File::read(input)
                .ok_or_else(|| Error::new(format!("failed to read `{}`", input.display())))?;
            result.push(file);
        }
    }

    Ok(result)
}

/// Writes a `TypeDef`, using `arch_override` to replace any existing arch attribute.
fn write_type(
    file: &mut Output,
    index: &reader::Index,
    def: reader::TypeDef,
    outer: Option<writer::TypeDef>,
    arch_override: Option<i32>,
    signature_override: Option<&Signature>,
) {
    let extends = def
        .extends()
        .map(|extends| {
            writer::TypeDefOrRef::TypeRef(file.TypeRef(extends.namespace(), extends.name()))
        })
        .unwrap_or_default();

    debug_assert!(
        !def.flags().is_nested() || def.namespace().is_empty(),
        "nested type should have empty namespace"
    );
    debug_assert!(
        def.flags().is_nested() || !def.namespace().is_empty(),
        "non-nested type should have non-empty namespace"
    );

    let type_def = file.TypeDef(def.namespace(), def.name(), extends, def.flags());

    if let Some(outer) = outer {
        file.NestedClass(type_def, outer);
    }

    for field in def.fields() {
        write_field(file, field, None);
    }

    let generics: Vec<_> = def
        .generic_params()
        .map(|param| Type::Generic(param.name().to_string(), param.sequence()))
        .collect();

    write_attributes(
        file,
        writer::HasAttribute::TypeDef(type_def),
        def,
        arch_override,
    );

    for map in def.interface_impls() {
        let interface_impl = file.InterfaceImpl(type_def, &map.interface(&generics));
        write_attributes(
            file,
            writer::HasAttribute::InterfaceImpl(interface_impl),
            map,
            None,
        );
    }

    for generic in def.generic_params() {
        file.GenericParam(
            generic.name(),
            writer::TypeOrMethodDef::TypeDef(type_def),
            generic.sequence(),
            generic.flags(),
        );
    }

    let is_winrt_class = def.category() == reader::TypeCategory::Class
        && def.flags().contains(TypeAttributes::WindowsRuntime);

    if !is_winrt_class {
        for method in def.methods() {
            write_method(
                file,
                method,
                &generics,
                None,
                signature_override.filter(|_| method.name() == "Invoke"),
            );
        }
    }

    if let Some(class_layout) = def.class_layout() {
        file.ClassLayout(
            type_def,
            class_layout.packing_size(),
            class_layout.class_size(),
        );
    }

    for inner_def in index.nested(def) {
        debug_assert!(inner_def.namespace().is_empty());
        debug_assert!(inner_def.flags().is_nested());
        write_type(file, index, inner_def, Some(type_def), arch_override, None);
    }
}

fn write_field(file: &mut Output, field: reader::Field, arch_override: Option<i32>) {
    let signature = file.field_signature(field);
    let field_def = file.FieldRow(field.name(), signature, field.flags());
    if let Some(offset) = field.offset() {
        file.FieldLayout(field_def, offset);
    }
    if let Some(constant) = field.constant() {
        file.Constant(writer::HasConstant::Field(field_def), &constant.value());
    }
    write_attributes(
        file,
        writer::HasAttribute::Field(field_def),
        field,
        arch_override,
    );
}

/// Returns the `SupportedArchitectureAttribute` bits on a type, or 0 (arch-neutral) if absent.
fn type_arch_bits(def: reader::TypeDef) -> i32 {
    for attribute in def.attributes() {
        let ty = attribute.ctor().parent();
        if ty.namespace() == "Windows.Win32.Metadata"
            && ty.name() == "SupportedArchitectureAttribute"
            && let Some((_, Value::I32(bits))) = attribute.value().first()
        {
            return *bits;
        }
    }
    0
}

/// Extracts the integer value of an enum member for comparison, or `None` for non-integer values.
fn enum_member_i64(value: &Value) -> Option<i64> {
    match value {
        Value::U8(v) => Some(*v as i64),
        Value::I8(v) => Some(*v as i64),
        Value::U16(v) => Some(*v as i64),
        Value::I16(v) => Some(*v as i64),
        Value::U32(v) => Some(*v as i64),
        Value::I32(v) => Some(*v as i64),
        Value::U64(v) => Some(*v as i64),
        Value::I64(v) => Some(*v),
        _ => None,
    }
}

/// Unions same-named class copies (the per-namespace `Apis` container) into one, combining every
/// copy's fields and methods. Each member keeps its own attributes, including any arch tag the
/// input winmd already applied, so the `um` and `km` function/constant surfaces both survive.
fn write_class_union(file: &mut Output, index: &reader::Index, copies: &[reader::TypeDef]) {
    let def = copies[0];

    let extends = def
        .extends()
        .map(|extends| {
            writer::TypeDefOrRef::TypeRef(file.TypeRef(extends.namespace(), extends.name()))
        })
        .unwrap_or_default();
    let type_def = file.TypeDef(def.namespace(), def.name(), extends, def.flags());

    write_attributes(file, writer::HasAttribute::TypeDef(type_def), def, None);

    let generics: Vec<_> = def
        .generic_params()
        .map(|param| Type::Generic(param.name().to_string(), param.sequence()))
        .collect();

    let mut seen_fields: HashSet<String> = HashSet::new();
    for copy in copies {
        for field in copy.fields() {
            let key = field_sig(field, false);
            if seen_fields.insert(key) {
                write_field(file, field, None);
            }
        }
    }

    let mut seen_methods: HashSet<String> = HashSet::new();
    for copy in copies {
        for method in copy.methods() {
            let key = method_sig(method, &generics, false);
            if seen_methods.insert(key) {
                write_method(file, method, &generics, None, None);
            }
        }
    }

    for inner_def in index.nested(def) {
        write_type(file, index, inner_def, Some(type_def), None, None);
    }
}

/// Returns `true` if the member name marks a trailing count sentinel in the NT naming style.
///
/// These enums terminate with a member whose value equals the member count, not a real value.
/// A truncated projection carries a smaller sentinel; the fuller definition carries a larger
/// one. The sentinel is the only member allowed to disagree across copies of the same enum.
///
/// The match is limited to the NT sentinel spellings - a `Max` prefix (`MaxKeySetInfoClass`,
/// `MaximumInterfaceType`) or a PascalCase `Maximum` suffix (`PowerSystemMaximum`,
/// `FileMaximumInformation`). A broader `contains("Max")` would also treat the many real enum
/// values that merely contain `MAX`/`_MAX` (`IPPROTO_MAX`, `WBEM_MAX_PATH`, `MaxPayload128Bytes`)
/// as tolerable, silently masking a genuine value conflict.
fn is_max_sentinel(name: &str) -> bool {
    name.starts_with("Max") || name.ends_with("Maximum") || name.ends_with("MaximumInformation")
}

/// Unions same-named enum copies into one enum carrying every member.
///
/// A `um` header often projects a value type in truncated or partial form while the `km` scrape
/// emits more of it; neither is guaranteed to be a superset (for example `THREADINFOCLASS`, where
/// `um` contributes `ThreadNameInformation` that `km` omits). The fullest copy sets the member
/// order, the type flags, and the attributes; members other copies add are appended. A member
/// shared by two copies must agree on its value, except for the trailing `Max*` count sentinel,
/// whose value legitimately grows with the member count. Any other disagreement is a real
/// metadata conflict and is rejected.
fn write_enum_union(file: &mut Output, copies: &[reader::TypeDef]) -> Result<(), Error> {
    let base = *copies
        .iter()
        .max_by_key(|copy| copy.fields().count())
        .unwrap();

    let base_members: HashMap<String, Value> = base
        .fields()
        .filter_map(|field| {
            field
                .constant()
                .map(|c| (field.name().to_string(), c.value()))
        })
        .collect();

    // Members present in some copy but not the fullest one, kept in first-appearance order.
    let mut extra_order: Vec<String> = Vec::new();
    let mut extras: HashMap<String, reader::Field> = HashMap::new();

    let conflict = |field: reader::Field| {
        Error::new(format!(
            "enum `{}.{}` member `{}` has conflicting values across inputs",
            base.namespace(),
            base.name(),
            field.name()
        ))
    };

    for copy in copies {
        for field in copy.fields() {
            let Some(constant) = field.constant() else {
                continue;
            };
            let value = constant.value();

            if let Some(base_value) = base_members.get(field.name()) {
                if *base_value == value {
                    continue;
                }
                // The fullest copy's sentinel is authoritative (its count is the largest); a
                // smaller sentinel from a truncated copy is discarded.
                let tolerated = is_max_sentinel(field.name())
                    && matches!(
                        (enum_member_i64(base_value), enum_member_i64(&value)),
                        (Some(b), Some(v)) if b >= v
                    );
                if !tolerated {
                    return Err(conflict(field));
                }
                continue;
            }

            match extras.get(field.name()) {
                None => {
                    extra_order.push(field.name().to_string());
                    extras.insert(field.name().to_string(), field);
                }
                Some(existing) => {
                    let existing_value = existing.constant().unwrap().value();
                    if existing_value == value {
                        continue;
                    }
                    let keep_larger = is_max_sentinel(field.name())
                        && matches!(
                            (enum_member_i64(&existing_value), enum_member_i64(&value)),
                            (Some(a), Some(b)) if a != b
                        );
                    if !keep_larger {
                        return Err(conflict(field));
                    }
                    if enum_member_i64(&value) > enum_member_i64(&existing_value) {
                        extras.insert(field.name().to_string(), field);
                    }
                }
            }
        }
    }

    let extends = base
        .extends()
        .map(|extends| {
            writer::TypeDefOrRef::TypeRef(file.TypeRef(extends.namespace(), extends.name()))
        })
        .unwrap_or_default();

    let type_def = file.TypeDef(base.namespace(), base.name(), extends, base.flags());
    write_attributes(file, writer::HasAttribute::TypeDef(type_def), base, None);

    for field in base.fields() {
        write_field(file, field, None);
    }
    for name in &extra_order {
        write_field(file, extras[name], None);
    }

    Ok(())
}

fn write_method(
    file: &mut Output,
    method: reader::MethodDef,
    generics: &[Type],
    arch_override: Option<i32>,
    signature_override: Option<&Signature>,
) {
    let signature = if let Some(signature) = signature_override {
        file.MethodDefSig(signature)
    } else {
        file.method_signature(method, generics)
    };
    let method_def = file.MethodDefRow(
        method.name(),
        signature,
        method.flags(),
        method.impl_flags(),
    );
    for param_def in method.params() {
        let param = file.Param(param_def.name(), param_def.sequence(), param_def.flags());
        write_attributes(file, writer::HasAttribute::Param(param), param_def, None);
    }
    write_attributes(
        file,
        writer::HasAttribute::MethodDef(method_def),
        method,
        arch_override,
    );
    if let Some(impl_map) = method.impl_map() {
        file.ImplMap(
            method_def,
            impl_map.flags(),
            impl_map.import_name(),
            impl_map.import_scope().name(),
        );
    }
}

/// Reconciles an unmanaged callback whose SDK signature explicitly uses a native-sized integer on
/// at least one architecture and the same-width fixed integer on the others.
///
/// This is intentionally not a general `i32`/`i64` merge heuristic. The `isize`/`usize` spelling
/// supplies the semantic evidence, and each fixed integer must match that input's pointer width.
fn merge_native_sized_callback(
    copies: &[(&reader::Index, reader::TypeDef, i32)],
) -> Option<Signature> {
    if copies.len() < 2
        || copies
            .iter()
            .any(|(_, def, _)| !is_unmanaged_callback(*def))
    {
        return None;
    }

    let first_def = copies[0].1;
    if copies.iter().any(|(_, def, _)| {
        def.flags() != first_def.flags()
            || attributes_sig(*def, true) != attributes_sig(first_def, true)
    }) {
        return None;
    }

    let methods: Vec<_> = copies
        .iter()
        .map(|(_, def, bits)| {
            let mut methods = def.methods();
            let method = methods.next()?;
            (method.name() == "Invoke" && methods.next().is_none()).then_some((method, *bits))
        })
        .collect::<Option<_>>()?;

    let first = methods[0].0;
    if methods
        .iter()
        .any(|(method, _)| method_contract(*method, false) != method_contract(first, false))
    {
        return None;
    }

    let signatures: Vec<_> = methods
        .iter()
        .map(|(method, bits)| (method.signature(&[]), *bits))
        .collect();
    let flags = signatures[0].0.flags;
    if signatures.iter().any(|(signature, _)| {
        signature.flags != flags || signature.types.len() != signatures[0].0.types.len()
    }) {
        return None;
    }

    let (return_type, mut changed) = merge_native_sized_type(
        &signatures
            .iter()
            .map(|(signature, bits)| (&signature.return_type, *bits))
            .collect::<Vec<_>>(),
    )?;

    let mut types = Vec::with_capacity(signatures[0].0.types.len());
    for index in 0..signatures[0].0.types.len() {
        let (ty, position_changed) = merge_native_sized_type(
            &signatures
                .iter()
                .map(|(signature, bits)| (&signature.types[index], *bits))
                .collect::<Vec<_>>(),
        )?;
        changed |= position_changed;
        types.push(ty);
    }

    changed.then_some(Signature {
        flags,
        return_type,
        types,
    })
}

fn is_unmanaged_callback(def: reader::TypeDef) -> bool {
    def.category() == reader::TypeCategory::Delegate
        && def.attributes().any(|attribute| {
            let ty = attribute.ctor().parent();
            ty.namespace() == "System.Runtime.InteropServices"
                && ty.name() == "UnmanagedFunctionPointerAttribute"
        })
}

fn field_sig(field: reader::Field, arch_override: bool) -> String {
    format!(
        "{}|{:?}|{:?}|{:?}|{:?}|{}",
        field.name(),
        field.ty(),
        field.constant().map(|constant| constant.value()),
        field.offset(),
        field.flags(),
        attributes_sig(field, arch_override),
    )
}

fn method_sig(method: reader::MethodDef, generics: &[Type], arch_override: bool) -> String {
    format!(
        "{}|{:?}|{}",
        method.name(),
        method.signature(generics),
        method_contract(method, arch_override),
    )
}

// Keep the contract separate from the signature so native-sized callback reconciliation can
// compare the remaining published contract before normalizing integer widths.
fn method_contract(method: reader::MethodDef, arch_override: bool) -> String {
    let params: Vec<_> = method
        .params()
        .map(|param| {
            (
                param.name().to_string(),
                param.sequence(),
                param.flags(),
                attributes_sig(param, false),
            )
        })
        .collect();
    let import = method
        .impl_map()
        .map(|map| (map.flags(), map.import_name(), map.import_scope().name()));
    format!(
        "{:?}|{:?}|{params:?}|{import:?}|{}",
        method.flags(),
        method.impl_flags(),
        attributes_sig(method, arch_override),
    )
}

fn attributes_sig<'a, R: HasAttributes<'a>>(row: R, arch_override: bool) -> String {
    let attributes: Vec<_> = row
        .attributes()
        .filter_map(|attribute| {
            let ctor = attribute.ctor();
            let ty = ctor.parent();
            (!(arch_override
                && ty.namespace() == "Windows.Win32.Metadata"
                && ty.name() == "SupportedArchitectureAttribute"))
                .then(|| {
                    (
                        ty.namespace(),
                        ty.name(),
                        ctor.signature(&[]),
                        attribute.value(),
                    )
                })
        })
        .collect();
    format!("{attributes:?}")
}

fn merge_native_sized_type(copies: &[(&Type, i32)]) -> Option<(Type, bool)> {
    let first = copies.first()?.0;
    if copies.iter().all(|(ty, _)| *ty == first) {
        return Some((first.clone(), false));
    }

    if copies.iter().any(|(ty, _)| **ty == Type::ISize)
        && copies
            .iter()
            .all(|(ty, bits)| native_signed_compatible(ty, *bits))
    {
        return Some((Type::ISize, true));
    }
    if copies.iter().any(|(ty, _)| **ty == Type::USize)
        && copies
            .iter()
            .all(|(ty, bits)| native_unsigned_compatible(ty, *bits))
    {
        return Some((Type::USize, true));
    }
    None
}

fn native_signed_compatible(ty: &Type, bits: i32) -> bool {
    matches!(ty, Type::ISize)
        || matches!(
            (ty, pointer_width(bits)),
            (Type::I32, Some(32)) | (Type::I64, Some(64))
        )
}

fn native_unsigned_compatible(ty: &Type, bits: i32) -> bool {
    matches!(ty, Type::USize)
        || matches!(
            (ty, pointer_width(bits)),
            (Type::U32, Some(32)) | (Type::U64, Some(64))
        )
}

fn pointer_width(bits: i32) -> Option<u8> {
    match bits {
        1 => Some(32),
        2 | 4 => Some(64),
        _ => None,
    }
}

/// Unions arch-specific Apis members and tags members absent from some arches.
fn write_type_arch_merged(
    file: &mut Output,
    index: &reader::Index,
    def: reader::TypeDef,
    copies: &[(&reader::Index, reader::TypeDef, i32)],
    all_mask: i32,
) {
    let extends = def
        .extends()
        .map(|e| writer::TypeDefOrRef::TypeRef(file.TypeRef(e.namespace(), e.name())))
        .unwrap_or_default();
    let type_def = file.TypeDef(def.namespace(), def.name(), extends, def.flags());

    let generics: Vec<_> = def
        .generic_params()
        .map(|p| Type::Generic(p.name().to_string(), p.sequence()))
        .collect();

    write_attributes(file, writer::HasAttribute::TypeDef(type_def), def, Some(0));
    for map in def.interface_impls() {
        let interface_impl = file.InterfaceImpl(type_def, &map.interface(&generics));
        write_attributes(
            file,
            writer::HasAttribute::InterfaceImpl(interface_impl),
            map,
            None,
        );
    }
    for generic in def.generic_params() {
        file.GenericParam(
            generic.name(),
            writer::TypeOrMethodDef::TypeDef(type_def),
            generic.sequence(),
            generic.flags(),
        );
    }

    let mut fields: BTreeMap<String, (reader::Field, i32)> = BTreeMap::new();
    for (_, ty, bits) in copies {
        for field in ty.fields() {
            let key = field_sig(field, true);
            fields.entry(key).or_insert((field, 0)).1 |= bits;
        }
    }
    for (field, bits) in fields.into_values() {
        write_field(file, field, Some(if bits == all_mask { 0 } else { bits }));
    }

    let is_winrt_class = def.category() == reader::TypeCategory::Class
        && def.flags().contains(TypeAttributes::WindowsRuntime);
    if !is_winrt_class {
        let mut methods: BTreeMap<String, (reader::MethodDef, i32)> = BTreeMap::new();
        for (_, ty, bits) in copies {
            for method in ty.methods() {
                let key = method_sig(method, &generics, true);
                methods.entry(key).or_insert((method, 0)).1 |= bits;
            }
        }
        for (method, bits) in methods.into_values() {
            write_method(
                file,
                method,
                &generics,
                Some(if bits == all_mask { 0 } else { bits }),
                None,
            );
        }
    }

    if let Some(class_layout) = def.class_layout() {
        file.ClassLayout(
            type_def,
            class_layout.packing_size(),
            class_layout.class_size(),
        );
    }

    for inner_def in index.nested(def) {
        write_type(file, index, inner_def, Some(type_def), Some(0), None);
    }
}

/// Include member contracts, type attributes, layout, and nested shapes so architecture-specific
/// definitions do not collapse into one neutral definition.
fn type_sig(index: &reader::Index, def: reader::TypeDef) -> String {
    let fields: Vec<String> = def.fields().map(|field| field_sig(field, false)).collect();
    let methods: Vec<String> = def
        .methods()
        .map(|method| method_sig(method, &[], false))
        .collect();
    let layout = def
        .class_layout()
        .map(|l| (l.packing_size(), l.class_size()));
    let attributes = attributes_sig(def, true);
    // Recurse into nested shapes; outer fields reference only invariant nested leaf names.
    let nested: Vec<String> = index
        .nested(def)
        .map(|inner| format!("{}={}", inner.name(), type_sig(index, inner)))
        .collect();
    format!(
        "{fields:?}|{methods:?}|{layout:?}|{attributes}|{:?}|{nested:?}",
        def.flags()
    )
}

/// Copies attributes, optionally replacing `SupportedArchitectureAttribute`.
fn write_attributes<'a, R: HasAttributes<'a>>(
    file: &mut Output,
    parent: writer::HasAttribute,
    row: R,
    arch_override: Option<i32>,
) {
    for attribute in row.attributes() {
        let ctor = attribute.ctor();
        let ty = ctor.parent();

        if arch_override.is_some()
            && ty.namespace() == "Windows.Win32.Metadata"
            && ty.name() == "SupportedArchitectureAttribute"
        {
            continue;
        }

        file.attribute(parent, attribute);
    }

    if let Some(arch_bits) = arch_override
        && arch_bits != 0
    {
        write_supported_architecture_attr(file, parent, arch_bits);
    }
}

fn write_supported_architecture_attr(
    file: &mut Output,
    parent: writer::HasAttribute,
    arch_bits: i32,
) {
    let ns = "Windows.Win32.Metadata";
    let name = "SupportedArchitectureAttribute";

    let type_ref = writer::MemberRefParent::TypeRef(file.TypeRef(ns, name));

    let sig = Signature {
        flags: MethodCallAttributes::HASTHIS,
        return_type: Type::Void,
        types: vec![Type::I32],
    };

    let ctor_ref = file.MemberRef(".ctor", &sig, type_ref);

    file.Attribute(
        parent,
        writer::AttributeType::MemberRef(ctor_ref),
        &[(String::new(), Value::I32(arch_bits))],
    );
}
