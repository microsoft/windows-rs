use super::*;

#[derive(Debug)]
pub enum Item {
    Attribute(Attribute),
    Callback(Callback),
    Class(Class),
    Const(Const),
    Delegate(Delegate),
    Enum(Enum),
    Fn(Fn),
    Interface(Interface),
    Module(Module),
    Struct(Struct),
    Typedef(Typedef),
    Union(Union),
}

impl Item {
    pub fn type_def_name(&self) -> String {
        let arity = match self {
            Self::Interface(item) => item.generics.params.len(),
            Self::Delegate(item) => item.sig.generics.params.len(),
            _ => 0,
        };
        type_def_name(&self.to_string(), arity)
    }

    pub fn ident(&self) -> &syn::Ident {
        match self {
            Self::Attribute(item) => &item.name,
            Self::Callback(item) => &item.sig.ident,
            Self::Class(item) => &item.name,
            Self::Const(item) => &item.name,
            Self::Delegate(item) => &item.sig.ident,
            Self::Enum(item) => &item.name,
            Self::Fn(item) => &item.sig.ident,
            Self::Interface(item) => &item.name,
            Self::Module(item) => &item.name,
            Self::Struct(item) => &item.name,
            Self::Typedef(item) => &item.name,
            Self::Union(item) => &item.name,
        }
    }

    pub fn attrs(&self) -> &[syn::Attribute] {
        match self {
            Self::Attribute(Attribute { attrs, .. })
            | Self::Callback(Callback { attrs, .. })
            | Self::Class(Class { attrs, .. })
            | Self::Const(Const { attrs, .. })
            | Self::Delegate(Delegate { attrs, .. })
            | Self::Enum(Enum { attrs, .. })
            | Self::Fn(Fn { attrs, .. })
            | Self::Interface(Interface { attrs, .. })
            | Self::Module(Module { attrs, .. })
            | Self::Struct(Struct { attrs, .. })
            | Self::Typedef(Typedef { attrs, .. })
            | Self::Union(Union { attrs, .. }) => attrs,
        }
    }

    fn replace_attrs(&mut self, new: Vec<syn::Attribute>) -> Vec<syn::Attribute> {
        match self {
            Self::Attribute(Attribute { attrs, .. })
            | Self::Callback(Callback { attrs, .. })
            | Self::Class(Class { attrs, .. })
            | Self::Const(Const { attrs, .. })
            | Self::Delegate(Delegate { attrs, .. })
            | Self::Enum(Enum { attrs, .. })
            | Self::Fn(Fn { attrs, .. })
            | Self::Interface(Interface { attrs, .. })
            | Self::Module(Module { attrs, .. })
            | Self::Struct(Struct { attrs, .. })
            | Self::Typedef(Typedef { attrs, .. })
            | Self::Union(Union { attrs, .. }) => std::mem::replace(attrs, new),
        }
    }
}

impl std::fmt::Display for Item {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.ident().unraw_to_string().fmt(f)
    }
}

impl syn::parse::Parse for Item {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let attrs = input.call(syn::Attribute::parse_outer)?;
        let lookahead = input.lookahead1();

        let mut item = if lookahead.peek(syn::Token![struct]) {
            input.parse().map(Item::Struct)
        } else if lookahead.peek(syn::Token![enum]) {
            input.parse().map(Item::Enum)
        } else if lookahead.peek(syn::Token![mod]) {
            input.parse().map(Item::Module)
        } else if lookahead.peek(interface) {
            input.parse().map(Item::Interface)
        } else if lookahead.peek(attribute) {
            input.parse().map(Item::Attribute)
        } else if lookahead.peek(syn::Token![union]) {
            input.parse().map(Item::Union)
        } else if lookahead.peek(syn::Token![extern]) {
            if attrs
                .iter()
                .find(|a| a.path().is_ident("library"))
                .is_some()
            {
                input.parse().map(Item::Fn)
            } else {
                input.parse().map(Item::Callback)
            }
        } else if lookahead.peek(syn::Token![const]) {
            input.parse().map(Item::Const)
        } else if lookahead.peek(delegate) {
            input.parse().map(Item::Delegate)
        } else if lookahead.peek(class) {
            input.parse().map(Item::Class)
        } else if lookahead.peek(syn::Token![type]) {
            input.parse().map(Item::Typedef)
        } else {
            Err(lookahead.error())
        }?;

        item.replace_attrs(attrs);
        Ok(item)
    }
}
