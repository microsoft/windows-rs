use super::guid;
use super::*;
use syn::ext::IdentExt;

#[derive(PartialEq)]
pub(super) enum GuidMode {
    None,
    Explicit,
    Auto,
}

pub struct AttributeRef {
    pub type_name: metadata::TypeName,
    pub args: Vec<(String, metadata::Value)>,
}

pub(super) struct ExtentTypes<'a> {
    pub counts: &'a [metadata::Type],
    pub optional: &'a [bool],
    pub subject: &'a metadata::Type,
}

struct AttributeInfo {
    type_name: metadata::TypeName,
    constructors: Vec<Vec<metadata::Type>>,
    properties: Vec<(String, metadata::Type)>,
}

struct SplitArgs<'a> {
    positional: Vec<&'a syn::Expr>,
    named: Vec<(String, &'a syn::Expr)>,
}

fn collect_bitor_variants(expr: &syn::Expr) -> Option<Vec<String>> {
    let mut names = Vec::new();
    collect_bitor_variants_inner(expr, &mut names)?;
    if names.len() >= 2 { Some(names) } else { None }
}

fn collect_bitor_variants_inner(expr: &syn::Expr, names: &mut Vec<String>) -> Option<()> {
    match expr {
        syn::Expr::Binary(syn::ExprBinary {
            left,
            op: syn::BinOp::BitOr(_),
            right,
            ..
        }) => {
            collect_bitor_variants_inner(left, names)?;
            collect_bitor_variants_inner(right, names)?;
            Some(())
        }
        syn::Expr::Path(syn::ExprPath { path, .. })
            if path.leading_colon.is_none() && path.segments.len() == 1 =>
        {
            names.push(path.segments[0].ident.unraw_to_string());
            Some(())
        }
        _ => None,
    }
}

fn is_attribute_property(field: metadata::reader::Field) -> bool {
    let flags = field.flags();
    flags.contains(metadata::FieldAttributes::Public)
        && !flags.contains(metadata::FieldAttributes::Static)
        && !flags.contains(metadata::FieldAttributes::Literal)
        && !flags.contains(metadata::FieldAttributes::SpecialName)
}

impl Encoder<'_> {
    fn find_attribute_type(&self, path: &syn::Path) -> Option<AttributeInfo> {
        let name = self.find_attribute_name(path)?;
        self.find_in_reference(&name.namespace, &name.name)
            .or_else(|| self.find_in_index(&name.namespace, &name.name))
    }

    /// Resolves an attribute path to the attribute type it names, without decoding its members.
    fn find_attribute_name(&self, path: &syn::Path) -> Option<metadata::TypeName> {
        let attr_name = format!("{}Attribute", path.segments.last()?.ident.unraw());
        let found = |namespace: &str| {
            (self.has_reference_attribute(namespace, &attr_name)
                || self.has_index_attribute(namespace, &attr_name))
            .then(|| metadata::TypeName::named(namespace, &attr_name))
        };

        if path.segments.len() > 1 {
            let namespace: Vec<String> = path
                .segments
                .iter()
                .take(path.segments.len() - 1)
                .map(|s| s.ident.unraw_to_string())
                .collect();
            return found(&namespace.join("."));
        }

        let mut namespace = self.namespace;
        loop {
            if let Some(name) = found(namespace) {
                return Some(name);
            }
            match namespace.rsplit_once('.') {
                Some((parent, _)) => namespace = parent,
                None => break,
            }
        }

        self.file
            .uses
            .iter()
            .filter_map(glob_use_namespace)
            .find_map(|namespace| found(&namespace))
    }

    fn has_reference_attribute(&self, namespace: &str, attr_name: &str) -> bool {
        self.output.reference().is_some_and(|reference| {
            reference.get(namespace, attr_name).any(|typedef| {
                typedef.category() == metadata::reader::TypeCategory::Attribute
                    && (typedef.methods().any(|method| method.name() == ".ctor")
                        || typedef.fields().any(is_attribute_property))
            })
        })
    }

    fn has_index_attribute(&self, namespace: &str, attr_name: &str) -> bool {
        self.index
            .namespaces
            .get(namespace)
            .and_then(|namespace| namespace.types.get(attr_name))
            .and_then(|variants| variants.first())
            .is_some_and(|(_, item)| matches!(item, Item::Attribute(_)))
    }

    fn find_in_reference(&self, namespace: &str, attr_name: &str) -> Option<AttributeInfo> {
        let mut constructors = vec![];
        let mut properties = vec![];

        if let Some(reference) = self.output.reference() {
            for typedef in reference.get(namespace, attr_name) {
                if typedef.category() == metadata::reader::TypeCategory::Attribute {
                    for method in typedef.methods() {
                        if method.name() == ".ctor" {
                            let sig = method.signature(&[]);
                            constructors.push(sig.types);
                        }
                    }
                    for field in typedef.fields() {
                        if is_attribute_property(field) {
                            properties.push((field.name().to_string(), field.ty()));
                        }
                    }
                }
            }
        }

        if constructors.is_empty() && properties.is_empty() {
            None
        } else {
            Some(AttributeInfo {
                type_name: metadata::TypeName::named(namespace, attr_name),
                constructors,
                properties,
            })
        }
    }

    fn find_in_index(&self, namespace: &str, attr_name: &str) -> Option<AttributeInfo> {
        let (file, item) = *self
            .index
            .namespaces
            .get(namespace)?
            .types
            .get(attr_name)?
            .first()?;
        let Item::Attribute(attr_item) = item else {
            return None;
        };
        let scope = TypeScope {
            namespace,
            file,
            generics: &[],
        };

        let mut constructors = vec![];
        for method in &attr_item.methods {
            let types: Result<Vec<_>, _> = method
                .inputs
                .iter()
                .map(|arg| self.encode_type_in(&arg.ty, scope))
                .collect();
            if let Ok(types) = types {
                constructors.push(types);
            }
        }

        let mut properties = vec![];
        for (prop_name, prop_ty) in &attr_item.properties {
            if let Ok(ty) = self.encode_type_in(prop_ty, scope) {
                properties.push((prop_name.unraw_to_string(), ty));
            }
        }

        Some(AttributeInfo {
            type_name: metadata::TypeName::named(namespace, attr_name),
            constructors,
            properties,
        })
    }

    fn split_args<'a>(&self, args: &'a [syn::Expr]) -> Result<SplitArgs<'a>, Error> {
        let mut positional: Vec<&syn::Expr> = vec![];
        let mut named: Vec<(String, &syn::Expr)> = vec![];

        for arg in args {
            if let syn::Expr::Assign(syn::ExprAssign { left, right, .. }) = arg {
                if let syn::Expr::Path(syn::ExprPath { path, .. }) = left.as_ref()
                    && path.leading_colon.is_none()
                    && path.segments.len() == 1
                {
                    let name = path.segments[0].ident.unraw_to_string();
                    if named.iter().any(|(existing, _)| *existing == name) {
                        return self.err(left, "duplicate named attribute argument");
                    }
                    named.push((name, right.as_ref()));
                    continue;
                }
                return self.err(arg, "expected `name = value` for named attribute argument");
            }
            if !named.is_empty() {
                return self.err(
                    arg,
                    "positional attribute arguments must come before named arguments",
                );
            }
            positional.push(arg);
        }

        Ok(SplitArgs { positional, named })
    }

    fn resolve_attribute_args(
        &self,
        attr: &syn::Attribute,
        info: &AttributeInfo,
        positional: &[&syn::Expr],
        named: &[(String, &syn::Expr)],
    ) -> Result<Vec<(String, metadata::Value)>, Error> {
        let mut last_type_error: Option<Error> = None;
        let mut ctor_values: Option<Vec<(String, metadata::Value)>> = None;

        for types in &info.constructors {
            if types.len() != positional.len() {
                continue;
            }

            let mut values = vec![];
            let mut type_error: Option<Error> = None;

            for (ty, arg) in types.iter().zip(positional.iter()) {
                match self.encode_attr_value(ty, arg) {
                    Ok(v) => values.push((String::new(), v)),
                    Err(e) => {
                        type_error = Some(e);
                        break;
                    }
                }
            }

            match type_error {
                None => {
                    ctor_values = Some(values);
                    break;
                }
                Some(e) => last_type_error = Some(e),
            }
        }

        let Some(mut result) = ctor_values else {
            if let Some(err) = last_type_error {
                return Err(err);
            } else {
                return self.err(attr, "no matching attribute constructor found");
            }
        };

        for (name, value_expr) in named {
            let prop_ty = info
                .properties
                .iter()
                .find(|(pname, _)| pname == name)
                .map(|(_, ty)| ty)
                .ok_or_else(|| self.error(attr, &format!("attribute has no property `{name}`")))?;
            let value = self.encode_attr_value(prop_ty, value_expr)?;
            result.push((name.clone(), value));
        }

        Ok(result)
    }

    fn encode_attr_value(
        &self,
        ty: &metadata::Type,
        value: &syn::Expr,
    ) -> Result<metadata::Value, Error> {
        match ty {
            metadata::Type::String => match value {
                syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(s),
                    ..
                }) => Ok(metadata::Value::Utf8(s.value())),
                _ => self.err(value, "expected string literal"),
            },
            metadata::Type::ClassName(tn) if tn == ("System", "Type") => match value {
                syn::Expr::Path(syn::ExprPath { path, .. }) => self
                    .encode_path(path)?
                    .type_name()
                    .map(metadata::Value::TypeName)
                    .ok_or_else(|| {
                        self.error(value, "expected a primitive or nongeneric type name")
                    }),
                _ => self.err(value, "expected type path"),
            },
            metadata::Type::ValueName(tn) | metadata::Type::ClassName(tn) => {
                if let syn::Expr::Path(syn::ExprPath { path, .. }) = value
                    && path.leading_colon.is_none()
                    && path.segments.len() == 1
                {
                    let variant_name = path.segments[0].ident.unraw_to_string();
                    let inner = self.find_enum_variant_value(tn, &variant_name, value)?;
                    return Ok(metadata::Value::EnumValue(tn.clone(), Box::new(inner)));
                }
                if self.enum_is_flags(tn)
                    && let Some(names) = collect_bitor_variants(value)
                {
                    let mut combined: i32 = 0;
                    for name in &names {
                        let inner = self.find_enum_variant_value(tn, name, value)?;
                        let metadata::Value::I32(v) = inner else {
                            return self
                                .err(value, &format!("expected `{}` variant name", tn.name));
                        };
                        combined |= v;
                    }
                    return Ok(metadata::Value::EnumValue(
                        tn.clone(),
                        Box::new(metadata::Value::I32(combined)),
                    ));
                }
                if matches!(
                    value,
                    syn::Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Int(_),
                        ..
                    }) | syn::Expr::Unary(syn::ExprUnary {
                        op: syn::UnOp::Neg(_),
                        ..
                    })
                ) {
                    return Ok(metadata::Value::EnumValue(
                        tn.clone(),
                        Box::new(self.encode_value(ty, value)?),
                    ));
                }
                self.err(value, &format!("expected `{}` variant name", tn.name))
            }
            _ => self.encode_value(ty, value),
        }
    }

    fn enum_is_flags(&self, tn: &metadata::TypeName) -> bool {
        if let Some(reference) = self.output.reference() {
            for typedef in reference.get(&tn.namespace, &tn.name) {
                if typedef.category() == metadata::reader::TypeCategory::Enum
                    && metadata::HasAttributes::attributes(&typedef).any(|attr| {
                        attr.name() == "FlagsAttribute"
                            && attr.ctor().parent().namespace() == "System"
                    })
                {
                    return true;
                }
            }
        }
        if let Some(ns) = self.index.namespaces.get(&tn.namespace)
            && let Some(variants) = ns.types.get(&tn.name)
            && let Some((_, Item::Enum(enum_item))) = variants.first()
            && enum_item.attrs.iter().any(|a| a.path().is_ident("flags"))
        {
            return true;
        }
        false
    }

    fn find_enum_variant_value(
        &self,
        tn: &metadata::TypeName,
        variant_name: &str,
        spanned: &syn::Expr,
    ) -> Result<metadata::Value, Error> {
        if let Some(reference) = self.output.reference() {
            for typedef in reference.get(&tn.namespace, &tn.name) {
                if typedef.category() == metadata::reader::TypeCategory::Enum {
                    for field in typedef.fields() {
                        if field.flags().contains(metadata::FieldAttributes::Literal)
                            && field.name() == variant_name
                            && let Some(constant) = field.constant()
                        {
                            return Ok(match constant.value() {
                                metadata::Value::I32(v) => metadata::Value::I32(v),
                                metadata::Value::U32(v) => metadata::Value::I32(v as i32),
                                other => {
                                    return self.err(
                                        spanned,
                                        &format!("unsupported enum constant type: {other:?}"),
                                    );
                                }
                            });
                        }
                    }
                }
            }
        }

        if let Some(ns) = self.index.namespaces.get(&tn.namespace)
            && let Some(variants) = ns.types.get(&tn.name)
            && let Some((_, Item::Enum(enum_item))) = variants.first()
        {
            for variant in &enum_item.variants {
                if variant.ident.unraw_to_string() == variant_name
                    && let Some((_, discriminant)) = &variant.discriminant
                {
                    let result = self
                        .encode_value(&metadata::Type::I32, discriminant)
                        .or_else(|_| {
                            self.encode_value(&metadata::Type::U32, discriminant)
                                .map(|v| match v {
                                    metadata::Value::U32(n) => metadata::Value::I32(n as i32),
                                    other => other,
                                })
                        });
                    return result;
                }
            }
        }

        self.err(spanned, "enum variant not found")
    }

    pub fn resolve_attribute_ref(&self, attr: &syn::Attribute) -> Result<AttributeRef, Error> {
        let path = attr.path();

        let info = self
            .find_attribute_type(path)
            .ok_or_else(|| self.error(attr, "attribute type not found"))?;

        let raw_args: Vec<syn::Expr> = match &attr.meta {
            syn::Meta::Path(_) => vec![],
            syn::Meta::List(_) => attr
                .parse_args_with(
                    syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated,
                )
                .map_err(|e| {
                    let start = e.span().start();
                    Error::new(&e.to_string(), &self.file.source, start.line, start.column)
                })?
                .into_iter()
                .collect(),
            syn::Meta::NameValue(_) => {
                return self.err(attr, "attribute cannot use top-level `name = value` syntax");
            }
        };

        let split = self.split_args(&raw_args)?;

        let args = self.resolve_attribute_args(attr, &info, &split.positional, &split.named)?;

        Ok(AttributeRef {
            type_name: info.type_name,
            args,
        })
    }

    pub fn encode_named_attribute(
        &mut self,
        has_attribute: metadata::writer::HasAttribute,
        attr_ref: &AttributeRef,
    ) {
        let attribute_typeref = self
            .output
            .TypeRef(&attr_ref.type_name.namespace, &attr_ref.type_name.name);

        let signature = metadata::Signature {
            flags: metadata::MethodCallAttributes::HASTHIS,
            return_type: metadata::Type::Void,
            types: attr_ref
                .args
                .iter()
                .filter(|(name, _)| name.is_empty())
                .map(|(_, v)| v.ty())
                .collect(),
        };

        let ctor = self.output.MemberRef(
            ".ctor",
            &signature,
            metadata::writer::MemberRefParent::TypeRef(attribute_typeref),
        );

        self.output.Attribute(
            has_attribute,
            metadata::writer::AttributeType::MemberRef(ctor),
            &attr_ref.args,
        );
    }

    pub fn encode_native_typedef_attribute(&mut self, target: metadata::writer::HasAttribute) {
        let attr_ref = AttributeRef {
            type_name: metadata::TypeName::named(METADATA_NAMESPACE, "NativeTypedefAttribute"),
            args: vec![],
        };
        self.encode_named_attribute(target, &attr_ref);
    }

    pub fn emit_pseudo_attribute(
        &mut self,
        target: metadata::writer::HasAttribute,
        pseudo: &PseudoAttr,
        attr: &syn::Attribute,
    ) -> Result<(), Error> {
        if pseudo.short == "anonymous" {
            return self.err(attr, "anonymous provenance requires a nested Win32 record");
        }
        if pseudo.short == "associated_enum" {
            if !matches!(
                target,
                metadata::writer::HasAttribute::Param(_) | metadata::writer::HasAttribute::Field(_)
            ) {
                return self.err(
                    attr,
                    "associated_enum requires a parameter, return value, or field",
                );
            }
            let attr_ref = self.resolve_pseudo_attr_ref(attr, pseudo)?;
            let [(_, metadata::Value::TypeName(name))] = attr_ref.args.as_slice() else {
                return self.err(attr, "associated_enum requires one enum type");
            };
            let valid = if let Some(variants) = self
                .index
                .namespaces
                .get(&name.namespace)
                .and_then(|namespace| namespace.types.get(&name.name))
            {
                variants
                    .iter()
                    .all(|(_, item)| matches!(item, Item::Enum(_)))
            } else {
                self.output.reference().is_some_and(|index| {
                    let variants: Vec<_> = index.get(&name.namespace, &name.name).collect();
                    !variants.is_empty()
                        && variants
                            .iter()
                            .all(|ty| ty.category() == metadata::reader::TypeCategory::Enum)
                })
            };
            if !valid {
                return self.err(attr, "associated_enum target must be an enum");
            }
            self.encode_named_attribute(target, &attr_ref);
            return Ok(());
        }
        let attr_ref = if matches!(attr.meta, syn::Meta::Path(_)) {
            AttributeRef {
                type_name: metadata::TypeName::named(METADATA_NAMESPACE, pseudo.metadata),
                args: vec![],
            }
        } else {
            self.resolve_pseudo_attr_ref(attr, pseudo)?
        };
        self.encode_named_attribute(target, &attr_ref);
        Ok(())
    }

    fn resolve_pseudo_attr_ref(
        &self,
        attr: &syn::Attribute,
        pseudo: &PseudoAttr,
    ) -> Result<AttributeRef, Error> {
        let info = self
            .find_in_reference(METADATA_NAMESPACE, pseudo.metadata)
            .or_else(|| self.find_in_index(METADATA_NAMESPACE, pseudo.metadata))
            .ok_or_else(|| self.error(attr, "pseudo-attribute type not found"))?;

        let raw_args: Vec<syn::Expr> = match &attr.meta {
            syn::Meta::Path(_) => vec![],
            syn::Meta::List(_) => attr
                .parse_args_with(
                    syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated,
                )
                .map_err(|e| {
                    let start = e.span().start();
                    Error::new(&e.to_string(), &self.file.source, start.line, start.column)
                })?
                .into_iter()
                .collect(),
            syn::Meta::NameValue(_) => {
                return self.err(attr, "attribute cannot use top-level `name = value` syntax");
            }
        };

        let split = self.split_args(&raw_args)?;
        let args = self.resolve_attribute_args(attr, &info, &split.positional, &split.named)?;

        Ok(AttributeRef {
            type_name: info.type_name,
            args,
        })
    }

    pub fn emit_arch_attribute(&mut self, target: metadata::writer::HasAttribute, arch_bits: i32) {
        let attr_ref = AttributeRef {
            type_name: metadata::TypeName::named(
                METADATA_NAMESPACE,
                "SupportedArchitectureAttribute",
            ),
            args: vec![(String::new(), metadata::Value::I32(arch_bits))],
        };
        self.encode_named_attribute(target, &attr_ref);
    }

    pub fn emit_align_attribute(&mut self, target: metadata::writer::HasAttribute, alignment: u16) {
        let attr_ref = AttributeRef {
            type_name: metadata::TypeName::named(METADATA_NAMESPACE, "AlignmentAttribute"),
            args: vec![(String::new(), metadata::Value::I32(alignment as i32))],
        };
        self.encode_named_attribute(target, &attr_ref);
    }

    pub fn emit_bitfield_attribute(
        &mut self,
        target: metadata::writer::HasAttribute,
        name: &str,
        offset: u32,
        width: u32,
        member_type: Option<metadata::TypeName>,
    ) {
        let mut attr_ref = AttributeRef {
            type_name: metadata::TypeName::named(METADATA_NAMESPACE, "NativeBitfieldAttribute"),
            args: vec![
                (String::new(), metadata::Value::Utf8(name.to_string())),
                (String::new(), metadata::Value::I64(offset as i64)),
                (String::new(), metadata::Value::I64(width as i64)),
            ],
        };
        if let Some(member_type) = member_type {
            attr_ref
                .args
                .push(("MemberType".into(), metadata::Value::TypeName(member_type)));
        }
        self.encode_named_attribute(target, &attr_ref);
    }

    pub fn is_guid_attribute(&self, attr: &syn::Attribute) -> bool {
        self.find_attribute_name(attr.path())
            .is_some_and(|name| &name == ("Windows.Foundation.Metadata", "GuidAttribute"))
    }

    pub fn is_bitfield_attribute(&self, attr: &syn::Attribute) -> bool {
        self.find_attribute_name(attr.path())
            .is_some_and(|name| &name == (METADATA_NAMESPACE, "NativeBitfieldAttribute"))
    }

    pub fn is_exclusive_to_attribute(&self, attr: &syn::Attribute) -> bool {
        self.find_attribute_name(attr.path())
            .is_some_and(|name| &name == ("Windows.Foundation.Metadata", "ExclusiveToAttribute"))
    }

    pub fn is_native_override_slot_attribute(&self, attr: &syn::Attribute) -> bool {
        attr.path().is_ident("override_slot")
            || self
                .find_attribute_name(attr.path())
                .is_some_and(|name| &name == (METADATA_NAMESPACE, "NativeOverrideSlotAttribute"))
    }

    pub fn method_abi_name(&self, name: &str, attrs: &[syn::Attribute]) -> Result<String, Error> {
        for attr in attrs {
            if self
                .find_attribute_name(attr.path())
                .is_some_and(|name| &name == ("Windows.Foundation.Metadata", "OverloadAttribute"))
            {
                let attribute = self.resolve_attribute_ref(attr)?;
                if let Some((_, metadata::Value::Utf8(name))) = attribute.args.first() {
                    return Ok(name.clone());
                }
                return self.err(attr, "overload name must be a string");
            }
        }
        Ok(name.to_string())
    }

    pub fn declaration_arch(&self, attrs: &[syn::Attribute]) -> Result<i32, Error> {
        let mut arch = self.read_arch(attrs)?;
        for attr in attrs {
            if self
                .find_attribute_name(attr.path())
                .is_some_and(|name| &name == (METADATA_NAMESPACE, "SupportedArchitectureAttribute"))
            {
                let attribute = self.resolve_attribute_ref(attr)?;
                let bits = match attribute.args.first().map(|(_, value)| value) {
                    Some(metadata::Value::I32(bits)) => *bits,
                    Some(metadata::Value::EnumValue(_, value)) => {
                        let metadata::Value::I32(bits) = **value else {
                            return self.err(attr, "architecture must be an i32 bitmask");
                        };
                        bits
                    }
                    _ => return self.err(attr, "architecture must be an i32 bitmask"),
                };
                if arch.is_some() {
                    return self.err(attr, "duplicate architecture attribute");
                }
                arch = Some(bits);
            }
        }
        Ok(arch.filter(|bits| *bits != 0).unwrap_or(-1))
    }

    pub fn encode_guid_pseudo_attrs(
        &mut self,
        target: metadata::writer::HasAttribute,
        attrs: &[syn::Attribute],
    ) -> Result<GuidMode, Error> {
        let mut mode = GuidMode::None;
        for attr in attrs {
            if attr.path().is_ident("no_guid") {
                return self.err(
                    attr,
                    "`#[no_guid]` is not supported; omit the GUID attribute on native interfaces",
                );
            }
            if !attr.path().is_ident("guid") && !self.is_guid_attribute(attr) {
                continue;
            }
            if mode != GuidMode::None {
                return self.err(attr, "duplicate GUID attribute");
            }
            mode = GuidMode::Explicit;
            if attr.path().is_ident("guid") {
                if attr
                    .parse_args_with(syn::Ident::parse_any)
                    .is_ok_and(|value| value == "auto")
                {
                    if !matches!(target, metadata::writer::HasAttribute::TypeDef(_)) {
                        return self.err(attr, "`#[guid(auto)]` requires an interface or delegate");
                    }
                    mode = GuidMode::Auto;
                    continue;
                }
                let lit: syn::LitInt = attr
                    .parse_args()
                    .map_err(|_| self.error(attr, "`#[guid]` requires a u128 literal or `auto`"))?;
                let v = parse_guid_u128(&lit)
                    .map_err(|_| self.error(attr, "invalid u128 literal in `#[guid]`"))?;
                let (d1, d2, d3, d4) = guid::u128_to_guid(v);
                guid::emit_guid_attribute(self.output, target, d1, d2, d3, d4);
            }
        }

        Ok(mode)
    }

    pub fn encode_buffer_extents(
        &mut self,
        target: metadata::writer::HasAttribute,
        attrs: &[syn::Attribute],
        names: &[&str],
        field: bool,
        types: ExtentTypes<'_>,
    ) -> Result<(), Error> {
        for attr in attrs {
            if attr.path().is_ident("buffer") {
                if field {
                    return self.err(attr, "buffer requires a parameter owner");
                }
                if attrs
                    .iter()
                    .filter(|other| other.path() == attr.path())
                    .count()
                    != 1
                {
                    return self.err(attr, "repeated buffer contract");
                }
                let info = buffer_info::parse_buffer_info(attr, names)
                    .map_err(|error| self.error(error.span(), &error.to_string()))?;
                if let metadata::BufferSize::Dereference(index) = info.count
                    && types.optional[index as usize]
                {
                    return self.err(
                        attr,
                        "buffer count cannot dereference an optional parameter",
                    );
                }
                if !buffer_info::is_buffer_count(&info.count, types.counts, |ty| {
                    self.extent_underlying(ty)
                }) {
                    return self.err(
                        attr,
                        "buffer count requires an integer at the specified indirection",
                    );
                }
                self.validate_buffer_subject(attr, types.subject)?;
                self.encode_named_attribute(
                    target,
                    &AttributeRef {
                        type_name: metadata::TypeName::named(METADATA_NAMESPACE, "BufferAttribute"),
                        args: info.to_values(),
                    },
                );
                continue;
            }
            if attr.path().is_ident("null_terminated")
                || attr.path().is_ident("null_null_terminated")
            {
                if field {
                    return self.err(attr, "termination requires a parameter owner");
                }
                if attrs
                    .iter()
                    .filter(|attr| {
                        attr.path().is_ident("null_terminated")
                            || attr.path().is_ident("null_null_terminated")
                    })
                    .count()
                    != 1
                {
                    return self.err(attr, "repeated or conflicting termination attributes");
                }
                self.validate_buffer_subject(attr, types.subject)?;
                continue;
            }
        }
        Ok(())
    }

    fn validate_buffer_subject(
        &self,
        attr: &syn::Attribute,
        ty: &metadata::Type,
    ) -> Result<(), Error> {
        if !buffer_info::is_buffer_storage(ty.clone(), |ty| self.extent_underlying(ty)) {
            return self.err(attr, "buffer contract requires pointer or array storage");
        }
        Ok(())
    }

    fn extent_underlying(&self, mut ty: metadata::Type) -> Option<metadata::Type> {
        let mut seen = HashSet::new();
        while let metadata::Type::ValueName(name) = &ty {
            let name = name.clone();
            if !seen.insert((name.namespace.clone(), name.name.clone())) {
                return None;
            }
            if let Some((file, Item::Typedef(alias))) = self
                .index
                .namespaces
                .get(&name.namespace)
                .and_then(|namespace| namespace.types.get(&name.name))
                .and_then(|items| items.first())
            {
                ty = self
                    .encode_type_in(
                        &alias.ty,
                        TypeScope {
                            namespace: &name.namespace,
                            file,
                            generics: &[],
                        },
                    )
                    .ok()?;
            } else if let Some(def) = self.output.reference().and_then(|index| {
                index
                    .get(&name.namespace, &name.name)
                    .find(|def| def.name() == name.name)
            }) && metadata::HasAttributes::has_attribute(&def, "NativeTypedefAttribute")
            {
                ty = def.underlying_type()?;
            } else {
                return Some(ty);
            }
        }
        Some(ty)
    }

    pub fn validate_associated_enum_storage(
        &mut self,
        attrs: &[syn::Attribute],
        ty: &metadata::Type,
        arch: i32,
    ) -> Result<(), Error> {
        let Some(attr) = attrs
            .iter()
            .find(|attr| attr.path().is_ident("associated_enum"))
        else {
            return Ok(());
        };
        let invalid = "associated_enum requires integer storage, not an already enum-typed use";
        let arch = arch & self.read_arch(attrs)?.unwrap_or(-1);
        let mut pending = vec![(ty.clone(), HashSet::new(), arch)];
        while let Some((ty, mut seen, arch)) = pending.pop() {
            match ty {
                metadata::Type::I8
                | metadata::Type::U8
                | metadata::Type::I16
                | metadata::Type::U16
                | metadata::Type::I32
                | metadata::Type::U32
                | metadata::Type::I64
                | metadata::Type::U64
                | metadata::Type::ISize
                | metadata::Type::USize => {}
                metadata::Type::PtrMut(inner, _)
                | metadata::Type::PtrConst(inner, _)
                | metadata::Type::Ptr64(inner, _)
                | metadata::Type::RefMut(inner)
                | metadata::Type::RefConst(inner)
                | metadata::Type::ArrayFixed(inner, _)
                | metadata::Type::Array(inner) => pending.push((*inner, seen, arch)),
                metadata::Type::ValueName(name) => {
                    if !seen.insert((name.namespace.clone(), name.name.clone())) {
                        return self.err(attr, "associated_enum storage is cyclic");
                    }
                    let source = self
                        .index
                        .namespaces
                        .get(&name.namespace)
                        .and_then(|namespace| namespace.types.get(&name.name))
                        .cloned()
                        .unwrap_or_default();
                    let mut found = false;
                    if !source.is_empty() {
                        for (file, item) in source {
                            let arch = arch & self.read_arch(item.attrs())?.unwrap_or(-1);
                            if arch == 0 {
                                continue;
                            }
                            found = true;
                            let Item::Typedef(alias) = item else {
                                return self.err(attr, invalid);
                            };
                            let ty = Encoder {
                                output: self.output,
                                index: self.index,
                                file,
                                namespace: &name.namespace,
                                name: &name.name,
                                generics: Vec::new(),
                                classes: self.classes,
                            }
                            .encode_type(&alias.ty)?;
                            pending.push((ty, seen.clone(), arch));
                        }
                    } else {
                        let definitions: Vec<_> = self
                            .output
                            .reference()
                            .into_iter()
                            .flat_map(|index| index.get(&name.namespace, &name.name))
                            .collect();
                        if definitions.is_empty() {
                            return self.err(attr, "associated_enum storage cannot be resolved");
                        }
                        for definition in definitions {
                            let supported = metadata::HasAttributes::arches(&definition);
                            let arch = if supported == 0 {
                                arch
                            } else {
                                arch & supported
                            };
                            if arch == 0 {
                                continue;
                            }
                            found = true;
                            if !metadata::HasAttributes::has_attribute(
                                &definition,
                                "NativeTypedefAttribute",
                            ) {
                                return self.err(attr, invalid);
                            }
                            let ty = definition
                                .underlying_type()
                                .ok_or_else(|| self.error(attr, invalid))?;
                            pending.push((ty, seen.clone(), arch));
                        }
                    }
                    if !found {
                        return self.err(
                            attr,
                            "associated_enum storage unavailable for the owner's architecture",
                        );
                    }
                }
                _ => return self.err(attr, invalid),
            }
        }
        Ok(())
    }

    /// Short spellings name single-valued contracts, so a repeat is an error rather than a merge.
    pub fn reject_repeated_pseudo_attributes(&self, attrs: &[syn::Attribute]) -> Result<(), Error> {
        for (index, attr) in attrs.iter().enumerate() {
            if let Some(pseudo) = PSEUDO_ATTRS
                .iter()
                .find(|pseudo| attr.path().is_ident(pseudo.short))
                && attrs[..index]
                    .iter()
                    .any(|prior| prior.path().is_ident(pseudo.short))
            {
                return self.err(attr, &format!("duplicate `{}` attribute", pseudo.short));
            }
        }
        Ok(())
    }

    pub fn encode_attrs(
        &mut self,
        has_attribute: metadata::writer::HasAttribute,
        attrs: &[syn::Attribute],
        skip: &[&str],
    ) -> Result<(), Error> {
        self.reject_repeated_pseudo_attributes(attrs)?;
        for attr in attrs {
            let path = attr.path();

            if path.is_ident("win32") || path.is_ident("winrt") || path.is_ident("arch") {
                continue;
            }

            if skip.iter().any(|s| path.is_ident(s)) {
                continue;
            }

            if path.is_ident("direction") {
                return self.err(
                    attr,
                    "use explicit `in`/`out` flags, or omit both for unspecified direction",
                );
            }
            if path.is_ident("buffer") {
                return self.err(attr, "buffer requires a parameter owner");
            }
            if path.is_ident("preserve_sig") {
                return self.err(
                    attr,
                    "preserve_sig requires a Win32 function, method, or callback",
                );
            }
            if path.is_ident("null_terminated") || path.is_ident("null_null_terminated") {
                self.emit_null_terminated(has_attribute, attr)?;
                continue;
            }

            // A naturalized pseudo-attribute (short SAL/IDL spelling) maps to its metadata
            // attribute via the shared table; the fully-qualified spelling still resolves
            // generically below.
            if let Some(pseudo) = path
                .get_ident()
                .and_then(|i| pseudo_by_short(&i.to_string()))
            {
                self.emit_pseudo_attribute(has_attribute, pseudo, attr)?;
                continue;
            }

            let attr_ref = self.resolve_attribute_ref(attr)?;
            self.encode_named_attribute(has_attribute, &attr_ref);
        }

        Ok(())
    }

    fn emit_null_terminated(
        &mut self,
        target: metadata::writer::HasAttribute,
        attr: &syn::Attribute,
    ) -> Result<(), Error> {
        if !matches!(attr.meta, syn::Meta::Path(_)) {
            return self.err(attr, "termination attributes do not accept arguments");
        }
        if !matches!(target, metadata::writer::HasAttribute::Param(_)) {
            return self.err(attr, "termination requires a parameter owner");
        }
        let expanded = if attr.path().is_ident("null_null_terminated") {
            syn::parse_quote! { #[Windows::Win32::Metadata::NullNullTerminated] }
        } else {
            syn::parse_quote! { #[Windows::Win32::Metadata::NullTerminated] }
        };
        let attr_ref = self.resolve_attribute_ref(&expanded)?;
        self.encode_named_attribute(target, &attr_ref);
        Ok(())
    }
}
