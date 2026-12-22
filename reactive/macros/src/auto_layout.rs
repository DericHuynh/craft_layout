//! The compiler and source watcher must split a builder in exactly the same way.
//! Only literal, append-only subtrees are data. Everything else stays Rust.

#[path = "auto_suffix.rs"]
mod auto_suffix;

use super::{Edit, StaticNode};
use auto_suffix::{Step, split_tail};
use std::prelude::v1::*;
use syn::spanned::Spanned;
use syn::{Expr, ExprCall, ExprMethodCall, Lit, PathArguments};

const MAX_DEPTH: usize = 16;
const MAX_NODES: usize = 256;

struct Layout<'a> {
    row: bool,
    gap: Option<u8>,
    methods: Vec<&'a ExprMethodCall>,
}

fn named(call: &ExprCall, module: &str, name: &str) -> bool {
    let Expr::Path(path) = &*call.func else {
        return false;
    };
    call.attrs.is_empty()
        && path.attrs.is_empty()
        && path.qself.is_none()
        && path.path.leading_colon.is_none()
        && path.path.segments.len() == 2
        && path
            .path
            .segments
            .iter()
            .zip([module, name])
            .all(|(part, name)| part.ident == name && matches!(part.arguments, PathArguments::None))
}

fn layout(mut expr: &Expr) -> Option<Layout<'_>> {
    let mut methods = Vec::new();
    let mut gap = None;
    while let Expr::MethodCall(method) = expr {
        if !method.attrs.is_empty() || method.turbofish.is_some() {
            return None;
        }
        let name = method.method.to_string();
        match (name.as_str(), method.args.len()) {
            ("id" | "child", 1) => methods.push(method),
            (
                "items_start" | "items_end" | "items_center" | "items_stretch" | "items_baseline"
                | "justify_start" | "justify_end" | "justify_center" | "justify_between"
                | "justify_around" | "justify_evenly" | "flex_wrap" | "flex_no_wrap" | "flex_1"
                | "flex_none",
                0,
            ) => methods.push(method),
            (name, 0) if gap.is_none() => {
                let suffix = name.strip_prefix("gap_")?;
                let n = suffix.parse::<u8>().ok()?;
                if n > 12 || n.to_string() != suffix {
                    return None;
                }
                gap = Some(n);
            }
            _ => return None,
        }
        expr = &method.receiver;
    }
    let Expr::Call(call) = expr else { return None };
    let row = named(call, "rx", "row");
    if !call.args.is_empty() || !(row || named(call, "rx", "column") || named(call, "rx", "div")) {
        return None;
    }
    methods.reverse();
    Some(Layout { row, gap, methods })
}

fn label(expr: &Expr) -> Option<StaticNode> {
    let Expr::Call(call) = expr else { return None };
    if !named(call, "rx", "label") || call.args.len() != 1 {
        return None;
    }
    let Expr::Call(text) = &call.args[0] else {
        return None;
    };
    if text.args.len() != 1 {
        return None;
    }
    let Expr::Lit(literal) = &text.args[0] else {
        return None;
    };
    let Lit::Str(value) = &literal.lit else {
        return None;
    };
    if !literal.attrs.is_empty() || !value.suffix().is_empty() {
        return None;
    }
    if named(text, "Text", "untranslated") {
        Some(StaticNode::Untranslated(value.value()))
    } else if named(text, "Text", "data") {
        Some(StaticNode::Text(value.value()))
    } else {
        None
    }
}

// A dynamic child stops extraction. Exceeding the budget instead rejects the
// entire edit, so a deep tree can never become a truncated patch.
fn static_node(expr: &Expr, depth: usize, remaining: &mut usize) -> Result<Option<StaticNode>, ()> {
    if depth > MAX_DEPTH {
        return Err(());
    }
    let node = if let Some(text) = label(expr) {
        text
    } else {
        let Some(Layout { row, gap, methods }) = layout(expr) else {
            return Ok(None);
        };
        let mut children = Vec::new();
        for method in methods {
            if method.method != "child" {
                return Ok(None);
            }
            let Some(child) = static_node(&method.args[0], depth + 1, remaining)? else {
                return Ok(None);
            };
            children.push(child);
        }
        StaticNode::Box { row, gap, children }
    };
    *remaining = remaining.checked_sub(1).ok_or(())?;
    Ok(Some(node))
}

// Rust function items have distinct types even for identical signatures.
// Check the lexical rx module against the constructor module we emit. No
// runtime function pointer comparisons, imports, or reliance on symbol names.
pub(super) fn guard() -> proc_macro2::TokenStream {
    quote::quote! {
        const _: () = {
            const fn same<T: ::core::marker::Copy>(_: T, _: T) {}
            same(::craft_ui::rx::row, rx::row);
            same(::craft_ui::rx::column, rx::column);
            same(::craft_ui::rx::div, rx::div);
            const fn same_label<T: ::core::marker::Copy +
                ::core::ops::Fn(::craft_ui::rx::Text) -> ::craft_ui::rx::Element<'static>
            >(_: T, _: T) {}
            same_label(::craft_ui::rx::label, rx::label);
        };
    }
}

pub(super) fn split(input: &Expr) -> Option<(Expr, Edit)> {
    let Layout { row, gap, methods } = layout(input)?;
    let (methods, children) = split_tail(methods, MAX_NODES, |method| {
        if method.method != "child" {
            return Step::Keep;
        }
        let mut remaining = MAX_NODES;
        match static_node(&method.args[0], 1, &mut remaining) {
            Ok(Some(node)) => Step::Lift(node, MAX_NODES - remaining),
            Ok(None) => Step::Keep,
            Err(()) => Step::Reject,
        }
    })?;

    // div() and column() are aliases. Rebuild just the receiver spine, keeping
    // original argument syntax, spans and evaluation order without repeatedly
    // cloning the growing prefix of the chain.
    let mut base: Expr = syn::parse_quote_spanned!(input.span()=> ::craft_ui::rx::column());
    for method in methods {
        base = Expr::MethodCall(ExprMethodCall {
            attrs: Vec::new(),
            receiver: Box::new(base),
            dot_token: method.dot_token,
            method: method.method.clone(),
            turbofish: None,
            paren_token: method.paren_token,
            args: method.args.clone(),
        });
    }
    Some((base, Edit::Layout { row, gap, children }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use quote::ToTokens;
    use std::vec;
    use syn::parse_quote;

    fn split_source(input: Expr) -> (String, Edit) {
        let (base, edit) = split(&input).expect("supported layout");
        (base.to_token_stream().to_string(), edit)
    }

    #[test]
    fn gallery_rows_keep_dynamic_code_and_order() {
        let (base, edit) = split_source(parse_quote!(
            rx::row()
                .id(Ids::FilterRow)
                .items_center()
                .flex_wrap()
                .gap_2()
                .justify_between()
                .child(filters)
                .child(completion)
        ));
        assert_eq!(
            base,
            quote::quote!(
                ::craft_ui::rx::column()
                    .id(Ids::FilterRow)
                    .items_center()
                    .flex_wrap()
                    .justify_between()
                    .child(filters)
                    .child(completion)
            )
            .to_string()
        );
        assert_eq!(
            edit,
            Edit::Layout {
                row: true,
                gap: Some(2),
                children: vec![]
            }
        );
    }

    #[test]
    fn direction_gap_and_static_tail_share_the_same_base() {
        let (base, _) = split_source(parse_quote!(rx::div().child(dynamic())));
        let (changed, edit) = split_source(parse_quote!(
            rx::row()
                .gap_12()
                .child(dynamic())
                .child(rx::label(Text::untranslated("Hello")))
                .child(
                    rx::column()
                        .gap_0()
                        .child(rx::label(Text::data("日本語")))
                        .child(rx::div())
                )
        ));
        assert_eq!(base, changed);
        assert_eq!(
            edit,
            Edit::Layout {
                row: true,
                gap: Some(12),
                children: vec![
                    StaticNode::Untranslated("Hello".into()),
                    StaticNode::Box {
                        row: false,
                        gap: Some(0),
                        children: vec![
                            StaticNode::Text("日本語".into()),
                            StaticNode::Box {
                                row: false,
                                gap: None,
                                children: vec![]
                            },
                        ]
                    },
                ]
            }
        );
    }

    #[test]
    fn only_a_contiguous_static_suffix_can_move() {
        let (base, edit) = split_source(parse_quote!(
            rx::row()
                .child(rx::label(Text::data("first")))
                .child(rx::column().child(rx::text(move |cx| count.get(cx))))
                .child(rx::label(Text::data("last")))
        ));
        assert_eq!(
            base,
            quote::quote!(
                ::craft_ui::rx::column()
                    .child(rx::label(Text::data("first")))
                    .child(rx::column().child(rx::text(move |cx| count.get(cx))))
            )
            .to_string()
        );
        assert_eq!(
            edit,
            Edit::Layout {
                row: true,
                gap: None,
                children: vec![StaticNode::Text("last".into())]
            }
        );
    }

    #[test]
    fn reject_impostors_conflicts_and_malformed_methods() {
        for source in [
            "row()",
            "div()",
            "column()",
            "other::row()",
            "::rx::row()",
            "rx::other::column()",
            "rx::div::<T>()",
            "rx::row(extra())",
            "#[allow(unused)] rx::row()",
            "#[cfg(test)] rx::column().gap_1()",
            "rx::row().gap_2().gap_2()",
            "rx::column().gap_01()",
            "rx::row().gap_13()",
            "rx::row().gap_2(x)",
            "rx::row().gap_2::<T>()",
            "rx::row().gap_x_1()",
            "rx::row().flex_col()",
            "rx::row().flex_row()",
            "rx::row().style(f)",
            "rx::row().child(a,b)",
            "rx::row().items_center(false)",
            "rx::row().into()",
        ] {
            let expr = syn::parse_str(source).unwrap();
            assert!(split(&expr).is_none(), "{source}");
        }
    }

    #[test]
    fn never_erase_attributes_opaque_children_or_nonliteral_text() {
        for source in [
            "label(Text::data(\"x\"))",
            "other::label(Text::data(\"x\"))",
            "rx::label(other::Text::data(\"x\"))",
            "rx::label(Text::data(value()))",
            "rx::label(Text::data(\"x\"suffix))",
            "rx::label(Text::data(b\"x\"))",
            "rx::label(Text::data(\"x\", y()))",
            "rx::label(Text::data(#[cfg(test)] \"x\"))",
            "rx::label(#[cfg(test)] Text::data(\"x\"))",
            "#[cfg(test)] rx::label(Text::data(\"x\"))",
            "rx::div().id(id())",
            "rx::row().child(rx::label(Text::data(\"x\"))).items_center()",
        ] {
            let child: Expr = syn::parse_str(source).unwrap();
            let (base, edit) = split_source(parse_quote!(rx::column().child(#child)));
            assert_eq!(
                base,
                quote::quote!(::craft_ui::rx::column().child(#child)).to_string()
            );
            assert_eq!(
                edit,
                Edit::Layout {
                    row: false,
                    gap: None,
                    children: vec![]
                }
            );
        }
    }

    #[test]
    fn oversized_edits_are_rejected_as_a_whole() {
        let mut deep: Expr = parse_quote!(rx::div());
        for _ in 0..MAX_DEPTH {
            deep = parse_quote!(rx::div().child(#deep));
        }
        assert!(split(&deep).is_some());
        assert!(split(&parse_quote!(rx::div().child(#deep))).is_none());
        let mut wide: Expr = parse_quote!(rx::row());
        for _ in 0..=MAX_NODES {
            let mut method: ExprMethodCall = parse_quote!(rx::row().child(rx::column()));
            method.receiver = Box::new(wide);
            wide = Expr::MethodCall(method);
        }
        assert!(split(&wide).is_none());
    }
}
