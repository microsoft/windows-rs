use super::*;

#[derive(Default)]
pub struct Layout {
    modules: BTreeMap<String, Self>,
    winrt: BTreeMap<String, Vec<TokenStream>>,
    win32: BTreeMap<String, Vec<TokenStream>>,
}

impl Layout {
    pub fn new() -> Self {
        Self {
            modules: BTreeMap::new(),
            winrt: BTreeMap::new(),
            win32: BTreeMap::new(),
        }
    }

    pub fn insert(&mut self, namespace: &str, name: &str, winrt: bool, tokens: TokenStream) {
        if let Some((first, rest)) = namespace.split_once('.') {
            self.modules
                .entry(first.to_string())
                .or_default()
                .insert(rest, name, winrt, tokens);
        } else if winrt {
            self.modules
                .entry(namespace.to_string())
                .or_default()
                .winrt
                .entry(name.to_string())
                .or_default()
                .push(tokens);
        } else {
            self.modules
                .entry(namespace.to_string())
                .or_default()
                .win32
                .entry(name.to_string())
                .or_default()
                .push(tokens);
        }
    }

    fn is_all_winrt(&self) -> bool {
        self.win32.is_empty() && self.modules.values().all(|m| m.is_all_winrt())
    }

    fn is_all_win32(&self) -> bool {
        self.winrt.is_empty() && self.modules.values().all(|m| m.is_all_win32())
    }

    fn into_module_plain(self, name: &str) -> TokenStream {
        if self.modules.is_empty() && self.winrt.is_empty() && self.win32.is_empty() {
            return TokenStream::new();
        }

        let mut body = TokenStream::new();

        for (name, module) in self.modules {
            body.extend(module.into_module_plain(&name));
        }

        for items in self.winrt.into_values().chain(self.win32.into_values()) {
            push_items(&mut body, items);
        }

        module(None, name, body)
    }

    fn into_module(self, name: &str) -> TokenStream {
        let has_modules = !self.modules.is_empty();
        let has_winrt = !self.winrt.is_empty();
        let has_win32 = !self.win32.is_empty();

        // When all content in this module (direct items and all nested sub-modules) is winrt-only,
        // emit a single `#[winrt] mod` block rather than separate `mod` and `#[winrt] mod` blocks.
        // This applies whether the winrt items are direct children or live only in nested
        // modules.
        if !has_win32 && has_modules && self.modules.values().all(|m| m.is_all_winrt()) {
            let mut body = TokenStream::new();
            for (name, module) in self.modules {
                body.extend(module.into_module_plain(&name));
            }
            for items in self.winrt.into_values() {
                push_items(&mut body, items);
            }
            return module(Some("winrt"), name, body);
        }

        // Symmetric case for win32.
        if !has_winrt && has_modules && self.modules.values().all(|m| m.is_all_win32()) {
            let mut body = TokenStream::new();
            for (name, module) in self.modules {
                body.extend(module.into_module_plain(&name));
            }
            for items in self.win32.into_values() {
                push_items(&mut body, items);
            }
            return module(Some("win32"), name, body);
        }

        let mut output = TokenStream::new();

        if has_modules {
            let mut body = TokenStream::new();
            for (name, module) in self.modules {
                body.extend(module.into_module(&name));
            }
            output.extend(module(None, name, body));
        }

        if has_winrt {
            let mut body = TokenStream::new();
            for items in self.winrt.into_values() {
                push_items(&mut body, items);
            }
            output.extend(module(Some("winrt"), name, body));
        }

        if has_win32 {
            let mut body = TokenStream::new();
            for items in self.win32.into_values() {
                push_items(&mut body, items);
            }
            output.extend(module(Some("win32"), name, body));
        }

        output
    }

    /// Formats the layout as RDL source.
    pub fn format(self) -> String {
        let mut output = TokenStream::new();
        for (name, module) in self.modules {
            output.extend(module.into_module(&name));
        }
        formatter::format_tokens(output)
    }
}

/// Appends same-named items in formatted order.
fn push_items(body: &mut TokenStream, mut items: Vec<TokenStream>) {
    items.sort_by_cached_key(|item| formatter::format_tokens(item.clone()));
    body.extend(items);
}

fn module(kind: Option<&str>, name: &str, body: TokenStream) -> TokenStream {
    let name = write_ident(name);
    let mut tokens = TokenStream::new();
    if let Some(kind) = kind {
        let kind = proc_macro2::Ident::new(kind, Span::call_site());
        tokens.extend(quote! { #[#kind] });
    }
    tokens.extend(quote! { mod #name });
    tokens.extend([proc_macro2::TokenTree::Group(proc_macro2::Group::new(
        proc_macro2::Delimiter::Brace,
        body,
    ))]);
    tokens
}
