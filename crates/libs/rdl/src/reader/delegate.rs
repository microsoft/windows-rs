use super::guid;
use super::*;

syn::custom_keyword!(delegate);

#[derive(Debug)]
pub struct Delegate {
    pub attrs: Vec<syn::Attribute>,
    pub sig: syn::Signature,
    pub return_attrs: Vec<syn::Attribute>,
}

impl syn::parse::Parse for Delegate {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let attrs = input.call(syn::Attribute::parse_outer)?;
        input.parse::<delegate>()?;

        let fn_token: syn::Token![fn] = input.parse()?;
        let ident: syn::Ident = input.parse()?;
        let generics: syn::Generics = input.parse()?;

        let content;
        let paren_token = syn::parenthesized!(content in input);
        let (inputs, variadic) = parse_fn_inputs(&content)?;

        let (output, return_attrs) = parse_return_type_with_attrs(input)?;

        input.parse::<syn::Token![;]>()?;

        let sig = make_sig(
            fn_token,
            ident,
            generics,
            paren_token,
            inputs,
            variadic,
            output,
        );

        Ok(Self {
            attrs,
            sig,
            return_attrs,
        })
    }
}

impl Encoder<'_> {
    pub fn encode_delegate(&mut self, item: &Delegate) -> Result<(), Error> {
        let extends = self.output.TypeRef("System", "MulticastDelegate");

        let flags = metadata::TypeAttributes::Public
            | metadata::TypeAttributes::Sealed
            | metadata::TypeAttributes::WindowsRuntime;

        self.generics = item
            .sig
            .generics
            .params
            .iter()
            .map(|generic| {
                if let syn::GenericParam::Type(ty) = generic {
                    Ok(ty.ident.to_string())
                } else {
                    Err(self.error(generic, "only type generic parameters are supported"))
                }
            })
            .collect::<Result<Vec<_>, Error>>()?;

        let mut name = self.name.to_string();

        if !self.generics.is_empty() {
            name = format!("{name}`{}", self.generics.len());
        }

        let delegate = self.output.TypeDef(
            self.namespace,
            &name,
            metadata::writer::TypeDefOrRef::TypeRef(extends),
            flags,
        );

        self.encode_attrs(
            metadata::writer::HasAttribute::TypeDef(delegate),
            &item.attrs,
            &["guid", "no_guid"],
        )?;

        if let Some(arch_bits) = self.read_arch(&item.attrs)? {
            self.emit_arch_attribute(metadata::writer::HasAttribute::TypeDef(delegate), arch_bits);
        }

        let guid_mode = self.encode_guid_pseudo_attrs(
            metadata::writer::HasAttribute::TypeDef(delegate),
            &item.attrs,
        )?;
        if guid_mode == GuidMode::None {
            return self.err(
                &item.sig.ident,
                "WinRT delegates require `#[guid(...)]` or `#[guid(auto)]`",
            );
        }

        for (number, name) in self.generics.iter().enumerate() {
            self.output.GenericParam(
                name,
                metadata::writer::TypeOrMethodDef::TypeDef(delegate),
                number.try_into().unwrap(),
                metadata::GenericParamAttributes::None,
            );
        }

        let flags = metadata::MethodAttributes::Public
            | metadata::MethodAttributes::HideBySig
            | metadata::MethodAttributes::SpecialName
            | metadata::MethodAttributes::NewSlot
            | metadata::MethodAttributes::Virtual;

        let params = self.collect_params(&item.sig)?;

        for (arg, param) in item.sig.inputs.iter().zip(&params) {
            if let syn::FnArg::Typed(pt) = arg {
                self.validate_winrt_param(pt, param, "Invoke")?;
            }
        }

        let types: Vec<metadata::Type> = params.iter().map(|param| param.ty.clone()).collect();
        let return_type = self.encode_return_type(&item.sig.output)?;

        if let syn::ReturnType::Type(_, return_syn_ty) = &item.sig.output {
            self.validate_type_is_winrt(return_syn_ty.as_ref(), &return_type)?;
        }

        if guid_mode == GuidMode::Auto {
            guid::derive_and_emit_guid(
                self.output,
                metadata::writer::HasAttribute::TypeDef(delegate),
                self.namespace,
                self.name,
                &[guid::Method {
                    name: "Invoke".into(),
                    params: types.clone(),
                    return_type: return_type.clone(),
                    event_remove: false,
                }],
                self.generics.is_empty(),
            )
            .map_err(|message| self.error(&item.sig.ident, message))?;
        }

        self.output.MethodDef(
            ".ctor",
            &metadata::Signature {
                flags: metadata::MethodCallAttributes::HASTHIS,
                types: vec![metadata::Type::Object, metadata::Type::ISize],
                ..Default::default()
            },
            metadata::MethodAttributes::Private
                | metadata::MethodAttributes::HideBySig
                | metadata::MethodAttributes::SpecialName
                | metadata::MethodAttributes::RTSpecialName,
            metadata::MethodImplAttributes::Runtime,
        );
        self.output.Param("object", 1, metadata::ParamAttributes(0));
        self.output.Param("method", 2, metadata::ParamAttributes(0));

        let signature = metadata::Signature {
            flags: metadata::MethodCallAttributes::HASTHIS,
            return_type,
            types,
        };

        // Delegate methods are runtime-implemented, matching real WinRT delegate metadata
        // so that strict consumers (e.g. CsWinRT) recognize the `Invoke` method.
        self.output.MethodDef(
            "Invoke",
            &signature,
            flags,
            metadata::MethodImplAttributes::Runtime,
        );

        let arch = self.read_arch(&item.attrs)?.unwrap_or(-1);
        self.encode_return_attrs(&item.return_attrs, &signature.return_type, arch)?;
        self.encode_params(&params, arch)?;

        Ok(())
    }
}
