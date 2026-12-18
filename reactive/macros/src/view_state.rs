//! Optional field-wise Clone and Copy bounds for ordinary Rust structs.
use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, Lifetime, parse_quote};

fn fresh_scope(generics: &syn::Generics) -> Lifetime {
    let mut name = String::from("'__craft_scope");
    while generics.lifetimes().any(|p| p.lifetime.ident == &name[1..]) { name.push('_'); }
    Lifetime::new(&name, proc_macro2::Span::call_site())
}

pub(super) fn derive_state_traits(item: syn::DeriveInput) -> syn::Result<TokenStream> {
    let syn::Data::Struct(data) = &item.data else {
        return Err(Error::new_spanned(&item.ident, "expected a view state struct"));
    };
    let name = &item.ident;
    let (_, args, _) = item.generics.split_for_impl();
    let mut generics = item.generics.clone();
    let scope = fresh_scope(&generics);
    // Even a concrete field's bound must be conditional: rustc rejects
    // unsatisfied non-generic bounds at the definition of an impl. This
    // impl-only lifetime makes the identity projection conditional without
    // changing the field, the struct's lifetime parameters, or its layout.
    generics.params.insert(0, parse_quote!(#scope));
    let mut clone_generics = generics.clone();
    let mut copy_generics = generics;
    for field in &data.fields {
        let ty = &field.ty;
        clone_generics.make_where_clause().predicates.push(
            parse_quote!(<#ty as ::craft_ui::rx::__ViewField<#scope>>::Value: ::core::clone::Clone));
        copy_generics.make_where_clause().predicates.push(
            parse_quote!(<#ty as ::craft_ui::rx::__ViewField<#scope>>::Value: ::core::marker::Copy));
    }

    let members: Vec<_> = data.fields.iter().enumerate().map(|(i, f)| {
        f.ident.clone().map(syn::Member::Named).unwrap_or_else(|| syn::Member::Unnamed(syn::Index::from(i)))
    }).collect();
    let construct = match &data.fields {
        syn::Fields::Named(_) => quote!(Self { #(#members: ::core::clone::Clone::clone(&self.#members)),* }),
        syn::Fields::Unnamed(_) => quote!(Self(#(::core::clone::Clone::clone(&self.#members)),*)),
        syn::Fields::Unit => quote!(Self),
    };
    let (clone_imp, _, clone_clause) = clone_generics.split_for_impl();
    let (copy_imp, _, copy_clause) = copy_generics.split_for_impl();
    Ok(quote! {
        impl #clone_imp ::core::clone::Clone for #name #args #clone_clause {
            fn clone(&self) -> Self { #construct }
        }
        impl #copy_imp ::core::marker::Copy for #name #args #copy_clause {}
    })
}
