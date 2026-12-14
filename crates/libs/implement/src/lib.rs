//! Implement COM interfaces for Rust types.
//!
//! See [`implement`] for an example.

use quote::{ToTokens, quote};

mod r#gen;
use r#gen::gen_all;

#[cfg(test)]
mod tests;

/// Implements one or more COM interfaces for a struct or enum.
///
/// ```
/// use windows_core::*;
///
/// #[interface("094d70d6-5202-44b8-abb8-43860da5aca2")]
/// unsafe trait IValue: IUnknown {
///     fn GetValue(&self, value: *mut i32) -> HRESULT;
/// }
///
/// #[implement(IValue)]
/// struct Value(i32);
///
/// impl IValue_Impl for Value_Impl {
///     unsafe fn GetValue(&self, value: *mut i32) -> HRESULT {
///         unsafe { *value = self.0 };
///         HRESULT(0)
///     }
/// }
///
/// let _: IValue = Value(123).into();
/// ```
///
/// Implementations must be `'static + Send + Sync`: interfaces can outlive their creator, COM
/// calls may overlap, and another thread may release the final reference. `Agile = false` does
/// not enforce thread affinity in the MTA.
///
/// A `Send` field that is not `Sync` cannot be published, even with agility disabled:
///
/// ```compile_fail,E0277
/// use std::cell::Cell;
/// use windows_core::*;
///
/// #[interface("094d70d6-5202-44b8-abb8-43860da5aca2")]
/// unsafe trait IValue: IUnknown {}
///
/// #[implement(IValue, Agile = false)]
/// struct Value(Cell<u32>);
///
/// impl IValue_Impl for Value_Impl {}
///
/// let _: IValue = Value(Cell::new(0)).into();
/// ```
///
/// A `Sync` field that is not `Send` is also rejected, including for static storage:
///
/// ```compile_fail,E0277
/// use std::sync::MutexGuard;
/// use windows_core::*;
///
/// #[interface("094d70d6-5202-44b8-abb8-43860da5aca2")]
/// unsafe trait IValue: IUnknown {}
///
/// #[implement(IValue)]
/// struct Value(Option<MutexGuard<'static, ()>>);
///
/// impl IValue_Impl for Value_Impl {}
///
/// let _ = Value(None).into_static();
/// ```
///
/// Interfaces can outlive their creator, so implementations cannot borrow stack data:
///
/// ```compile_fail,E0597
/// use windows_core::*;
/// #[interface("094d70d6-5202-44b8-abb8-43860da5aca2")]
/// unsafe trait IValue: IUnknown {}
/// #[implement(IValue, Agile = false)]
/// struct Value<'a>(&'a u32);
/// impl IValue_Impl for Value_Impl<'_> {}
/// fn escape() -> IValue {
///     let value = 123;
///     Value(&value).into()
/// }
/// ```
///
/// Constructing a `ComObject` does not permit borrowed implementation state either:
///
/// ```compile_fail,E0597
/// use windows_core::*;
/// #[implement(Agile = false)]
/// struct Value<'a>(&'a u32);
/// fn escape() -> IUnknown {
///     let value = 123;
///     ComObject::new(Value(&value)).into_interface()
/// }
/// ```
///
/// Requesting only a borrowed interface view still requires `'static` implementation state:
///
/// ```compile_fail,E0597
/// use windows_core::*;
/// #[implement(Agile = false)]
/// struct Value<'a>(&'a u32);
/// fn escape() -> IUnknown {
///     let value = 123;
///     let object = ComObject::new(Value(&value));
///     object.as_interface::<IUnknown>().to_owned()
/// }
/// ```
///
/// Lifetime-generic types can still refer to static data:
///
/// ```
/// use windows_core::*;
/// #[implement]
/// struct Value<'a>(&'a u32);
/// static VALUE: u32 = 123;
/// let object = ComObject::new(Value(&VALUE));
/// assert_eq!(*object.get().0, 123);
/// let interface: IUnknown = object.clone().into_interface();
/// assert_eq!(interface, object.as_interface::<IUnknown>().to_owned());
/// ```
///
/// # Composable classes
///
/// `Composable = true` implements an unsealed WinRT runtime class that other classes can derive
/// from. The runtime class comes first, followed by its overridable and protected interfaces:
///
/// ```ignore
/// #[implement(Base, IBaseOverrides, IBaseProtected, Composable = true)]
/// struct BaseImpl(i32);
///
/// impl IBase_Impl for BaseImpl_Impl {
///     fn Describe(&self) -> Result<HSTRING> {
///         // Calls through the outer object, so a derived override wins.
///         let name = self.as_interface::<Base>().Name()?;
///         Ok(format!("{}({})", name.to_string_lossy(), self.0).into())
///     }
/// }
///
/// impl IBaseFactory_Impl for Factory_Impl {
///     unsafe fn WithValue(
///         &self,
///         value: i32,
///         outer: Ref<IInspectable>,
///         inner: OutRef<IInspectable>,
///     ) -> Result<Base> {
///         unsafe { BaseImpl(value).into_composable(outer, inner) }
///     }
/// }
/// ```
///
/// With a null `outer`, `into_composable` returns an ordinary object and `inner` receives another
/// reference to it. Otherwise, the object delegates `QueryInterface`, reference counting, and the
/// `IInspectable` methods to `outer`, and `inner` receives the non-delegating `IInspectable` that
/// the outer object owns. The outer must be agile, since the object calls it, and the interfaces
/// it returns, from any thread. `From<BaseImpl> for Base` constructs a standalone object.
///
/// | Call on `self` | Dispatches to |
/// | --- | --- |
/// | `as_interface::<Base>()` | The outer object, including derived overrides |
/// | `as_interface::<IBaseOverrides>()` | This implementation |
/// | `to_interface::<I>()` | An owned reference that keeps the outer object alive |
///
/// A composable object has no `ComObject`, so `cast_object` cannot find it. The aggregated inner
/// object answers only `IUnknown`, `IInspectable`, and the declared interfaces; weak references,
/// `IAgileObject`, and `IMarshal` come from the outer object.
///
/// Adding `Compose = true` implements a composable class that derives from another composable
/// class. `into_composable` then takes a closure that composes the base class, and there is no
/// `From` conversion. The object declares the base class's overridable interfaces that it
/// overrides; queries for anything else reach the base:
///
/// ```ignore
/// #[implement(Middle, IMiddleOverrides, IBaseOverrides, Composable = true, Compose = true)]
/// struct MiddleImpl;
///
/// impl IMiddleFactory_Impl for Factory_Impl {
///     unsafe fn WithValue(
///         &self,
///         value: i32,
///         outer: Ref<IInspectable>,
///         inner: OutRef<IInspectable>,
///     ) -> Result<Middle> {
///         unsafe {
///             MiddleImpl.into_composable(outer, inner, |base| {
///                 Base::WithValue_compose(value, base)
///             })
///         }
///     }
/// }
/// ```
///
/// Any `Compose = true` object can call the base class's implementation of an overridable method
/// with `base`, which queries the base's inner object and so does not dispatch to an override.
/// Only methods of the requested interface bypass overrides; calling `Name` through
/// `base::<Base>()` queries the outer object for `IBaseOverrides` and reaches the override again.
/// `base` accepts the base classes and their exclusive instance interfaces, including protected
/// interfaces, which bindgen marks with `ComposableInterface`:
///
/// ```ignore
/// impl IBaseOverrides_Impl for MiddleImpl_Impl {
///     fn Name(&self) -> Result<HSTRING> {
///         let base = self.base::<IBaseOverrides>()?.Name()?;
///         Ok(format!("Middle:{}", base.to_string_lossy()).into())
///     }
/// }
/// ```
#[proc_macro_attribute]
pub fn implement(
    attributes: proc_macro::TokenStream,
    type_tokens: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    implement_core(attributes.into(), type_tokens.into()).into()
}

fn implement_core(
    attributes: proc_macro2::TokenStream,
    item_tokens: proc_macro2::TokenStream,
) -> proc_macro2::TokenStream {
    let attributes = match syn::parse2::<ImplementAttributes>(attributes) {
        Ok(a) => a,
        Err(e) => return e.into_compile_error(),
    };
    let original_type = match syn::parse2::<syn::DeriveInput>(item_tokens) {
        Ok(t) => t,
        Err(e) => return e.into_compile_error(),
    };
    if let syn::Data::Union(union) = &original_type.data {
        return syn::Error::new_spanned(union.union_token, "expected a struct or enum")
            .into_compile_error();
    }
    if attributes.composable && attributes.implement.is_empty() {
        return syn::Error::new(
            proc_macro2::Span::call_site(),
            "`Composable` requires the runtime class as the first interface",
        )
        .into_compile_error();
    }

    let inputs = ImplementInputs {
        original_ident: original_type.ident.clone(),
        interface_chains: convert_implements_to_interface_chains(attributes.implement),
        trust_level: attributes.trust_level,
        agile: attributes.agile,
        compose: attributes.compose,
        composable: attributes.composable,
        impl_ident: quote::format_ident!("{}_Impl", &original_type.ident),
        constraints: {
            let ident = &original_type.ident;
            let (_, ty_generics, where_clause) = original_type.generics.split_for_impl();
            let predicates = where_clause.map(|clause| &clause.predicates);
            quote! { #ident #ty_generics: 'static, #predicates }
        },
        generics: original_type
            .generics
            .split_for_impl()
            .0
            .into_token_stream(),
        generics_idents: if !original_type.generics.params.is_empty() {
            let idents: Vec<_> = original_type
                .generics
                .params
                .iter()
                .map(|param| {
                    let mut ident = quote! {};
                    match param {
                        syn::GenericParam::Type(ty) => ty.ident.to_tokens(&mut ident),
                        syn::GenericParam::Lifetime(lt) => lt.lifetime.to_tokens(&mut ident),
                        syn::GenericParam::Const(cnst) => cnst.ident.to_tokens(&mut ident),
                    };

                    ident
                })
                .collect();
            quote! { <#(#idents),*> }
        } else {
            quote! { <> }
        },
        is_generic: !original_type.generics.params.is_empty(),
        original_type,
    };

    let mut tokens = inputs.original_type.to_token_stream();
    gen_all(&inputs, &mut tokens);
    tokens
}

/// This provides the inputs to the `gen_*` functions, which generate the proc macro output.
struct ImplementInputs {
    /// The user's type that was marked with `#[implement]`.
    original_type: syn::DeriveInput,

    /// The identifier for the user's original type definition.
    original_ident: syn::Ident,

    /// The list of interface chains that this type implements.
    interface_chains: Vec<InterfaceChain>,

    /// The "trust level", which is returned by `IInspectable::GetTrustLevel`.
    trust_level: usize,

    /// Determines whether `IAgileObject` and `IMarshal` are implemented automatically.
    agile: bool,

    /// Determines whether the object can aggregate a composable WinRT class.
    compose: bool,

    /// Determines whether the object can be the base of a composed WinRT class.
    composable: bool,

    /// The identifier of the `Foo_Impl` type.
    impl_ident: syn::Ident,

    /// The list of constraints needed for this `Foo_Impl` type.
    constraints: proc_macro2::TokenStream,

    /// The generic parameters for `impl` blocks, without defaults, e.g. `<T: Clone, const N: usize>`.
    /// Empty if there are no generics.
    generics: proc_macro2::TokenStream,

    /// The list of generic parameters without any bounds, e.g. `<T, 'a, THING>`.
    /// Used when applying the parameters to the generated type.
    generics_idents: proc_macro2::TokenStream,

    /// True if the user type has any generic parameters.
    is_generic: bool,
}

/// Describes one COM interface chain.
struct InterfaceChain {
    /// The name of the associated constant item for the vtable chain's initializer,
    /// e.g. `VTABLE_INTERFACE3_IFOO`.
    vtable_const_ident: syn::Ident,

    /// The interface type, e.g. `IFoo<T>`.
    ident: proc_macro2::TokenStream,

    /// The interface's vtable type.
    vtbl: proc_macro2::TokenStream,

    implement: ImplementType,
}

struct ImplementType {
    type_name: String,
    generics: Vec<Self>,

    /// The best span for diagnostics.
    span: proc_macro2::Span,
}

impl ImplementType {
    fn to_ident(&self) -> proc_macro2::TokenStream {
        let type_name = syn::parse_str::<proc_macro2::TokenStream>(&self.type_name)
            .expect("Invalid token stream");
        let generics = self.generics.iter().map(|g| g.to_ident());
        quote! { #type_name<#(#generics,)*> }
    }
}

#[derive(Default)]
struct ImplementAttributes {
    pub implement: Vec<ImplementType>,
    pub trust_level: usize,
    pub agile: bool,
    pub compose: bool,
    pub composable: bool,
}

impl syn::parse::Parse for ImplementAttributes {
    fn parse(cursor: syn::parse::ParseStream) -> syn::parse::Result<Self> {
        let mut input = Self {
            agile: true,
            ..Default::default()
        };

        while !cursor.is_empty() {
            input.parse_implement(cursor)?;
        }

        Ok(input)
    }
}

impl ImplementAttributes {
    fn parse_implement(&mut self, cursor: syn::parse::ParseStream) -> syn::parse::Result<()> {
        let tree = cursor.parse::<UseTree2>()?;
        self.walk_implement(&tree, &mut String::new())?;

        if !cursor.is_empty() {
            cursor.parse::<syn::Token![,]>()?;
        }

        Ok(())
    }

    fn walk_implement(
        &mut self,
        tree: &UseTree2,
        namespace: &mut String,
    ) -> syn::parse::Result<()> {
        match tree {
            UseTree2::Path(input) => {
                if !namespace.is_empty() {
                    namespace.push_str("::");
                }

                namespace.push_str(&input.ident.to_string());
                self.walk_implement(&input.tree, namespace)?;
            }
            UseTree2::Name(_) => {
                self.implement.push(tree.to_element_type(namespace)?);
            }
            UseTree2::Group(input) => {
                for tree in &input.items {
                    self.walk_implement(tree, namespace)?;
                }
            }
            UseTree2::TrustLevel(input) => self.trust_level = *input,
            UseTree2::Agile(agile) => self.agile = *agile,
            UseTree2::Compose(compose) => self.compose = *compose,
            UseTree2::Composable(composable) => self.composable = *composable,
        }

        Ok(())
    }
}

enum UseTree2 {
    Path(UsePath2),
    Name(UseName2),
    Group(UseGroup2),
    TrustLevel(usize),
    Agile(bool),
    Compose(bool),
    Composable(bool),
}

impl UseTree2 {
    fn to_element_type(&self, namespace: &mut String) -> syn::parse::Result<ImplementType> {
        match self {
            Self::Path(input) => {
                if !namespace.is_empty() {
                    namespace.push_str("::");
                }

                namespace.push_str(&input.ident.to_string());
                input.tree.to_element_type(namespace)
            }
            Self::Name(input) => {
                let mut type_name = input.ident.to_string();
                let span = input.ident.span();

                if !namespace.is_empty() {
                    type_name = format!("{namespace}::{type_name}");
                }

                let mut generics = vec![];

                for g in &input.generics {
                    generics.push(g.to_element_type(&mut String::new())?);
                }

                Ok(ImplementType {
                    type_name,
                    generics,
                    span,
                })
            }
            Self::Group(input) => Err(syn::parse::Error::new(
                input.brace_token.span.join(),
                "Syntax not supported",
            )),
            _ => unimplemented!(),
        }
    }
}

struct UsePath2 {
    pub ident: syn::Ident,
    pub tree: Box<UseTree2>,
}

struct UseName2 {
    pub ident: syn::Ident,
    pub generics: Vec<UseTree2>,
}

struct UseGroup2 {
    pub brace_token: syn::token::Brace,
    pub items: syn::punctuated::Punctuated<UseTree2, syn::Token![,]>,
}

impl syn::parse::Parse for UseTree2 {
    fn parse(input: syn::parse::ParseStream) -> syn::parse::Result<Self> {
        let lookahead = input.lookahead1();
        if lookahead.peek(syn::Ident) {
            use syn::ext::IdentExt;
            let ident = input.call(syn::Ident::parse_any)?;
            if input.peek(syn::Token![::]) {
                input.parse::<syn::Token![::]>()?;
                Ok(Self::Path(UsePath2 {
                    ident,
                    tree: Box::new(input.parse()?),
                }))
            } else if input.peek(syn::Token![=]) {
                if ident == "TrustLevel" {
                    input.parse::<syn::Token![=]>()?;
                    let span = input.span();
                    let value = input.call(syn::Ident::parse_any)?;
                    match value.to_string().as_str() {
                        "Partial" => Ok(Self::TrustLevel(1)),
                        "Full" => Ok(Self::TrustLevel(2)),
                        _ => Err(syn::parse::Error::new(
                            span,
                            "`TrustLevel` must be `Partial` or `Full`",
                        )),
                    }
                } else if ident == "Agile" {
                    input.parse::<syn::Token![=]>()?;
                    let span = input.span();
                    let value = input.call(syn::Ident::parse_any)?;
                    match value.to_string().as_str() {
                        "true" => Ok(Self::Agile(true)),
                        "false" => Ok(Self::Agile(false)),
                        _ => Err(syn::parse::Error::new(
                            span,
                            "`Agile` must be `true` or `false`",
                        )),
                    }
                } else if ident == "Compose" {
                    input.parse::<syn::Token![=]>()?;
                    let span = input.span();
                    let value = input.call(syn::Ident::parse_any)?;
                    match value.to_string().as_str() {
                        "true" => Ok(Self::Compose(true)),
                        "false" => Ok(Self::Compose(false)),
                        _ => Err(syn::parse::Error::new(
                            span,
                            "`Compose` must be `true` or `false`",
                        )),
                    }
                } else if ident == "Composable" {
                    input.parse::<syn::Token![=]>()?;
                    let span = input.span();
                    let value = input.call(syn::Ident::parse_any)?;
                    match value.to_string().as_str() {
                        "true" => Ok(Self::Composable(true)),
                        "false" => Ok(Self::Composable(false)),
                        _ => Err(syn::parse::Error::new(
                            span,
                            "`Composable` must be `true` or `false`",
                        )),
                    }
                } else {
                    Err(syn::parse::Error::new(
                        ident.span(),
                        "Unrecognized key-value pair",
                    ))
                }
            } else {
                let generics = if input.peek(syn::Token![<]) {
                    input.parse::<syn::Token![<]>()?;
                    let mut generics = Vec::new();
                    loop {
                        generics.push(input.parse::<Self>()?);

                        if input.parse::<syn::Token![,]>().is_err() {
                            break;
                        }
                    }
                    input.parse::<syn::Token![>]>()?;
                    generics
                } else {
                    Vec::new()
                };

                Ok(Self::Name(UseName2 { ident, generics }))
            }
        } else if lookahead.peek(syn::token::Brace) {
            let content;
            let brace_token = syn::braced!(content in input);
            let items = content.parse_terminated(Self::parse, syn::Token![,])?;

            Ok(Self::Group(UseGroup2 { brace_token, items }))
        } else {
            Err(lookahead.error())
        }
    }
}

fn convert_implements_to_interface_chains(implements: Vec<ImplementType>) -> Vec<InterfaceChain> {
    let mut chains = Vec::with_capacity(implements.len());

    for (i, implement) in implements.into_iter().enumerate() {
        let mut ident_string = format!("interface{i}");

        let suffix = get_interface_ident_suffix(&implement.type_name);
        if !suffix.is_empty() {
            ident_string.push('_');
            ident_string.push_str(&suffix);
        }

        let mut vtable_const_string = ident_string.clone();
        vtable_const_string.make_ascii_uppercase();
        vtable_const_string.insert_str(0, "VTABLE_");
        let vtable_const_ident = syn::Ident::new(&vtable_const_string, implement.span);

        let ident = implement.to_ident();
        let vtbl = quote! { <#ident as ::windows_core::Interface>::Vtable };

        chains.push(InterfaceChain {
            vtable_const_ident,
            ident,
            vtbl,
            implement,
        });
    }

    chains
}

fn get_interface_ident_suffix(type_name: &str) -> String {
    let mut suffix = String::new();
    for c in type_name.chars() {
        let c = c.to_ascii_lowercase();

        if suffix.len() >= 20 {
            break;
        }

        if c.is_ascii_alphanumeric() {
            suffix.push(c);
        }
    }

    suffix
}
