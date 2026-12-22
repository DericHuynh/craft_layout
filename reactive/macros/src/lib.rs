//! Derives and attributes for craft_planes and craft_ui. Each turns a
//! plain Rust item into what the crate's (hidden, tested) expansion makes
//! of it, so the item stays ordinary Rust: a struct, an enum, with doc
//! comments, derives and go-to-definition as usual.
//!
//! - `#[derive(Model)]` (craft_planes, re-exported by craft_ui) gives each
//!   field of a struct a cell of its own; `#[model]` on a field
//!   whose type is a model too.
//! - `#[view]`
//!   (craft_ui): convert a function or method result into a view.
//! - `#[derive(ViewState)]` (craft_ui): conditional Clone and Copy for state.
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

/// Resolve the model expansion through the direct engine dependency
/// or the UI facade for apps that only depend on craft_ui.
fn reactive_path() -> Tokens {
    if depends_on("craft_planes") { quote!(::craft_planes) } else { quote!(::craft_ui::__reactive) }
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
mod view_state;

/// Implement Clone and Copy conditionally on field types, preserving the
/// struct's own generics and lifetimes. Use ordinary derives for recursive
/// state and manual implementations for types with a destructor.
#[proc_macro_derive(ViewState)]
pub fn view_state(input: TokenStream) -> TokenStream {
    let state = parse_macro_input!(input as DeriveInput);
    view_state::derive_state_traits(state).unwrap_or_else(Error::into_compile_error).into()
}

#[cfg(feature = "auto-reload")]
mod automatic;
#[cfg(feature = "auto-reload")]
mod auto_view;

/// Convert a function or method with an omitted result type to a View.
/// Only the UI context and the result share the inferred scope.
#[proc_macro_attribute]
pub fn view(attr: TokenStream, item: TokenStream) -> TokenStream {
    let scope = if attr.is_empty() { None } else { Some(parse_macro_input!(attr as syn::Lifetime)) };
    let function = parse_macro_input!(item as syn::ItemFn);
    #[cfg(feature = "auto-reload")]
    use auto_view::expand;
    #[cfg(not(feature = "auto-reload"))]
    use view::expand;
    expand(function, scope).unwrap_or_else(Error::into_compile_error).into()
}

mod model_dx;

/// A model's Default impl with optional per-field #[initial(expression)].
/// Other fields use their regular Default implementation.
#[proc_macro_derive(ModelDefault, attributes(initial))]
pub fn model_default(item: TokenStream) -> TokenStream {
    model_dx::default_impl(parse_macro_input!(item as DeriveInput))
        .unwrap_or_else(Error::into_compile_error).into()
}

/// Compile the methods of an inherent impl into tracked read functions on
/// the model's handles as well as ordinary methods on the owned value.
///
/// Group pure `&self` methods returning owned values in the same impl.
/// For example, `self.total()` can multiply `self.copies` by
/// `self.unit_price()`. On a model handle, `quote.total()` returns a
/// rule for `cx.derive` or a view. Each nested call reads in that same
/// context, so only fields reached by the current branch are tracked.
/// Methods may appear in any order. Calls use normal Rust control flow
/// and do not allocate a separate memo for every helper.
///
/// An ordinary method outside this impl, or passing `self` to another
/// function, reads the whole model. Keep tracked expressions outside
/// macros with custom argument syntax.
#[proc_macro_attribute]
pub fn computed(args: TokenStream, item: TokenStream) -> TokenStream {
    model_dx::computed(args.into(), parse_macro_input!(item as syn::ItemImpl))
        .unwrap_or_else(Error::into_compile_error).into()
}

/// Inside this module, mark fields whose types are other Model structs
/// defined in the same module as nested models.
#[proc_macro_attribute]
pub fn models(args: TokenStream, item: TokenStream) -> TokenStream {
    model_dx::models(args.into(), parse_macro_input!(item as syn::ItemMod))
        .unwrap_or_else(Error::into_compile_error).into()
}

mod ui_test;

/// Generate a headless test per device, theme and locale combination.
#[proc_macro_attribute]
pub fn ui_test(attr: TokenStream, item: TokenStream) -> TokenStream {
    ui_test::expand(attr, item, false)
}

/// Run interaction contracts against fresh mounts of a component fixture.
#[proc_macro_attribute]
pub fn component_test(attr: TokenStream, item: TokenStream) -> TokenStream {
    ui_test::expand(attr, item, true)
}

mod action;

/// Attach a localized label, an optional icon and a default keyboard shortcut
/// to each command. Keep the usual Clone, Debug, Hash, PartialEq, Eq derives.
#[proc_macro_derive(Action, attributes(action))]
pub fn derive_action(input: TokenStream) -> TokenStream {
    action::derive(parse_macro_input!(input as DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// Build the source snapshot in the patched binary itself. Each include is
/// a normal rustc dependency, even during incremental compilation.
#[doc(hidden)]
#[proc_macro]
pub fn __craft_source_files(_: TokenStream) -> TokenStream {
    use std::path::Path;

    fn collect(root: &Path, dir: &Path, files: &mut Vec<String>) -> std::io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                collect(root, &path, files)?;
            } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "rs") {
                files.push(path.strip_prefix(root).unwrap().to_string_lossy().into_owned());
            }
        }
        Ok(())
    }

    let mut files = Vec::new();
    let root = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    if let Err(error) = collect(&root, &root.join("src"), &mut files) {
        let reason = format!("cannot read the source directory for hot reload ({error})");
        return quote!(compile_error!(#reason)).into();
    }
    files.sort_unstable();
    quote!(&[#((#files, include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", #files)))),*]).into()
}
