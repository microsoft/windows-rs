use super::*;

#[derive(Default)]
pub struct Index<'a> {
    pub namespaces: BTreeMap<String, Namespace<'a>>,
}

#[derive(Default)]
pub struct Namespace<'a> {
    pub types: BTreeMap<String, Vec<(&'a File, &'a Item)>>,
    nested: BTreeMap<String, bool>,
    pub functions: BTreeMap<String, Vec<(&'a File, &'a Item)>>,
    pub constants: BTreeMap<String, Vec<(&'a File, &'a Item)>>,
}

impl<'a> Index<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, file: &'a File, namespace: &str, item: &'a Item) {
        if let Item::Module(module) = item {
            let name = module.name.unraw_to_string();
            for item in &module.items {
                let namespace = if namespace.is_empty() {
                    name.clone()
                } else {
                    format!("{namespace}.{name}")
                };
                self.insert(file, &namespace, item);
            }
        } else {
            match item {
                Item::Struct(record) => self.insert_nested(
                    namespace,
                    &record.name.unraw_to_string(),
                    &record.body,
                    record.winrt,
                ),
                Item::Union(record) => self.insert_nested(
                    namespace,
                    &record.name.unraw_to_string(),
                    &record.body,
                    false,
                ),
                _ => {}
            }
            let namespace = self.namespaces.entry(namespace.to_string()).or_default();

            match item {
                Item::Fn(..) => {
                    namespace
                        .functions
                        .entry(item.to_string())
                        .or_default()
                        .push((file, item));
                }
                Item::Const(..) => {
                    namespace
                        .constants
                        .entry(item.to_string())
                        .or_default()
                        .push((file, item));
                }
                _ => {
                    namespace
                        .types
                        .entry(item.to_string())
                        .or_default()
                        .push((file, item));
                }
            }
        }
    }

    pub fn validate(&self, output: &mut metadata::writer::File) -> Result<(), Error> {
        for (namespace, members) in &self.namespaces {
            for table in [&members.types, &members.functions, &members.constants] {
                for (name, variants) in table {
                    let mut architectures = BTreeMap::<usize, i32>::new();
                    for (file, item) in variants {
                        let encoder = Encoder {
                            output,
                            index: self,
                            file,
                            namespace,
                            name,
                            generics: vec![],
                            classes: None,
                        };
                        let arity = match item {
                            Item::Interface(item) => item.generics.params.len(),
                            Item::Delegate(item) => item.sig.generics.params.len(),
                            _ => 0,
                        };
                        if name == "Apis"
                            && arity == 0
                            && !matches!(item, Item::Fn(_) | Item::Const(_))
                            && (!members.functions.is_empty() || !members.constants.is_empty())
                        {
                            return encoder.err(
                                item.ident(),
                                "`Apis` conflicts with the generated function and constant container",
                            );
                        }
                        let arch = if matches!(item, Item::Attribute(_) | Item::Class(_)) {
                            -1
                        } else {
                            encoder.declaration_arch(item.attrs())?
                        };
                        let previous = architectures.entry(arity).or_default();
                        if *previous & arch != 0 {
                            return encoder
                                .err(item.ident(), &format!("duplicate declaration `{name}`"));
                        }
                        *previous |= arch;
                    }
                }
            }
        }
        Ok(())
    }

    fn insert_nested(&mut self, namespace: &str, parent: &str, body: &'a RecordBody, winrt: bool) {
        let inline = body
            .fields
            .iter()
            .enumerate()
            .filter_map(|(position, field)| {
                if let FieldType::Nested(record) = &field.ty {
                    let name = parent.rsplit('/').next().unwrap();
                    Some((format!("{name}_{position}"), record.as_ref()))
                } else {
                    None
                }
            });
        for (name, record) in body
            .records
            .iter()
            .map(|record| (record.name.as_ref().unwrap().unraw_to_string(), record))
            .chain(inline)
        {
            let name = format!("{parent}/{name}");
            self.namespaces
                .entry(namespace.to_string())
                .or_default()
                .nested
                .entry(name.clone())
                .or_insert(winrt);
            self.insert_nested(namespace, &name, &record.body, winrt);
        }
    }

    pub fn contains(&self, namespace: &str, name: &str) -> bool {
        self.namespaces.get(namespace).is_some_and(|namespace| {
            namespace.nested.contains_key(name)
                || namespace.types.get(name).is_some_and(|v| !v.is_empty())
        })
    }

    pub fn is_value_type(&self, namespace: &str, name: &str) -> bool {
        self.namespaces
            .get(namespace)
            .is_some_and(|namespace| namespace.nested.contains_key(name))
            || self
                .namespaces
                .get(namespace)
                .and_then(|namespace| namespace.types.get(name))
                .and_then(|v| v.first())
                .is_some_and(|(_, item)| {
                    matches!(
                        item,
                        Item::Struct(_) | Item::Enum(_) | Item::Union(_) | Item::Typedef(_)
                    )
                })
    }

    pub fn get<'b>(&'b self, namespace: &str, name: &str) -> impl Iterator<Item = &'b Item> {
        self.namespaces
            .get(namespace)
            .and_then(|namespace| namespace.types.get(name))
            .into_iter()
            .flatten()
            .map(|(_, item)| *item)
    }

    pub fn is_winrt(&self, namespace: &str, name: &str) -> Option<bool> {
        if let Some(winrt) = self
            .namespaces
            .get(namespace)
            .and_then(|namespace| namespace.nested.get(name))
        {
            return Some(*winrt);
        }
        self.namespaces
            .get(namespace)
            .and_then(|ns| ns.types.get(name))
            .and_then(|v| v.first())
            .map(|(_, item)| match item {
                Item::Struct(s) => s.winrt,
                Item::Enum(e) => e.winrt,
                Item::Interface(i) => i.winrt,
                Item::Attribute(a) => a.winrt,
                // Delegates and classes are always WinRT.
                Item::Delegate(_) | Item::Class(_) => true,
                // Unions, callbacks, and typedefs are always non-WinRT.
                Item::Union(_) | Item::Callback(_) | Item::Typedef(_) => false,
                Item::Fn(_) | Item::Const(_) | Item::Module(_) => false,
            })
    }
}
