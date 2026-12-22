//! Typed command metadata. Labels stay as message expressions until the
//! control is constructed, so a locale change can re-resolve the same key.
use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Error, Expr, Fields, LitStr, Result};

pub(super) fn derive(input: DeriveInput) -> Result<TokenStream> {
    let Data::Enum(data) = input.data else {
        return Err(Error::new_spanned(input.ident, "Action needs an enum"));
    };
    let mut labels = Vec::new();
    let mut icons = Vec::new();
    let mut keys = Vec::new();
    for variant in data.variants {
        let mut label = None;
        let mut icon = None;
        let mut shortcut = None;
        for attr in variant
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("action"))
        {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("label") {
                    if label.replace(meta.value()?.parse::<Expr>()?).is_some() {
                        return Err(meta.error("duplicate action label"));
                    }
                } else if meta.path.is_ident("icon") {
                    if icon.replace(meta.value()?.parse::<Expr>()?).is_some() {
                        return Err(meta.error("duplicate action icon"));
                    }
                } else if meta.path.is_ident("shortcut") {
                    if shortcut.replace(meta.value()?.parse::<LitStr>()?).is_some() {
                        return Err(meta.error("duplicate action shortcut"));
                    }
                } else {
                    return Err(meta.error("expected label, icon or shortcut"));
                }
                Ok(())
            })?;
        }
        let name = variant.ident;
        let pattern = match variant.fields {
            Fields::Unit => quote!(Self::#name),
            Fields::Named(_) => quote!(Self::#name { .. }),
            Fields::Unnamed(_) => quote!(Self::#name(..)),
        };
        let label = label.ok_or_else(|| {
            Error::new_spanned(
                &name,
                "missing accessible name, add #[action(label = Messages::Label)]",
            )
        })?;
        let icon = icon.map_or_else(
            || quote!(::core::option::Option::None),
            |expr| quote!(::core::option::Option::Some(#expr)),
        );
        let key = shortcut.map_or_else(
            || quote!(::core::option::Option::None),
            |keys| quote!(::core::option::Option::Some(::craft_ui::shortcut!(#keys))),
        );
        labels.push(quote!(#pattern => ::craft_ui::rx::Text::from(#label)));
        icons.push(quote!(#pattern => #icon));
        keys.push(quote!(#pattern => #key));
    }
    let name = input.ident;
    let (impl_generics, generics, clause) = input.generics.split_for_impl();
    Ok(quote! {
        impl #impl_generics ::craft_ui::keymap::Action for #name #generics #clause {
            fn default_shortcut(&self) -> ::core::option::Option<::craft_ui::keymap::Shortcut> {
                match self { #(#keys,)* }
            }
        }

        impl #impl_generics ::craft_ui::rx::NamedAction for #name #generics #clause {
            fn label(&self) -> ::craft_ui::rx::Text {
                match self { #(#labels,)* }
            }
            fn icon(&self) -> ::core::option::Option<::craft_ui::components::IconName> {
                match self { #(#icons,)* }
            }
        }
    })
}
