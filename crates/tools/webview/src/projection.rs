use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use windows_metadata::reader::{Index, MethodDef, ParamDirection, TypeCategory, TypeDef};
use windows_metadata::{HasAttributes, MethodAttributes, Type};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schema {
    objects: BTreeMap<String, Object>,
    #[serde(default)]
    enums: BTreeMap<String, Enum>,
    #[serde(default)]
    external: BTreeMap<String, External>,
}

// An object projects every supported member of its native interface family. Unsupported shapes are
// skipped and reported; `docs` and `rename` entries must name supported members.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Object {
    native: String,
    doc: String,
    #[serde(default)]
    clone: bool,
    #[serde(default)]
    docs: BTreeMap<String, String>,
    #[serde(default)]
    exclude: BTreeSet<String>,
    #[serde(default)]
    rename: BTreeMap<String, String>,
    // Object results are `Option` unless the native contract promises a non-null object.
    #[serde(default)]
    required: BTreeMap<String, bool>,
}

// Enums referenced by projected members are generated with all of their native values. Entries here
// only override the derived name or document values.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Enum {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    doc: String,
    #[serde(default)]
    docs: BTreeMap<String, String>,
    #[serde(default)]
    rename: BTreeMap<String, String>,
    #[serde(default)]
    input: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct External {
    name: String,
    constructor: String,
    #[serde(default)]
    input: bool,
}

pub struct Projection {
    pub code: String,
    pub handlers: String,
    pub filters: BTreeSet<String>,
    pub implement: BTreeSet<String>,
    pub skipped: Vec<String>,
}

struct Parameter {
    name: String,
    ty: Type,
    direction: ParamDirection,
    retval: bool,
}

fn named(ty: &Type, namespace: &str, name: &str) -> bool {
    matches!(ty, Type::ValueName(n) | Type::ClassName(n) if n.namespace == namespace && n.name == name)
}

fn parameters(method: MethodDef) -> Option<Vec<Parameter>> {
    let signature = method.signature(&[]);
    if !named(&signature.return_type, "Windows.Win32", "HRESULT")
        || method.attributes().next().is_some()
    {
        return None;
    }
    let map = method.params_by_sequence(signature.types.len()).ok()?;
    if map.return_param().is_some() {
        return None;
    }
    signature
        .types
        .into_iter()
        .zip(map.params())
        .map(|(ty, param)| {
            let param = (*param)?;
            if param.is_optional()
                || param.attributes().any(|a| {
                    a.namespace() != "Windows.Win32.Metadata" || a.name() != "RetValAttribute"
                })
            {
                return None;
            }
            Some(Parameter {
                name: snake_case(param.name()),
                ty,
                direction: param.direction(),
                retval: param.is_retval_attribute(),
            })
        })
        .collect()
}

fn interface(ty: &Type) -> Option<&str> {
    match ty {
        Type::ClassName(n) if n.namespace == "WebView2" => Some(&n.name),
        _ => None,
    }
}

fn family(ty: TypeDef, root: &str, interfaces: &BTreeMap<&str, TypeDef>) -> bool {
    let mut ty = ty;
    let mut visited = BTreeSet::new();
    loop {
        if ty.name() == root {
            return true;
        }
        assert!(visited.insert(ty.name()), "interface inheritance cycle");
        let bases: Vec<_> = ty.interface_impls().collect();
        assert_eq!(bases.len(), 1);
        let base = bases[0].interface(&[]);
        let Some(name) = interface(&base) else {
            return false;
        };
        ty = interfaces[name];
    }
}

fn doc(output: &mut String, text: &str) {
    for line in text.trim().lines() {
        output.push_str(&format!("/// {line}\n"));
    }
}

fn native_doc(output: &mut String, text: &str, native: &str, page: &str, anchor: &str) {
    doc(output, text);
    if !text.trim().is_empty() {
        output.push_str("///\n");
    }
    let anchor = if anchor.is_empty() {
        String::new()
    } else {
        format!("#{}", anchor.to_ascii_lowercase())
    };
    doc(
        output,
        &format!(
            "[{native}](https://learn.microsoft.com/microsoft-edge/webview2/reference/win32/{}{anchor})",
            page.to_ascii_lowercase()
        ),
    );
}

fn native_call(method: MethodDef) -> String {
    let native = method.name();
    if method.flags().contains(MethodAttributes::SpecialName) {
        for (prefix, replacement) in [
            ("get_", ""),
            ("put_", "Set"),
            ("add_", ""),
            ("remove_", "Remove"),
        ] {
            if let Some(name) = native.strip_prefix(prefix) {
                return format!("{replacement}{name}");
            }
        }
        panic!("unsupported special member {native}");
    }
    native.into()
}

fn method_name(native: &str) -> String {
    if let Some(name) = native.strip_prefix("get_") {
        snake_case(name)
    } else if let Some(name) = native.strip_prefix("put_") {
        format!(
            "set_{}",
            snake_case(
                name.strip_prefix("Is")
                    .or_else(|| name.strip_prefix("Are"))
                    .unwrap_or(name)
            )
        )
    } else if let Some(name) = native.strip_prefix("add_") {
        format!("on_{}", snake_case(name))
    } else {
        snake_case(native)
    }
}

fn snake_case(value: &str) -> String {
    // The crate spells WebView as the single word `webview`.
    let chars: Vec<char> = value.replace("WebView", "Webview").chars().collect();
    let mut output = String::new();
    for (index, &c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() && index != 0 {
            let previous = chars[index - 1];
            let next_lower = chars.get(index + 1).is_some_and(char::is_ascii_lowercase);
            if !previous.is_ascii_uppercase() || next_lower {
                output.push('_');
            }
        }
        output.push(c.to_ascii_lowercase());
    }
    output
}

// Each conversion describes one type in one direction, independent of property/method naming.
struct Conversion {
    rust: String,
    prepare: String,
    expression: String,
}

// A member's generated code and the bindings it needs, committed only when the whole member is
// supported.
#[derive(Default)]
struct Member {
    code: String,
    filters: Vec<String>,
    handler: Option<(String, String)>,
    enums: Vec<(String, bool)>,
    required: Option<String>,
}

fn pascal_case(value: &str) -> String {
    value
        .split('_')
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (first, rest) = s.split_at(1);
            format!("{first}{}", rest.to_ascii_lowercase())
        })
        .collect()
}

// Where a member is declared and how the generated method reaches its native interface.
struct Site<'a> {
    root: TypeDef<'a>,
    owner: TypeDef<'a>,
    method: MethodDef<'a>,
    source: String,
    source_name: String,
    public: String,
}

struct Emitter<'a> {
    schema: &'a Schema,
    interfaces: BTreeMap<&'a str, TypeDef<'a>>,
    // Projectable native enums and their public names.
    enums: BTreeMap<&'a str, (String, TypeDef<'a>)>,
}

impl Emitter<'_> {
    fn object(&self, native: &str) -> Option<&str> {
        self.schema
            .objects
            .iter()
            .find(|(_, o)| o.native == native)
            .map(|(name, _)| name.as_str())
    }

    fn convert(&self, ty: &Type, input: bool, value: &str) -> Option<(Conversion, Option<String>)> {
        let mut used = None;
        let (rust, prepare, expression) = if named(ty, "Windows.Win32", "BOOL") {
            (
                "bool".into(),
                String::new(),
                if input {
                    value.into()
                } else {
                    format!("{value}.as_bool()")
                },
            )
        } else if named(
            ty,
            "Windows.Win32",
            if input { "LPCWSTR" } else { "LPWSTR" },
        ) {
            if input {
                (
                    "&str".into(),
                    format!("let {value} = HSTRING::from({value});\n"),
                    format!("&{value}"),
                )
            } else {
                (
                    "String".into(),
                    String::new(),
                    format!("unsafe {{ string::take({value}) }}"),
                )
            }
        } else if let Some(rust) = [
            (Type::I32, "INT32", "i32"),
            (Type::U32, "UINT32", "u32"),
            (Type::U32, "UINT", "u32"),
            (Type::I64, "INT64", "i64"),
            (Type::U64, "UINT64", "u64"),
            (Type::F64, "", "f64"),
        ]
        .into_iter()
        .find_map(|(primitive, alias, rust)| {
            (*ty == primitive || named(ty, "Windows.Win32", alias)).then_some(rust)
        }) {
            (rust.into(), String::new(), value.into())
        } else if let Type::ValueName(name) = ty {
            if name.namespace != "WebView2" {
                return None;
            }
            let (rust, _) = self.enums.get(name.name.as_ref() as &str)?;
            used = Some(name.name.clone());
            (
                rust.clone(),
                String::new(),
                if input {
                    format!("{value}.to_raw()")
                } else {
                    format!("{rust}::from_raw({value})")
                },
            )
        } else {
            let native = interface(ty)?;
            let (rust, constructor) = if let Some(external) = self.schema.external.get(native) {
                if input && !external.input {
                    return None;
                }
                (external.name.as_str(), external.constructor.as_str())
            } else {
                let name = self.object(native)?;
                (name, name)
            };
            (
                if input {
                    format!("&{rust}")
                } else {
                    rust.into()
                },
                String::new(),
                if input {
                    format!("&{value}.0")
                } else {
                    format!("{constructor}({value})")
                },
            )
        };
        Some((
            Conversion {
                rust,
                prepare,
                expression,
            },
            used,
        ))
    }

    // Converts a borrowed completion result to an owned value: (native parameter, Rust type,
    // `Result` expression reading `value`, whether a nullability contract applied).
    fn completed(
        &self,
        ty: &Type,
        required: Option<bool>,
    ) -> Option<(String, String, String, bool)> {
        if named(ty, "Windows.Win32", "LPCWSTR") {
            return Some((
                "&PCWSTR".into(),
                "String".into(),
                "Ok(unsafe { string::borrow(value) })".into(),
                false,
            ));
        }
        let native = interface(ty)?;
        let name = self.object(native)?;
        Some(if required == Some(true) {
            (
                format!("Ref<{native}>"),
                name.into(),
                format!("Ok({name}(value.ok()?.clone()))"),
                true,
            )
        } else {
            (
                format!("Ref<{native}>"),
                format!("Option<{name}>"),
                format!("Ok(value.as_ref().cloned().map({name}))"),
                required.is_some(),
            )
        })
    }

    fn event(&self, site: &Site, params: &[Parameter]) -> Result<Member, &'static str> {
        let Site {
            root,
            owner,
            method,
            source,
            source_name,
            public,
        } = site;
        let (root, owner, method) = (*root, *owner, *method);
        let native = method.name();
        let event = native.strip_prefix("add_").unwrap();
        let [handler, token] = params else {
            return Err("event parameters");
        };
        if handler.direction != ParamDirection::Input
            || token.direction != ParamDirection::Output
            || handler.retval
            || token.retval
        {
            return Err("event parameters");
        }
        let Type::PtrMut(token_type, 1) = &token.ty else {
            return Err("event token");
        };
        if !named(token_type, "WebView2", "EventRegistrationToken") {
            return Err("event token");
        }
        let remove = format!("remove_{event}");
        let removal = owner
            .methods()
            .find(|m| m.name() == remove)
            .ok_or("event removal")?;
        let remove_call = native_call(removal);
        let removal = parameters(removal).ok_or("event removal")?;
        if !matches!(removal.as_slice(), [p] if p.direction == ParamDirection::Input && !p.retval && p.ty == **token_type)
        {
            return Err("event removal");
        }
        let handler = interface(&handler.ty).ok_or("event handler")?;
        let invoke = parameters(callback(self.interfaces[handler]).ok_or("event callback")?)
            .ok_or("event callback")?;
        let [sender, args] = invoke.as_slice() else {
            return Err("event callback");
        };
        if sender.direction != ParamDirection::Input
            || args.direction != ParamDirection::Input
            || sender.retval
            || args.retval
            || interface(&sender.ty) != Some(root.name())
        {
            return Err("event sender");
        }
        let name = self.object(root.name()).unwrap();
        // Callbacks receive the args object, or the sender when the args are untyped.
        let (argument, form) = if named(&args.ty, "Windows.Win32", "IUnknown") {
            ("Self", format!("sender {} => {name}", root.name()))
        } else {
            let args = interface(&args.ty).ok_or("event args")?;
            let wrapper = self.object(args).ok_or("event args")?;
            (wrapper, format!("{}, {args} => {wrapper}", root.name()))
        };
        let adapter = handler
            .strip_prefix("ICoreWebView2")
            .unwrap()
            .strip_suffix("EventHandler")
            .ok_or("event handler")?;
        let retain = if owner == root {
            format!("let {source_name} = {source_name}.clone();\n")
        } else {
            String::new()
        };
        let call = native_call(method);
        Ok(Member {
            code: format!(
                "pub fn {public}<F: FnMut({argument}) + 'static>(&self, handler: F) -> Result<EventRegistration> {{\n\
                 {source}let handler = handler::{adapter}::create(handler);\nlet mut token = Default::default();\n\
                 unsafe {{ {source_name}.{call}(&handler, &mut token).ok()?; }}\n{retain}\
                 Ok(EventRegistration::new(move || {{ let _ = unsafe {{ {source_name}.{remove_call}(token) }}; }}))\n}}\n"
            ),
            filters: vec![format!("WebView2.{}::{remove}", owner.name())],
            handler: Some((
                format!("WebView2.{handler}"),
                format!(
                    "event_handler!({adapter} / {adapter}_Impl, {handler} / {handler}_Impl, {form});\n"
                ),
            )),
            ..Default::default()
        })
    }

    fn member(
        &self,
        object: &Object,
        root: TypeDef,
        owner: TypeDef,
        method: MethodDef,
        public: &str,
    ) -> Result<Member, &'static str> {
        let native = method.name();
        let params = parameters(method).ok_or("parameters")?;
        let mut source_name = "source".to_string();
        while params.iter().any(|p| p.name == source_name) {
            source_name.push('_');
        }
        let source = if owner == root {
            format!("let {source_name} = &self.0;\n")
        } else {
            format!("let {source_name}: {} = self.0.cast()?;\n", owner.name())
        };
        let site = Site {
            root,
            owner,
            method,
            source,
            source_name,
            public: public.to_string(),
        };
        let mut member = if native.starts_with("add_") {
            self.event(&site, &params)?
        } else {
            self.call(object, &site, &params)?
        };
        member
            .filters
            .push(format!("WebView2.{}::{native}", owner.name()));
        Ok(member)
    }

    fn call(
        &self,
        object: &Object,
        site: &Site,
        params: &[Parameter],
    ) -> Result<Member, &'static str> {
        let Site {
            method,
            source,
            source_name,
            public,
            ..
        } = site;
        let method = *method;
        let native = method.name();
        let required = object.required.get(native).copied();
        let mut member = Member::default();
        let mut declarations = Vec::new();
        let mut arguments = Vec::new();
        let mut prepare = String::new();
        let mut output = None;
        let mut completion = None;
        for (position, param) in params.iter().enumerate() {
            let value = &param.name;
            match param.direction {
                ParamDirection::Input if !param.retval => {
                    if let Some((conversion, used)) = self.convert(&param.ty, true, value) {
                        member.enums.extend(used.map(|e| (e, true)));
                        declarations.push(format!("{value}: {}", conversion.rust));
                        prepare.push_str(&conversion.prepare);
                        arguments.push(conversion.expression);
                        continue;
                    }
                    if completion.is_some() || position + 1 != params.len() {
                        return Err("input");
                    }
                    let handler = interface(&param.ty).ok_or("input")?;
                    let invoke = parameters(callback(self.interfaces[handler]).ok_or("input")?)
                        .ok_or("input")?;
                    if !invoke
                        .first()
                        .is_some_and(|p| named(&p.ty, "Windows.Win32", "HRESULT"))
                        || !invoke
                            .iter()
                            .all(|p| p.direction == ParamDirection::Input && !p.retval)
                    {
                        return Err("completion");
                    }
                    let adapter = handler
                        .strip_prefix("ICoreWebView2")
                        .unwrap()
                        .strip_suffix("Handler")
                        .ok_or("completion")?;
                    let (rust, form) = match &invoke[1..] {
                        [] => ("()".to_string(), None),
                        [value] => {
                            let (param, rust, expression, contract) =
                                self.completed(&value.ty, required).ok_or("completion")?;
                            if contract {
                                member.required = Some(native.into());
                            }
                            let form = format!("value: {param} => {rust}, {expression}");
                            (rust, Some(form))
                        }
                        _ => return Err("completion"),
                    };
                    let head = format!("{adapter} / {adapter}_Impl, {handler} / {handler}_Impl");
                    member.handler = Some((
                        format!("WebView2.{handler}"),
                        match form {
                            None => format!("status_handler!({head});\n"),
                            Some(form) => format!("result_handler!({head}, {form});\n"),
                        },
                    ));
                    declarations.push(format!("{value}: F"));
                    prepare.push_str(&format!(
                        "let {value} = handler::{adapter}::create({value});\n"
                    ));
                    arguments.push(format!("&{value}"));
                    completion = Some(rust);
                }
                ParamDirection::Output if param.retval && position + 1 == params.len() => {
                    let Type::PtrMut(ty, 1) = &param.ty else {
                        return Err("output");
                    };
                    let (conversion, used) = self.convert(ty, false, "value").ok_or("output")?;
                    member.enums.extend(used.map(|e| (e, false)));
                    let mut optional = false;
                    if interface(ty).is_some() {
                        optional = required != Some(true);
                        if required.is_some() {
                            member.required = Some(native.into());
                        }
                    }
                    output = Some((conversion, optional));
                }
                _ => return Err("direction"),
            }
        }
        if completion.is_some() && output.is_some() {
            return Err("completion");
        }
        let generic = completion.map_or(String::new(), |rust| {
            format!("<F: FnOnce(Result<{rust}>) + 'static>")
        });
        let returns = match &output {
            None => "()".to_string(),
            Some((conversion, false)) => conversion.rust.clone(),
            Some((conversion, true)) => format!("Option<{}>", conversion.rust),
        };
        let declarations = declarations
            .into_iter()
            .map(|p| format!(", {p}"))
            .collect::<String>();
        let call = format!(
            "unsafe {{ {source_name}.{}({}) }}",
            native_call(method),
            arguments.join(", ")
        );
        member.code = format!(
            "pub fn {public}{generic}(&self{declarations}) -> Result<{returns}> {{\n{source}{prepare}"
        );
        match output {
            Some((conversion, false)) => member.code.push_str(&format!(
                "let value = {call}?;\nOk({})\n",
                conversion.expression
            )),
            // Bindings report a null object result as an error with a success code.
            Some((conversion, true)) => member.code.push_str(&format!(
                "match {call} {{\nOk(value) => Ok(Some({})),\nErr(error) if error.code().is_ok() => Ok(None),\nErr(error) => Err(error),\n}}\n",
                conversion.expression
            )),
            None => member.code.push_str(&format!("{call}.ok()\n")),
        }
        member.code.push_str("}\n");
        Ok(member)
    }
}

pub fn resolve(schema: &Schema, index: &Index) -> Projection {
    let mut interfaces = BTreeMap::new();
    let mut enums = BTreeMap::new();
    for (ns, name, ty) in index.iter() {
        if ns != "WebView2" {
            continue;
        }
        match ty.category() {
            TypeCategory::Interface => {
                assert!(
                    interfaces.insert(name, ty).is_none(),
                    "ambiguous interface {name}"
                );
            }
            // Flags need a separate representation.
            TypeCategory::Enum
                if !ty.has_attribute("FlagsAttribute")
                    && matches!(ty.underlying_type(), Some(Type::I32 | Type::U32)) =>
            {
                let public = schema
                    .enums
                    .get(name)
                    .and_then(|e| e.name.clone())
                    .unwrap_or_else(|| pascal_case(name.strip_prefix("COREWEBVIEW2_").unwrap()));
                enums.insert(name, (public, ty));
            }
            _ => {}
        }
    }
    for native in schema.enums.keys() {
        assert!(
            enums.contains_key(native.as_str()),
            "unsupported enum {native}"
        );
    }
    let emitter = Emitter {
        schema,
        interfaces,
        enums,
    };
    let interfaces = &emitter.interfaces;
    let mut result = Projection {
        code: "// This file is generated by tool-webview.\nuse super::*;\n".into(),
        handlers: "// This file is generated by tool-webview.\n".into(),
        filters: BTreeSet::new(),
        implement: BTreeSet::new(),
        skipped: Vec::new(),
    };
    let mut input_enums = BTreeSet::new();
    let mut output_enums = BTreeSet::new();
    let mut handlers = BTreeMap::new();
    for (name, object) in &schema.objects {
        let root = *interfaces
            .get(object.native.as_str())
            .unwrap_or_else(|| panic!("unknown interface {}", object.native));
        let mut members = BTreeMap::new();
        for ty in interfaces
            .values()
            .filter(|ty| family(**ty, root.name(), interfaces))
        {
            for method in ty.methods().filter(|m| !m.name().starts_with("remove_")) {
                assert!(
                    members.insert(method.name(), (*ty, method)).is_none(),
                    "ambiguous member {name}::{}",
                    method.name()
                );
            }
        }
        for key in object
            .docs
            .keys()
            .chain(object.exclude.iter())
            .chain(object.rename.keys())
            .chain(object.required.keys())
        {
            assert!(
                members.contains_key(key.as_str()),
                "stale member {name}::{key}"
            );
        }
        for key in &object.exclude {
            assert!(
                !object.docs.contains_key(key)
                    && !object.rename.contains_key(key)
                    && !object.required.contains_key(key),
                "excluded member {name}::{key} has contracts"
            );
        }
        let mut code = String::new();
        let mut names = BTreeSet::from(["as_interface".to_string(), "to_interface".to_string()]);
        let mut required = BTreeSet::new();
        for (native, (owner, method)) in members {
            if object.exclude.contains(native) {
                continue;
            }
            let public = object
                .rename
                .get(native)
                .cloned()
                .unwrap_or_else(|| method_name(native));
            let member = match emitter.member(object, root, owner, method, &public) {
                Ok(member) => member,
                Err(reason) => {
                    assert!(
                        !object.docs.contains_key(native) && !object.rename.contains_key(native),
                        "unsupported {reason} {name}::{native}"
                    );
                    result
                        .skipped
                        .push(format!("{name}::{native}: unsupported {reason}"));
                    continue;
                }
            };
            assert!(
                names.insert(public.clone()),
                "duplicate public member {name}::{public}"
            );
            native_doc(
                &mut code,
                object.docs.get(native).map_or("", String::as_str),
                &format!("{}::{native}", owner.name()),
                owner.name(),
                native,
            );
            code.push_str(&member.code);
            result.filters.extend(member.filters);
            if let Some((implement, line)) = member.handler {
                // Handlers are shared by every member using the same native interface.
                let existing = handlers.entry(implement.clone()).or_insert_with(|| {
                    result.handlers.push_str(&line);
                    line.clone()
                });
                assert!(
                    *existing == line,
                    "conflicting result contracts for {implement} at {name}::{native}"
                );
                result.implement.insert(implement);
            }
            for (native, input) in member.enums {
                if input {
                    input_enums.insert(native);
                } else {
                    output_enums.insert(native);
                }
            }
            required.extend(member.required);
        }
        for key in object.required.keys() {
            assert!(
                required.contains(key),
                "unused object-nullability contract {name}::{key}"
            );
        }
        assert!(names.len() > 2, "object {name} has no supported members");
        native_doc(
            &mut result.code,
            &object.doc,
            &object.native,
            &object.native,
            "",
        );
        if object.clone {
            result.code.push_str("#[derive(Clone)]\n");
        }
        let native = &object.native;
        result.code.push_str(&format!(
            "pub struct {name}(pub(crate) {native});\nimpl {name} {{\n\
             /// Borrows the retained `{native}` as `T` without `QueryInterface` or `AddRef`.\n\
             ///\n\
             /// `T` must describe the same IID, for example a caller-defined\n\
             /// `windows_core::interface`; a different IID fails to build.\n\
             pub fn as_interface<T: Interface>(&self) -> &T {{ self.0.as_interface() }}\n\
             /// Queries the native object for another interface, such as a caller-defined\n\
             /// binding for an API this crate does not wrap.\n\
             pub fn to_interface<T: Interface>(&self) -> Result<T> {{ self.0.cast() }}\n"
        ));
        result.code.push_str(&code);
        result.code.push_str("}\n");
    }
    let used_enums: BTreeSet<_> = input_enums.union(&output_enums).cloned().collect();
    for (native, item) in &schema.enums {
        assert!(used_enums.contains(native), "unreferenced enum {native}");
        if item.input {
            input_enums.insert(native.clone());
        }
    }
    let empty = Enum {
        name: None,
        doc: String::new(),
        docs: BTreeMap::new(),
        rename: BTreeMap::new(),
        input: false,
    };
    for native in &used_enums {
        let (public, ty) = &emitter.enums[native.as_str()];
        let item = schema.enums.get(native).unwrap_or(&empty);
        let storage = match ty.underlying_type() {
            Some(Type::I32) => "i32",
            _ => "u32",
        };
        let mut docs = item.docs.clone();
        let mut rename = item.rename.clone();
        let mut constants = Vec::new();
        native_doc(&mut result.code, &item.doc, native, "webview2-idl", native);
        result.code.push_str(&format!(
            "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[non_exhaustive]\npub enum {public} {{\n"
        ));
        for field in ty.fields().filter(|f| f.constant().is_some()) {
            let derived = pascal_case(field.name().strip_prefix(&format!("{native}_")).unwrap());
            let name = rename.remove(&derived).unwrap_or(derived);
            assert!(
                name != "Other",
                "{native} value Other collides with the fallback variant; rename it"
            );
            result.filters.insert(format!("WebView2.{}", field.name()));
            native_doc(
                &mut result.code,
                &docs.remove(&name).unwrap_or_default(),
                field.name(),
                "webview2-idl",
                native,
            );
            result.code.push_str(&format!("{name},\n"));
            constants.push((name, field.name()));
        }
        assert!(docs.is_empty(), "stale enum docs for {native}");
        assert!(rename.is_empty(), "stale enum renames for {native}");
        result.code.push_str(&format!(
            "/// A native value not represented by the named variants.\nOther({storage}),\n}}\n"
        ));
        if output_enums.contains(native) {
            result.code.push_str(&format!(
                "impl {public} {{\npub(crate) fn from_raw(value: {native}) -> Self {{ match value {{\n"
            ));
            for (name, constant) in &constants {
                result
                    .code
                    .push_str(&format!("{constant} => Self::{name},\n"));
            }
            result.code.push_str("value => Self::Other(value),\n}}}\n");
        }
        if input_enums.contains(native) {
            result.code.push_str(&format!(
                "impl {public} {{ pub(crate) fn to_raw(self) -> {native} {{ match self {{\n"
            ));
            for (name, constant) in &constants {
                result
                    .code
                    .push_str(&format!("Self::{name} => {constant},\n"));
            }
            result.code.push_str("Self::Other(value) => value,\n}}}\n");
        }
    }
    result
}

// Returns the `Invoke` method of a handler interface, or `None` for other interfaces.
fn callback(ty: TypeDef) -> Option<MethodDef> {
    let bases: Vec<_> = ty.interface_impls().collect();
    if !matches!(bases.as_slice(), [b] if named(&b.interface(&[]), "Windows.Win32", "IUnknown")) {
        return None;
    }
    let methods: Vec<_> = ty.methods().collect();
    match methods.as_slice() {
        [m] if m.name() == "Invoke" => Some(*m),
        _ => None,
    }
}

pub(super) fn write_generated(path: &std::path::Path, code: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--config", "newline_style=Unix"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(code.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "generated Rust did not format");
    let formatted = String::from_utf8(output.stdout).unwrap();
    match std::fs::read_to_string(path) {
        Ok(existing) if existing.replace("\r\n", "\n") == formatted => return false,
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("failed to read {}: {error}", path.display()),
    }
    std::fs::write(path, formatted).unwrap();
    true
}

pub fn generate() -> Vec<String> {
    let schema = toml::from_str(include_str!("schema.toml")).unwrap();
    let index = Index::new(vec![
        windows_metadata::reader::File::read("target\\webview\\WebView2.winmd").unwrap(),
    ]);
    let projection = resolve(&schema, &index);
    let files = [
        ("crates\\libs\\webview\\src\\generated.rs", &projection.code),
        (
            "crates\\libs\\webview\\src\\generated_handlers.rs",
            &projection.handlers,
        ),
    ];
    for (path, code) in files {
        write_generated(std::path::Path::new(path), code);
    }
    let mut skipped = projection.skipped.join("\n");
    skipped.push('\n');
    std::fs::write("target\\webview\\skipped.txt", skipped).unwrap();
    println!(
        "skipped {} unsupported WebView2 members (target\\webview\\skipped.txt)",
        projection.skipped.len()
    );
    let mut args = vec!["--filter".into()];
    args.extend(projection.filters);
    args.push("--implement".into());
    args.extend(projection.implement);
    args
}
