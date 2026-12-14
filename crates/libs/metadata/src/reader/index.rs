use super::*;

/// Indexes metadata as raw types and as Win32 `Apis`-expanded items.
pub struct Index {
    // Keys borrow from the string heaps of `files`; see `Index::name`.
    namespaces: FxHashMap<&'static str, Namespace>,
    nested: FxHashMap<(usize, usize), Vec<usize>>,
    files: Vec<File>,
    architecture: i32,
}

#[derive(Default)]
struct Namespace {
    // Every type, including `Apis` classes, as `(file_pos, typedef_pos)`.
    types: FxHashMap<&'static str, Slots<(u32, u32)>>,
    // The members of `Apis` classes.
    apis: FxHashMap<&'static str, Slots<Api>>,
}

#[derive(Copy, Clone)]
enum Api {
    Fn(u32, u32),    // (file_pos, methoddef_pos)
    Const(u32, u32), // (file_pos, field_pos)
}

/// The rows sharing a name. Most names have one row, which is stored inline.
enum Slots<T> {
    One(T),
    Many(Vec<T>),
}

impl<T: Copy> Slots<T> {
    fn insert(map: &mut FxHashMap<&'static str, Self>, name: &'static str, value: T) {
        match map.entry(name) {
            hash_map::Entry::Vacant(entry) => {
                entry.insert(Self::One(value));
            }
            hash_map::Entry::Occupied(mut entry) => match entry.get_mut() {
                Self::One(first) => {
                    let first = *first;
                    entry.insert(Self::Many(vec![first, value]));
                }
                Self::Many(values) => values.push(value),
            },
        }
    }
}

impl<T> std::ops::Deref for Slots<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        match self {
            Self::One(value) => std::slice::from_ref(value),
            Self::Many(values) => values,
        }
    }
}

impl<'a, T> IntoIterator for &'a Slots<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// An individually-addressable item exposed by [`Index::iter_items`] and friends.
#[derive(Copy, Clone, Debug)]
pub enum Item<'a> {
    Type(TypeDef<'a>),
    Fn(MethodDef<'a>),
    Const(Field<'a>),
}

impl Index {
    /// Reads a single metadata file from disk and builds an `Index` for it.
    #[must_use]
    pub fn read<P: AsRef<std::path::Path>>(path: P) -> Option<Self> {
        Some(Self::new(vec![File::read(path)?]))
    }

    /// Builds an `Index` over the given metadata files.
    #[must_use]
    pub fn new(files: Vec<File>) -> Self {
        Self::new_for_architecture(files, 0)
    }

    /// Builds an `Index` filtered to one architecture bit (1=X86, 2=X64, 4=Arm64). A zero bit
    /// preserves all architecture-specific rows.
    #[must_use]
    pub fn new_for_architecture(files: Vec<File>, architecture: i32) -> Self {
        let mut index = Self {
            namespaces: FxHashMap::default(),
            nested: FxHashMap::default(),
            files,
            architecture,
        };

        let mut namespaces: FxHashMap<&'static str, Namespace> = FxHashMap::default();
        let mut nested: FxHashMap<(usize, usize), Vec<usize>> = FxHashMap::default();

        for (file_pos, file) in index.files.iter().enumerate() {
            for def_pos in file.TypeDef() {
                let namespace = file.str(def_pos, TypeDef::TABLE, 2);

                if namespace.is_empty()
                    || !index.supported(&TypeDef(Row::new(&index, file_pos, def_pos)))
                {
                    continue;
                }

                let name = trim_tick(file.str(def_pos, TypeDef::TABLE, 1));

                Slots::insert(
                    &mut namespaces.entry(Self::name(namespace)).or_default().types,
                    Self::name(name),
                    (file_pos as u32, def_pos as u32),
                );
            }

            for map in file.NestedClass() {
                let inner = file.usize(map, NestedClass::TABLE, 0) - 1;
                let outer = file.usize(map, NestedClass::TABLE, 1) - 1;

                if index.supported(&TypeDef(Row::new(&index, file_pos, inner))) {
                    nested.entry((file_pos, outer)).or_default().push(inner);
                }
            }
        }

        index.namespaces = namespaces;
        index.nested = nested;

        let apis: Vec<_> = index
            .namespaces
            .iter()
            .map(|(name, namespace)| (*name, index.expand_apis(namespace)))
            .collect();
        for (name, apis) in apis {
            index.namespaces.get_mut(name).unwrap().apis = apis;
        }

        index
    }

    fn supported(&self, row: &dyn HasAttributes) -> bool {
        if self.architecture == 0 {
            return true;
        }
        let arches = row.arches();
        arches == 0 || arches & self.architecture != 0
    }

    fn type_def(&self, (file, pos): (u32, u32)) -> TypeDef<'_> {
        TypeDef(Row::new(self, file as usize, pos as usize))
    }

    // Win32 `Apis` classes hold functions and constants and are not items themselves.
    fn is_apis(def: TypeDef) -> bool {
        !def.flags().contains(TypeAttributes::WindowsRuntime)
            && def.category() == TypeCategory::Class
    }

    fn expand_apis(&self, namespace: &Namespace) -> FxHashMap<&'static str, Slots<Api>> {
        let defs: Vec<_> = namespace
            .types
            .get("Apis")
            .into_iter()
            .flatten()
            .filter(|def| Self::is_apis(self.type_def(**def)))
            .collect();
        let capacity = defs
            .iter()
            .map(|def| self.type_def(**def))
            .map(|def| def.methods().len() + def.fields().len())
            .sum();
        let mut apis = FxHashMap::with_capacity_and_hasher(capacity, Default::default());

        for def in defs {
            let file = def.0;
            let def = self.type_def(*def);
            for method in def.methods().filter(|method| self.supported(method)) {
                Slots::insert(
                    &mut apis,
                    Self::name(method.name()),
                    Api::Fn(file, method.0.pos as u32),
                );
            }
            for field in def.fields().filter(|field| self.supported(field)) {
                Slots::insert(
                    &mut apis,
                    Self::name(field.name()),
                    Api::Const(file, field.0.pos as u32),
                );
            }
        }

        apis
    }

    // The items in `namespace`: its types other than `Apis` classes, then their members.
    fn items_in<'a>(
        &'a self,
        namespace: &'a Namespace,
    ) -> impl Iterator<Item = (&'a str, Item<'a>)> + 'a {
        let types = namespace.types.iter().flat_map(move |(name, defs)| {
            defs.iter()
                .map(move |def| self.type_def(*def))
                .filter(move |def| !(*name == "Apis" && Self::is_apis(*def)))
                .map(move |def| (*name, Item::Type(def)))
        });
        let apis = namespace
            .apis
            .iter()
            .flat_map(move |(name, apis)| apis.iter().map(move |api| (*name, self.api(*api))));
        types.chain(apis)
    }

    // Extends a string read from one of the index's files to the index's own lifetime.
    fn name(name: &str) -> &'static str {
        // SAFETY: every key comes from the string heap of a `File` owned by the `Index`. A
        // `File` never mutates or reallocates its bytes, the `Index` never removes or mutates its
        // files, and the heap allocation does not move when the `Index` moves. Keys are only
        // exposed through borrows of the `Index`.
        unsafe { std::mem::transmute::<&str, &'static str>(name) }
    }

    /// Leaks `self` for consumers that need `'static` metadata rows.
    #[must_use]
    pub fn leak(self) -> &'static Self {
        Box::leak(Box::new(self))
    }

    /// Reads one metadata file and leaks the resulting `Index`.
    #[must_use]
    pub fn read_static<P: AsRef<std::path::Path>>(path: P) -> Option<&'static Self> {
        Some(Self::new(vec![File::read(path)?]).leak())
    }

    pub(crate) fn files(&self, pos: usize) -> &File {
        &self.files[pos]
    }

    /// Iterates `(namespace, name, TypeDef)` triples over every type in the index.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str, TypeDef<'_>)> + '_ {
        self.namespaces
            .iter()
            .flat_map(|(namespace, entry)| {
                entry
                    .types
                    .iter()
                    .map(move |(name, types)| (*namespace, *name, types))
            })
            .flat_map(move |(namespace, name, types)| {
                types
                    .iter()
                    .map(move |def| (namespace, name, self.type_def(*def)))
            })
    }

    /// Iterates every `TypeDef` in the index.
    pub fn types(&self) -> impl Iterator<Item = TypeDef<'_>> + '_ {
        self.namespaces
            .values()
            .flat_map(|namespace| namespace.types.values())
            .flatten()
            .map(|def| self.type_def(*def))
    }

    /// Iterates the `TypeDef`s matching `(namespace, name)`.
    pub fn get(&self, namespace: &str, name: &str) -> impl Iterator<Item = TypeDef<'_>> + '_ {
        self.namespaces
            .get(namespace)
            .and_then(|namespace| namespace.types.get(name))
            .into_iter()
            .flatten()
            .map(|def| self.type_def(*def))
    }

    /// Returns whether any type lives in `namespace`.
    pub fn contains_namespace(&self, namespace: &str) -> bool {
        self.namespaces.contains_key(namespace)
    }

    /// Returns whether the `(namespace, name)` type exists.
    pub fn contains(&self, namespace: &str, name: &str) -> bool {
        self.get(namespace, name).next().is_some()
    }

    /// Returns the assembly name of the first file in which `(namespace, name)` was defined.
    pub fn assembly_name(&self, namespace: &str, name: &str) -> Option<&str> {
        self.namespaces
            .get(namespace)
            .and_then(|namespace| namespace.types.get(name))
            .and_then(|types| types.first())
            .map(|(file, _)| self.files(*file as usize))
            .and_then(|file| file.assembly_name())
    }

    /// Returns the single `TypeDef` matching `(namespace, name)`, panicking if there are zero
    /// or more than one.
    #[track_caller]
    pub fn expect(&self, namespace: &str, name: &str) -> TypeDef<'_> {
        let mut iter = self.get(namespace, name);

        if let Some(def) = iter.next() {
            if iter.next().is_none() {
                def
            } else {
                panic!("more than one type found: {namespace}.{name}");
            }
        } else {
            panic!("type not found: {namespace}.{name}")
        }
    }

    /// Iterates the types directly nested inside `ty`. Use [`Self::nested_recursive`] to recurse.
    pub fn nested(&self, ty: TypeDef) -> impl Iterator<Item = TypeDef<'_>> + '_ {
        self.nested
            .get(&(ty.0.file, ty.0.pos))
            .into_iter()
            .flatten()
            .copied()
            .map(move |pos| {
                TypeDef(Row {
                    index: self,
                    file: ty.0.file,
                    pos,
                })
            })
    }

    /// Depth-first walk of every type nested directly or transitively inside `ty`.
    pub fn nested_recursive<'a>(&'a self, ty: TypeDef<'a>) -> Vec<TypeDef<'a>> {
        let mut out = Vec::new();
        self.collect_nested(ty, &mut out);
        out
    }

    fn collect_nested<'a>(&'a self, ty: TypeDef<'a>, out: &mut Vec<TypeDef<'a>>) {
        for inner in self.nested(ty) {
            out.push(inner);
            self.collect_nested(inner, out);
        }
    }

    /// Iterates every namespace that contains at least one item.
    pub fn namespaces(&self) -> impl Iterator<Item = &str> + '_ {
        self.namespaces
            .iter()
            .filter(|(_, namespace)| self.items_in(namespace).next().is_some())
            .map(|(namespace, _)| *namespace)
    }

    /// Iterates `(namespace, name, Item)` triples over every item in the index.
    pub fn iter_items(&self) -> impl Iterator<Item = (&str, &str, Item<'_>)> + '_ {
        self.namespaces.iter().flat_map(|(namespace, entry)| {
            self.items_in(entry)
                .map(move |(name, item)| (*namespace, name, item))
        })
    }

    /// Iterates every `Item` in the index.
    pub fn items(&self) -> impl Iterator<Item = Item<'_>> + '_ {
        self.namespaces
            .values()
            .flat_map(|namespace| self.items_in(namespace).map(|(_, item)| item))
    }

    /// Iterates `(name, Item)` pairs in `namespace`.
    pub fn namespace_items(&self, namespace: &str) -> impl Iterator<Item = (&str, Item<'_>)> + '_ {
        self.namespaces
            .get(namespace)
            .into_iter()
            .flat_map(|namespace| self.items_in(namespace))
    }

    /// Iterates the `Item`s matching `(namespace, name)`.
    pub fn get_item(&self, namespace: &str, name: &str) -> impl Iterator<Item = Item<'_>> + '_ {
        let namespace = self.namespaces.get(namespace);
        let apis = name == "Apis";
        let types = namespace
            .and_then(|namespace| namespace.types.get(name))
            .into_iter()
            .flatten()
            .map(|def| self.type_def(*def))
            .filter(move |def| !(apis && Self::is_apis(*def)))
            .map(Item::Type);
        let members = namespace
            .and_then(|namespace| namespace.apis.get(name))
            .into_iter()
            .flatten()
            .map(|api| self.api(*api));
        types.chain(members)
    }

    /// Returns the single `Item` matching `(namespace, name)`, panicking if there are zero
    /// or more than one.
    #[track_caller]
    pub fn expect_item(&self, namespace: &str, name: &str) -> Item<'_> {
        let mut iter = self.get_item(namespace, name);

        if let Some(item) = iter.next() {
            if iter.next().is_none() {
                item
            } else {
                panic!("more than one item found: {namespace}.{name}");
            }
        } else {
            panic!("item not found: {namespace}.{name}")
        }
    }

    fn api(&self, api: Api) -> Item<'_> {
        match api {
            Api::Fn(file, pos) => Item::Fn(MethodDef(Row::new(self, file as usize, pos as usize))),
            Api::Const(file, pos) => {
                Item::Const(Field(Row::new(self, file as usize, pos as usize)))
            }
        }
    }
}
