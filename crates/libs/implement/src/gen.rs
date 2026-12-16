//! Generates output for the `implement` proc macro.
//!
//! Each function in this module focuses on generating one thing, or one kind of thing.
//! Each takes `ImplementInputs` as its input. `gen_all` calls all of the `gen_*` functions
//! and appends their tokens to the output.

use super::*;
use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};

/// Generates code for the `#[implements]` macro.
pub(crate) fn gen_all(inputs: &ImplementInputs, tokens: &mut TokenStream) {
    tokens.extend(gen_original_impl(inputs));
    tokens.extend(gen_impl_struct(inputs));
    tokens.extend(gen_impl_deref(inputs));
    tokens.extend(gen_impl_impl(inputs));
    tokens.extend(gen_iunknown_impl(inputs));

    if inputs.composable {
        tokens.extend(gen_impl_composable(inputs));
        // An object that composes its own base needs that base's constructor arguments.
        if !inputs.compose {
            tokens.extend(gen_impl_composable_from(inputs));
        }
    } else {
        tokens.extend(gen_impl_com_object_inner(inputs));
        tokens.extend(gen_impl_from(inputs));

        if supports_dynamic_cast(inputs) {
            tokens.extend(gen_impl_dynamic_cast(inputs));
        }

        if inputs.compose {
            tokens.extend(gen_impl_compose(inputs));
        }
    }

    tokens.extend(gen_impl_com_object_interfaces(inputs));

    for (i, interface_chain) in inputs.interface_chains.iter().enumerate() {
        tokens.extend(gen_impl_as_impl(inputs, interface_chain, i));
    }
}

/// The interface at index 0: the first interface chain, or `IInspectable` if there are none.
fn identity_type(inputs: &ImplementInputs) -> TokenStream {
    if let Some(first) = inputs.interface_chains.first() {
        first.ident.clone()
    } else {
        quote! { ::windows_core::IInspectable }
    }
}

// A composed object's outer owns dynamic casting.
fn supports_dynamic_cast(inputs: &ImplementInputs) -> bool {
    !inputs.composable && inputs.original_type.generics.lifetimes().next().is_none()
}

/// The number of interface slots, including the inner slot of a composable object.
fn slot_count(inputs: &ImplementInputs) -> usize {
    inputs.interface_chains.len().max(1)
        + usize::from(supports_dynamic_cast(inputs))
        + usize::from(inputs.composable)
}

/// The `ComCell` type wrapped by `Foo_Impl`.
fn cell_type(inputs: &ImplementInputs) -> TokenStream {
    let original_ident = &inputs.original_ident;
    let generics_idents = &inputs.generics_idents;
    let count = proc_macro2::Literal::usize_unsuffixed(slot_count(inputs));

    let base = match (inputs.composable, inputs.compose) {
        (true, true) => quote! { ::windows_core::imp::ComposableBase<::windows_core::ComposeBase> },
        (true, false) => quote! { ::windows_core::imp::ComposableBase },
        (false, true) => quote! { ::windows_core::ComposeBase },
        (false, false) => quote! { () },
    };

    quote! { ::windows_core::imp::ComCell<#count, #base, #original_ident::#generics_idents> }
}

/// Generates an `impl` block for the original `Foo` type.
///
/// This `impl` block will contain `into_outer` and `into_static` (if applicable).
fn gen_original_impl(inputs: &ImplementInputs) -> TokenStream {
    let original_ident = &inputs.original_ident;
    let generics = &inputs.generics;
    let generics_idents = &inputs.generics_idents;
    let constraints = &inputs.constraints;
    let into_outer = gen_into_outer(inputs);

    let into_composable = if inputs.composable {
        gen_into_composable(inputs)
    } else {
        quote! {}
    };

    // Static COM objects can't be generic: an open generic type has no known representation.
    // A composable object must be created by `into_composable`.
    let into_static = if !inputs.is_generic && !inputs.composable {
        gen_into_static(inputs)
    } else {
        quote! {}
    };

    quote! {
        impl #generics #original_ident::#generics_idents where #constraints {
            #into_outer
            #into_composable
            #into_static
        }
    }
}

/// Generates the structure definition for the `Foo_Impl` type.
fn gen_impl_struct(inputs: &ImplementInputs) -> TokenStream {
    let impl_ident = &inputs.impl_ident;
    let generics = &inputs.original_type.generics;
    let constraints = &inputs.constraints;
    let vis = &inputs.original_type.vis;
    let cell = cell_type(inputs);

    quote! {
        #[repr(transparent)]
        #[allow(non_camel_case_types)]
        #vis struct #impl_ident #generics where #constraints { __com: #cell }
    }
}

/// Generates the implementation of `core::ops::Deref` for the generated `Foo_Impl` type.
fn gen_impl_deref(inputs: &ImplementInputs) -> TokenStream {
    let generics = &inputs.generics;
    let generics_idents = &inputs.generics_idents;
    let constraints = &inputs.constraints;
    let original_ident = &inputs.original_type.ident;
    let impl_ident = &inputs.impl_ident;

    quote! {
        impl #generics ::core::ops::Deref for #impl_ident::#generics_idents where #constraints {
            type Target = #original_ident::#generics_idents;

            #[inline(always)]
            fn deref(&self) -> &Self::Target {
                self.__com.get()
            }
        }
    }
}

/// Generates the vtable constants for `Foo_Impl`.
///
/// Associated constants support generic implementers where local constants cannot refer to
/// outer generic parameters.
fn gen_impl_impl(inputs: &ImplementInputs) -> TokenStream {
    let impl_ident = &inputs.impl_ident;
    let generics = &inputs.generics;
    let generics_idents = &inputs.generics_idents;
    let constraints = &inputs.constraints;

    let mut items = TokenStream::new();

    if inputs.interface_chains.is_empty() {
        items.extend(quote! {
            const VTABLE_IDENTITY: ::windows_core::IInspectable_Vtbl =
                ::windows_core::IInspectable_Vtbl::new::<
                    #impl_ident::#generics_idents,
                    0,
                >();
        });
    }

    for (interface_index, interface_chain) in inputs.interface_chains.iter().enumerate() {
        let vtbl_ty = &interface_chain.vtbl;
        let vtable_const_ident = &interface_chain.vtable_const_ident;

        // Interface `i` is the `i`th pointer of the object.
        let offset: isize = -(interface_index as isize);
        items.extend(quote! {
            const #vtable_const_ident: #vtbl_ty = #vtbl_ty::new::<
                #impl_ident::#generics_idents,
                #offset,
            >();
        });
    }

    if supports_dynamic_cast(inputs) {
        let offset = -(inputs.interface_chains.len().max(1) as isize);
        items.extend(quote! {
            const VTABLE_RUST_OBJECT: ::windows_core::imp::IRustObject_Vtbl =
                ::windows_core::imp::IRustObject_Vtbl::new::<
                    #impl_ident::#generics_idents,
                    #offset,
                >();
        });
    }

    if inputs.composable {
        let offset = -(inputs.interface_chains.len() as isize);
        items.extend(quote! {
            const VTABLE_INNER: ::windows_core::IInspectable_Vtbl =
                ::windows_core::imp::inner_vtable::<
                    #impl_ident::#generics_idents,
                    #offset,
                >();
        });
    }

    if inputs.compose {
        items.extend(quote! {
            /// Queries the inner object of the composed base class for an interface.
            ///
            /// Methods of the requested interface run the base class's implementation, not this
            /// object's overrides, so an override can extend the base behavior. Request the
            /// interface that declares the method: other methods on the result, such as class
            /// methods from overridable interfaces, query the outer object and can reach an override.
            #[allow(dead_code)]
            pub fn base<__I: ::windows_core::ComposableInterface>(&self) -> ::windows_core::Result<__I> {
                self.__com.base()
            }
        });
    }

    quote! {
        impl #generics #impl_ident::#generics_idents where #constraints {
            #items
        }
    }
}

/// Generates the `IUnknownImpl` implementation for the `Foo_Impl` type.
fn gen_iunknown_impl(inputs: &ImplementInputs) -> TokenStream {
    let generics = &inputs.generics;
    let generics_idents = &inputs.generics_idents;
    let constraints = &inputs.constraints;
    let impl_ident = &inputs.impl_ident;
    let original_ident = &inputs.original_type.ident;
    let identity_type = identity_type(inputs);
    let query_interface = gen_query_interface(inputs);
    let reference_counting = gen_reference_counting(inputs);

    quote! {
        impl #generics ::windows_core::IUnknownImpl for #impl_ident::#generics_idents where #constraints {
            type Impl = #original_ident::#generics_idents;
            type Identity = #identity_type;

            #[inline(always)]
            fn get_impl(&self) -> &Self::Impl {
                self.__com.get()
            }

            #[inline(always)]
            fn get_impl_mut(&mut self) -> &mut Self::Impl {
                self.__com.get_mut()
            }

            #[inline(always)]
            fn into_inner(self) -> Self::Impl {
                self.__com.into_inner()
            }

            #[inline(always)]
            fn is_reference_count_one(&self) -> bool {
                self.__com.count().is_one()
            }

            #reference_counting

            #query_interface
        }
    }
}

/// Generates the reference counting and trust level of `IUnknownImpl`.
///
/// A composable object delegates `IUnknown` and `IInspectable` to its outer, if any.
fn gen_reference_counting(inputs: &ImplementInputs) -> TokenStream {
    let trust_level = proc_macro2::Literal::usize_unsuffixed(inputs.trust_level);

    if !inputs.composable {
        return quote! {
            #[inline(always)]
            fn AddRef(&self) -> u32 {
                self.__com.count().add_ref()
            }

            #[inline(always)]
            unsafe fn Release(self_: *mut Self) -> u32 {
                let remaining = (*self_).__com.count().release();
                if remaining == 0 {
                    _ = ::windows_core::imp::object_from_raw(self_);
                }
                remaining
            }

            unsafe fn GetTrustLevel(&self, value: *mut i32) -> ::windows_core::HRESULT {
                if value.is_null() {
                    return ::windows_core::imp::E_POINTER;
                }
                *value = #trust_level;
                ::windows_core::HRESULT(0)
            }
        };
    }

    quote! {
        const COMPOSABLE: bool = true;

        #[inline(always)]
        fn outer(this: &Self) -> ::core::option::Option<&::windows_core::IInspectable> {
            this.__com.outer()
        }

        #[inline(always)]
        fn AddRef(&self) -> u32 {
            self.__com.add_ref_delegating()
        }

        #[inline(always)]
        unsafe fn Release(self_: *mut Self) -> u32 {
            unsafe {
                match ::windows_core::imp::ComCell::release_outer(&raw const (*self_).__com) {
                    ::core::option::Option::Some(remaining) => remaining,
                    ::core::option::Option::None => {
                        <Self as ::windows_core::imp::ComposableImpl>::inner_release(self_)
                    }
                }
            }
        }

        unsafe fn GetTrustLevel(&self, value: *mut i32) -> ::windows_core::HRESULT {
            unsafe {
                if let ::core::option::Option::Some(outer) = self.__com.outer() {
                    return (::windows_core::Interface::vtable(outer).GetTrustLevel)(
                        ::windows_core::Interface::as_raw(outer),
                        value,
                    );
                }
                if value.is_null() {
                    return ::windows_core::imp::E_POINTER;
                }
                *value = #trust_level;
                ::windows_core::HRESULT(0)
            }
        }
    }
}

/// Generates the non-delegating `ComposableImpl` entry points of a composable object.
fn gen_impl_composable(inputs: &ImplementInputs) -> TokenStream {
    let generics = &inputs.generics;
    let generics_idents = &inputs.generics_idents;
    let constraints = &inputs.constraints;
    let impl_ident = &inputs.impl_ident;
    let trust_level = proc_macro2::Literal::usize_unsuffixed(inputs.trust_level);
    let find = gen_find(inputs);

    // SAFETY: the object is a composable `ComCell` whose last interface is `VTABLE_INNER`.
    quote! {
        unsafe impl #generics ::windows_core::imp::ComposableImpl for #impl_ident::#generics_idents where #constraints {
            unsafe fn inner_query(
                &self,
                iid: *const ::windows_core::GUID,
                interface: *mut *mut ::core::ffi::c_void,
            ) -> ::windows_core::HRESULT {
                unsafe { self.__com.query_inner(iid, interface, #find) }
            }

            #[inline(always)]
            fn inner_add_ref(&self) -> u32 {
                self.__com.count().add_ref()
            }

            unsafe fn inner_release(self_: *mut Self) -> u32 {
                unsafe {
                    let remaining = (*self_).__com.count().release();
                    if remaining == 0 {
                        _ = ::windows_core::imp::object_from_raw(self_);
                    }
                    remaining
                }
            }

            #[inline(always)]
            fn inner_trust_level(&self) -> i32 {
                #trust_level
            }
        }
    }
}

/// Generates `From<Foo>` for the identity of a composable object, creating a standalone object.
fn gen_impl_composable_from(inputs: &ImplementInputs) -> TokenStream {
    let original_ident = &inputs.original_type.ident;
    let generics = &inputs.generics;
    let generics_idents = &inputs.generics_idents;
    let constraints = &inputs.constraints;
    let identity_type = identity_type(inputs);

    // SAFETY: a standalone object has no outer.
    quote! {
        impl #generics ::core::convert::From<#original_ident::#generics_idents> for #identity_type where #constraints {
            fn from(this: #original_ident::#generics_idents) -> Self {
                let mut inner: ::core::option::Option<::windows_core::IInspectable> =
                    ::core::option::Option::None;
                unsafe {
                    this.into_composable(::core::default::Default::default(), (&mut inner).into())
                }
                .unwrap()
            }
        }
    }
}

/// Generates the implementation of `ComObjectInner`.
fn gen_impl_com_object_inner(inputs: &ImplementInputs) -> TokenStream {
    let original_ident = &inputs.original_type.ident;
    let generics = &inputs.generics;
    let generics_idents = &inputs.generics_idents;
    let constraints = &inputs.constraints;
    let impl_ident = &inputs.impl_ident;

    // Safe code must get only a `ComObject`, never an owned `Foo_Impl` with direct
    // reference-count controls.
    quote! {
        impl #generics ::windows_core::ComObjectInner for #original_ident::#generics_idents where #constraints {
            type Outer = #impl_ident::#generics_idents;

            fn into_object(self) -> ::windows_core::ComObject<Self> {
                let ptr = ::windows_core::imp::object_into_raw(unsafe { self.into_outer() });
                unsafe { ::windows_core::ComObject::from_raw(ptr) }
            }
        }
    }
}

/// Generates `DynamicCast`, allowing checked downcasts to `Foo_Impl`.
fn gen_impl_dynamic_cast(inputs: &ImplementInputs) -> TokenStream {
    let generics = &inputs.generics;
    let generics_idents = &inputs.generics_idents;
    let constraints = &inputs.constraints;
    let impl_ident = &inputs.impl_ident;

    quote! {
        // SAFETY: `QueryInterface` answers `DYNAMIC_CAST_IID` with `VTABLE_RUST_OBJECT`.
        unsafe impl #generics ::windows_core::imp::DynamicCast for #impl_ident::#generics_idents where #constraints {}
    }
}

/// Generates `Compose`, letting `Foo` back a composable WinRT runtime class.
///
/// The factory writes the inner non-delegating `IInspectable` into the returned `base` slot.
fn gen_impl_compose(inputs: &ImplementInputs) -> TokenStream {
    let original_ident = &inputs.original_type.ident;
    let impl_ident = &inputs.impl_ident;
    let generics = &inputs.generics;
    let generics_idents = &inputs.generics_idents;
    let constraints = &inputs.constraints;
    let identity_type = identity_type(inputs);
    let mut lifetime = syn::Lifetime::new("'a", proc_macro2::Span::call_site());
    while inputs
        .original_type
        .generics
        .lifetimes()
        .any(|param| param.lifetime.ident == lifetime.ident)
    {
        lifetime.ident = quote::format_ident!("{}_", lifetime.ident);
    }

    // SAFETY: `ComCell::compose` returns the identity of a new object that owns the slot,
    // delegates unrecognized queries to it, and releases it on destruction. The object is agile
    // because it is `Send` and `Sync` and the slot's contents must be agile.
    quote! {
        unsafe impl #generics ::windows_core::Compose for #original_ident::#generics_idents where #constraints {
            unsafe fn compose<#lifetime>(
                implementation: Self,
            ) -> (::windows_core::IInspectable, &#lifetime mut ::core::option::Option<::windows_core::IInspectable>) {
                unsafe {
                    let identity: ::windows_core::IUnknown = ::windows_core::ComObject::new(implementation).into_interface();
                    let this = ::windows_core::Interface::as_raw(&identity) as *mut #impl_ident::#generics_idents;
                    ::windows_core::imp::ComCell::compose::<#identity_type>(&raw mut (*this).__com, identity)
                }
            }
        }
    }
}

/// Generates the closure that maps an IID to the index of the interface that implements it.
fn gen_find(inputs: &ImplementInputs) -> TokenStream {
    let iid = quote! { iid };
    let queries = inputs
        .interface_chains
        .iter()
        .enumerate()
        .map(|(index, interface_chain)| {
            let chain_ty = &interface_chain.vtbl;
            let interface_ty = &interface_chain.ident;
            quote_spanned! {
                interface_chain.implement.span =>
                if #chain_ty::matches(#iid)
                    || (<#interface_ty as ::windows_core::Interface>::INSPECTABLE
                        && *#iid == <::windows_core::IInspectable as ::windows_core::Interface>::IID)
                {
                    return ::core::option::Option::Some(#index);
                }
            }
        });

    if inputs.interface_chains.is_empty() {
        quote! { |_| ::core::option::Option::None }
    } else {
        quote! {
            |#iid| {
                #(#queries)*
                ::core::option::Option::None
            }
        }
    }
}

/// Generates the `query_interface` method.
fn gen_query_interface(inputs: &ImplementInputs) -> TokenStream {
    let agile = inputs.agile;
    let find = gen_find(inputs);

    let query = if inputs.composable {
        quote! {
            self.__com.query_delegating::<<Self as ::windows_core::IUnknownImpl>::Identity>(
                iid,
                interface,
                #agile,
                #find,
            )
        }
    } else {
        // Dynamic casting requires that the object not contain non-static lifetimes.
        let rust_object = if supports_dynamic_cast(inputs) {
            let index = inputs.interface_chains.len().max(1);
            quote! { ::core::option::Option::Some(#index) }
        } else {
            quote! { ::core::option::Option::None }
        };

        quote! {
            self.__com.query_interface::<<Self as ::windows_core::IUnknownImpl>::Identity>(
                iid,
                interface,
                #agile,
                #rust_object,
                #find,
            )
        }
    };

    quote! {
        unsafe fn QueryInterface(
            &self,
            iid: *const ::windows_core::GUID,
            interface: *mut *mut ::core::ffi::c_void,
        ) -> ::windows_core::HRESULT {
            unsafe { #query }
        }
    }
}

/// Generates `Foo::into_composable`, which creates the base object of a composed runtime class.
///
/// An object that also derives from a composable class takes a closure that composes its own base.
fn gen_into_composable(inputs: &ImplementInputs) -> TokenStream {
    let identity_type = identity_type(inputs);

    let (generics, base_doc, base_safety, base_param, base_call) = if inputs.compose {
        (
            quote! { <__Base> },
            quote! {
                ///
                /// `base` must compose the object's own base class by passing its argument to a
                /// `_compose` factory method of that class. If it fails, the object is released.
            },
            quote! {
                ///
                /// If `base` fails or panics, no interface it obtained may outlive the call, since
                /// releasing the object also releases its base.
            },
            quote! {
                base: impl ::core::ops::FnOnce(
                    ::windows_core::imp::ComposeOuter<'_>,
                ) -> ::windows_core::Result<__Base>,
            },
            // Only the inner object owns the object here, so a failure releases it.
            quote! {
                base(unsafe { ::windows_core::imp::ComCell::compose_base(&raw mut (*this).__com) })?;
            },
        )
    } else {
        (quote! {}, quote! {}, quote! {}, quote! {}, quote! {})
    };

    quote! {
        /// Creates the object as the base of a composed runtime class, as a composable factory
        /// method does.
        ///
        /// With a null `outer`, this creates a standalone object and writes it to `inner`.
        /// Otherwise the object delegates `IUnknown` and `IInspectable` to `outer`, and `inner`
        /// receives the non-delegating `IInspectable` that the outer uses to query the object's
        /// interfaces. The result holds a reference on the outer, if any.
        #base_doc
        ///
        /// # Safety
        ///
        /// A non-null `outer` must own the inner object and release it only while being
        /// destroyed. The object does not hold a reference on the outer. The outer must be agile:
        /// it and every interface it returns from `QueryInterface` must be safe to call from any
        /// thread, since this object is `Send` and `Sync` and calls the outer through them.
        #base_safety
        pub unsafe fn into_composable #generics(
            self,
            outer: ::windows_core::Ref<'_, ::windows_core::IInspectable>,
            inner: ::windows_core::OutRef<'_, ::windows_core::IInspectable>,
            #base_param
        ) -> ::windows_core::Result<#identity_type> {
            if inner.is_null() {
                return ::core::result::Result::Err(::windows_core::Error::from_hresult(
                    ::windows_core::imp::E_POINTER,
                ));
            }
            let this = ::windows_core::imp::object_into_raw(unsafe { self.into_outer() }).as_ptr();
            let inner_object = unsafe {
                ::windows_core::imp::ComCell::compose_outer(&raw mut (*this).__com, outer.as_ref())
            };
            #base_call
            let identity = unsafe {
                ::windows_core::imp::ComCell::identity::<#identity_type>(&raw const (*this).__com)
            };
            inner.write(::core::option::Option::Some(inner_object))?;
            ::core::result::Result::Ok(identity)
        }
    }
}

/// Generates the `T::into_outer` function. This function is part of how we construct a
/// `ComObject<T>` from a `T`.
fn gen_into_outer(inputs: &ImplementInputs) -> TokenStream {
    let generics_idents = &inputs.generics_idents;
    let impl_ident = &inputs.impl_ident;

    let mut vtables: Vec<_> = if inputs.interface_chains.is_empty() {
        vec![quote! {
            ::windows_core::imp::Vtable::new(&#impl_ident::#generics_idents::VTABLE_IDENTITY)
        }]
    } else {
        inputs
            .interface_chains
            .iter()
            .map(|interface_chain| {
                let vtable_const_ident = &interface_chain.vtable_const_ident;
                quote_spanned! {
                    interface_chain.implement.span =>
                    ::windows_core::imp::Vtable::new(&#impl_ident::#generics_idents::#vtable_const_ident)
                }
            })
            .collect()
    };

    if supports_dynamic_cast(inputs) {
        vtables.push(quote! {
            ::windows_core::imp::Vtable::new(&#impl_ident::#generics_idents::VTABLE_RUST_OBJECT)
        });
    }

    if inputs.composable {
        vtables.push(quote! {
            ::windows_core::imp::Vtable::new(&#impl_ident::#generics_idents::VTABLE_INNER)
        });
    }

    let base = match (inputs.composable, inputs.compose) {
        (true, true) => quote! {
            ::windows_core::imp::ComposableBase::new(::windows_core::ComposeBase::new())
        },
        (true, false) => quote! { ::windows_core::imp::ComposableBase::new(()) },
        (false, true) => quote! { ::windows_core::ComposeBase::new() },
        (false, false) => quote! { () },
    };

    // If the type is generic then into_outer() cannot be a const fn.
    let maybe_const = if inputs.is_generic {
        quote!()
    } else {
        quote!(const)
    };

    // Builds the outer object. Internal only: app code must never own a `Foo_Impl`, since
    // mutable access to it would shear the refcount. Callers `into_static` and `into_object`
    // uphold this by only handing out `StaticComObject` / `ComObject`.
    quote! {
        #[inline(always)]
        #maybe_const unsafe fn into_outer(self) -> #impl_ident::#generics_idents {
            #impl_ident { __com: unsafe { ::windows_core::imp::ComCell::new([#(#vtables),*], #base, self) } }
        }
    }
}

/// Generates the `T::into_static` function. This function is part of how we construct a
/// `StaticComObject<T>` from a `T`.
fn gen_into_static(inputs: &ImplementInputs) -> TokenStream {
    assert!(!inputs.is_generic);
    quote! {
        /// This converts a partially-constructed COM object (containing application state but
        /// without vtable and reference count yet set up) into a `StaticComObject`. This allows
        /// the COM object to be stored in static (global) variables.
        pub const fn into_static(self) -> ::windows_core::StaticComObject<Self> {
            ::windows_core::StaticComObject::from_outer(unsafe { self.into_outer() })
        }
    }
}

/// Generates `From<Foo>` conversions to each declared interface (shorthand for
/// `ComObject::new(value).into_interface()`). `IUnknown` and `IInspectable` conversions are
/// provided by `windows-core`.
///
/// Only the declared interface chain roots get a conversion - the macro can't see an
/// interface's parents. For a base interface, go through the child:
/// `IFoo3::from(value).into()`.
fn gen_impl_from(inputs: &ImplementInputs) -> TokenStream {
    let original_ident = &inputs.original_type.ident;
    let generics = &inputs.generics;
    let generics_idents = &inputs.generics_idents;
    let constraints = &inputs.constraints;

    inputs
        .interface_chains
        .iter()
        .map(|interface_chain| {
            let interface_ident = &interface_chain.ident;

            quote_spanned! {
                interface_chain.implement.span =>
                impl #generics ::core::convert::From<#original_ident::#generics_idents> for #interface_ident where #constraints {
                    #[inline(always)]
                    fn from(this: #original_ident::#generics_idents) -> Self {
                        let com_object = ::windows_core::ComObject::new(this);
                        com_object.into_interface()
                    }
                }
            }
        })
        .collect()
}

/// Generates the `ComObjectInterface` implementation for `IUnknown` and each interface chain.
///
/// Each of these `impl` blocks says "this COM object implements this COM interface".
/// It allows the `ComObject` type to do conversions from the `ComObject` to `IFoo` instances,
/// _without_ doing a `QueryInterface` call. `IInspectable` is provided by `windows-core`.
fn gen_impl_com_object_interfaces(inputs: &ImplementInputs) -> TokenStream {
    let generics = &inputs.generics;
    let generics_idents = &inputs.generics_idents;
    let constraints = &inputs.constraints;
    let impl_ident = &inputs.impl_ident;

    // A composed object's identity is the outer's, so interface 0 is not its `IUnknown`.
    let mut items = if inputs.composable {
        quote! {}
    } else {
        quote! {
            impl #generics ::windows_core::ComObjectInterface<::windows_core::IUnknown> for #impl_ident::#generics_idents where #constraints {
                #[inline(always)]
                fn as_interface_ref(&self) -> ::windows_core::InterfaceRef<'_, ::windows_core::IUnknown> {
                    unsafe { self.__com.interface_ref(0) }
                }
            }
        }
    };

    for (index, interface_chain) in inputs.interface_chains.iter().enumerate() {
        let interface_ident = &interface_chain.ident;

        items.extend(quote_spanned! {
            interface_chain.implement.span =>
            #[allow(clippy::needless_lifetimes)]
            impl #generics ::windows_core::ComObjectInterface<#interface_ident> for #impl_ident::#generics_idents where #constraints {
                #[inline(always)]
                fn as_interface_ref(&self) -> ::windows_core::InterfaceRef<'_, #interface_ident> {
                    unsafe { self.__com.interface_ref(#index) }
                }
            }
        });
    }

    items
}

/// Generates the implementation of the `AsImpl` trait for a given interface chain.
fn gen_impl_as_impl(
    inputs: &ImplementInputs,
    interface_chain: &InterfaceChain,
    interface_chain_index: usize,
) -> TokenStream {
    let generics = &inputs.generics;
    let generics_idents = &inputs.generics_idents;
    let constraints = &inputs.constraints;
    let interface_ident = &interface_chain.ident;
    let original_ident = &inputs.original_type.ident;
    let impl_ident = &inputs.impl_ident;

    // SAFETY: interface `i` is the `i`th pointer of the object, and the object lives at least
    // as long as `self`.
    quote_spanned! {
        interface_chain.implement.span =>
        impl #generics ::windows_core::AsImpl<#original_ident::#generics_idents> for #interface_ident where #constraints {
            #[inline(always)]
            unsafe fn as_impl_ptr(&self) -> ::core::ptr::NonNull<#original_ident::#generics_idents> {
                unsafe {
                    let this = ::windows_core::Interface::as_raw(self);
                    let this = (this as *mut *mut ::core::ffi::c_void).sub(#interface_chain_index) as *mut #impl_ident::#generics_idents;
                    ::core::ptr::NonNull::new_unchecked(::windows_core::imp::ComCell::this_ptr(&raw mut (*this).__com))
                }
            }
        }
    }
}
