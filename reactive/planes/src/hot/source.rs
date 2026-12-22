//! Classify direct edits to synchronous computations. The compiler reports
//! the method name to `#[track_caller]`, whereas the only bytes allowed to
//! change here belong to the body of the compute closure.
//!
//! This is a syntax check, not type resolution or an ABI check. The graph
//! must still match each site against a registered computation. An edit to
//! a helper, a macro invocation surrounding a site, or an effect's delivery
//! callback requires the conservative path. Captures must stay compatible.

use alloc::vec::Vec;
use core::ops::Range;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Expr, ExprMethodCall};

struct Site {
    caller: (usize, usize),
    body: Range<usize>,
}

#[derive(Default)]
struct Sites(Vec<Site>);

impl<'ast> Visit<'ast> for Sites {
    fn visit_expr_method_call(&mut self, call: &'ast ExprMethodCall) {
        let method = &call.method;
        let compute = match call.args.len() {
            1 if method == "derive" => call.args.first(),
            2 if method == "derive_in_place" => call.args.last(),
            2 if method == "effect" => call.args.first(),
            _ => None,
        };
        if let Some(Expr::Closure(closure)) = compute {
            let start = method.span().start();
            // Span columns count Unicode scalar values from zero. Rust's
            // caller locations count them from one. Slice by byte offsets.
            self.0.push(Site {
                caller: (start.line, start.column + 1),
                body: closure.body.span().byte_range(),
            });
        }
        visit::visit_expr_method_call(self, call);
    }
}

fn sites(source: &str) -> Option<Vec<Site>> {
    // parse_file strips shebangs and BOMs, shifting offsets into the source.
    // Use parse_str on the original bytes and decline unsupported headers.
    if source.starts_with('\u{feff}') {
        return None;
    }
    let file = syn::parse_str::<syn::File>(source).ok()?;
    let mut sites = Sites::default();
    sites.visit_file(&file);
    sites.0.sort_unstable_by_key(|site| site.body.start);
    Some(sites.0)
}

fn compare(old: &str, new: &str) -> Option<Vec<(u32, u32)>> {
    let before = sites(old)?;
    let after = sites(new)?;
    if before.len() != after.len() {
        return None;
    }
    let mut dirty = Vec::new();
    let (mut left, mut right) = (0, 0);
    for (a, b) in before.into_iter().zip(after) {
        // Check every position, including unchanged sites after an edit.
        // Checked slicing also rejects overlapping nested registrations.
        if a.caller != b.caller
            || a.body.is_empty()
            || b.body.is_empty()
            || old.get(left..a.body.start)? != new.get(right..b.body.start)?
        {
            return None;
        }
        left = a.body.end;
        right = b.body.end;
        if old.get(a.body)? != new.get(b.body)? {
            dirty.push((a.caller.0.try_into().ok()?, a.caller.1.try_into().ok()?));
        }
    }
    (old.get(left..)? == new.get(right..)?).then_some(dirty)
}

/// Return one-based `(line, column)` pairs in source order, or `None` if
/// any change cannot be attributed to a stable computation site.
pub(super) fn changes(old: &str, new: &str) -> Option<Vec<(u32, u32)>> {
    if old == new {
        return Some(Vec::new());
    }
    // proc_macro2 retains every parsed source in its thread-local span map.
    // Let a short-lived worker own it, leaving any host spans untouched.
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn_scoped(scope, || compare(old, new))
            .ok()?
            .join()
            .ok()?
    })
}

#[cfg(test)]
mod tests {
    use super::changes;
    use alloc::vec;

    #[test]
    fn locates_the_same_site_as_rustc() {
        struct Context;
        impl Context {
            #[track_caller]
            fn derive(self, _: impl Fn() -> i32) -> (u32, u32) {
                let at = core::panic::Location::caller();
                (at.line(), at.column())
            }
        }
        let site = Context.derive(|| 12345);
        let old = include_str!("source.rs");
        let new = old.replacen("12345", "54321", 1);
        assert_eq!(changes(old, &new), Some(vec![site]));
    }

    #[test]
    fn gallery_predicate_and_undo_keep_the_method_site() {
        let old = "fn page() {\n    let done = cx.derive(move |cx| cx[tasks].iter().filter(|task| task.done).count());\n}";
        let new = old.replace("task.done", "!task.done");
        assert_eq!(changes(old, old), Some(vec![]));
        assert_eq!(changes(old, &new), Some(vec![(2, 19)]));
        assert_eq!(changes(&new, old), Some(vec![(2, 19)]));
    }

    #[test]
    fn recognizes_only_changed_computations_in_source_order() {
        let old = "fn app() {
    cx.derive_in_place(0, move |cx, n| { *n = cx[input]; true });
    cx.derive(|cx| cx[other]);
    cx.effect(move |cx| cx[input] + 1, move |_, result| send(result));
}";
        let new = old.replace("*n = ", "*n = 2 * ").replace("+ 1", "+ 2");
        assert_eq!(changes(old, &new), Some(vec![(2, 8), (4, 8)]));
        for mixed in [
            new.replace("(0,", "(1,"),
            new.replace("move |cx, n|", "|cx, n|"),
            new.replace("send(result)", "save(result)"),
            new.replace("fn app()", "fn another()"),
            new + "// outside",
        ] {
            assert_eq!(changes(old, &mixed), None);
        }
    }

    #[test]
    fn preserves_unicode_columns_and_crlf_offsets() {
        let old = "fn app() {\r\n    let é = cx.derive(|_| \"東京\");\r\n}";
        let new = old.replace("東京", "大阪");
        assert_eq!(changes(old, &new), Some(vec![(2, 16)]));
        assert_eq!(changes(old, &new.replace("\r\n", "\n")), None);
    }

    #[test]
    fn declines_shifted_or_overlapping_sites() {
        let old = "fn app() { cx.derive(|_| 1); cx.derive(|_| 2); }";
        assert_eq!(changes(old, &old.replace("1", "3")), Some(vec![(1, 15)]));
        assert_eq!(changes(old, &old.replace("1", "10")), None);
        assert_eq!(changes(old, &old.replace("1", "{\n1\n}")), None);
        let nested = "fn app() { cx.derive(|_| other.derive(|_| 1)); }";
        assert_eq!(changes(nested, &nested.replace("1", "2")), None);
    }

    #[test]
    fn declines_opaque_sites_and_malformed_source() {
        for old in [
            "fn app() { cx.derive(rule1); }",
            "fn app() { button.on_click(move |_| send(1)); }",
            "fn app() { mount!(cx.derive(|_| 1)); }",
            "fn app() { /* cx.derive(|_| 1) */ }",
            "fn app() { cx.derive(|_| 1);",
        ] {
            assert_eq!(changes(old, &old.replace("1", "2")), None);
        }
    }
}
