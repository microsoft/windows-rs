use super::*;

// WinRT methods only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Method {
    pub def: MethodDef,
    pub signature: Signature,
}

impl Dependencies for Method {
    fn combine(&self, dependencies: &mut TypeMap, reader: &Reader) {
        self.signature.combine(dependencies, reader);
    }
}

impl Method {
    pub fn new(def: MethodDef, generics: &[Type], reader: &Reader) -> Self {
        let signature = def.method_signature(generics, reader);
        Self { def, signature }
    }

    // Package output gates methods independently from their parent interface.
    pub fn write_cfg(&self, config: &Config, parent: &Cfg, not: bool) -> TokenStream {
        parent.difference(self, config).write(config, not)
    }

    pub fn write_upcall(&self, inner: TokenStream, this: bool, config: &Config) -> TokenStream {
        let reader = config.reader;
        let noexcept = self.def.has_attribute("NoExceptionAttribute");

        let invoke_args = self.write_upcall_args(reader);

        let this = if this {
            quote! { this, }
        } else {
            quote! {}
        };

        match &self.signature.return_type {
            Type::Void => {
                if noexcept {
                    quote! {
                        #inner(#this #(#invoke_args,)*);
                        windows_core::HRESULT(0)
                    }
                } else {
                    quote! {
                        #inner(#this #(#invoke_args,)*).into()
                    }
                }
            }
            Type::Array(_) => {
                if noexcept {
                    quote! {
                        let ok__ = #inner(#this #(#invoke_args,)*);
                        let (ok_data__, ok_data_len__) = ok__.into_abi();
                        result__.write(ok_data__.cast());
                        result_size__.write(ok_data_len__);
                        windows_core::HRESULT(0)
                    }
                } else {
                    quote! {
                        match #inner(#this #(#invoke_args,)*) {
                            Ok(ok__) => {
                                let (ok_data__, ok_data_len__) = ok__.into_abi();
                                result__.write(ok_data__.cast());
                                result_size__.write(ok_data_len__);
                                windows_core::HRESULT(0)
                            }
                            Err(err) => {
                                result__.write_bytes(0, 1);
                                result_size__.write(0);
                                err.into()
                            }
                        }
                    }
                }
            }
            _ => {
                let write_result = if self.signature.return_type.is_copyable(reader) {
                    quote! { result__.write(ok__); }
                } else {
                    quote! { core::ptr::write(result__.cast(), ok__); }
                };

                if noexcept {
                    quote! {
                        let ok__ = #inner(#this #(#invoke_args,)*);
                        #write_result
                        windows_core::HRESULT(0)
                    }
                } else {
                    quote! {
                        match #inner(#this #(#invoke_args,)*) {
                            Ok(ok__) => {
                                #write_result
                                windows_core::HRESULT(0)
                            }
                            Err(err) => {
                                result__.write_bytes(0, 1);
                                err.into()
                            }
                        }
                    }
                }
            }
        }
    }

    /// Returns the inner parameter if this is a composable factory method of `factory`: its last
    /// parameters are the outer and inner objects and it returns a class composed by `factory`.
    pub fn composable_inner(&self, factory: &Interface) -> Option<&Param> {
        let Type::Class(class) = &self.signature.return_type else {
            return None;
        };
        let [.., outer, inner] = self.signature.params.as_slice() else {
            return None;
        };
        if !outer.is_input_only()
            || outer.ty != Type::Object
            || !inner.is_metadata_output_only()
            || inner.ty != Type::Object
        {
            return None;
        }
        class
            .def
            .attributes()
            .filter(|attribute| attribute.name() == "ComposableAttribute")
            .any(|attribute| {
                attribute.value().iter().any(|(_, arg)| {
                    matches!(arg, Value::TypeName(name) if name.namespace == factory.def.namespace()
                        && name.name == factory.def.name())
                })
            })
            .then_some(inner)
    }

    /// Like `write_upcall`, but releases the inner object if a composable factory method fails.
    pub fn write_composable_upcall(
        &self,
        call: TokenStream,
        inner: &Param,
        config: &Config,
    ) -> TokenStream {
        let upcall = self.write_upcall(call, true, config);
        let inner = inner.write_ident();
        quote! {
            if !#inner.is_null() {
                #inner.write(core::ptr::null_mut());
            }
            let hresult__ = { #upcall };
            if hresult__.is_err() && !#inner.is_null() {
                let inner__ = #inner.replace(core::ptr::null_mut());
                if !inner__.is_null() {
                    _ = <windows_core::IInspectable as windows_core::Interface>::from_raw(inner__);
                }
            }
            hresult__
        }
    }

    /// Like `write_upcall`, but for minimal event handlers returning `S_OK`.
    pub fn write_upcall_no_return(
        &self,
        inner: TokenStream,
        this: bool,
        config: &Config,
    ) -> TokenStream {
        let invoke_args = self.write_upcall_args(config.reader);

        let this = if this {
            quote! { this, }
        } else {
            quote! {}
        };

        quote! {
            #inner(#this #(#invoke_args,)*);
            windows_core::HRESULT(0)
        }
    }

    fn write_upcall_args(&self, reader: &Reader) -> Vec<TokenStream> {
        self.signature
            .params
            .iter()
            .map(|param| {
                let name = param.write_ident();
                let abi_size_name: TokenStream =
                    format!("{}_array_size", param.write_ident()).parse().unwrap();

                if param.is_input_only() {
                    if param.is_winrt_array() {
                        quote! { windows_core::imp::array_slice(core::mem::transmute_copy(&#name), #abi_size_name) }
                    } else if param.is_primitive(reader) {
                        quote! { #name }
                    } else if param.is_const_ref()
                        || param.is_interface()
                        || matches!(&param.ty, Type::Generic(_))
                    {
                        quote! { core::mem::transmute_copy(&#name) }
                    } else {
                        quote! { &*(&raw const #name).cast() }
                    }
                } else if param.is_winrt_array() {
                    quote! { windows_core::imp::array_slice_mut(core::mem::transmute_copy(&#name), #abi_size_name) }
                } else if param.is_winrt_array_ref() {
                    quote! { &mut windows_core::imp::array_proxy(core::mem::transmute_copy(&#name), #abi_size_name) }
                } else {
                    quote! { core::mem::transmute_copy(&#name) }
                }
            })
            .collect()
    }

    pub fn write_impl_signature(
        &self,
        config: &Config,
        named_params: bool,
        has_this: bool,
    ) -> TokenStream {
        let noexcept = self.def.has_attribute("NoExceptionAttribute");
        let params = self.write_impl_params(config, named_params);

        let return_type_tokens = if self.signature.return_type == Type::Void {
            quote! { () }
        } else {
            let tokens = self.signature.return_type.write_name(config);

            if self.signature.return_type.is_winrt_array() {
                quote! { windows_core::Array<#tokens> }
            } else {
                tokens
            }
        };

        let return_type_tokens = if noexcept {
            if self.signature.return_type.is_interface() {
                quote! { -> Option<#return_type_tokens> }
            } else if self.signature.return_type == Type::Void {
                quote! {}
            } else {
                quote! { -> #return_type_tokens }
            }
        } else {
            let result = config.write_core();
            quote! { -> #result Result<#return_type_tokens> }
        };

        if has_this {
            quote! {
               (&self, #(#params),*) #return_type_tokens
            }
        } else {
            quote! {
                (#(#params),*) #return_type_tokens
            }
        }
    }

    /// Returns the parenthesized parameter signature without a return type.
    pub fn write_impl_signature_no_return(&self, config: &Config) -> TokenStream {
        let params = self.write_impl_params(config, false);
        quote! { (#(#params),*) }
    }

    fn write_impl_params(&self, config: &Config, named_params: bool) -> Vec<TokenStream> {
        self.signature
            .params
            .iter()
            .map(|p| {
                let default_type = p.write_default(config);

                let sig = if p.is_input_only() {
                    if p.is_winrt_array() {
                        quote! { &[#default_type] }
                    } else if p.is_primitive(config.reader) {
                        quote! { #default_type }
                    } else if p.is_interface() || matches!(&p.ty, Type::Generic(_)) {
                        let type_name = p.write_name(config);
                        quote! { windows_core::Ref<#type_name> }
                    } else {
                        quote! { &#default_type }
                    }
                } else if p.is_winrt_array() {
                    quote! { &mut [#default_type] }
                } else if p.is_winrt_array_ref() {
                    let kind = p.write_name(config);
                    quote! { &mut windows_core::Array<#kind> }
                } else if p.is_interface() {
                    let type_name = p.write_name(config);
                    quote! { windows_core::OutRef<#type_name> }
                } else {
                    quote! { &mut #default_type }
                };

                if named_params {
                    let name = to_ident(p.name());
                    quote! { #name: #sig }
                } else {
                    sig
                }
            })
            .collect()
    }

    pub fn write_abi(&self, config: &Config, named_params: bool) -> TokenStream {
        let args = self.signature.params.iter().map(|param| {
            let name = param.write_ident();
            let abi = if param.is_input_only() && !param.is_winrt_array() && !param.is_const_ref() {
                param.write_abi(config)
            } else {
                param.write_abi_pointee(config)
            };
            let abi_size_name: TokenStream = format!("{name}_array_size").parse().unwrap();

            if param.is_input_only() {
                if param.is_winrt_array() {
                    if named_params {
                        quote! { #abi_size_name: u32, #name: *const #abi }
                    } else {
                        quote! { u32, *const #abi }
                    }
                } else if param.is_const_ref() {
                    if named_params {
                        quote! { #name: &#abi }
                    } else {
                        quote! { &#abi }
                    }
                } else if named_params {
                    quote! { #name: #abi }
                } else {
                    quote! { #abi }
                }
            } else if param.is_winrt_array() {
                if named_params {
                    quote! { #abi_size_name: u32, #name: *mut #abi }
                } else {
                    quote! { u32, *mut #abi }
                }
            } else if param.is_winrt_array_ref() {
                if named_params {
                    quote! { #abi_size_name: *mut u32, #name: *mut *mut #abi }
                } else {
                    quote! { *mut u32, *mut *mut #abi }
                }
            } else if named_params {
                quote! { #name: *mut #abi }
            } else {
                quote! { *mut #abi }
            }
        });

        let return_arg = match &self.signature.return_type {
            Type::Void => quote! {},
            Type::Array(ty) => {
                let ty = ty.write_abi_pointee(config);
                if named_params {
                    quote! { result_size__: *mut u32, result__: *mut *mut #ty }
                } else {
                    quote! { *mut u32, *mut *mut #ty }
                }
            }
            ty => {
                let ty = ty.write_abi_pointee(config);
                if named_params {
                    quote! { result__: *mut #ty }
                } else {
                    quote! { *mut #ty }
                }
            }
        };

        if named_params {
            quote! {
                this: *mut core::ffi::c_void, #(#args,)* #return_arg
            }
        } else {
            quote! {
                *mut core::ffi::c_void, #(#args,)* #return_arg
            }
        }
    }

    pub fn write(
        &self,
        config: &Config,
        interface: Option<&Interface>,
        kind: InterfaceKind,
        method_names: &mut MethodNames,
        vname: &TokenStream,
        emit_compose: bool,
    ) -> TokenStream {
        let params = if kind == InterfaceKind::Composable {
            &self.signature.params[..self.signature.params.len() - 2]
        } else {
            &self.signature.params
        };

        let (name, name_compose) = if kind == InterfaceKind::Composable && params.is_empty() {
            // Parameterless composable constructors emit `new` and aggregating `compose`.
            (quote!(new), quote!(compose))
        } else if kind == InterfaceKind::Composable {
            let name = method_names.add(self.def);
            let compose = name.join("_compose");
            (name, compose)
        } else {
            (method_names.add(self.def), TokenStream::new())
        };

        // `--dead-code` uses pub(crate) so unused generated methods are linted.
        let vis = config.item_vis();

        let typed_args: Vec<TokenStream> = params.iter().map(|param|{
            let name = param.write_ident();

            if param.is_input_only() {
                if param.is_winrt_array() {
                    if param.is_copyable(config.reader) {
                        quote! { #name.len().try_into().unwrap(), #name.as_ptr() }
                    } else {
                        quote! { #name.len().try_into().unwrap(), #name.as_ptr().cast() }
                    }
                } else if param.ireference_inner(config.reader).is_some() {
                    // Sugared `Option<T>` is materialized as `Option<IReference<T>>` in the
                    // prelude.
                    let local: TokenStream = format!("{name}__").parse().unwrap();
                    quote! { windows_core::Param::param(#local.as_ref()).abi() }
                } else if param.is_convertible() {
                    quote! { #name.param().abi() }
                } else if config.bindgen.style.minimal_string_input(param) {
                    // Minimal string params accept `&str` and convert to `HSTRING` internally.
                    quote! { core::mem::transmute_copy(&windows_core::HSTRING::from(#name)) }
                } else if param.is_copyable(config.reader) {
                    if param.is_const_ref() {
                        quote! { &#name }
                    } else {
                        quote! { #name }
                    }
                } else {
                    quote! { core::mem::transmute_copy(#name) }
                }
            } else if param.is_winrt_array() {
                if param.is_copyable(config.reader) {
                    quote! { #name.len().try_into().unwrap(), #name.as_mut_ptr() }
                } else {
                    quote! { #name.len().try_into().unwrap(), core::mem::transmute_copy(&#name) }
                }
            } else if param.is_winrt_array_ref() {
                quote! { #name.set_abi_len(), #name as *mut _ as _ }
            } else if param.is_copyable(config.reader) {
                quote! { #name }
            } else {
                quote! { #name as *mut _ as _ }
            }
        }).collect();

        let return_arg = match &self.signature.return_type {
            Type::Void => quote! {},
            ty => {
                if ty.is_winrt_array() {
                    quote! { &mut result_size__, &mut result__ }
                } else {
                    ty.write_result_arg(config.reader)
                }
            }
        };

        let args = if kind == InterfaceKind::Composable {
            // Composable factories take `outer` and an out-pointer for `inner` as the last
            // two parameters before the result. Without an outer, factories still return the
            // inner object, so pass a temporary that releases it after the call.
            quote! {
                #(#typed_args,)* core::ptr::null_mut(), &mut None::<windows_core::IInspectable> as *mut _ as _, #return_arg
            }
        } else {
            quote! {
                #(#typed_args,)* #return_arg
            }
        };

        let compose_args = if kind == InterfaceKind::Composable {
            quote! {
                #(#typed_args,)* core::mem::transmute_copy(&derived__), base__ as *mut _ as _, #return_arg
            }
        } else {
            TokenStream::new()
        };

        // Only `IReference<HSTRING>` sugar needs `P{n}: Into<IReference<HSTRING>>`.
        let is_ireference_string = |param: &Param| -> bool {
            matches!(param.ireference_inner(config.reader), Some(Type::String))
        };

        // Minimal HSTRING inputs accept `&str`; the method body converts them.
        let is_string_param =
            |param: &Param| -> bool { config.bindgen.style.minimal_string_input(param) };

        let generics: Vec<TokenStream> = params
            .iter()
            .enumerate()
            .filter_map(|(position, param)| {
                if is_ireference_string(param)
                    || (param.is_convertible() && param.ireference_inner(config.reader).is_none())
                {
                    let name: TokenStream = format!("P{position}").parse().unwrap();
                    Some(name)
                } else {
                    None
                }
            })
            .collect();

        let where_clause = {
            let constraints: Vec<_> = params
                .iter()
                .enumerate()
                .filter_map(|(position, param)| {
                    let name: TokenStream = format!("P{position}").parse().unwrap();
                    if is_ireference_string(param) {
                        let iref = param.ty.write_name(config);
                        Some(quote! { #name: core::convert::Into<#iref>, })
                    } else if param.is_convertible()
                        && param.ireference_inner(config.reader).is_none()
                    {
                        let ty = param.write_name(config);
                        Some(quote! { #name: windows_core::Param<#ty>, })
                    } else {
                        None
                    }
                })
                .collect();

            if constraints.is_empty() {
                quote! {}
            } else {
                quote! { where #(#constraints)* }
            }
        };

        let where_clause_compose = if kind == InterfaceKind::Composable {
            let constraints: Vec<_> = params
                .iter()
                .enumerate()
                .filter_map(|(position, param)| {
                    let name: TokenStream = format!("P{position}").parse().unwrap();
                    if is_ireference_string(param) {
                        let iref = param.ty.write_name(config);
                        Some(quote! { #name: core::convert::Into<#iref>, })
                    } else if param.is_convertible()
                        && param.ireference_inner(config.reader).is_none()
                    {
                        let ty = param.write_name(config);
                        Some(quote! { #name: windows_core::Param<#ty>, })
                    } else {
                        None
                    }
                })
                .collect();
            quote! { where #(#constraints)* T: windows_core::Compose, }
        } else {
            TokenStream::new()
        };

        // Release owned output values before native code overwrites them. Materialize
        // IReference<T> input wrappers outside the unsafe block so they outlive the call.
        let prelude = {
            let lines: Vec<_> = params
                .iter()
                .enumerate()
                .filter_map(|(position, param)| {
                    let name = param.write_ident();
                    if param.is_metadata_output_only() {
                        if param.is_winrt_array_ref() {
                            return Some(quote! { #name.clear(); });
                        } else if !param.is_copyable(config.reader) {
                            let ty = param.write_default(config);
                            // WinRT defaults are zero-initialized, including generic defaults
                            // that do not have a Rust Default bound.
                            let reset = if param.is_winrt_array() {
                                quote! { #name.fill_with(|| unsafe { core::mem::zeroed() }); }
                            } else {
                                quote! { *#name = unsafe { core::mem::zeroed() }; }
                            };
                            return Some(quote! {
                                if core::mem::needs_drop::<#ty>() {
                                    #reset
                                }
                            });
                        }
                    }
                    param.ireference_inner(config.reader)?;
                    let local: TokenStream = format!("{name}__").parse().unwrap();
                    let iref = param.ty.write_name(config);
                    if is_ireference_string(param) {
                        let pname: TokenStream = format!("P{position}").parse().unwrap();
                        Some(quote! { let #local = #name.map(<#pname as Into<#iref>>::into); })
                    } else {
                        Some(quote! { let #local = #name.map(<#iref as From<_>>::from); })
                    }
                })
                .collect();
            quote! { #(#lines)* }
        };

        let params: Vec<TokenStream> = params
            .iter()
            .enumerate()
            .map(|(position, param)| {
                let name = param.write_ident();
                let kind = param.write_name(config);
                let default_type = param.write_default(config);

                if param.is_input_only() {
                    if param.is_winrt_array() {
                        quote! { #name: &[#default_type], }
                    } else if is_ireference_string(param) {
                        let pname: TokenStream = format!("P{position}").parse().unwrap();
                        quote! { #name: Option<#pname>, }
                    } else if let Some(inner) = param.ireference_inner(config.reader) {
                        let inner_name = inner.write_name(config);
                        quote! { #name: Option<#inner_name>, }
                    } else if is_string_param(param) {
                        quote! { #name: &str, }
                    } else if param.is_convertible() {
                        let kind: TokenStream = format!("P{position}").parse().unwrap();
                        quote! { #name: #kind, }
                    } else if param.is_copyable(config.reader) {
                        quote! { #name: #kind, }
                    } else {
                        quote! { #name: &#kind, }
                    }
                } else if param.is_winrt_array() {
                    quote! { #name: &mut [#default_type], }
                } else if param.is_winrt_array_ref() {
                    quote! { #name: &mut windows_core::Array<#kind>, }
                } else {
                    quote! { #name: &mut #default_type, }
                }
            })
            .collect();

        let noexcept = self.def.has_attribute("NoExceptionAttribute");
        let assert_success = quote! { debug_assert!(hresult__.0 == 0); };

        // Return-position `IReference<T>` sugar unwraps to `Result<T>` after `from_abi`.
        let return_unwrap_inner = if !noexcept && !self.signature.return_type.is_winrt_array() {
            self.signature
                .return_type
                .ireference_inner_for_sugar(config.reader)
        } else {
            None
        };

        let return_type = if self.signature.return_type == Type::Void {
            quote! { () }
        } else {
            let tokens = if config
                .bindgen
                .style
                .minimal_string_return(&self.signature.return_type)
            {
                quote! { String }
            } else if let Some(inner) = return_unwrap_inner {
                inner.write_name(config)
            } else {
                self.signature.return_type.write_name(config)
            };
            if self.signature.return_type.is_winrt_array() {
                quote! { windows_core::Array<#tokens> }
            } else {
                quote! { #tokens }
            }
        };

        let return_type = if noexcept {
            if self.signature.return_type.is_interface() {
                quote! { -> Option<#return_type> }
            } else if self.signature.return_type == Type::Void {
                quote! {}
            } else {
                quote! { -> #return_type }
            }
        } else {
            let result = config.write_core();
            quote! { -> #result Result<#return_type> }
        };

        let receiver: TokenStream = if kind == InterfaceKind::Default {
            quote! { self }
        } else {
            quote! { this }
        };

        let build_vcall = |args: &TokenStream| -> TokenStream {
            let vcall = quote! { (windows_core::Interface::vtable(#receiver).#vname)(windows_core::Interface::as_raw(#receiver), #args) };

            match &self.signature.return_type {
                Type::Void => {
                    if noexcept {
                        quote! {
                            let hresult__ = #vcall;
                            #assert_success
                        }
                    } else {
                        quote! {
                            #vcall.ok()
                        }
                    }
                }
                _ if self.signature.return_type.is_winrt_array() => {
                    let ty = self.signature.return_type.write_name(config);
                    if noexcept {
                        quote! {
                            let mut result__ = core::ptr::null_mut();
                            let mut result_size__ = 0;
                            let hresult__ = #vcall;
                            #assert_success
                            windows_core::Array::<#ty>::from_raw_parts(result__.cast(), result_size__)
                        }
                    } else {
                        quote! {
                            let mut result__ = core::ptr::null_mut();
                            let mut result_size__ = 0;
                            #vcall
                                .map(|| windows_core::Array::<#ty>::from_raw_parts(result__.cast(), result_size__))
                        }
                    }
                }
                _ => {
                    let init = self.signature.return_type.write_result_init(config);
                    let value = self.signature.return_type.write_result_value(config.reader);
                    if noexcept {
                        if matches!(self.signature.return_type, Type::Generic(_)) {
                            quote! {
                                #init
                                let hresult__ = #vcall;
                                #assert_success
                                windows_core::imp::Type::from_default_owned(#value).unwrap()
                            }
                        } else if self.signature.return_type.is_copyable(config.reader)
                            || self
                                .signature
                                .return_type
                                .needs_result_storage(config.reader)
                        {
                            quote! {
                                #init
                                let hresult__ = #vcall;
                                #assert_success
                                #value
                            }
                        } else if config
                            .bindgen
                            .style
                            .minimal_string_return(&self.signature.return_type)
                        {
                            quote! {
                                #init
                                let hresult__ = #vcall;
                                #assert_success
                                let hstring: windows_core::HSTRING = core::mem::transmute(#value);
                                hstring.to_string_lossy()
                            }
                        } else {
                            let abi = self.signature.return_type.write_abi(config);
                            let name = self.signature.return_type.write_name(config);
                            let name = if self.signature.return_type.is_interface() {
                                quote! { Option<#name> }
                            } else {
                                name
                            };
                            quote! {
                                #init
                                let hresult__ = #vcall;
                                #assert_success
                                core::mem::transmute::<#abi, #name>(#value)
                            }
                        }
                    } else {
                        let map = self.signature.return_type.write_result_map(config.reader);

                        if return_unwrap_inner.is_some() {
                            // Sugared `Result<IReference<T>>` -> `Result<T>`:
                            // materialize the IReference and then call `.Value()`.
                            // Explicit type annotation pins `from_abi`'s generic.
                            let iref = self.signature.return_type.write_name(config);
                            quote! {
                                #init
                                #vcall.#map.and_then(|r__: #iref| r__.Value())
                            }
                        } else if config
                            .bindgen
                            .style
                            .minimal_string_return(&self.signature.return_type)
                        {
                            // In minimal mode, return String instead of HSTRING.
                            quote! {
                                #init
                                #vcall.map(|| {
                                    let hstring: windows_core::HSTRING = core::mem::transmute(#value);
                                    hstring.to_string_lossy()
                                })
                            }
                        } else {
                            quote! {
                                #init
                                #vcall.#map
                            }
                        }
                    }
                }
            }
        };

        let vcall = build_vcall(&args);

        // Event add methods become revoker-returning wrappers; paired remove methods are hidden.
        // Legacy packages keep both accessors as ordinary token-based methods.
        let raw_method_name = self.def.name();
        let is_event_add = !noexcept
            && !config.reader.legacy()
            && self.def.flags().contains(MethodAttributes::SpecialName)
            && raw_method_name.starts_with("add_");
        let is_event_remove = !config.reader.legacy()
            && self.def.flags().contains(MethodAttributes::SpecialName)
            && raw_method_name.starts_with("remove_");
        let suppress_event_remove = is_event_remove
            && kind != InterfaceKind::Composable
            && {
                let paired_event_add = format!("add_{}", &raw_method_name[7..]);
                matches!(self.def.parent(), MemberRefParent::TypeDef(def) if def.methods().any(|method| {
                    method.flags().contains(MethodAttributes::SpecialName)
                        && !method.has_attribute("NoExceptionAttribute")
                        && method.name() == paired_event_add
                }))
            };

        if suppress_event_remove {
            return quote! {};
        }

        if is_event_add && kind != InterfaceKind::Composable {
            let event_part = &raw_method_name[4..];

            // Use the bare event name because the paired remove method is suppressed.
            let name = to_ident(event_part);

            let remove_vname = to_ident(&format!("Remove{event_part}"));

            // Promote the delegate parameter to a generic closure accepted directly by callers.
            let sig_params = &self.signature.params[..];
            let delegate_idx = sig_params
                .iter()
                .position(|p| matches!(&p.ty, Type::Delegate(_)));

            let (event_generics, event_where_clause, event_params_decl, event_args, event_prelude) =
                if let Some(idx) = delegate_idx {
                    let dp = &sig_params[idx];
                    let Type::Delegate(d) = &dp.ty else {
                        unreachable!()
                    };
                    let invoke = d.method(config.reader);
                    let delegate_name = d.write_name(config);
                    let pname = dp.write_ident();

                    // The wrapper closure uses the delegate parameters but no return type.
                    let fn_sig_no_return = invoke.write_impl_signature_no_return(config);

                    // Local minimal delegates accept void closures; other delegates need `Result`.
                    let delegate_is_local_minimal = config.bindgen.style.is_minimal()
                        && !config.plan.external.contains_key(&d.type_name());

                    // Replace the delegate slot with the local delegate's raw interface pointer.
                    let event_typed_args: Vec<TokenStream> = typed_args
                        .iter()
                        .enumerate()
                        .map(|(i, ts)| {
                            if i == idx {
                                quote! { windows_core::Interface::as_raw(&#pname) }
                            } else {
                                ts.clone()
                            }
                        })
                        .collect();
                    let event_args = quote! { #(#event_typed_args,)* &mut result__ };

                    // Keep non-delegate generics and add `F` for the closure.
                    let mut event_generics: Vec<TokenStream> = sig_params
                        .iter()
                        .enumerate()
                        .filter_map(|(position, param)| {
                            if position == idx {
                                return None;
                            }
                            if is_ireference_string(param)
                                || (param.is_convertible()
                                    && param.ireference_inner(config.reader).is_none())
                            {
                                let name: TokenStream = format!("P{position}").parse().unwrap();
                                Some(name)
                            } else {
                                None
                            }
                        })
                        .collect();
                    event_generics.push(quote! { F });

                    let other_constraints: Vec<TokenStream> = sig_params
                        .iter()
                        .enumerate()
                        .filter_map(|(position, param)| {
                            if position == idx {
                                return None;
                            }
                            let name: TokenStream = format!("P{position}").parse().unwrap();
                            if is_ireference_string(param) {
                                let iref = param.ty.write_name(config);
                                Some(quote! { #name: core::convert::Into<#iref>, })
                            } else if param.is_convertible()
                                && param.ireference_inner(config.reader).is_none()
                            {
                                let ty = param.write_name(config);
                                Some(quote! { #name: windows_core::Param<#ty>, })
                            } else {
                                None
                            }
                        })
                        .collect();

                    let event_where_clause = quote! {
                        where #(#other_constraints)* F: Fn #fn_sig_no_return + Send + Sync + 'static,
                    };

                    // Replace only the delegate parameter declaration with `handler: F`.
                    let event_params_decl: Vec<TokenStream> = params
                        .iter()
                        .enumerate()
                        .map(|(i, rendered)| {
                            if i == idx {
                                let pname = sig_params[i].write_ident();
                                quote! { #pname: F, }
                            } else {
                                rendered.clone()
                            }
                        })
                        .collect();

                    let event_prelude = if delegate_is_local_minimal {
                        // Local minimal delegates can omit their public constructor.
                        let boxed_name: TokenStream =
                            format!("{}Box", trim_tick(d.def.name())).parse().unwrap();
                        let generic_names = d.generics.iter().map(|ty| ty.write_name(config));
                        let generic_names = quote! { #(#generic_names,)* };
                        quote! {
                            #prelude
                            let #pname: #delegate_name = {
                                let com = windows_core::imp::DelegateBox::<#delegate_name, F>::new(&#boxed_name::<#generic_names F>::VTABLE, #pname);
                                unsafe { core::mem::transmute(windows_core::imp::box_new(com)) }
                            };
                        }
                    } else {
                        // Synthetic closure argument names cannot collide with user-visible
                        // parameters.
                        let invoke_arg_idents: Vec<TokenStream> =
                            (0..invoke.signature.params.len())
                                .map(|i| format!("a{i}").parse().unwrap())
                                .collect();
                        quote! {
                            #prelude
                            let #pname = <#delegate_name>::new(move |#(#invoke_arg_idents),*| {
                                #pname(#(#invoke_arg_idents),*);
                                Ok(())
                            });
                        }
                    };

                    (
                        event_generics,
                        event_where_clause,
                        event_params_decl,
                        event_args,
                        event_prelude,
                    )
                } else {
                    // No delegate parameter detected: fall back to the existing signature.
                    (generics, where_clause, params, args, prelude)
                };

            // Raw vtable call that maps the HRESULT into Result<i64> via `?`.
            let raw_vcall = quote! {
                (windows_core::Interface::vtable(#receiver).#vname)(
                    windows_core::Interface::as_raw(#receiver),
                    #event_args
                )
            };

            let core = config.write_core();

            let event_body = quote! {
                let mut result__ = core::mem::zeroed();
                let token__ = #raw_vcall.map(|| result__)?;
                Ok(#core EventRevoker::new(
                    #receiver.clone(),
                    token__,
                    windows_core::Interface::vtable(#receiver).#remove_vname,
                ))
            };

            return match kind {
                InterfaceKind::Default => quote! {
                    #vis fn #name<#(#event_generics,)*>(&self, #(#event_params_decl)*) -> #core Result<#core EventRevoker> #event_where_clause {
                        #event_prelude
                        unsafe {
                            #event_body
                        }
                    }
                },
                InterfaceKind::None | InterfaceKind::Base => {
                    let interface_name = interface.unwrap().write_name(config);
                    quote! {
                        #vis fn #name<#(#event_generics,)*>(&self, #(#event_params_decl)*) -> #core Result<#core EventRevoker> #event_where_clause {
                            let this = &windows_core::Interface::cast::<#interface_name>(self)?;
                            #event_prelude
                            unsafe {
                                #event_body
                            }
                        }
                    }
                }
                InterfaceKind::Static => {
                    let factory_name = to_ident(trim_tick(interface.unwrap().def.name()));
                    quote! {
                        #vis fn #name<#(#event_generics,)*>(#(#event_params_decl)*) -> #core Result<#core EventRevoker> #event_where_clause {
                            #event_prelude
                            Self::#factory_name(|this| unsafe {
                                #event_body
                            })
                        }
                    }
                }
                // Composable is excluded by the `kind != Composable` guard above.
                InterfaceKind::Composable => unreachable!(),
            };
        }

        // Raw composable factory methods retain an uncounted outer, so callers must uphold the
        // ownership contract. Class constructors and `compose` uphold it themselves.
        let unsafety = if interface.is_some_and(|factory| {
            kind != InterfaceKind::Composable && self.composable_inner(factory).is_some()
        }) {
            quote! { unsafe }
        } else {
            quote! {}
        };

        match kind {
            InterfaceKind::Default => quote! {
                #vis #unsafety fn #name<#(#generics,)*>(&self, #(#params)*) #return_type #where_clause {
                    #prelude
                    unsafe {
                        #vcall
                    }
                }
            },
            InterfaceKind::None | InterfaceKind::Base => {
                let unwrap = if noexcept {
                    quote! { .unwrap() }
                } else {
                    quote! { ? }
                };

                let interface_name = interface.unwrap().write_name(config);

                quote! {
                    #vis #unsafety fn #name<#(#generics,)*>(&self, #(#params)*) #return_type #where_clause {
                        let this = &windows_core::Interface::cast::<#interface_name>(self)#unwrap;
                        #prelude
                        unsafe {
                            #vcall
                        }
                    }
                }
            }
            InterfaceKind::Static => {
                let interface_name = to_ident(trim_tick(interface.unwrap().def.name()));
                let invoke = if !noexcept {
                    quote! { Self::#interface_name(|this| unsafe { #vcall }) }
                } else if self.signature.return_type == Type::Void {
                    quote! {
                        Self::#interface_name(|this| unsafe {
                            #vcall
                            Ok(())
                        }).unwrap();
                    }
                } else {
                    quote! { Self::#interface_name(|this| Ok(unsafe { #vcall })).unwrap() }
                };

                quote! {
                    #vis fn #name<#(#generics,)*>(#(#params)*) #return_type #where_clause {
                        #prelude
                        #invoke
                    }
                }
            }
            InterfaceKind::Composable => {
                // Composable factories return the delegating interface so the outer stays alive.
                let interface_name = to_ident(trim_tick(interface.unwrap().def.name()));

                let compose = if emit_compose {
                    quote! {
                        #vis fn #name_compose<#(#generics,)* T>(#(#params)* compose: T) #return_type #where_clause_compose {
                            #prelude
                            Self::#interface_name(|this| unsafe {
                                let (derived__, base__) = windows_core::Compose::compose(compose);
                                let mut result__ = core::mem::zeroed();
                                (windows_core::Interface::vtable(#receiver).#vname)(windows_core::Interface::as_raw(#receiver), #compose_args).ok()?;
                                // Keep `derived__` alive until the factory returns; its owning
                                // ref is replaced by the delegating ref in `result__`.
                                let _ = &derived__;
                                windows_core::imp::from_abi(result__)
                            })
                        }
                    }
                } else {
                    quote! {}
                };

                // An explicit minimal composition target emits `compose()` instead of the
                // non-aggregating `new()`.
                let suppress_new = emit_compose && config.bindgen.style.is_minimal();
                let new = if !suppress_new {
                    quote! {
                        #vis fn #name<#(#generics,)*>(#(#params)*) #return_type #where_clause {
                            #prelude
                            Self::#interface_name(|this| unsafe { #vcall })
                        }
                    }
                } else {
                    quote! {}
                };

                quote! {
                    #new
                    #compose
                }
            }
        }
    }
}
