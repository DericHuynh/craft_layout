//! Convenience macros for working with typed model fields. No registration
//! table, process-global names or type inspection at runtime.
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use std::collections::HashSet;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::visit_mut::{self, VisitMut};
use syn::{
    Data, DeriveInput, Error, Expr, Fields, Ident, ImplItem, Item, ItemImpl, ItemMod, Meta, Path,
    PathArguments, ReturnType, Token, Type, parse_quote,
};

pub(super) fn default_impl(input: DeriveInput) -> syn::Result<TokenStream> {
    let Data::Struct(data) = input.data else {
        return Err(Error::new_spanned(
            input.ident,
            "ModelDefault requires a struct",
        ));
    };
    let Fields::Named(named) = data.fields else {
        return Err(Error::new_spanned(
            input.ident,
            "ModelDefault requires named fields",
        ));
    };
    let mut fields = Vec::new();
    for field in named.named {
        let mut initial = None;
        for attr in field.attrs.iter().filter(|a| a.path().is_ident("initial")) {
            if initial.is_some() {
                return Err(Error::new_spanned(attr, "duplicate initial value"));
            }
            initial = Some(attr.parse_args::<Expr>()?);
        }
        let name = field.ident;
        let value = initial.unwrap_or_else(|| parse_quote!(::core::default::Default::default()));
        fields.push(quote!(#name: #value));
    }
    let name = &input.ident;
    let (params, args, predicates) = input.generics.split_for_impl();
    Ok(quote! {
        impl #params ::core::default::Default for #name #args #predicates {
            fn default() -> Self { Self { #(#fields),* } }
        }
    })
}

/// The scope of discovery is intentionally lexical. External models and
/// aliases still use #[model], and the derive remains usable on its own.
pub(super) fn models(args: TokenStream, mut module: ItemMod) -> syn::Result<TokenStream> {
    if !args.is_empty() {
        return Err(Error::new_spanned(args, "#[models] takes no arguments"));
    }
    let Some((_, items)) = &mut module.content else {
        return Err(Error::new_spanned(
            module.ident,
            "#[models] needs an inline module",
        ));
    };
    let derives_model = |s: &syn::ItemStruct| {
        s.attrs.iter().any(|attr| {
            attr.path().is_ident("derive")
                && attr
                    .parse_args_with(Punctuated::<Path, Token![,]>::parse_terminated)
                    .is_ok_and(|paths| {
                        paths
                            .iter()
                            .any(|p| p.segments.last().is_some_and(|s| s.ident == "Model"))
                    })
        })
    };
    let mut names = HashSet::new();
    for item in &*items {
        if let Item::Struct(s) = item
            && derives_model(s)
        {
            names.insert(s.ident.clone());
        }
    }
    for item in items {
        let Item::Struct(s) = item else { continue };
        if !derives_model(s) {
            continue;
        }
        for field in &mut s.fields {
            if let Type::Path(t) = &field.ty
                && t.qself.is_none()
                && t.path.get_ident().is_some_and(|id| names.contains(id))
                && !field.attrs.iter().any(|a| a.path().is_ident("model"))
            {
                field.attrs.push(parse_quote!(#[model]));
            }
        }
    }
    Ok(quote!(#module))
}

/// Resolve only calls on the current model in this impl. Other receivers
/// may have methods with the same names and must keep normal Rust dispatch.
struct Reads<'a> {
    model: &'a Path,
    methods: HashSet<&'a Ident>,
}

fn is_self(expr: &Expr) -> bool {
    match expr {
        Expr::Paren(p) => is_self(&p.expr),
        Expr::Group(g) => is_self(&g.expr),
        Expr::Path(p) => p.path.is_ident("self"),
        _ => false,
    }
}

impl Reads<'_> {
    fn computed_call<'a>(&self, expr: &'a Expr) -> Option<&'a Ident> {
        let name = match expr {
            Expr::MethodCall(call)
                if is_self(&call.receiver) && call.args.is_empty() && call.turbofish.is_none() =>
            {
                &call.method
            }
            Expr::Call(call) if call.args.len() == 1 && is_self(&call.args[0]) => {
                let Expr::Path(f) = &*call.func else {
                    return None;
                };
                let path = &f.path.segments;
                if f.qself.is_some()
                    || path.len() != 2
                    || !(path[0].ident == "Self" || self.model.is_ident(&path[0].ident))
                {
                    return None;
                }
                &path[1].ident
            }
            _ => return None,
        };
        self.methods.contains(name).then_some(name)
    }
}

impl VisitMut for Reads<'_> {
    fn visit_expr_mut(&mut self, expr: &mut Expr) {
        if let Some(name) = self.computed_call(expr) {
            // Call the other rule in the caller's tracking context. Never
            // inline its body or visit the generated call again. Rust keeps
            // branch selection, short-circuiting and recursion intact.
            *expr = parse_quote!(self.#name()(__craft_cx));
            return;
        }
        match expr {
            Expr::Field(field) if is_self(&field.base) => {
                let name = &field.member;
                *expr = parse_quote!(__craft_cx[self.#name]);
            }
            Expr::Path(path) if path.path.is_ident("self") => {
                // Passing &self to ordinary code tracks the whole value.
                *expr = parse_quote!(&__craft_cx[self.__whole]);
            }
            Expr::Path(path) if path.path.segments[0].ident == "Self" => {
                let model = self.model;
                let suffix = path.path.segments.iter().skip(1);
                *expr = parse_quote!(#model #(::#suffix)*);
            }
            // Expressions passed to format!, matches of literal arguments,
            // and ordinary macro argument lists use the same field lowering.
            Expr::Macro(mac) => {
                if let Ok(mut args) =
                    Punctuated::<Expr, Token![,]>::parse_terminated.parse2(mac.mac.tokens.clone())
                {
                    for arg in &mut args {
                        self.visit_expr_mut(arg);
                    }
                    mac.mac.tokens = quote!(#args);
                }
            }
            _ => visit_mut::visit_expr_mut(self, expr),
        }
    }
    fn visit_item_mut(&mut self, _: &mut Item) {}
}

pub(super) fn computed(args: TokenStream, item: ItemImpl) -> syn::Result<TokenStream> {
    if !args.is_empty() {
        return Err(Error::new_spanned(args, "#[computed] takes no arguments"));
    }
    if item.trait_.is_some() || !item.generics.params.is_empty() {
        return Err(Error::new_spanned(
            &item.self_ty,
            "use an inherent impl of a model",
        ));
    }
    let Type::Path(ty) = item.self_ty.as_ref() else {
        return Err(Error::new_spanned(&item.self_ty, "expected a model name"));
    };
    let mut cells = ty.path.clone();
    let last = cells.segments.last_mut().unwrap();
    if ty.qself.is_some() || !matches!(last.arguments, PathArguments::None) {
        return Err(Error::new_spanned(ty, "expected a model name"));
    }
    last.ident = format_ident!("{}Cells", last.ident);
    // Collect before lowering so declaration order does not matter.
    let mut reads = Reads {
        model: &ty.path,
        methods: item
            .items
            .iter()
            .filter_map(|member| match member {
                ImplItem::Fn(f) => Some(&f.sig.ident),
                _ => None,
            })
            .collect(),
    };
    let mut methods = Vec::new();
    // Each version of a method mentions the other, so using either one, on a
    // plain value or on the live model, counts as using the method.
    let mut plain = item.clone();
    for member in &mut plain.items {
        let ImplItem::Fn(f) = member else { continue };
        let name = &f.sig.ident;
        let first = f.block.stmts.iter().take_while(|s| matches!(s, syn::Stmt::Item(_))).count();
        f.block.stmts.insert(first, parse_quote!(#[allow(deprecated)] let _ = #cells::<(), ::craft_ui::rx::Brand<'static>>::#name;));
    }
    for member in &item.items {
        let ImplItem::Fn(f) = member else {
            return Err(Error::new_spanned(
                member,
                "only computed methods belong in this impl",
            ));
        };
        let sig = &f.sig;
        if sig.inputs.len() != 1
            || !sig.receiver().is_some_and(|r| {
                r.reference.is_some() && r.mutability.is_none() && r.colon_token.is_none()
            })
            || !sig.generics.params.is_empty()
            || sig.asyncness.is_some()
            || sig.unsafety.is_some()
        {
            return Err(Error::new_spanned(
                sig,
                "a computed method takes only &self",
            ));
        }
        let ReturnType::Type(_, result) = &sig.output else {
            return Err(Error::new_spanned(
                sig,
                "a computed method must return an owned value",
            ));
        };
        let attrs = f
            .attrs
            .iter()
            .filter(|a| matches!(a.meta, Meta::NameValue(_)) || a.path().is_ident("cfg") || a.path().is_ident("deprecated"));
        let (name, vis) = (&sig.ident, &f.vis);
        let mut body = f.block.clone();
        reads.visit_block_mut(&mut body);
        let model = &ty.path;
        methods.push(quote! {
            #(#attrs)*
            #vis fn #name(self) -> impl ::core::ops::Fn(&::craft_ui::rx::Ctx<'__scope>) -> #result + Copy + '__scope {
                #[allow(deprecated)]
                let _ = #model::#name;
                move |__craft_cx| #body
            }
        });
    }
    Ok(quote! {
        #plain
        impl<'__scope, __Root: 'static> #cells<__Root, ::craft_ui::rx::Brand<'__scope>> {
            #(#methods)*
        }
    })
}
