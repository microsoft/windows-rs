use super::*;

pub struct Param {
    pub name: String,
    pub span: Span,
    pub ty: metadata::Type,
    pub attributes: metadata::ParamAttributes,
    pub attrs: Vec<syn::Attribute>,
}

impl Encoder<'_> {
    pub fn validate_winrt_param(
        &self,
        syntax: &syn::PatType,
        param: &Param,
        method: &str,
    ) -> Result<(), Error> {
        if param.attributes.contains(metadata::ParamAttributes::In)
            == param.attributes.contains(metadata::ParamAttributes::Out)
        {
            return self.err(
                &syntax.pat,
                &format!(
                    "WinRT parameter `{}.{}.{method}.{}` requires exactly one of #[in] or #[out]",
                    self.namespace, self.name, param.name
                ),
            );
        }
        self.validate_type_is_winrt(&syntax.ty, &param.ty)
    }

    fn parse_param_attributes(
        &mut self,
        attrs: &[syn::Attribute],
    ) -> Result<metadata::ParamAttributes, Error> {
        let mut attributes = metadata::ParamAttributes::default();

        for attr in attrs {
            if attr.path().is_ident("out") {
                if !matches!(attr.meta, syn::Meta::Path(_)) {
                    return self.err(attr, "`out` attribute does not accept arguments");
                }
                attributes |= metadata::ParamAttributes::Out;
            } else if attr.path().is_ident("r#in") {
                if !matches!(attr.meta, syn::Meta::Path(_)) {
                    return self.err(attr, "`in` attribute does not accept arguments");
                }
                attributes |= metadata::ParamAttributes::In;
            } else if attr.path().is_ident("opt") {
                if !matches!(attr.meta, syn::Meta::Path(_)) {
                    return self.err(attr, "`opt` attribute does not accept arguments");
                }
                attributes |= metadata::ParamAttributes::Optional;
            }
        }

        Ok(attributes)
    }

    pub fn param(&mut self, param: &syn::PatType) -> Result<Param, Error> {
        let syn::Pat::Ident(ref name) = *param.pat else {
            return self.err(param, "param name not found");
        };

        let span = name.ident.span();
        let name = name.ident.unraw_to_string();
        let ty = self.encode_type(&param.ty)?;
        let attributes = self.parse_param_attributes(&param.attrs)?;

        Ok(Param {
            name,
            span,
            ty,
            attributes,
            attrs: param.attrs.clone(),
        })
    }

    pub fn bare_param(&mut self, param: &syn::BareFnArg) -> Result<Param, Error> {
        let Some((ref name, _)) = param.name else {
            return self.err(param, "param name not found");
        };

        let ty = self.encode_type(&param.ty)?;
        let attributes = self.parse_param_attributes(&param.attrs)?;

        Ok(Param {
            name: name.unraw_to_string(),
            span: name.span(),
            ty,
            attributes,
            attrs: param.attrs.clone(),
        })
    }

    pub fn encode_return_attrs(
        &mut self,
        return_attrs: &[syn::Attribute],
        ty: &metadata::Type,
        arch: i32,
    ) -> Result<(), Error> {
        self.validate_associated_enum_storage(return_attrs, ty, arch)?;
        if !return_attrs.is_empty() {
            let param_id = self
                .output
                .Param("", 0, metadata::ParamAttributes::default());
            for attr in return_attrs {
                if attr.path().is_ident("null_terminated")
                    || attr.path().is_ident("null_null_terminated")
                {
                    return self.err(attr, "termination requires a parameter owner");
                }
            }
            self.encode_attrs(
                metadata::writer::HasAttribute::Param(param_id),
                return_attrs,
                &[],
            )?;
        }
        Ok(())
    }

    pub fn encode_params(&mut self, params: &[Param], arch: i32) -> Result<(), Error> {
        self.validate_param_names(params)?;
        let names: Vec<_> = params.iter().map(|param| param.name.as_str()).collect();
        let types: Vec<_> = params.iter().map(|param| param.ty.clone()).collect();
        let optional: Vec<_> = params
            .iter()
            .map(|param| {
                param
                    .attributes
                    .contains(metadata::ParamAttributes::Optional)
            })
            .collect();
        for (sequence, param) in params.iter().enumerate() {
            self.validate_associated_enum_storage(&param.attrs, &param.ty, arch)?;
            let param_id = self.output.Param(
                &param.name,
                (sequence + 1).try_into().unwrap(),
                param.attributes,
            );

            // The generic `encode_attrs` pass below skips these pseudo-attributes.
            self.reject_repeated_pseudo_attributes(&param.attrs)?;
            for pseudo in PSEUDO_ATTRS {
                if let Some(attr) = param.attrs.iter().find(|a| a.path().is_ident(pseudo.short)) {
                    self.emit_pseudo_attribute(
                        metadata::writer::HasAttribute::Param(param_id),
                        pseudo,
                        attr,
                    )?;
                }
            }

            self.encode_buffer_extents(
                metadata::writer::HasAttribute::Param(param_id),
                &param.attrs,
                &names,
                false,
                attribute_ref::ExtentTypes {
                    counts: &types,
                    optional: &optional,
                    subject: &param.ty,
                },
            )?;
            let mut skip: Vec<&str> = vec!["r#in", "out", "opt", "buffer"];
            skip.extend(PSEUDO_ATTRS.iter().map(|p| p.short));
            self.encode_attrs(
                metadata::writer::HasAttribute::Param(param_id),
                &param.attrs,
                &skip,
            )?;
        }
        Ok(())
    }

    pub fn encode_input_params(&mut self, params: &[&str]) {
        for (sequence, name) in params.iter().enumerate() {
            self.output.Param(
                name,
                (sequence + 1).try_into().unwrap(),
                metadata::ParamAttributes::In,
            );
        }
    }

    pub fn collect_params(&mut self, sig: &syn::Signature) -> Result<Vec<Param>, Error> {
        let mut params = vec![];

        for arg in &sig.inputs {
            match arg {
                syn::FnArg::Receiver(receiver) => {
                    return self.err(receiver, "unexpected `self` parameter");
                }
                syn::FnArg::Typed(pt) => {
                    params.push(self.param(pt)?);
                }
            }
        }

        Ok(params)
    }

    pub fn validate_param_names(&self, params: &[Param]) -> Result<(), Error> {
        let mut names = HashSet::new();
        for param in params {
            if !names.insert(&param.name) {
                return self.err(param.span, "param names must be unique");
            }
        }
        Ok(())
    }

    pub fn collect_generics(&self, generics: &syn::Generics) -> Result<Vec<String>, Error> {
        let mut names = Vec::with_capacity(generics.params.len());
        for generic in &generics.params {
            let syn::GenericParam::Type(generic) = generic else {
                return self.err(generic, "only type generic parameters are supported");
            };
            let name = generic.ident.unraw_to_string();
            if names.contains(&name) {
                return self.err(&generic.ident, "generic parameter names must be unique");
            }
            names.push(name);
        }
        Ok(names)
    }
}
