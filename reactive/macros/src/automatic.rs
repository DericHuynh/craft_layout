//! Shared by #[view] and the watcher. Lower only a closed set of expressions.
//! After lowering, *all* residual Rust tokens must match the compiled source.
//! The watcher only publishes the extracted data, never its generated tokens.
use proc_macro2::{Ident, Span};
use quote::format_ident;
use std::prelude::v1::*;
use syn::{Expr, ExprClosure, FnArg, ItemFn, Lit, Pat, Stmt, Type, parse_quote};

#[path = "auto_layout.rs"]
mod auto_layout;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
/// A piece of a view's static layout.
pub enum StaticNode {
    /// Text shown as data.
    Text(String),
    /// Text marked as not translated.
    Untranslated(String),
    /// A row or column.
    Box {
        /// A row, not a column.
        row: bool,
        /// The space between its children.
        gap: Option<u8>,
        /// What it holds.
        children: Vec<StaticNode>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// What a live site's source says now: the part of it an edit may change
/// without a rebuild.
pub enum Edit {
    /// Whether a comparison is negated.
    Predicate(bool),
    /// Whether text is upper case.
    Uppercase(bool),
    /// A multiplication and an addition.
    Affine {
        /// What it multiplies by.
        factor: u64,
        /// Whether the operands change places.
        swap: bool,
        /// Whether it adds.
        add: bool,
    },
    /// A static layout.
    Layout {
        /// A row, not a column.
        row: bool,
        /// The space between its children.
        gap: Option<u8>,
        /// What it holds.
        children: Vec<StaticNode>,
    },
}

pub(super) fn handle(index: usize) -> Ident {
    format_ident!("__craft_live_{}", index, span = Span::mixed_site())
}

fn binding(pat: &Pat) -> Option<&Ident> {
    match pat {
        Pat::Type(t) => binding(&t.pat),
        Pat::Ident(i) if i.subpat.is_none() && i.by_ref.is_none() => Some(&i.ident),
        _ => None,
    }
}

pub(super) fn context(function: &ItemFn) -> Option<&Ident> {
    let FnArg::Typed(arg) = function.sig.inputs.first()? else {
        return None;
    };
    let Type::Reference(r) = &*arg.ty else {
        return None;
    };
    let Type::Path(t) = &*r.elem else { return None };
    if r.mutability.is_none() || t.path.segments.last()?.ident != "Ui" {
        return None;
    }
    binding(&arg.pat)
}

fn index<'a>(expr: &'a Expr, cx: &Ident) -> Option<&'a Ident> {
    let Expr::Index(i) = expr else { return None };
    let (Expr::Path(root), Expr::Path(handle)) = (&*i.expr, &*i.index) else {
        return None;
    };
    if !i.attrs.is_empty()
        || !root.attrs.is_empty()
        || !handle.attrs.is_empty()
        || !root.path.is_ident(cx)
        || root.qself.is_some()
        || handle.qself.is_some()
    {
        return None;
    }
    handle.path.get_ident()
}

fn unary_method<'a>(expr: &'a Expr, name: &str) -> Option<&'a Expr> {
    let Expr::MethodCall(m) = expr else {
        return None;
    };
    (m.method == name && m.args.is_empty() && m.attrs.is_empty() && m.turbofish.is_none())
        .then_some(&m.receiver)
}

fn casing(expr: &mut Expr, cx: &Ident, slot: &Ident) -> Option<Edit> {
    let (trim, upper) = if let Some(trim) = unary_method(expr, "to_uppercase") {
        (trim, true)
    } else {
        let Expr::Call(c) = expr else { return None };
        let Expr::Path(path) = &*c.func else {
            return None;
        };
        let names = &path.path.segments;
        if !c.attrs.is_empty()
            || c.args.len() != 1
            || path.qself.is_some()
            || !path.attrs.is_empty()
            || path.path.leading_colon.is_some()
            || names.len() != 2
            || names[0].ident != "String"
            || names[1].ident != "from"
            || names.iter().any(|s| !s.arguments.is_empty())
        {
            return None;
        }
        (&c.args[0], false)
    };
    index(unary_method(trim, "trim")?, cx)?;
    *expr = parse_quote!(#cx[#slot].string(#trim));
    Some(Edit::Uppercase(upper))
}

// Only lift explicit checked expressions. A bad edit can produce None, but
// it must never turn an otherwise valid computation into a debug overflow.
fn arithmetic(expr: &mut Expr, cx: &Ident, slot: &Ident) -> Option<Edit> {
    let Expr::MethodCall(sum) = expr else {
        return None;
    };
    let add = match sum.method.to_string().as_str() {
        "checked_add" => true,
        "checked_sub" => false,
        _ => return None,
    };
    let Expr::Try(first) = &*sum.receiver else {
        return None;
    };
    let Expr::MethodCall(product) = &*first.expr else {
        return None;
    };
    if product.method != "checked_mul"
        || !first.attrs.is_empty()
        || [product, &*sum]
            .iter()
            .any(|m| m.args.len() != 1 || !m.attrs.is_empty() || m.turbofish.is_some())
    {
        return None;
    }
    let Expr::Lit(lit) = &product.args[0] else {
        return None;
    };
    let Lit::Int(n) = &lit.lit else { return None };
    if n.suffix() != "u64" || !lit.attrs.is_empty() {
        return None;
    }
    let factor = n.base10_parse().ok()?;
    let a = index(&product.receiver, cx)?;
    let b = index(&sum.args[0], cx)?;
    let swap = a > b;
    let (x, y) = if swap { (b, a) } else { (a, b) };
    *expr = parse_quote!(#cx[#slot].calculate(|| #cx[#x], || #cx[#y]));
    Some(Edit::Affine { factor, swap, add })
}

fn filter(expr: &mut Expr, cx: &Ident, slot: &Ident) -> Option<Edit> {
    let Expr::MethodCall(count) = expr else {
        return None;
    };
    if count.method != "count" || !count.args.is_empty() {
        return None;
    }
    let Expr::MethodCall(filter) = &mut *count.receiver else {
        return None;
    };
    if filter.method != "filter" || filter.args.len() != 1 {
        return None;
    }
    index(unary_method(&filter.receiver, "iter")?, cx)?;
    let Expr::Closure(test) = &mut filter.args[0] else {
        return None;
    };
    if test.inputs.len() != 1 {
        return None;
    }
    let item = binding(&test.inputs[0])?;
    if item == cx {
        return None;
    }
    let (field, invert) = match &*test.body {
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Not(_)) && u.attrs.is_empty() => {
            (&*u.expr, true)
        }
        e => (e, false),
    };
    let Expr::Field(f) = field else { return None };
    let Expr::Path(base) = &*f.base else {
        return None;
    };
    if !base.path.is_ident(item) || base.qself.is_some() {
        return None;
    }
    *test.body = parse_quote!(#cx[#slot].test(#field));
    Some(Edit::Predicate(invert))
}

fn closure(f: &mut ExprClosure, edits: &mut Vec<Edit>) {
    if f.capture.is_none() || f.asyncness.is_some() || f.inputs.is_empty() {
        return;
    }
    let Some(cx) = binding(&f.inputs[0]) else {
        return;
    };
    // The ? belongs to the result expression. Moving it out of a local
    // initializer could change the caller's early return.
    if let Some(edit) = arithmetic(&mut f.body, cx, &handle(edits.len())) {
        edits.push(edit);
        return;
    }
    let mut lift = |e: &mut Expr| {
        let slot = handle(edits.len());
        if let Some(edit) = filter(e, cx, &slot).or_else(|| casing(e, cx, &slot)) {
            edits.push(edit);
        }
    };
    match &mut *f.body {
        Expr::Block(block) => {
            for stmt in &mut block.block.stmts {
                match stmt {
                    Stmt::Local(local) => {
                        if let Some(init) = &mut local.init {
                            lift(&mut init.expr)
                        }
                    }
                    Stmt::Expr(expr, None) => lift(expr),
                    _ => {}
                }
            }
        }
        expr => lift(expr),
    }
}

fn context_parameter(f: &ExprClosure) -> bool {
    let Some(Pat::Type(pat)) = f.inputs.first() else {
        return false;
    };
    let Type::Reference(r) = &*pat.ty else {
        return false;
    };
    matches!(&*r.elem,Type::Path(p) if p.path.segments.last().is_some_and(|s|s.ident=="Ctx"))
}

// A local builder is safe to instrument only at its last style operation.
// Accept a single direct .child(name) use or a bare view return. In
// particular, never put a dynamic layout layer ahead of later static styles.
fn consumed_as_child(name: &Ident, rest: &mut [Stmt]) -> bool {
    struct Uses<'a> {
        name: &'a Ident,
        uses: usize,
        direct: bool,
    }
    impl syn::visit_mut::VisitMut for Uses<'_> {
        fn visit_ident_mut(&mut self, id: &mut Ident) {
            if id == self.name {
                self.uses += 1
            }
        }
        fn visit_macro_mut(&mut self, mac: &mut syn::Macro) {
            // Macros can use or rebind the name in opaque ways.
            if mac.tokens.to_string().contains(&self.name.to_string()) {
                self.uses += 2
            }
        }
        fn visit_expr_method_call_mut(&mut self, call: &mut syn::ExprMethodCall) {
            if call.method == "child"
                && call.args.len() == 1
                && matches!(&call.args[0],Expr::Path(p) if p.path.is_ident(self.name))
            {
                self.direct = true;
            }
            syn::visit_mut::visit_expr_method_call_mut(self, call);
        }
    }
    let direct =
        matches!(rest.last(),Some(Stmt::Expr(Expr::Path(p),None)) if p.path.is_ident(name));
    let mut uses = Uses {
        name,
        uses: 0,
        direct,
    };
    for stmt in rest {
        syn::visit_mut::VisitMut::visit_stmt_mut(&mut uses, stmt);
    }
    uses.uses == 1 && uses.direct
}

pub(super) fn lower(function: &mut ItemFn) -> Vec<Edit> {
    let mut edits = Vec::new();
    let Some(cx) = context(function).cloned() else {
        return edits;
    };
    for i in 0..function.block.stmts.len() {
        let (prefix, rest) = function.block.stmts.split_at_mut(i + 1);
        let (expr, local) = match &mut prefix[i] {
            Stmt::Local(local) => {
                let Some(init) = &mut local.init else {
                    continue;
                };
                let Some(name) = binding(&local.pat) else {
                    continue;
                };
                (&mut *init.expr, Some(name))
            }
            Stmt::Expr(e, None) if rest.is_empty() => (e, None),
            _ => continue,
        };
        match expr {
            Expr::Closure(f) if context_parameter(f) => closure(f, &mut edits),
            Expr::MethodCall(call)
                if call.method == "derive"
                    && call.args.len() == 1
                    && matches!(&*call.receiver, Expr::Path(p) if p.path.is_ident(&cx)) =>
            {
                if let Expr::Closure(f) = &mut call.args[0] {
                    closure(f, &mut edits)
                }
            }
            Expr::MethodCall(_) | Expr::Call(_) => {
                if let Some((base, edit)) = auto_layout::split(expr) {
                    if local.is_some_and(|name| !consumed_as_child(name, rest)) {
                        continue;
                    }
                    let slot = handle(edits.len());
                    let guard = auto_layout::guard();
                    *expr =
                        parse_quote!({ #guard ::craft_ui::rx::automatic::layout(#base, #slot) });
                    edits.push(edit);
                }
            }
            _ => {}
        }
    }
    edits
}
