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
        return Err(Error::new_spanned(&sig.output, "#[component] supplies the View return type; omit the return type or the attribute"));
    }
    let scope = scope(sig, requested)?;
    sig.output = parse_quote!(-> ::craft_ui::rx::View<#scope>);
    Returns.visit_block_mut(&mut f.block);
    convert_tail(&mut f.block);
    Ok(quote!(#f))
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
        return Err(Error::new_spanned(&sig.ident, "name the view scope with #[component('b)] or a parameter of type &mut Ui<'b>"));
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
