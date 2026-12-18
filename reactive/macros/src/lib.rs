//! Derives and attributes for craft_reactive and craft_ui. Each turns a
//! plain Rust item into what the crate's (hidden, tested) expansion makes
//! of it, so the item stays ordinary Rust: a struct, an enum, with doc
//! comments, derives and go-to-definition as usual.
//!
//! - `#[derive(Model)]` (craft_reactive, re-exported by craft_ui; and
//!   craft_planes, its own expansion): a
//!   struct whose fields are cells of their own; `#[model]` on a field
//!   whose type is a model too.
//! - `#[component]`, `#[derive(Component)]` and `#[derive(Scoped)]`
//!   (craft_ui): views and their state.
//! - `#[open_enum]` (craft_ui): a public enum that can grow, with
//!   exhaustive views in `snake_name_views`.
//! - `#[messages]` (craft_ui): a message enum, each variant's English in
//!   `#[text("..")]`, other texts as `#[text("..", Tooltip = "..")]`;
//!   `#[messages(namespace = "..")]` names its keys' namespace.
//! - `#[name(Kind)]` (craft_ui): a name enum of kind `Id`, `Group`,
//!   `Peer`, `State`, `Pref`, `Container`, `Area` or `Action`.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote};
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{Data, DataEnum, DeriveInput, Error, Fields, Ident, LitStr, Meta, Token, parse_macro_input};

/// Whether the package being built depends on `name` (or is it): read from
/// its manifest, as `proc-macro-crate` does.
fn depends_on(name: &str) -> bool {
    if std::env::var("CARGO_PKG_NAME").is_ok_and(|p| p == name) { return true; }
    let Ok(dir) = std::env::var("CARGO_MANIFEST_DIR") else { return false };
    let Ok(manifest) = std::fs::read_to_string(std::path::Path::new(&dir).join("Cargo.toml")) else { return false };
    let mut in_dependencies = false;
    for line in manifest.lines() {
        let line = line.trim();
        if let Some(header) = line.strip_prefix('[') {
            let header = header.trim_end_matches(']').trim();
            if header.ends_with(&format!("dependencies.{name}")) { return true; }
            in_dependencies = header.ends_with("dependencies");
            continue;
        }
        if in_dependencies {
            let key = line.split(['=', '.', ' ']).next().unwrap_or("");
            if key == name { return true; }
        }
    }
    false
}

/// Where the model expansions are: craft_planes's for craft_planes (its
/// own tests) and a package that depends on it alone; craft_reactive's
/// when the package depends on it; else through craft_ui (an app that
/// names only craft_ui).
fn reactive_path() -> Tokens {
    let planes = std::env::var("CARGO_PKG_NAME").is_ok_and(|p| p == "craft_planes");
    if planes || (depends_on("craft_planes") && !depends_on("craft_reactive")) { return quote!(::craft_planes); }
    if depends_on("craft_reactive") { quote!(::craft_reactive) } else { quote!(::craft_ui::__reactive) }
}

fn snake(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_uppercase() {
            let after_lower = i > 0 && (chars[i - 1].is_lowercase() || chars[i - 1].is_ascii_digit());
            let before_lower = i > 0 && chars[i - 1].is_uppercase() && chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            if after_lower || before_lower { out.push('_'); }
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// The enum's views module: `Role` → `role_views`.
fn views_of(name: &Ident) -> Ident { format_ident!("{}_views", snake(&name.to_string())) }

fn the_enum<'a>(input: &'a DeriveInput, what: &str) -> Result<&'a DataEnum, Error> {
    if !input.generics.params.is_empty() { return Err(Error::new_spanned(&input.generics, format!("{what} takes an enum without generics"))); }
    match &input.data {
        Data::Enum(data) => Ok(data),
        _ => Err(Error::new_spanned(&input.ident, format!("{what} goes on an enum"))),
    }
}

/// A variant's fields as the expansions take them: `(A, B)` or `{ a: A }`,
/// a named field with its docs.
fn fields_of(fields: &Fields) -> Result<Tokens, Error> {
    for field in fields.iter() {
        let named = field.ident.is_some();
        if let Some(attr) = field.attrs.iter().find(|a| !(named && a.path().is_ident("doc"))) { return Err(Error::new_spanned(attr, "attributes on a variant's fields are not supported here (but docs on a named field)")); }
    }
    Ok(match fields {
        Fields::Unit => quote!(),
        Fields::Unnamed(f) => { let tys = f.unnamed.iter().map(|f| &f.ty); quote!(( #(#tys),* )) }
        Fields::Named(f) => {
            let fields = f.named.iter().map(|f| { let (attrs, name, ty) = (&f.attrs, &f.ident, &f.ty); quote!(#(#attrs)* #name: #ty) });
            quote!({ #(#fields),* })
        }
    })
}

fn variants(data: &DataEnum, skip: impl Fn(&syn::Attribute) -> bool) -> Result<Vec<Tokens>, Error> {
    data.variants.iter().map(|v| {
        if let Some((_, d)) = &v.discriminant { return Err(Error::new_spanned(d, "explicit discriminants are not supported here")); }
        let attrs = v.attrs.iter().filter(|a| !skip(a));
        let ident = &v.ident;
        let fields = fields_of(&v.fields)?;
        Ok(quote!(#(#attrs)* #ident #fields))
    }).collect()
}

/// A struct whose fields are cells of their own: a rule reading one field
/// does not run for a change of another. `#[model]` marks a field whose
/// type is a model too, so its own fields are cells as well. Makes
/// `NameCells` (the handles) and `NameMut` (every field borrowed mutably
/// at once, for `Cx::fields`).
#[proc_macro_derive(Model, attributes(model))]
pub fn derive_model(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    model(&input).unwrap_or_else(Error::into_compile_error).into()
}

fn model(input: &DeriveInput) -> Result<Tokens, Error> {
    if !input.generics.params.is_empty() { return Err(Error::new_spanned(&input.generics, "a model has no generics")); }
    let Data::Struct(data) = &input.data else { return Err(Error::new_spanned(&input.ident, "a model is a struct")) };
    let Fields::Named(named) = &data.fields else { return Err(Error::new_spanned(&input.ident, "a model's fields are named")) };
    let fields = named.named.iter().map(|f| {
        let nested = f.attrs.iter().any(|a| a.path().is_ident("model"));
        for a in f.attrs.iter().filter(|a| a.path().is_ident("model")) {
            if !matches!(a.meta, Meta::Path(_)) { return Err(Error::new_spanned(a, "`#[model]` takes no arguments")); }
        }
        let (vis, ident, ty) = (&f.vis, &f.ident, &f.ty);
        let kind = if nested { quote!(#[model]) } else { quote!() };
        Ok(quote!(#kind #vis #ident : #ty))
    }).collect::<Result<Vec<_>, Error>>()?;
    let (vis, name) = (&input.vis, &input.ident);
    let cells = format_ident!("{}Cells", name);
    let muts = format_ident!("{}Mut", name);
    let path = reactive_path();
    Ok(quote!(#path::__model_impl! { #vis #name : #cells, #muts { #(#fields),* } }))
}

/// A public enum that can grow: `#[non_exhaustive]`, with exhaustive views
/// in a hidden module named after it (`Role` → `role_views`).
#[proc_macro_attribute]
pub fn open_enum(args: TokenStream, input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let args = Tokens::from(args);
    let out = (|| {
        if !args.is_empty() { return Err(Error::new_spanned(args, "`#[open_enum]` takes no arguments")); }
        let data = the_enum(&input, "`#[open_enum]`")?;
        let variants = variants(data, |_| false)?;
        let (attrs, vis, name, views) = (&input.attrs, &input.vis, &input.ident, views_of(&input.ident));
        Ok(quote!(::craft_ui::__open_enum! { #(#attrs)* #vis enum #name in #views { #(#variants),* } }))
    })();
    out.unwrap_or_else(Error::into_compile_error).into()
}

/// A message enum: each variant's English in `#[text("..")]`, its other
/// texts (`MessagePart`s) after it (`#[text("Save", Tooltip = "Save the
/// file")]`). `#[messages(namespace = "tasks")]` gives its keys another
/// namespace than the enum's name.
#[proc_macro_attribute]
pub fn messages(args: TokenStream, input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let out = messages_impl(args.into(), &input);
    out.unwrap_or_else(Error::into_compile_error).into()
}

fn messages_impl(args: Tokens, input: &DeriveInput) -> Result<Tokens, Error> {
    let mut namespace = None::<LitStr>;
    let parsed = Punctuated::<Meta, Token![,]>::parse_terminated.parse2(args)?;
    for meta in parsed {
        match &meta {
            Meta::NameValue(nv) if nv.path.is_ident("namespace") => match &nv.value {
                syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(s), .. }) => namespace = Some(s.clone()),
                other => return Err(Error::new_spanned(other, "`namespace` is a string")),
            },
            other => return Err(Error::new_spanned(other, "`#[messages]` takes only `namespace = \"..\"`")),
        }
    }
    let data = the_enum(input, "`#[messages]`")?;
    let mut out = Vec::new();
    for v in &data.variants {
        let texts: Vec<_> = v.attrs.iter().filter(|a| a.path().is_ident("text")).collect();
        let [text] = texts.as_slice() else {
            return Err(Error::new_spanned(&v.ident, if texts.is_empty() { "each message needs its English: `#[text(\"..\")]`" } else { "one `#[text(..)]` per message" }));
        };
        let (english, parts) = text.parse_args_with(|stream: syn::parse::ParseStream| {
            let english: LitStr = stream.parse()?;
            let mut parts = Vec::new();
            while !stream.is_empty() {
                stream.parse::<Token![,]>()?;
                if stream.is_empty() { break; }
                let part: Ident = stream.parse()?;
                stream.parse::<Token![=]>()?;
                let text: LitStr = stream.parse()?;
                parts.push(quote!(#part: #text));
            }
            Ok((english, parts))
        })?;
        if let Some((_, d)) = &v.discriminant { return Err(Error::new_spanned(d, "explicit discriminants are not supported here")); }
        let attrs = v.attrs.iter().filter(|a| !a.path().is_ident("text"));
        let (ident, fields) = (&v.ident, fields_of(&v.fields)?);
        let parts = if parts.is_empty() { quote!() } else { quote!({ #(#parts),* }) };
        out.push(quote!(#(#attrs)* #ident #fields => #english #parts));
    }
    let (attrs, vis, name, views) = (&input.attrs, &input.vis, &input.ident, views_of(&input.ident));
    let namespace = namespace.map(|n| quote!(as #n));
    Ok(quote!(::craft_ui::__messages! { #(#attrs)* #vis enum #name in #views #namespace { #(#out),* } }))
}

/// A name enum: `#[name(Id)]`, `#[name(Group)]`, .. or `#[name(Action)]`.
/// It gets `Clone, Copy, PartialEq, Eq, Hash, Debug` and the impl its kind
/// needs; its values' fields must be `Copy`.
#[proc_macro_attribute]
pub fn name(args: TokenStream, input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let out = (|| {
        let kind: Ident = syn::parse(args).map_err(|e| Error::new(e.span(), "`#[name(..)]` takes the kind: `Id`, `Group`, `Peer`, `State`, `Pref`, `Container`, `Area` or `Action`"))?;
        const KINDS: [&str; 8] = ["Id", "Group", "Peer", "State", "Pref", "Container", "Area", "Action"];
        if !KINDS.contains(&kind.to_string().as_str()) { return Err(Error::new(kind.span(), format!("no kind `{kind}`: one of {}", KINDS.join(", ")))); }
        let data = the_enum(&input, "`#[name(..)]`")?;
        let variants = variants(data, |_| false)?;
        let (attrs, vis, name) = (&input.attrs, &input.vis, &input.ident);
        Ok(quote!(::craft_ui::__names! { #kind : #(#attrs)* #vis enum #name { #(#variants),* } }))
    })();
    out.unwrap_or_else(Error::into_compile_error).into()
}


/// Rebuild a UI state struct with its handles narrowed to the current scope.
/// Fields containing a direct scope lifetime argument use their own
/// `within`. Move plain values and references without conversion.
#[proc_macro_derive(Scoped, attributes(scoped, within))]
pub fn derive_scoped(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand_scoped(&input).unwrap_or_else(Error::into_compile_error).into()
}

fn expand_scoped(input: &DeriveInput) -> syn::Result<Tokens> {
    let name = &input.ident;
    let Data::Struct(data) = &input.data else {
        return Err(Error::new_spanned(name, "Scoped needs a struct of component state"));
    };
    let mut lifetimes = input.generics.lifetimes();
    let (Some(scope), None) = (lifetimes.next(), lifetimes.next()) else {
        return Err(Error::new_spanned(name, "Scoped needs one scope lifetime, e.g. Editor<'b>"));
    };
    let child = if scope.lifetime.ident == "__child" {
        syn::Lifetime::new("'__inner", name.span())
    } else {
        syn::Lifetime::new("'__child", name.span())
    };
    let (params, args, bounds) = input.generics.split_for_impl();
    let mut narrowed = input.generics.clone();
    narrowed.lifetimes_mut().next().unwrap().lifetime = child.clone();
    let (_, inner, _) = narrowed.split_for_impl();
    let mut assignments = Vec::new();
    for (i, field) in data.fields.iter().enumerate() {
        let member = field.ident.clone().map(syn::Member::Named)
            .unwrap_or_else(|| syn::Member::Unnamed(i.into()));
        let mut narrow = matches!(&field.ty, syn::Type::Path(path) if path.path.segments.iter().any(|s|
            matches!(&s.arguments, syn::PathArguments::AngleBracketed(a) if a.args.iter().any(|arg|
                matches!(arg, syn::GenericArgument::Lifetime(l) if l == &scope.lifetime)))));
        for attr in field.attrs.iter().filter(|a| a.path().is_ident("scoped") || a.path().is_ident("within")) {
            attr.parse_nested_meta(|meta| {
                if !meta.path.is_ident("skip") { return Err(meta.error("expected #[scoped(skip)]")); }
                narrow = false;
                Ok(())
            })?;
        }
        let value = if narrow { quote!(self.#member.within()) } else { quote!(self.#member) };
        assignments.push(quote!(#member: #value));
    }
    Ok(quote! {
        impl #params ::craft_ui::rx::ScopeFamily for #name #args #bounds {
            type Scoped<#child> = #name #inner;
        }
        impl #params ::craft_ui::rx::Scoped for #name #args #bounds {
            fn within<#child>(self) -> #name #inner where Self: #child {
                use ::craft_ui::rx::Scoped as _;
                #name { #(#assignments),* }
            }
        }
    })
}

/// Compatibility spelling for `#[derive(Scoped)]`.
#[proc_macro_derive(Within, attributes(within, scoped))]
pub fn derive_within(input: TokenStream) -> TokenStream { derive_scoped(input) }

/// Use a struct with a `view(self, cx: &mut Ui<'b>)` method as a child.
/// State is constructed by the caller and the view builds at mount time.
#[proc_macro_derive(Component)]
pub fn derive_component(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    component::derive(&input).unwrap_or_else(Error::into_compile_error).into()
}

mod component;

/// Turn a function or method into a view. The resulting function has the
/// same arguments and returns `View` in the scope of its `Ui` or `Sub`.
/// The last expression, branches and explicit returns can be any `IntoView`.
/// Context-free methods name their enclosing scope with `#[component('b)]`.
#[proc_macro_attribute]
pub fn component(attr: TokenStream, item: TokenStream) -> TokenStream {
    let scope = if attr.is_empty() { None } else { Some(parse_macro_input!(attr as syn::Lifetime)) };
    let function = parse_macro_input!(item as syn::ItemFn);
    component::expand(function, scope).unwrap_or_else(Error::into_compile_error).into()
}
