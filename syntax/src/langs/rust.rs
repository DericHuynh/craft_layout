//! Rust (edition 2024), enough to highlight real code: items, types,
//! patterns, expressions with Rust's precedence, let chains, closures,
//! attributes, and macros as token trees. Node kinds follow
//! tree-sitter-rust's where the two grammars agree.
//!
//! Where the grammars differ:
//! - Primitive types are `type_identifier`s (the highlight query names them
//!   by text), so `u32::MAX` parses as a path like any other.
//! - Strings, characters and lifetimes are single tokens.
//! - Conditions (`if`, `while`, `match`, `for … in`) use a copy of the
//!   expression rules without struct literals, as Rust reads them. The
//!   copies show the same kind names (`binary_expression` and so on), so
//!   queries cannot tell them apart; nothing forks on `if x {`.
//! - A struct literal's or struct pattern's name is the expression path
//!   (`identifier`, `scoped_identifier`), which keeps the LALR states of
//!   expression paths apart from those of type paths.
//! - The contextual keywords `union`, `default`, `auto`, `raw` and `safe`
//!   are keywords where the next word makes them one (`union U`,
//!   `default fn`, `auto trait`, `&raw const`, `safe fn`), as rustc reads
//!   them, and identifiers elsewhere: their scanners look ahead. Of
//!   specialization's `default`, only `default fn` is covered.

use crate::grammar::*;
use crate::scan;
use crate::{choice, seq, Language};
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use alloc::format;

// Precedences, as tree-sitter-rust's.
const CALL: i32 = 15;
const FIELD: i32 = 14;
const TRY: i32 = 13;
const UNARY: i32 = 12;
const CAST: i32 = 11;
const MULTIPLY: i32 = 10;
const ADD: i32 = 9;
const SHIFT: i32 = 8;
const BIT_AND: i32 = 7;
const BIT_XOR: i32 = 6;
const BIT_OR: i32 = 5;
const COMPARE: i32 = 4;
const AND: i32 = 3;
const OR: i32 = 2;
const RANGE: i32 = 1;
const ASSIGN: i32 = 0;
const CLOSURE: i32 = -1;
/// A block-like expression at statement start ends the statement.
const ENDS_STATEMENT: i32 = 20;

/// A comma list with an optional trailing comma.
fn list(rule: impl Into<Rule>) -> Rule { opt(seq![sep1(rule, ","), opt(",")]) }

/// A rule with outer attributes before it.
fn attributed(rule: impl Into<Rule>) -> Rule { seq![repeat(s("attribute_item")), rule.into()] }

fn type_id() -> Rule { alias(s("identifier"), "type_identifier") }
fn field_id() -> Rule { alias(s("identifier"), "field_identifier") }
fn label() -> Rule { alias(s("lifetime"), "label") }

/// The grammar.
pub fn grammar() -> Grammar {
    let mut g = Grammar::new("rust");
    g.rule("source_file", repeat(s("_declaration_statement")));
    items(&mut g);
    types(&mut g);
    patterns(&mut g);
    statements(&mut g);
    expressions(&mut g, false);
    expressions(&mut g, true);
    macros(&mut g);
    g.tokens(SCANNERS)
        .anonymous(&["union", "default", "auto", "raw", "safe"])
        .extras(&["line_comment", "block_comment"])
        .whitespace(|b| b.is_ascii_whitespace())
        .split(">>", ">", ">")
        .split(">>=", ">", ">=")
        .split(">=", ">", "=")
        .split("<<", "<", "<")
        .split("&&", "&", "&")
        .split("||", "|", "|")
        .skeleton(&["{", "(", "["], &["}", ")", "]"], 0, &["}", ";"]);
    token_tree_tokens(&mut g);
    g
}

fn items(g: &mut Grammar) {
    let vis = || opt(s("visibility_modifier"));
    let tparams = || opt(field("type_parameters", s("type_parameters")));
    let where_ = || opt(s("where_clause"));
    g.rule("_declaration_statement", choice![
        s("const_item"), s("macro_invocation"), s("macro_definition"), s("empty_statement"),
        s("attribute_item"), s("inner_attribute_item"), s("mod_item"), s("foreign_mod_item"),
        s("struct_item"), s("enum_item"), s("type_item"), s("function_item"),
        s("function_signature_item"), s("impl_item"), s("trait_item"), s("associated_type"),
        s("let_declaration"), s("use_declaration"), s("extern_crate_declaration"), s("static_item"),
        s("union_item")
    ])
    .rule("empty_statement", ";")
    .rule("attribute_item", seq!["#", "[", s("attribute"), "]"])
    .rule("inner_attribute_item", seq!["#", "!", "[", s("attribute"), "]"])
    .rule("attribute", choice![
        seq![s("_path"), opt(choice![seq!["=", field("value", s("_expression"))], field("arguments", s("token_tree"))])],
        seq!["unsafe", field("arguments", s("token_tree"))]
    ])
    // `pub(crate)`: `pub` is a token of its own kind where `(` and then
    // `crate`, `self`, `super` or `in` follow (both kinds shown as
    // `pub`), so a tuple struct's field can start with a tuple type
    // (`pub (A, B)`) without a fork.
    .rule("visibility_modifier", choice![pub_kw("_pub"), seq![pub_kw("_pub_scoped"), s("_visibility_scope")]])
    .rule("field_visibility", choice![pub_kw("_pub"), seq![pub_kw("_pub_scoped"), s("_visibility_scope")]])
    .rule("_visibility_scope", seq!["(", choice![s("self"), s("super"), s("crate"), seq!["in", s("_path")]], ")"])
    .rule("mod_item", seq![vis(), "mod", field("name", s("identifier")), choice![";", field("body", s("declaration_list"))]])
    .rule("foreign_mod_item", seq![vis(), opt("unsafe"), s("extern_modifier"), choice![";", field("body", s("declaration_list"))]])
    .rule("declaration_list", seq!["{", repeat(s("_declaration_statement")), "}"])
    .rule("struct_item", seq![
        vis(), "struct", field("name", type_id()), tparams(),
        choice![
            seq![where_(), field("body", s("field_declaration_list"))],
            seq![field("body", s("ordered_field_declaration_list")), where_(), ";"],
            ";"
        ]
    ])
    .rule("field_declaration_list", seq!["{", list(attributed(s("field_declaration"))), "}"])
    .rule("field_declaration", seq![vis(), field("name", field_id()), ":", field("type", s("_type"))])
    .rule("ordered_field_declaration_list", seq!["(", list(attributed(seq![
        opt(alias(s("field_visibility"), "visibility_modifier")), field("type", s("_type"))
    ])), ")"])
    .rule("union_item", seq![vis(), s("union"), field("name", type_id()), tparams(), where_(), field("body", s("field_declaration_list"))])
    .rule("enum_item", seq![vis(), "enum", field("name", type_id()), tparams(), where_(), field("body", s("enum_variant_list"))])
    .rule("enum_variant_list", seq!["{", list(attributed(s("enum_variant"))), "}"])
    .rule("enum_variant", seq![
        vis(), field("name", s("identifier")),
        opt(field("body", choice![s("field_declaration_list"), s("ordered_field_declaration_list")])),
        opt(seq!["=", field("value", s("_expression"))])
    ])
    .rule("type_item", seq![vis(), "type", field("name", type_id()), tparams(), where_(), "=", field("type", s("_type")), where_(), ";"])
    .rule("associated_type", seq![
        "type", field("name", type_id()), tparams(), opt(field("bounds", s("trait_bounds"))), where_(), ";"
    ])
    .rule("const_item", seq![
        vis(), "const", field("name", choice![s("identifier"), "_"]), ":", field("type", s("_type")),
        opt(seq!["=", field("value", s("_expression"))]), ";"
    ])
    .rule("static_item", seq![
        vis(), opt(s("safe")), "static", opt("ref"), opt(s("mutable_specifier")), field("name", s("identifier")), ":", field("type", s("_type")),
        opt(seq!["=", field("value", s("_expression"))]), ";"
    ])
    .rule("function_item", seq![
        vis(), opt(s("function_modifiers")), "fn", field("name", s("identifier")), tparams(),
        field("parameters", s("parameters")), opt(seq!["->", field("return_type", s("_type"))]), where_(),
        field("body", s("block"))
    ])
    .rule("function_signature_item", seq![
        vis(), opt(s("function_modifiers")), "fn", field("name", s("identifier")), tparams(),
        field("parameters", s("parameters")), opt(seq!["->", field("return_type", s("_type"))]), where_(), ";"
    ])
    .rule("function_modifiers", repeat1(choice!["async", s("default"), "const", "unsafe", s("safe"), s("extern_modifier")]))
    .rule("extern_modifier", seq!["extern", opt(s("string_literal"))])
    .rule("parameters", seq!["(", list(attributed(choice![s("self_parameter"), s("parameter"), s("variadic_parameter"), "_"])), ")"])
    .rule("self_parameter", seq![opt("&"), opt(s("lifetime")), opt(s("mutable_specifier")), s("self")])
    .rule("parameter", seq![field("pattern", s("_simple_pattern")), ":", field("type", s("_type"))])
    .rule("variadic_parameter", "...")
    .rule("impl_item", seq![
        opt("unsafe"), "impl", tparams(),
        opt(seq![opt("!"), field("trait", s("_type")), "for"]),
        field("type", s("_type")), where_(),
        choice![field("body", s("declaration_list")), ";"]
    ])
    .rule("trait_item", seq![
        vis(), opt("unsafe"), opt(s("auto")), "trait", field("name", type_id()), tparams(),
        opt(field("bounds", s("trait_bounds"))), where_(), field("body", s("declaration_list"))
    ])
    .rule("use_declaration", seq![vis(), "use", field("argument", s("_use_clause")), ";"])
    .rule("_use_clause", choice![s("_path"), s("use_as_clause"), s("use_list"), s("scoped_use_list"), s("use_wildcard")])
    .rule("use_as_clause", seq![field("path", s("_path")), "as", field("alias", choice![s("identifier"), "_"])])
    .rule("use_list", seq!["{", list(s("_use_clause")), "}"])
    .rule("scoped_use_list", seq![field("path", opt(s("_path"))), "::", field("list", s("use_list"))])
    .rule("use_wildcard", seq![opt(seq![opt(s("_path")), "::"]), "*"])
    .rule("extern_crate_declaration", seq![
        vis(), "extern", s("crate"), field("name", choice![s("identifier"), s("self")]), opt(seq!["as", field("alias", s("identifier"))]), ";"
    ])
    .rule("type_parameters", seq!["<", list(attributed(choice![
        s("lifetime_parameter"), s("type_parameter"), s("const_parameter")
    ])), ">"])
    .rule("lifetime_parameter", seq![field("name", s("lifetime")), opt(field("bounds", s("trait_bounds")))])
    // Over `_type` when `impl<T>` could start a qualified path.
    .rule("type_parameter", prec(1, seq![
        field("name", type_id()), opt(field("bounds", s("trait_bounds"))), opt(seq!["=", field("default_type", s("_type"))])
    ]))
    .rule("const_parameter", seq![
        "const", field("name", s("identifier")), ":", field("type", s("_type")),
        opt(seq!["=", field("value", choice![s("block"), s("_literal"), s("identifier")])])
    ])
    .rule("where_clause", seq!["where", list(s("where_predicate"))])
    .rule("where_predicate", seq![
        field("left", choice![s("lifetime"), s("_type")]),
        field("bounds", s("trait_bounds"))
    ])
    .rule("trait_bounds", seq![":", sep1(s("_bound"), "+")])
    .rule("_bound", choice![
        s("_type"), s("lifetime"), s("removed_trait_bound"), s("use_bounds")
    ])
    .rule("higher_ranked_trait_bound", seq!["for", field("type_parameters", s("type_parameters")), field("type", s("_type"))])
    .rule("removed_trait_bound", seq!["?", s("_type")])
    .rule("use_bounds", seq!["use", "<", list(choice![s("lifetime"), type_id()]), ">"]);
}

fn types(g: &mut Grammar) {
    g.rule("_type", choice![
        s("abstract_type"), s("reference_type"), s("pointer_type"), s("generic_type"),
        s("scoped_type_identifier"), s("tuple_type"), s("unit_type"), s("array_type"),
        s("function_type"), type_id(), s("macro_invocation"), s("never_type"), s("dynamic_type"),
        s("bounded_type"), s("higher_ranked_trait_bound"), "Self", "_"
    ])
    .rule("abstract_type", prec_right(0, seq!["impl", sep1(s("_bound"), "+")]))
    .rule("dynamic_type", prec_right(0, seq!["dyn", sep1(s("_bound"), "+")]))
    .rule("bounded_type", prec_left(-1, seq![s("lifetime"), "+", s("_type")]))
    .rule("reference_type", seq!["&", opt(s("lifetime")), opt(s("mutable_specifier")), field("type", s("_type"))])
    .rule("pointer_type", seq!["*", choice!["const", s("mutable_specifier")], field("type", s("_type"))])
    .rule("generic_type", prec(1, seq![
        field("type", choice![type_id(), s("scoped_type_identifier")]),
        field("type_arguments", s("type_arguments"))
    ]))
    .rule("scoped_type_identifier", seq![
        field("path", opt(choice![s("_path"), s("bracketed_type"), s("generic_type_with_turbofish")])),
        "::", field("name", type_id())
    ])
    .rule("bracketed_type", seq!["<", choice![s("_type"), s("qualified_type")], ">"])
    .rule("qualified_type", seq![field("type", s("_type")), "as", field("alias", s("_type"))])
    // Over ending a type at `<`, as Rust reads `x as T < y`.
    .rule("type_arguments", prec(1, seq!["<", s("_type_argument_list"), ">"]))
    .rule("_type_argument_list", list(choice![s("_type"), s("type_binding"), s("lifetime"), s("_literal"), s("block")]))
    // `::<` is one token, so a path's `::` needs no second token of
    // lookahead to tell a turbofish from a path segment.
    .rule_as("turbofish_arguments", "type_arguments", seq!["::<", s("_type_argument_list"), ">"])
    .rule("type_binding", seq![
        field("name", type_id()), opt(field("type_arguments", s("type_arguments"))),
        choice![seq!["=", field("type", s("_type"))], field("bounds", s("trait_bounds"))]
    ])
    .rule("tuple_type", seq!["(", sep1(s("_type"), ","), opt(","), ")"])
    .rule("unit_type", seq!["(", ")"])
    .rule("array_type", seq!["[", field("element", s("_type")), opt(seq![";", field("length", s("_expression"))]), "]"])
    .rule("never_type", "!")
    // Over ending a type at `(`: `Fn(A)`.
    .rule("function_type", prec_right(1, seq![
        choice![
            field("trait", choice![type_id(), s("scoped_type_identifier")]),
            seq![opt(s("function_modifiers")), "fn"]
        ],
        field("parameters", s("type_parameter_list")),
        opt(seq!["->", field("return_type", s("_type"))])
    ]))
    .rule_as("type_parameter_list", "parameters", prec(1, seq!["(", list(attributed(choice![
        s("_type"), seq![field("pattern", choice![s("identifier"), "_"]), ":", field("type", s("_type"))]
    ])), ")"]))
    .rule("mutable_specifier", "mut");
}

fn patterns(g: &mut Grammar) {
    g.rule("_pattern", choice![s("_simple_pattern"), s("or_pattern")])
        .rule("or_pattern", prec_left(-2, seq![s("_pattern"), "|", s("_pattern")]))
        .rule("_simple_pattern", choice![
            s("_literal_pattern"), s("identifier"), s("scoped_identifier"), s("tuple_pattern"),
            s("tuple_struct_pattern"), s("struct_pattern"), s("ref_pattern"), s("slice_pattern"),
            s("captured_pattern"), s("reference_pattern"), s("remaining_field_pattern"), s("mut_pattern"),
            s("range_pattern"), s("const_block"), s("macro_invocation"), "_", s("self")
        ])
        .rule("_literal_pattern", choice![
            s("string_literal"), s("raw_string_literal"), s("char_literal"), s("boolean_literal"),
            s("integer_literal"), s("float_literal"), s("negative_literal")
        ])
        .rule("negative_literal", seq!["-", choice![s("integer_literal"), s("float_literal")]])
        .rule("tuple_pattern", seq!["(", list(s("_pattern")), ")"])
        .rule("slice_pattern", seq!["[", list(s("_pattern")), "]"])
        .rule("tuple_struct_pattern", seq![
            field("type", choice![s("identifier"), s("scoped_identifier"), s("generic_type_with_turbofish")]),
            "(", list(s("_pattern")), ")"
        ])
        .rule("struct_pattern", seq![
            field("type", choice![s("identifier"), s("scoped_identifier"), "Self"]),
            "{", list(choice![s("field_pattern"), s("remaining_field_pattern")]), "}"
        ])
        .rule("field_pattern", seq![
            opt("ref"), opt(s("mutable_specifier")),
            choice![
                field("name", alias(s("identifier"), "shorthand_field_identifier")),
                seq![field("name", choice![field_id(), s("integer_literal")]), ":", field("pattern", s("_pattern"))]
            ]
        ])
        .rule("remaining_field_pattern", "..")
        .rule("ref_pattern", seq!["ref", s("_simple_pattern")])
        .rule("mut_pattern", prec(-1, seq![s("mutable_specifier"), s("_simple_pattern")]))
        .rule("captured_pattern", seq![s("identifier"), "@", s("_simple_pattern")])
        .rule("reference_pattern", seq!["&", opt(s("mutable_specifier")), s("_simple_pattern")])
        .rule("range_pattern", choice![
            seq![field("left", s("_range_bound")), choice!["...", "..=", ".."], field("right", s("_range_bound"))],
            seq![field("left", s("_range_bound")), ".."],
            seq![choice!["..=", ".."], field("right", s("_range_bound"))]
        ])
        .rule("_range_bound", choice![s("_literal_pattern"), s("identifier"), s("scoped_identifier")]);
}

fn statements(g: &mut Grammar) {
    g.rule("_statement", choice![s("expression_statement"), s("_declaration_in_block")])
        // As `_declaration_statement`, but macros are expressions here.
        .rule("_declaration_in_block", choice![
            s("const_item"), s("macro_definition"), s("empty_statement"), s("attribute_item"),
            s("inner_attribute_item"), s("mod_item"), s("foreign_mod_item"), s("struct_item"),
            s("enum_item"), s("type_item"), s("function_item"), s("impl_item"), s("trait_item"),
            s("let_declaration"), s("use_declaration"), s("extern_crate_declaration"), s("static_item")
        ])
        .rule("expression_statement", choice![seq![s("_expression"), ";"], s("_expression_ending_with_block")])
        .rule("_expression_ending_with_block", prec(ENDS_STATEMENT, choice![
            s("unsafe_block"), s("async_block"), s("const_block"), s("block"), s("if_expression"),
            s("match_expression"), s("while_expression"), s("loop_expression"), s("for_expression"),
            s("macro_invocation")
        ]))
        .rule("let_declaration", seq![
            "let", field("pattern", s("_pattern")), opt(seq![":", field("type", s("_type"))]),
            opt(seq!["=", field("value", s("_expression"))]),
            opt(seq!["else", field("alternative", s("block"))]), ";"
        ])
        .rule("block", seq!["{", repeat(s("_statement")), opt(s("_expression")), "}"]);
}

/// The expression rules; with `ns`, the copy that reads no struct literal
/// at its top level (conditions and `match`/`for` heads).
fn expressions(g: &mut Grammar, ns: bool) {
    let n = |base: &str| -> String { if ns { format!("{base}_ns") } else { base.to_string() } };
    let e = || s(&n("_expression"));
    let rule = |g: &mut Grammar, base: &str, r: Rule| {
        if ns { g.rule_as(&n(base), base, r); } else { g.rule(base, r); }
    };
    let mut forms = alloc::vec![
        s(&n("unary_expression")), s(&n("reference_expression")), s(&n("try_expression")),
        s(&n("binary_expression")), s(&n("assignment_expression")), s(&n("compound_assignment_expr")),
        s(&n("type_cast_expression")), s(&n("call_expression")), s(&n("range_expression")),
        s(&n("index_expression")), s(&n("field_expression")), s(&n("await_expression")),
        s(&n("generic_function")), s("continue_expression"),
        s("_literal"), s("identifier"), s("scoped_identifier"), s("self"), "Self".into(),
        s("unit_expression"), s("array_expression"), s("tuple_expression"), s("parenthesized_expression"),
        s("macro_invocation"), s("unsafe_block"), s("async_block"), s("const_block"), s("block"),
        s("if_expression"), s("match_expression"), s("while_expression"), s("loop_expression"),
        s("for_expression"),
    ];
    if !ns {
        // A condition's `return x {` would read `x {` as a struct.
        forms.push(s("return_expression"));
        forms.push(s("break_expression"));
        forms.push(s("struct_expression"));
        forms.push(s("closure_expression"));
    }
    g.rule(&n("_expression"), Rule::Choice(forms));
    rule(g, "unary_expression", prec(UNARY, seq![choice!["-", "*", "!"], e()]));
    rule(g, "reference_expression", prec(UNARY, seq![
        "&", choice![seq![s("raw"), choice!["const", s("mutable_specifier")]], opt(s("mutable_specifier"))], field("value", e())
    ]));
    rule(g, "try_expression", prec(TRY, seq![e(), "?"]));
    let binary = |op: &str, p: i32| prec_left(p, seq![field("left", e()), field("operator", Rule::Lit(op.to_string())), field("right", e())]);
    let mut ops = Vec::new();
    for (p, list) in [
        (AND, &["&&"][..]), (OR, &["||"]), (BIT_AND, &["&"]), (BIT_OR, &["|"]), (BIT_XOR, &["^"]),
        (COMPARE, &["==", "!=", "<", "<=", ">", ">="]), (SHIFT, &["<<", ">>"]),
        (ADD, &["+", "-"]), (MULTIPLY, &["*", "/", "%"]),
    ] {
        for op in list { ops.push(binary(op, p)); }
    }
    rule(g, "binary_expression", Rule::Choice(ops));
    rule(g, "assignment_expression", prec_right(ASSIGN, seq![field("left", e()), "=", field("right", e())]));
    rule(g, "compound_assignment_expr", prec_right(ASSIGN, seq![
        field("left", e()),
        field("operator", choice!["+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>="]),
        field("right", e())
    ]));
    rule(g, "type_cast_expression", prec_left(CAST, seq![field("value", e()), "as", field("type", s("_type"))]));
    rule(g, "call_expression", prec(CALL, seq![field("function", e()), field("arguments", s("arguments"))]));
    rule(g, "range_expression", prec_left(RANGE, choice![
        seq![e(), choice!["..", "...", "..="], e()],
        seq![e(), ".."],
        seq![choice!["..", "..="], e()],
        ".."
    ]));
    rule(g, "index_expression", prec(CALL, seq![e(), "[", s("_expression"), "]"]));
    rule(g, "field_expression", prec(FIELD, seq![
        field("value", e()), ".",
        field("field", choice![field_id(), s("integer_literal"), s("float_literal")])
    ]));
    rule(g, "await_expression", prec(FIELD, seq![e(), ".", "await"]));
    rule(g, "generic_function", prec(1, seq![
        field("function", choice![s("identifier"), s("scoped_identifier"), s(&n("field_expression"))]),
        field("type_arguments", s("turbofish_arguments"))
    ]));
    if ns { return; }

    g.rule("_literal", choice![
        s("string_literal"), s("raw_string_literal"), s("char_literal"), s("boolean_literal"),
        s("integer_literal"), s("float_literal")
    ])
    .rule("boolean_literal", choice!["true", "false"])
    .rule("self", "self")
    .rule("super", "super")
    .rule("crate", "crate")
    .rule("_path", choice![s("self"), "Self", s("super"), s("crate"), s("identifier"), s("scoped_identifier")])
    .rule("scoped_identifier", seq![
        field("path", opt(choice![s("_path"), s("bracketed_type"), s("generic_type_with_turbofish")])),
        "::", field("name", choice![s("identifier"), s("super")])
    ])
    .rule("generic_type_with_turbofish", seq![
        field("type", choice![type_id(), s("scoped_identifier")]), field("type_arguments", s("turbofish_arguments"))
    ])
    .rule("arguments", seq!["(", list(attributed(s("_expression"))), ")"])
    .rule("return_expression", choice![prec_left(0, seq!["return", s("_expression")]), prec(CLOSURE - 1, "return")])
    .rule("break_expression", prec_left(0, seq!["break", opt(label()), opt(s("_expression"))]))
    .rule("continue_expression", prec_left(0, seq!["continue", opt(label())]))
    .rule("unit_expression", seq!["(", ")"])
    .rule("parenthesized_expression", seq!["(", s("_expression"), ")"])
    .rule("tuple_expression", seq!["(", s("_expression"), ",", list(s("_expression")), ")"])
    .rule("array_expression", seq!["[", choice![
        seq![s("_expression"), ";", field("length", s("_expression"))],
        list(attributed(s("_expression")))
    ], "]"])
    .rule("struct_expression", seq![
        field("name", choice![type_id(), s("scoped_identifier"), s("generic_type_with_turbofish"), "Self"]),
        field("body", s("field_initializer_list"))
    ])
    .rule("field_initializer_list", seq!["{", list(choice![
        s("shorthand_field_initializer"), s("field_initializer"), s("base_field_initializer")
    ]), "}"])
    .rule("shorthand_field_initializer", attributed(s("identifier")))
    .rule("field_initializer", attributed(seq![
        field("field", choice![field_id(), s("integer_literal")]), ":", field("value", s("_expression"))
    ]))
    .rule("base_field_initializer", seq!["..", s("_expression")])
    .rule("closure_expression", prec(CLOSURE, seq![
        opt("static"), opt("async"), opt("move"),
        field("parameters", choice![s("closure_parameters"), alias("||", "closure_parameters")]),
        choice![
            seq!["->", field("return_type", s("_type")), field("body", s("block"))],
            field("body", s("_expression"))
        ]
    ]))
    .rule("closure_parameters", seq!["|", list(attributed(choice![
        s("_simple_pattern"), seq![field("pattern", s("_simple_pattern")), ":", field("type", s("_type"))]
    ])), "|"])
    .rule("unsafe_block", seq!["unsafe", s("block")])
    .rule("async_block", seq!["async", opt("move"), s("block")])
    .rule("const_block", seq!["const", field("body", s("block"))])
    // Right-associative: an `else` belongs to the `if`, not to a
    // `let … else` around it.
    .rule("if_expression", prec_right(0, seq![
        "if", field("condition", s("_condition")), field("consequence", s("block")),
        opt(field("alternative", s("else_clause")))
    ]))
    .rule("else_clause", seq!["else", choice![s("block"), s("if_expression")]])
    .rule("_condition", choice![s("_expression_ns"), s("let_condition"), s("let_chain")])
    .rule("let_condition", prec_left(AND, seq!["let", field("pattern", s("_pattern")), "=", field("value", s("_expression_ns"))]))
    .rule("let_chain", prec_left(AND, choice![
        seq![s("let_condition"), "&&", s("let_condition")],
        seq![s("let_condition"), "&&", s("_expression_ns")],
        seq![s("let_chain"), "&&", s("let_condition")],
        seq![s("let_chain"), "&&", s("_expression_ns")],
        seq![s("_expression_ns"), "&&", s("let_condition")]
    ]))
    .rule("match_expression", seq!["match", field("value", s("_expression_ns")), field("body", s("match_block"))])
    .rule("match_block", seq!["{", repeat(s("match_arm")), opt(alias(s("last_match_arm"), "match_arm")), "}"])
    .rule("match_arm", attributed(seq![
        field("pattern", s("match_pattern")), "=>",
        choice![seq![field("value", s("_expression")), ","], field("value", s("_expression_ending_with_block"))]
    ]))
    .rule("last_match_arm", attributed(seq![field("pattern", s("match_pattern")), "=>", field("value", s("_expression"))]))
    .rule("match_pattern", seq![opt("|"), s("_pattern"), opt(seq!["if", field("condition", s("_condition"))])])
    .rule("while_expression", seq![
        opt(seq![label(), ":"]), "while", field("condition", s("_condition")), field("body", s("block"))
    ])
    .rule("loop_expression", seq![opt(seq![label(), ":"]), "loop", field("body", s("block"))])
    .rule("for_expression", seq![
        opt(seq![label(), ":"]), "for", field("pattern", s("_pattern")), "in", field("value", s("_expression_ns")),
        field("body", s("block"))
    ]);
}

fn macros(g: &mut Grammar) {
    g.rule("macro_invocation", seq![
        field("macro", choice![s("identifier"), s("scoped_identifier")]), "!", s("token_tree")
    ])
    .rule("macro_definition", seq![
        "macro_rules!", field("name", s("identifier")),
        choice![s("_brace_tree"), seq![choice![s("_paren_tree"), s("_bracket_tree")], ";"]]
    ])
    .rule("token_tree", choice![s("_paren_tree"), s("_bracket_tree"), s("_brace_tree")])
    .rule("_paren_tree", seq!["(", repeat(s("_tt")), ")"])
    .rule("_bracket_tree", seq!["[", repeat(s("_tt")), "]"])
    .rule("_brace_tree", seq!["{", repeat(s("_tt")), "}"])
    .rule("_tt", choice![alias(s("token_tree"), "token_tree"), s("_tt_token")]);
}

/// Inside a token tree, any token but a delimiter: every literal the
/// grammar names, every named token, and the punctuation only macros use.
/// A `pub` token, shown as the keyword.
fn pub_kw(token: &str) -> Rule { Rule::Alias("pub".into(), false, alloc::boxed::Box::new(s(token))) }

fn token_tree_tokens(g: &mut Grammar) {
    let mut tokens: Vec<Rule> = Vec::new();
    let mut lits = g.literals();
    for extra in ["$", "~", "@", "#", "=>", "::", ";", ",", ".", "..", "->", "<-"] {
        if !lits.iter().any(|l| l == extra) { lits.push(extra.to_string()); }
    }
    for l in lits {
        if matches!(l.as_str(), "(" | ")" | "[" | "]" | "{" | "}") { continue; }
        tokens.push(Rule::Lit(l));
    }
    for t in g.token_names() {
        if t == "line_comment" || t == "block_comment" { continue; }
        tokens.push(s(&t));
    }
    g.rule("_tt_token", Rule::Choice(tokens));
}

/// The named tokens.
/// Contextual keywords come before `identifier`: a scanner declared
/// first wins a tie.
pub const SCANNERS: &[TokenScanner] = &[
    ("_pub_scoped", scan::rust_pub_scoped, scan::starts_p),
    ("_pub", scan::rust_pub, scan::starts_p),
    ("union", scan::rust_union, scan::starts_u),
    ("default", scan::rust_default, scan::starts_d),
    ("auto", scan::rust_auto, scan::starts_a),
    ("raw", scan::rust_raw, scan::starts_r),
    ("safe", scan::rust_safe, scan::starts_s),
    ("identifier", scan::rust_ident, scan::starts_ident),
    ("lifetime", scan::rust_lifetime, scan::starts_lifetime),
    ("char_literal", scan::rust_char, scan::starts_char),
    ("string_literal", scan::rust_string, scan::starts_string),
    ("raw_string_literal", scan::rust_raw_string, scan::starts_raw_string),
    ("float_literal", scan::rust_float, scan::starts_digit),
    ("integer_literal", scan::rust_integer, scan::starts_digit),
    ("line_comment", scan::line_comment, scan::starts_slash),
    ("block_comment", scan::block_comment, scan::starts_slash),
];

/// The compiled language, read from the tables `build.rs` compiled.
pub fn language() -> Arc<Language> { super::shipped!("rust", SCANNERS) }

/// The compiled tables, as bytes (a data file's contents).
pub const TABLES: &[u8] = super::tables!("rust");

/// Highlights, with tree-sitter-rust's capture names. A node takes the
/// first pattern that captures it, so the specific patterns come first.
pub const HIGHLIGHTS: &str = r#"
(line_comment) @comment
(block_comment) @comment

(string_literal) @string
(raw_string_literal) @string
(char_literal) @string
(integer_literal) @number
(float_literal) @number
(boolean_literal) @constant.builtin

(lifetime) @label
(label) @label

((type_identifier) @type.builtin
  (#match? @type.builtin "^(u8|u16|u32|u64|u128|usize|i8|i16|i32|i64|i128|isize|f32|f64|bool|char|str)$"))
(type_identifier) @type

(function_item name: (identifier) @function)
(function_signature_item name: (identifier) @function)
(call_expression function: (identifier) @function)
(call_expression function: (scoped_identifier name: (identifier) @function))
(call_expression function: (field_expression field: (field_identifier) @function.method))
(generic_function function: (identifier) @function)
(generic_function function: (scoped_identifier name: (identifier) @function))
(generic_function function: (field_expression field: (field_identifier) @function.method))
(macro_invocation macro: (identifier) @function.macro "!" @function.macro)
(macro_invocation macro: (scoped_identifier name: (identifier) @function.macro) "!" @function.macro)
(macro_definition name: (identifier) @function.macro)

(struct_expression name: (scoped_identifier name: (identifier) @type))
(struct_pattern type: (identifier) @type)
(struct_pattern type: (scoped_identifier name: (identifier) @type))
(tuple_struct_pattern type: (identifier) @type)
(tuple_struct_pattern type: (scoped_identifier name: (identifier) @type))
(enum_variant name: (identifier) @type)
(scoped_identifier path: (identifier) @type (#match? @type "^[A-Z]"))
((scoped_identifier name: (identifier) @type) (#match? @type "^[A-Z][a-z]"))
((identifier) @constant (#match? @constant "^[A-Z][A-Z0-9_]+$"))

(field_identifier) @property
(shorthand_field_identifier) @property
(parameter pattern: (identifier) @variable.parameter)
(self) @variable.builtin

(attribute_item) @attribute
(inner_attribute_item) @attribute

[
  "as" "async" "await" "break" "const" "continue" "dyn" "else" "enum" "extern" "fn" "for" "if"
  "impl" "in" "let" "loop" "macro_rules!" "match" "mod" "move" "pub" "ref" "return" "static"
  "struct" "trait" "type" "unsafe" "use" "where" "while" "Self" "safe" "union" "default" "auto" "raw"
] @keyword
(crate) @keyword
(super) @keyword
(mutable_specifier) @keyword

["(" ")" "[" "]" "{" "}"] @punctuation.bracket
["," "." ":" "::" ";"] @punctuation.delimiter
"#;

/// Injections: doc comments (`///`, `//!`) as Markdown, all of a file's
/// as one text.
pub const INJECTIONS: &str = r#"
((line_comment) @injection.content
  (#match? @injection.content "^//[/!]")
  (#not-match? @injection.content "^////")
  (#offset! @injection.content 0 3 0 0)
  (#set! injection.language "markdown")
  (#set! injection.combined))
"#;

/// Locals: scopes, the names that parameters, `let`, closures, `for`
/// and match arms bind, and the identifiers that use them.
pub const LOCALS: &str = r#"
[(block) (function_item) (closure_expression) (for_expression) (match_arm)] @local.scope
(parameter pattern: (identifier) @local.definition)
(closure_parameters (identifier) @local.definition)
(let_declaration pattern: (identifier) @local.definition)
(let_condition pattern: (identifier) @local.definition)
(for_expression pattern: (identifier) @local.definition)
(identifier) @local.reference
"#;
