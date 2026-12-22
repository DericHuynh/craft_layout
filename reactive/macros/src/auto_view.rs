use super::automatic::{self, Edit, StaticNode};
use proc_macro2::TokenStream;
use quote::quote;
use syn::{ItemFn, Lifetime, parse_quote};

fn layout(ctor: TokenStream, row: bool, gap: Option<u8>, children: &[StaticNode]) -> TokenStream {
    let gap = match gap {
        Some(n) => quote!(Some(#n)),
        None => quote!(None),
    };
    let children = children.iter().map(|node| match node {
        StaticNode::Text(s) => quote!(::craft_ui::hot::StaticNode::Text(#s.into())),
        StaticNode::Untranslated(s) => quote!(::craft_ui::hot::StaticNode::Untranslated(#s.into())),
        StaticNode::Box { row, gap, children } => layout(
            quote!(::craft_ui::hot::StaticNode::Box),
            *row,
            *gap,
            children,
        ),
    });
    quote!(#ctor{row:#row,gap:#gap,children:[#(#children),*].into()})
}

fn seed(edit: Edit) -> TokenStream {
    match edit {
        Edit::Uppercase(v) => quote!(::craft_ui::hot::Edit::Uppercase(#v)),
        Edit::Predicate(v) => quote!(::craft_ui::hot::Edit::Predicate(#v)),
        Edit::Affine { factor, swap, add } => {
            quote!(::craft_ui::hot::Edit::Affine{factor:#factor,swap:#swap,add:#add})
        }
        Edit::Layout { row, gap, children } => {
            layout(quote!(::craft_ui::hot::Edit::Layout), row, gap, &children)
        }
    }
}

pub(super) fn expand(mut function: ItemFn, scope: Option<Lifetime>) -> syn::Result<TokenStream> {
    let normal = super::view::expand(function.clone(), scope.clone())?;
    let edits = automatic::lower(&mut function);
    if edits.is_empty() {
        return Ok(normal);
    }
    let cx = automatic::context(&function).unwrap().clone();
    let name = function.sig.ident.to_string();
    // file!() can be workspace-relative or remapped. Prefer the compiler's
    // local path resolved against rustc's working directory in those builds.
    let file = proc_macro::Span::call_site()
        .local_file()
        .and_then(|path| std::path::absolute(path).ok())
        .and_then(|path| path.into_os_string().into_string().ok())
        .map_or_else(|| quote!(file!()), |path| quote!(#path));
    let registrations = edits.into_iter().enumerate().map(|(i, edit)| {
        let slot = automatic::handle(i);
        let edit = seed(edit);
        parse_quote! {
            #[allow(unused_variables)]
            let #slot = #cx.__auto(env!("CARGO_MANIFEST_DIR"),#file,#name,#i,||#edit);
        }
    });
    function.block.stmts.splice(..0, registrations);
    let patched = super::view::expand(function, scope)?;
    Ok(quote! {::craft_ui::__craft_auto_view!{{#normal}{#patched}}})
}
