//! Derives and attributes for craft_reactive and craft_ui. Each turns a
//! plain Rust item into what the crate's (hidden, tested) expansion makes
//! of it, so the item stays ordinary Rust: a struct, an enum, with doc
//! comments, derives and go-to-definition as usual.
//!
//! - `#[derive(Model)]` (craft_reactive, re-exported by craft_ui; and
//!   craft_planes, its own expansion): a
//!   struct whose fields are cells of their own; `#[model]` on a field
//!   whose type is a model too.
//! - `#[view]`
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


mod view;

/// Internal implementation detail of #[view] state declarations.
#[doc(hidden)]
#[proc_macro_derive(__ViewTraits)]
pub fn view_traits(input: TokenStream) -> TokenStream {
    let state = parse_macro_input!(input as DeriveInput);
    view::derive_state_traits(state).unwrap_or_else(Error::into_compile_error).into()
}

/// Supply the scope for functions, state structs and impl blocks.
/// Functions with no return type convert their branches and tail into View.
/// Explicit returns retain the selected type. State gets conditional Clone
/// and Copy implementations based on the actual field traits, unless explicitly
/// supplied or disabled by `#[view(no_derive)]`. Recursive state can use an
/// explicit derive; state implementing Drop needs the opt-out.
#[proc_macro_attribute]
pub fn view(attr: TokenStream, item: TokenStream) -> TokenStream {
    let no_derive = attr.to_string() == "no_derive";
    if no_derive {
        let state = parse_macro_input!(item as syn::ItemStruct);
        return view::expand_state(state, true).unwrap_or_else(Error::into_compile_error).into();
    }
    let scope = if attr.is_empty() { None } else { Some(parse_macro_input!(attr as syn::Lifetime)) };
    if let Ok(block) = syn::parse::<syn::ItemImpl>(item.clone()) {
        if let Some(lt) = scope {
            return Error::new_spanned(lt, "impl blocks infer their own scope").into_compile_error().into();
        }
        return view::expand_impl(block).unwrap_or_else(Error::into_compile_error).into();
    }
    if let Ok(state) = syn::parse::<syn::ItemStruct>(item.clone()) {
        if let Some(lt) = scope {
            return Error::new_spanned(lt, "structs infer their own scope").into_compile_error().into();
        }
        return view::expand_state(state, false).unwrap_or_else(Error::into_compile_error).into();
    }
    let function = parse_macro_input!(item as syn::ItemFn);
    view::expand(function, scope).unwrap_or_else(Error::into_compile_error).into()
}
