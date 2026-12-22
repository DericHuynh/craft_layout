//! Keep the call and ownership model of a plain Rust function. Only the
//! signature's scope and the values leaving the function change.
use proc_macro2::TokenStream;
use quote::quote;
use syn::visit_mut::{self, VisitMut};
use syn::{Block, Error, Expr, FnArg, GenericArgument, ItemFn, Lifetime, PathArguments, ReturnType, Signature, Stmt, Type, parse_quote};

pub(super) fn expand(mut f: ItemFn, requested: Option<Lifetime>) -> syn::Result<TokenStream> {
    let sig = &mut f.sig;
    if let Some(keyword) = sig.asyncness {
        return Err(Error::new_spanned(keyword, "a component builds its view synchronously; start asynchronous work with cx.task"));
    }
    if !matches!(sig.output, ReturnType::Default) {
        return Err(Error::new_spanned(&sig.output, "#[view] supplies the View return type; omit the return type or the attribute"));
    }
    let scope = scope(sig, requested)?;
    let narrow = bound_models(sig, &scope)?;
    f.block.stmts.splice(..0, narrow);
    Handlers(&scope).visit_block_mut(&mut f.block);
    sig.output = parse_quote!(-> ::craft_ui::rx::View<#scope>);
    Returns.visit_block_mut(&mut f.block);
    convert_tail(&mut f.block);
    Ok(quote!(#f))
}

// A view's Bind<T> can come from the root or from a nested model.
// Generate fresh parameters for its actual root type and its parent's
// scope, and reborrow the handles for exactly the output scope. The
// outlives constraint is checked by Rust even when a branch is dynamic.
fn bound_models(sig: &mut Signature, scope: &Lifetime) -> syn::Result<Vec<Stmt>> {
    let mut narrow = Vec::new();
    for (i, arg) in sig.inputs.iter_mut().enumerate() {
        let FnArg::Typed(arg) = arg else { continue };
        let Type::Path(path) = &*arg.ty else { continue };
        let Some(segment) = path.path.segments.last() else { continue };
        if segment.ident != "Bind" || path.qself.is_some() { continue; }
        // Keep qualified user types such as protocol::Bind<T> untouched.
        let segments = &path.path.segments;
        if segments.len() != 1 && !(segments.len() == 3
            && segments[0].ident == "craft_ui" && segments[1].ident == "rx") { continue; }
        let PathArguments::AngleBracketed(args) = &segment.arguments else { continue };
        let Some(GenericArgument::Type(model)) = args.args.first() else { continue };
        if args.args.len() != 1 { continue; }
        let syn::Pat::Ident(var) = arg.pat.as_ref() else {
            return Err(Error::new_spanned(&arg.pat, "give a bound model a parameter name"));
        };
        let name = &var.ident;
        let lt = Lifetime::new(&format!("'__craft_parent_{i}"), name.span());
        let root = quote::format_ident!("__CraftRoot{i}");
        sig.generics.params.insert(0, parse_quote!(#lt: #scope));
        sig.generics.params.push(parse_quote!(#root: 'static));
        narrow.push(parse_quote! {
            let #name: ::craft_ui::rx::ModelHandle<#scope, #model, #root> = #name.within();
        });
        *arg.ty = parse_quote!(::craft_ui::rx::ModelHandle<#lt, #model, #root>);
    }
    Ok(narrow)
}

// The lifetime inside Ui is the scope. The temporary &mut borrow can be
// much shorter, so Rust's ordinary output lifetime elision won't do here.
fn scope(sig: &mut Signature, requested: Option<Lifetime>) -> syn::Result<Lifetime> {
    let method = sig.receiver().is_some();
    let mut context = None;
    for arg in &mut sig.inputs {
        let FnArg::Typed(arg) = arg else { continue };
        let Type::Reference(reference) = &mut *arg.ty else { continue };
        let Type::Path(path) = &mut *reference.elem else { continue };
        let Some(last) = path.path.segments.last_mut() else { continue };
        if last.ident != "Ui" && last.ident != "Sub" { continue; }
        if context.is_some() {
            return Err(Error::new_spanned(last, "a component takes at most one UI context"));
        }
        context = Some(last);
    }

    if let Some(segment) = &context {
        if let PathArguments::AngleBracketed(args) = &segment.arguments {
            if let Some(GenericArgument::Lifetime(lt)) = args.args.first() {
                if lt.ident != "_" {
                    if requested.as_ref().is_some_and(|r| r != lt) {
                        return Err(Error::new_spanned(lt, "the component scope must match the UI context"));
                    }
                    return Ok(lt.clone());
                }
            }
        }
    }
    let scope = if let Some(lt) = requested {
        lt
    } else if context.is_none() && sig.generics.lifetimes().count() == 1 {
        sig.generics.lifetimes().next().unwrap().lifetime.clone()
    } else if method
        || (context.is_none() && sig.generics.lifetimes().count() > 1) {
        return Err(Error::new_spanned(&sig.ident, "name the view scope with #[view('b)] or a parameter of type &mut Ui<'b>"));
    } else {
        let mut name = String::from("'__craft_ui");
        while sig.generics.lifetimes().any(|p| p.lifetime.ident == &name[1..]) { name.push('_'); }
        let lt = Lifetime::new(&name, sig.ident.span());
        sig.generics.params.insert(0, parse_quote!(#lt));
        lt
    };
    if let Some(segment) = context {
        match &mut segment.arguments {
            PathArguments::None if segment.ident == "Ui" => segment.arguments = PathArguments::AngleBracketed(parse_quote!(<#scope>)),
            PathArguments::AngleBracketed(args) => {
                let Some(GenericArgument::Lifetime(first)) = args.args.first_mut() else {
                    return Err(Error::new_spanned(args, "expected a scope lifetime"));
                };
                *first = scope.clone();
            }
            _ => return Err(Error::new_spanned(segment, "use &mut Ui or &mut Sub<'child, 'parent>")),
        }
    }
    Ok(scope)
}

fn convert_tail(block: &mut Block) {
    if let Some(Stmt::Expr(expr, None)) = block.stmts.last_mut() { convert(expr); }
}

// Convert each arm separately so that the two sides can be different
// builders. Never walk through a callback's own return boundary.
fn convert(expr: &mut Expr) {
    match expr {
        Expr::If(branch) => {
            convert_tail(&mut branch.then_branch);
            if let Some((_, other)) = &mut branch.else_branch { convert(other); }
        }
        Expr::Match(branch) => {
            for arm in &mut branch.arms { convert(&mut arm.body); }
        }
        Expr::Block(b) if b.label.is_none() => convert_tail(&mut b.block),
        Expr::Return(_) | Expr::Break(_) | Expr::Continue(_) => {}
        _ => *expr = parse_quote!(::craft_ui::rx::IntoView::into_view(#expr)),
    }
}

/// A closure kept in a `let` to be shared, `let add = move |cx: &mut Ui| ..`,
/// has no caller to infer its scope from. Rust reads the bare `Ui` as any
/// scope at all, which can't write the cells of this one. The component's is
/// meant, so name it. `Ui<'_>` still says any scope. Closures in a row or a
/// callback are left alone: their scope is not the component's. So is one
/// whose `let` has a type of its own, and a `Ui` or `Ctx` of another path.
struct Handlers<'a>(&'a Lifetime);

impl VisitMut for Handlers<'_> {
    fn visit_item_mut(&mut self, _: &mut syn::Item) {}
    fn visit_local_mut(&mut self, local: &mut syn::Local) {
        let Some(init) = &mut local.init else { return };
        if let Expr::Closure(closure) = &mut *init.expr && !matches!(local.pat, syn::Pat::Type(_)) {
            for input in &mut closure.inputs {
                let syn::Pat::Type(param) = input else { continue };
                let Type::Reference(reference) = &mut *param.ty else { continue };
                let Type::Path(path) = &mut *reference.elem else { continue };
                let segments = &mut path.path.segments;
                let ours = segments.len() == 1 || segments[0].ident == "craft_ui" || segments[0].ident == "rx";
                let Some(last) = segments.last_mut().filter(|_| ours && path.qself.is_none()) else { continue };
                if (last.ident == "Ui" || last.ident == "Ctx") && last.arguments.is_empty() {
                    let scope = self.0;
                    last.arguments = PathArguments::AngleBracketed(parse_quote!(<#scope>));
                }
            }
        }
        visit_mut::visit_local_mut(self, local);
    }
    fn visit_expr_mut(&mut self, expr: &mut Expr) {
        if !matches!(expr, Expr::Closure(_) | Expr::Async(_) | Expr::Const(_)) { visit_mut::visit_expr_mut(self, expr); }
    }
}

struct Returns;
impl VisitMut for Returns {
    fn visit_item_mut(&mut self, _: &mut syn::Item) {}
    fn visit_expr_mut(&mut self, expr: &mut Expr) {
        match expr {
            Expr::Closure(_) | Expr::Async(_) | Expr::Const(_) => {}
            Expr::Return(ret) => if let Some(value) = &mut ret.expr {
                self.visit_expr_mut(value);
                convert(value);
            },
            _ => visit_mut::visit_expr_mut(self, expr),
        }
    }
}
