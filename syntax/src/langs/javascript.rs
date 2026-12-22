//! JavaScript (ES2024, with JSX), and with types the TypeScript subset
//! that highlighting needs ([`build`]). Node kinds follow
//! tree-sitter-javascript's and tree-sitter-typescript's where the
//! grammars agree.
//!
//! What a context-free lexer cannot tell, the parser does:
//! - a regular expression, JSX text, and the rest of a template string
//!   after `}` are on-demand tokens ([`Grammar::on_demand`]), scanned
//!   where the parser's state asks for them;
//! - keywords are read as identifiers where no keyword fits
//!   (`x.default`, `{ class: 1 }`), and the contextual ones (`get`, `of`,
//!   `async`, `type`, ...) both ways where both fit ([`Grammar::word`]).
//!
//! Where the grammars differ:
//! - An expression statement does not start with `{`, `function` or
//!   `class` (as the language says); the rules leading an expression
//!   statement are a copy without them (kinds shown as the originals'),
//!   so blocks and declarations never fork against expressions.
//! - Automatic semicolons follow the newline rule (before a line break,
//!   a `}` or the end), but `throw` takes an expression from the next
//!   line. A statement without a semicolon weighs less.
//! - Destructuring assignment reads its left side as an `array` or
//!   `object` expression (a cover grammar), not as a pattern.
//! - A function's `*` is a child of `function_declaration` and
//!   `function_expression` (no separate generator kinds).
//! - JSX names with dashes (`aria-label`) are a `property_identifier`
//!   (or `identifier`) node around the parts.
//! - Of TypeScript: annotations, generics, interfaces, type aliases,
//!   enums, namespaces, `declare`, modifiers, `as`/`satisfies`/`!`,
//!   decorators, and the type forms. Parameters are the JavaScript
//!   patterns with a `type_annotation` (no `required_parameter` nodes);
//!   predefined types are `type_identifier`s (the query names them).

use crate::grammar::*;
use crate::scan::{Cur, utf8_len};
use crate::{choice, seq, Language};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;

// Precedences, as tree-sitter-javascript orders them.
const ASI: i32 = -10;
const COMMA: i32 = -1;
const ASSIGN: i32 = 0;
const TERNARY: i32 = 1;
const OR: i32 = 2;
const AND: i32 = 3;
const BIT_OR: i32 = 4;
const BIT_XOR: i32 = 5;
const BIT_AND: i32 = 6;
const EQUALITY: i32 = 7;
const RELATION: i32 = 8;
const SHIFT: i32 = 9;
const ADD: i32 = 10;
const MULTIPLY: i32 = 11;
const EXPONENT: i32 = 12;
const UNARY: i32 = 13;
const UPDATE: i32 = 14;
const NEW: i32 = 15;
const CALL: i32 = 16;
const MEMBER: i32 = 17;
// Types: above every expression operator, so a type after `as` takes
// all of `A & B`, `A | B`, `T[]`.
const TYPE_UNION: i32 = 20;
const TYPE_INTERSECTION: i32 = 21;
const TYPE_PREFIX: i32 = 22;
const TYPE_POSTFIX: i32 = 23;

/// Which language: JavaScript's syntax, with TypeScript's types, with JSX.
#[derive(Clone, Copy)]
pub struct Dialect {
    pub name: &'static str,
    pub types: bool,
    pub jsx: bool,
}

/// JavaScript with JSX.
pub const JAVASCRIPT: Dialect = Dialect { name: "javascript", types: false, jsx: true };

/// The grammar.
pub fn grammar() -> Grammar { build(JAVASCRIPT) }

/// The grammar of a dialect.
pub fn build(d: Dialect) -> Grammar {
    let mut g = Grammar::new(d.name);
    g.rule("program", seq![opt(s("hash_bang_line")), repeat(s("_statement"))]);
    g.rule("_asi", prec_dynamic(-1, prec(ASI, Rule::Blank)));
    // What a line break ends: `break label`, `return x`, `x++`, `x!`.
    g.rule("_same_line", prec(MEMBER, Rule::Blank));
    statements(&mut g, d);
    expressions(&mut g, d, false);
    expressions(&mut g, d, true);
    primaries(&mut g, d);
    if d.jsx { jsx(&mut g, d.types); }
    if d.types { types(&mut g, d.jsx); }
    let mut contextual = alloc::vec!["async", "get", "set", "static", "of", "let", "using", "from", "await", "yield", "target", "meta"];
    if d.types {
        contextual.extend([
            "type", "interface", "declare", "namespace", "module", "abstract", "readonly", "keyof", "infer",
            "public", "private", "protected", "override", "global", "accessor", "satisfies", "is", "asserts",
            "unique", "enum", "implements", "as", "out",
        ]);
    }
    g.tokens(SCANNERS)
        .on_demand(&["regex", "jsx_text", "jsx_string", "jsx_name_part", "_template_middle", "_template_tail"])
        .word("identifier", &contextual)
        .automatic_semicolon("_asi", &["}"])
        .same_line(if d.types { &["_same_line", "_type_same_line", "_extends_same_line"] } else { &["_same_line"] })
        .extras(&["comment", "_byte_order_mark"])
        .whitespace(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c))
        .skeleton(&["{", "(", "["], &["}", ")", "]"], 0, &["}", ";"]);
    if d.types {
        g.split_either(">>", ">", ">").split_either(">>>", ">", ">>").split_either(">=", ">", "=").split_either(">>=", ">", ">=");
    }
    g
}

/// `rule` ended by a semicolon, or not: then by `_asi`, an empty rule of
/// the lowest precedence (whatever may continue the statement does) that
/// weighs less when a text reads two ways.
fn semi(rule: impl Into<Rule>) -> Rule {
    let rule = rule.into();
    choice![seq![rule.clone(), ";"], seq![rule, s("_asi")]]
}

/// A comma list, a trailing comma allowed.
fn list(rule: impl Into<Rule>) -> Rule { opt(seq![sep1(rule, ","), opt(",")]) }

fn type_id() -> Rule { alias(s("identifier"), "type_identifier") }
fn prop_id() -> Rule { alias(s("identifier"), "property_identifier") }
fn annotation() -> Rule { s("type_annotation") }

/// A class member's modifiers, inline (no empty rule to reduce first).
fn modifiers(types: bool) -> Rule {
    if types {
        opt(repeat1(choice![s("accessibility_modifier"), "static", s("override_modifier"), "readonly", "abstract", "declare", "accessor"]))
    } else {
        opt("static")
    }
}

fn statements(g: &mut Grammar, d: Dialect) {
    let t = d.types;
    let mut decls = alloc::vec![
        s("function_declaration"), s("class_declaration"), s("lexical_declaration"), s("variable_declaration"),
    ];
    if t {
        decls.extend([
            s("interface_declaration"), s("type_alias_declaration"), s("enum_declaration"),
            s("abstract_class_declaration"), s("module"), s("internal_module"), s("ambient_declaration"),
            s("function_signature"), s("import_alias"),
        ]);
    }
    g.rule("_declaration", Rule::Choice(decls))
        .rule("_statement", choice![
            s("export_statement"), s("import_statement"), s("debugger_statement"), s("expression_statement"),
            s("_declaration"), s("statement_block"), s("if_statement"), s("switch_statement"), s("for_statement"),
            s("for_in_statement"), s("while_statement"), s("do_statement"), s("try_statement"),
            s("with_statement"), s("break_statement"), s("continue_statement"), s("return_statement"),
            s("throw_statement"), s("empty_statement"), s("labeled_statement")
        ])
        .rule("expression_statement", semi(s("_expressions_stmt")))
        .rule("_expressions", choice![s("_expression"), s("sequence_expression")])
        .rule("_expressions_stmt", choice![s("_expression_stmt"), s("sequence_expression_stmt")])
        .rule("variable_declaration", semi(seq!["var", sep1(s("variable_declarator"), ",")]))
        .rule("lexical_declaration", semi(seq![field("kind", choice!["let", "const", "using", seq!["await", "using"]]), sep1(s("variable_declarator"), ",")]))
        .rule("variable_declarator", seq![
            field("name", s("_pattern")), if t { opt(choice!["!", "?"]) } else { Rule::Blank }, if t { opt(field("type", annotation())) } else { Rule::Blank },
            opt(seq!["=", field("value", s("_expression"))])
        ])
        .rule("statement_block", prec_right(0, seq!["{", repeat(s("_statement")), "}"]))
        .rule("else_clause", seq!["else", s("_statement")])
        .rule("if_statement", prec_right(0, seq![
            "if", field("condition", s("parenthesized_expression")), field("consequence", s("_statement")),
            opt(field("alternative", s("else_clause")))
        ]))
        .rule("switch_statement", seq!["switch", field("value", s("parenthesized_expression")), field("body", s("switch_body"))])
        .rule("switch_body", seq!["{", repeat(choice![s("switch_case"), s("switch_default")]), "}"])
        .rule("switch_case", seq!["case", field("value", s("_expressions")), ":", repeat(field("body", s("_statement")))])
        .rule("switch_default", seq!["default", ":", repeat(field("body", s("_statement")))])
        .rule("for_statement", seq![
            "for", "(",
            field("initializer", opt(choice![s("for_declaration"), s("_expressions")])), ";",
            field("condition", opt(s("_expressions"))), ";",
            field("increment", opt(s("_expressions"))), ")",
            field("body", s("_statement"))
        ])
        .rule_as("for_declaration", "lexical_declaration", seq![
            field("kind", choice!["var", "let", "const"]), sep1(s("variable_declarator"), ",")
        ])
        .rule("for_in_statement", seq![
            "for", opt("await"), "(",
            choice![
                seq![field("kind", choice!["var", "let", "const"]), field("left", s("_pattern"))],
                field("left", s("_lhs_expression"))
            ],
            field("operator", choice!["in", "of"]), field("right", s("_expressions")), ")",
            field("body", s("_statement"))
        ])
        .rule("while_statement", seq!["while", field("condition", s("parenthesized_expression")), field("body", s("_statement"))])
        .rule("do_statement", seq!["do", field("body", s("_statement")), "while", field("condition", s("parenthesized_expression")), opt(";")])
        .rule("try_statement", seq![
            "try", field("body", s("statement_block")),
            opt(field("handler", s("catch_clause"))), opt(field("finalizer", s("finally_clause")))
        ])
        .rule("catch_clause", seq![
            "catch", opt(seq!["(", field("parameter", s("_pattern")), if t { opt(field("type", annotation())) } else { Rule::Blank }, ")"]),
            field("body", s("statement_block"))
        ])
        .rule("finally_clause", seq!["finally", field("body", s("statement_block"))])
        .rule("with_statement", seq!["with", field("object", s("parenthesized_expression")), field("body", s("_statement"))])
        .rule("break_statement", semi(seq!["break", opt(seq![s("_same_line"), field("label", alias(s("identifier"), "statement_identifier"))])]))
        .rule("continue_statement", semi(seq!["continue", opt(seq![s("_same_line"), field("label", alias(s("identifier"), "statement_identifier"))])]))
        .rule("return_statement", semi(prec_right(0, seq!["return", opt(seq![s("_same_line"), s("_expressions")])])))
        .rule("throw_statement", semi(seq!["throw", s("_expressions")]))
        .rule("empty_statement", ";")
        .rule("debugger_statement", semi("debugger"))
        .rule("labeled_statement", seq![field("label", alias(s("identifier"), "statement_identifier")), ":", field("body", s("_statement"))])
        .rule("function_declaration", seq![
            opt("async"), "function", opt("*"), field("name", s("identifier")), s("_call_signature"),
            field("body", s("statement_block"))
        ])
        .rule("_call_signature", seq![
            if t { opt(field("type_parameters", s("type_parameters"))) } else { Rule::Blank },
            field("parameters", s("formal_parameters")),
            if t { opt(field("return_type", s("_return_annotation"))) } else { Rule::Blank }
        ])
        .rule("formal_parameters", seq!["(", list(s("_formal_parameter")), ")"])
        .rule("_formal_parameter", seq![
            repeat(s("decorator")),
            if t { opt(s("_parameter_modifiers")) } else { Rule::Blank },
            Rule::Choice({
                let mut forms = alloc::vec![
                    seq![s("_pattern"), if t { opt("?") } else { Rule::Blank }, if t { opt(field("type", annotation())) } else { Rule::Blank }],
                    s("assignment_pattern_param"),
                    s("rest_pattern"),
                ];
                if t { forms.push(seq![s("this"), opt(field("type", annotation()))]); }
                forms
            })
        ])
        .rule_as("assignment_pattern_param", "assignment_pattern", seq![
            field("left", s("_pattern")), if t { opt("?") } else { Rule::Blank }, if t { opt(field("type", annotation())) } else { Rule::Blank },
            "=", field("right", s("_expression"))
        ])
        .rule("class_declaration", seq![
            repeat(s("decorator")), "class", field("name", if t { type_id() } else { s("identifier") }),
            if t { opt(field("type_parameters", s("type_parameters"))) } else { Rule::Blank },
            opt(s("class_heritage")), field("body", s("class_body"))
        ])
        .rule("class_heritage", if t {
            choice![seq![s("extends_clause"), opt(s("implements_clause"))], s("implements_clause")]
        } else {
            seq!["extends", s("_expression")]
        })
        .rule("class_body", seq!["{", repeat(Rule::Choice({
            let mut members = alloc::vec![
                seq![s("method_definition"), opt(";")],
                semi(s("field_definition")),
                s("class_static_block"),
                ";".into(),
            ];
            if t { members.push(seq![choice![s("method_signature"), s("index_signature")], choice![";", ",", s("_asi")]]); }
            members
        })), "}"])
        .rule("class_static_block", seq!["static", field("body", s("statement_block"))])
        .rule("field_definition", seq![
            repeat(s("decorator")), modifiers(t),
            field("property", s("_property_name")),
            if t { opt(choice!["?", "!"]) } else { Rule::Blank },
            if t { opt(field("type", annotation())) } else { Rule::Blank },
            opt(seq!["=", field("value", s("_expression"))])
        ])
        .rule("method_definition", seq![
            repeat(s("decorator")), modifiers(t),
            opt("async"), opt(choice!["get", "set", "*"]),
            field("name", s("_property_name")), if t { opt("?") } else { Rule::Blank },
            s("_call_signature"), field("body", s("statement_block"))
        ])
        .rule("decorator", seq!["@", choice![
            s("identifier"),
            alias(s("decorator_member_expression"), "member_expression"),
            alias(s("decorator_call_expression"), "call_expression"),
            s("parenthesized_expression")
        ]])
        .rule("decorator_member_expression", prec(MEMBER, seq![
            field("object", choice![s("identifier"), alias(s("decorator_member_expression"), "member_expression")]),
            ".", field("property", prop_id())
        ]))
        .rule("decorator_call_expression", prec(CALL, seq![
            field("function", choice![s("identifier"), alias(s("decorator_member_expression"), "member_expression")]),
            if t { opt(field("type_arguments", s("type_arguments"))) } else { Rule::Blank },
            field("arguments", s("arguments"))
        ]))
        // Modules.
        .rule("import_statement", semi(seq![
            "import", if t { opt(choice!["type", "typeof"]) } else { Rule::Blank },
            choice![seq![s("import_clause"), s("_from_clause")], field("source", s("string"))],
            opt(s("import_attribute"))
        ]))
        .rule("import_attribute", seq![choice!["with", "assert"], s("object")])
        .rule("import_clause", choice![
            s("namespace_import"), s("named_imports"),
            seq![s("identifier"), opt(seq![",", choice![s("namespace_import"), s("named_imports")]])]
        ])
        .rule("_from_clause", seq!["from", field("source", s("string"))])
        .rule("namespace_import", seq!["*", "as", s("identifier")])
        .rule("named_imports", seq!["{", list(s("import_specifier")), "}"])
        .rule("import_specifier", seq![
            if t { opt(choice!["type", "typeof"]) } else { Rule::Blank },
            choice![
                field("name", s("identifier")),
                seq![field("name", choice![s("identifier"), s("string")]), "as", field("alias", s("identifier"))]
            ]
        ])
        .rule("export_statement", Rule::Choice({
            let mut forms = alloc::vec![
                semi(seq!["export", if t { opt("type") } else { Rule::Blank }, choice![
                    seq!["*", s("_from_clause")],
                    seq![s("namespace_export"), s("_from_clause")],
                    seq![s("export_clause"), opt(s("_from_clause"))]
                ]]),
                seq![repeat(s("decorator")), "export", choice![
                    field("declaration", s("_declaration")),
                    seq!["default", choice![
                        field("declaration", s("_declaration")),
                        semi(field("value", if t { choice![s("_expression_stmt"), s("object"), s("default_as_expression"), s("default_satisfies_expression")] } else { choice![s("_expression_stmt"), s("object")] })),
                        // Unnamed: the expression forms (named ones read as declarations).
                        prec_dynamic(-1, field("value", choice![s("class"), s("function_expression")]))
                    ]]
                ]],
            ];
            if t {
                forms.push(semi(seq!["export", "=", s("_expression")]));
                forms.push(semi(seq!["export", "as", "namespace", s("identifier")]));
            }
            forms
        }))
        .rule("namespace_export", seq!["*", "as", choice![s("identifier"), s("string")]])
        .rule("export_clause", seq!["{", list(s("export_specifier")), "}"])
        .rule("export_specifier", seq![
            if t { opt("type") } else { Rule::Blank },
            field("name", choice![s("identifier"), s("string")]),
            opt(seq!["as", field("alias", choice![s("identifier"), s("string")])])
        ]);
    // Patterns.
    g.rule("_pattern", choice![s("identifier"), s("object_pattern"), s("array_pattern")])
        // Patterns weigh less than the expressions they look like: where a
        // text is both for a while (`u = {a, b: {c}}` until a `=` may
        // follow), the expression readings are kept first.
        .rule("object_pattern", prec_dynamic(-1, seq!["{", list(choice![
            s("pair_pattern"), s("rest_pattern"), s("object_assignment_pattern"),
            alias(s("identifier"), "shorthand_property_identifier_pattern")
        ]), "}"]))
        .rule("pair_pattern", seq![field("key", s("_property_name")), ":", field("value", choice![s("_target"), s("assignment_pattern")])])
        .rule("object_assignment_pattern", seq![
            field("left", alias(s("identifier"), "shorthand_property_identifier_pattern")), "=", field("right", s("_expression"))
        ])
        .rule("assignment_pattern", seq![field("left", s("_target")), "=", field("right", s("_expression"))])
        .rule("array_pattern", prec_dynamic(-1, seq!["[", sep1(opt(choice![s("_target"), s("assignment_pattern"), s("rest_pattern")]), ","), "]"]))
        // What destructuring assigns to: a pattern, or a member (`[this.a, b.c] = e`).
        .rule("_target", choice![s("_pattern"), s("member_expression"), s("subscript_expression")])
        .rule("rest_pattern", seq!["...", s("_pattern"), if t { opt(field("type", annotation())) } else { Rule::Blank }]);
}

/// The expression rules; with `lead`, the copy that leads an expression
/// statement: no object, function or class at its start.
fn expressions(g: &mut Grammar, d: Dialect, lead: bool) {
    let t = d.types;
    let n = |base: &str| -> String { if lead { format!("{base}_stmt") } else { base.to_string() } };
    // The expression at the start of a form, and elsewhere.
    let first = || s(&n("_expression"));
    let e = || s("_expression");
    let rule = |g: &mut Grammar, base: &str, r: Rule| {
        if lead { g.rule_as(&n(base), base, r); } else { g.rule(base, r); }
    };
    let mut forms = alloc::vec![
        s(&n("binary_expression")), s(&n("assignment_expression")), s(&n("augmented_assignment_expression")),
        s(&n("ternary_expression")), s(&n("call_expression")), s(&n("member_expression")),
        s(&n("subscript_expression")), s(&n("update_expression")),
        s("unary_expression"), s("await_expression"), s("yield_expression"), s("new_expression"),
        s("arrow_function"), s("identifier"), s("this"), s("super"), s("number"), s("string"),
        s("template_string"), s("regex"), s("true"), s("false"), s("null"), s("array"),
        s("parenthesized_expression"), s("meta_property"), s("import"),
    ];
    if !lead {
        forms.extend([s("object"), s("function_expression"), s("class")]);
    }
    if d.jsx { forms.extend([s("jsx_element"), s("jsx_self_closing_element")]); }
    if t { forms.extend([s(&n("as_expression")), s(&n("satisfies_expression")), s(&n("non_null_expression")), s(&n("instantiation_expression"))]); }
    // In TSX, `<T>x` would open an element.
    if t && !d.jsx { forms.push(s("type_assertion")); }
    g.rule(&n("_expression"), Rule::Choice(forms));
    rule(g, "sequence_expression", prec_left(COMMA, seq![field("left", first()), ",", field("right", choice![s("sequence_expression"), e()])]));
    let binary = |op: &str, p: i32, right: bool| {
        let body = seq![field("left", first()), field("operator", Rule::Lit(op.to_string())), field("right", e())];
        if right { prec_right(p, body) } else { prec_left(p, body) }
    };
    let mut ops = Vec::new();
    for (p, list) in [
        (OR, &["||", "??"][..]), (AND, &["&&"]), (BIT_OR, &["|"]), (BIT_XOR, &["^"]), (BIT_AND, &["&"]),
        (EQUALITY, &["==", "!=", "===", "!=="]), (RELATION, &["<", "<=", ">", ">=", "instanceof", "in"]),
        (SHIFT, &["<<", ">>", ">>>"]), (ADD, &["+", "-"]), (MULTIPLY, &["*", "/", "%"]),
    ] {
        for op in list { ops.push(binary(op, p, false)); }
    }
    ops.push(binary("**", EXPONENT, true));
    rule(g, "binary_expression", Rule::Choice(ops));
    // Destructuring assigns to an array or object read as an expression
    // (a cover grammar: `[a, b] = [b, a]` reads its left side as it would
    // any array), so the two readings never fork.
    let lhs = || {
        let mut forms = alloc::vec![s(&n("member_expression")), s(&n("subscript_expression")), s("identifier"), s("array"), s("parenthesized_expression")];
        if !lead { forms.push(s("object")); }
        if t { forms.push(s(&n("non_null_expression"))); }
        Rule::Choice(forms)
    };
    if !lead { g.rule("_lhs_expression", lhs()); }
    rule(g, "assignment_expression", prec_right(ASSIGN, seq![field("left", lhs()), "=", field("right", e())]));
    rule(g, "augmented_assignment_expression", prec_right(ASSIGN, seq![
        field("left", if t {
            choice![s(&n("member_expression")), s(&n("subscript_expression")), s("identifier"), s("parenthesized_expression"), s(&n("non_null_expression"))]
        } else {
            choice![s(&n("member_expression")), s(&n("subscript_expression")), s("identifier"), s("parenthesized_expression")]
        }),
        field("operator", choice!["+=", "-=", "*=", "/=", "%=", "^=", "&=", "|=", ">>=", ">>>=", "<<=", "**=", "&&=", "||=", "??="]),
        field("right", e())
    ]));
    rule(g, "ternary_expression", prec_right(TERNARY, seq![
        field("condition", first()), "?", field("consequence", e()), ":", field("alternative", e())
    ]));
    let targs = || if t { opt(field("type_arguments", s("type_arguments"))) } else { Rule::Blank };
    let mut calls = alloc::vec![
        prec(CALL, seq![field("function", first()), targs(), field("arguments", s("arguments"))]),
        prec(MEMBER, seq![field("function", first()), field("arguments", s("template_string"))]),
        prec(MEMBER, seq![field("function", first()), field("optional_chain", s("optional_chain")), targs(), field("arguments", s("arguments"))]),
    ];
    // A tag with types, not `a < b > `c``.
    if t { calls.push(prec_dynamic(1, prec(MEMBER, seq![field("function", first()), field("type_arguments", s("type_arguments")), field("arguments", s("template_string"))]))); }
    rule(g, "call_expression", Rule::Choice(calls));
    rule(g, "member_expression", prec(MEMBER, seq![
        field("object", first()), choice![".", field("optional_chain", s("optional_chain"))],
        field("property", choice![prop_id(), s("private_property_identifier")])
    ]));
    rule(g, "subscript_expression", prec_right(MEMBER, seq![
        field("object", first()), opt(field("optional_chain", s("optional_chain"))), "[", field("index", s("_expressions")), "]"
    ]));
    rule(g, "update_expression", prec_left(UPDATE, choice![
        seq![field("argument", first()), s("_same_line"), field("operator", choice!["++", "--"])],
        seq![field("operator", choice!["++", "--"]), field("argument", e())]
    ]));
    if t && !lead {
        // After `export default`, where an object may lead.
        let object = || choice![s("object"), s("default_as_expression")];
        g.rule_as("default_as_expression", "as_expression", prec_left(RELATION, seq![object(), "as", choice![s("_type"), "const"]]));
        g.rule_as("default_satisfies_expression", "satisfies_expression", prec_left(RELATION, seq![object(), "satisfies", s("_type")]));
    }
    if t {
        rule(g, "as_expression", prec_left(RELATION, seq![first(), "as", choice![s("_type"), "const"]]));
        rule(g, "satisfies_expression", prec_left(RELATION, seq![first(), "satisfies", s("_type")]));
        // `f<T>` with no call: below all that may take the arguments, and
        // weighing less than comparisons (`a < b > -c`).
        rule(g, "instantiation_expression", prec_dynamic(-1, prec(-1, seq![field("function", first()), field("type_arguments", s("type_arguments"))])));
        rule(g, "non_null_expression", prec_left(MEMBER, seq![first(), s("_same_line"), "!"]));
    }
}

fn primaries(g: &mut Grammar, d: Dialect) {
    let t = d.types;
    let e = || s("_expression");
    g.rule("unary_expression", prec_left(UNARY, seq![
        field("operator", choice!["!", "~", "-", "+", "typeof", "void", "delete"]), field("argument", e())
    ]))
    .rule("await_expression", prec(UNARY, seq!["await", e()]))
    .rule("yield_expression", prec_right(ASSIGN, seq!["yield", choice![seq!["*", e()], opt(e())]]))
    .rule("new_expression", prec_right(NEW, seq![
        "new", field("constructor", s("_constructor")),
        if t { opt(field("type_arguments", s("type_arguments"))) } else { Rule::Blank },
        opt(field("arguments", s("arguments")))
    ]))
    .rule("_constructor", choice![
        s("identifier"), s("this"), s("parenthesized_expression"), s("new_expression"), s("class"), s("function_expression"),
        alias(s("constructor_member_expression"), "member_expression"), s("meta_property")
    ])
    .rule("constructor_member_expression", prec(MEMBER, seq![
        field("object", s("_constructor")), ".", field("property", choice![prop_id(), s("private_property_identifier")])
    ]))
    .rule("arrow_function", prec_right(ASSIGN, seq![
        opt("async"),
        choice![field("parameter", s("identifier")), s("_call_signature")],
        "=>", field("body", choice![s("_expression_stmt"), s("function_expression"), s("class"), s("statement_block")])
    ]))
    .rule("function_expression", seq![
        opt("async"), "function", opt("*"), opt(field("name", s("identifier"))), s("_call_signature"),
        field("body", s("statement_block"))
    ])
    .rule("class", seq![
        repeat(s("decorator")), "class", opt(field("name", if t { type_id() } else { s("identifier") })),
        if t { opt(field("type_parameters", s("type_parameters"))) } else { Rule::Blank },
        opt(s("class_heritage")), field("body", s("class_body"))
    ])
    .rule("parenthesized_expression", seq!["(", s("_expressions"), if t { opt(field("type", annotation())) } else { Rule::Blank }, ")"])
    .rule("arguments", seq!["(", list(choice![e(), s("spread_element")]), ")"])
    .rule("spread_element", seq!["...", e()])
    .rule("array", seq!["[", sep1(opt(choice![e(), s("spread_element")]), ","), "]"])
    .rule("object", seq!["{", list(choice![
        s("pair"), s("spread_element"), s("method_definition"),
        alias(s("identifier"), "shorthand_property_identifier"),
        // A default, in an object destructured by assignment.
        s("object_assignment_pattern")
    ]), "}"])
    .rule("pair", seq![field("key", s("_property_name")), ":", field("value", e())])
    .rule("_property_name", choice![
        prop_id(), s("private_property_identifier"), s("string"), s("number"), s("computed_property_name")
    ])
    .rule("computed_property_name", seq!["[", e(), "]"])
    .rule("meta_property", choice![seq!["new", ".", "target"], seq!["import", ".", "meta"]])
    .rule("import", "import")
    .rule("this", "this")
    .rule("super", "super")
    .rule("true", "true")
    .rule("false", "false")
    .rule("null", "null")
    .rule("template_string", choice![
        s("_template_whole"),
        seq![s("_template_head"), s("template_substitution"), repeat(seq![s("_template_middle"), s("template_substitution")]), s("_template_tail")]
    ])
    .rule("template_substitution", s("_expressions"));
}

fn jsx(g: &mut Grammar, types: bool) {
    // `<List<Item> of={xs} />`.
    let targs = || if types { opt(field("type_arguments", s("type_arguments"))) } else { Rule::Blank };
    g.rule("jsx_element", seq![
        field("open_tag", s("jsx_opening_element")), repeat(s("_jsx_child")), field("close_tag", s("jsx_closing_element"))
    ])
    .rule("jsx_opening_element", seq!["<", opt(seq![field("name", s("_jsx_element_name")), targs(), repeat(field("attribute", s("_jsx_attribute")))]), ">"])
    // `</>` lexes as `<` and `/>`.
    .rule("jsx_closing_element", choice![seq!["<", "/", opt(field("name", s("_jsx_element_name"))), ">"], seq!["<", "/>"]])
    .rule("jsx_self_closing_element", seq!["<", field("name", s("_jsx_element_name")), targs(), repeat(field("attribute", s("_jsx_attribute"))), "/>"])
    .rule("_jsx_child", choice![s("jsx_text"), s("jsx_element"), s("jsx_self_closing_element"), s("jsx_expression")])
    .rule("jsx_expression", seq!["{", opt(choice![s("_expressions"), s("spread_element")]), "}"])
    .rule("_jsx_element_name", choice![
        s("identifier"), alias(s("jsx_dashed_name"), "identifier"), s("jsx_namespace_name"),
        alias(s("jsx_member_name"), "member_expression")
    ])
    .rule("jsx_member_name", seq![
        field("object", choice![s("identifier"), alias(s("jsx_member_name"), "member_expression")]), ".", field("property", prop_id())
    ])
    .rule("jsx_dashed_name", seq![s("identifier"), repeat1(seq!["-", choice![s("identifier"), s("number"), alias(s("jsx_name_part"), "identifier")]])])
    .rule("jsx_namespace_name", seq![s("identifier"), ":", s("identifier")])
    .rule("_jsx_attribute", choice![s("jsx_attribute"), s("jsx_expression")])
    .rule("jsx_attribute", seq![
        choice![prop_id(), alias(s("jsx_dashed_name"), "property_identifier"), s("jsx_namespace_name")],
        opt(seq!["=", choice![s("string"), alias(s("jsx_string"), "string"), s("jsx_expression"), s("jsx_element"), s("jsx_self_closing_element")]])
    ]);
}

fn types(g: &mut Grammar, jsx: bool) {
    let ty = || s("_type");
    if !jsx {
        g.rule("type_assertion", prec_right(UNARY, seq![choice![s("type_arguments"), seq!["<", "const", ">"]], s("_expression")]));
    }
    g.rule("type_annotation", seq![":", ty()])
        .rule("_return_annotation", choice![
            s("type_annotation"),
            alias(s("predicate_annotation"), "type_annotation"),
            alias(s("asserts_annotation"), "type_annotation")
        ])
        .rule("predicate_annotation", seq![":", s("type_predicate")])
        .rule("type_predicate", seq![field("name", choice![s("identifier"), s("this")]), "is", field("type", ty())])
        .rule("asserts_annotation", seq![":", s("asserts")])
        .rule("asserts", seq!["asserts", choice![s("identifier"), s("this"), s("type_predicate")]])
        .rule("_parameter_modifiers", repeat1(choice![s("accessibility_modifier"), s("override_modifier"), "readonly"]))
        .rule("accessibility_modifier", choice!["public", "private", "protected"])
        .rule("override_modifier", "override")
        .rule("type_parameters", seq!["<", list(s("type_parameter")), ">"])
        .rule("type_parameter", seq![
            repeat(choice!["const", "in", "out"]), field("name", type_id()),
            opt(field("constraint", s("constraint"))), opt(field("value", s("default_type")))
        ])
        .rule("constraint", seq!["extends", ty()])
        .rule("default_type", seq!["=", ty()])
        .rule("type_arguments", seq!["<", list(ty()), ">"])
        .rule("extends_clause", seq!["extends", sep1(seq![field("value", s("_expression")), opt(field("type_arguments", s("type_arguments")))], ",")])
        .rule("implements_clause", seq!["implements", sep1(ty(), ",")])
        .rule("interface_declaration", seq![
            "interface", field("name", type_id()), opt(field("type_parameters", s("type_parameters"))),
            opt(s("extends_type_clause")), field("body", alias(s("object_type"), "interface_body"))
        ])
        .rule("extends_type_clause", seq!["extends", sep1(field("type", ty()), ",")])
        // `import A = B.C`, `import a = require('a')`.
        .rule("import_alias", semi(seq!["import", opt("type"), field("name", s("identifier")), "=", field("value", s("_expression"))]))
        .rule("type_alias_declaration", semi(seq![
            "type", field("name", type_id()), opt(field("type_parameters", s("type_parameters"))), "=", field("value", ty())
        ]))
        .rule("enum_declaration", seq![opt("const"), "enum", field("name", s("identifier")), field("body", s("enum_body"))])
        .rule("enum_body", seq!["{", list(choice![field("name", s("_property_name")), s("enum_assignment")]), "}"])
        .rule("enum_assignment", seq![field("name", s("_property_name")), "=", field("value", s("_expression"))])
        .rule("abstract_class_declaration", seq![
            repeat(s("decorator")), "abstract", "class", field("name", type_id()), opt(field("type_parameters", s("type_parameters"))),
            opt(s("class_heritage")), field("body", s("class_body"))
        ])
        .rule("function_signature", semi(seq![
            opt("async"), "function", opt("*"), field("name", s("identifier")), s("_call_signature")
        ]))
        .rule("method_signature", seq![
            modifiers(true), opt("async"), opt(choice!["get", "set", "*"]),
            field("name", s("_property_name")), opt("?"), s("_call_signature")
        ])
        .rule("index_signature", seq![
            modifiers(true), opt(seq![choice!["-", "+"], "readonly"]), "[", choice![
                seq![field("name", s("identifier")), ":", field("index_type", ty())],
                s("mapped_type_clause")
            ], "]",
            opt(choice!["?", seq![choice!["-", "+"], "?"]]),
            field("type", choice![s("type_annotation"), alias(s("omitting_type_annotation"), "type_annotation")])
        ])
        .rule("omitting_type_annotation", seq!["-?:", ty()])
        .rule("mapped_type_clause", seq![field("name", type_id()), "in", field("type", ty()), opt(seq!["as", field("alias", ty())])])
        .rule("internal_module", seq!["namespace", field("name", s("_module_name")), field("body", s("statement_block"))])
        .rule("module", seq!["module", field("name", choice![s("string"), s("_module_name")]), opt(field("body", s("statement_block")))])
        .rule("_module_name", choice![s("identifier"), alias(s("nested_module_name"), "nested_identifier")])
        .rule("nested_module_name", seq![s("_module_name"), ".", s("identifier")])
        .rule("ambient_declaration", seq!["declare", choice![
            s("_declaration"),
            seq!["global", s("statement_block")],
            semi(seq!["module", ".", alias(s("identifier"), "property_identifier"), ":", ty()])
        ]])
        // Types.
        .rule("_type", choice![
            s("_primary_type"), s("function_type"), s("constructor_type"), s("conditional_type"),
            s("union_type"), s("intersection_type"), s("infer_type")
        ])
        .rule("_primary_type", choice![
            // `void` leads an expression too (`f<void>()`, `f < void 0`).
            s("parenthesized_type"), type_id(), alias("void", "type_identifier"), s("nested_type_identifier"), s("generic_type"),
            s("object_type"), s("array_type"), s("tuple_type"), s("lookup_type"), s("literal_type"),
            s("type_query"), s("index_type_query"), s("readonly_type"), s("this_type"),
            s("template_literal_type"), s("unique_symbol"), s("import_type"),
            alias(s("import_type_member"), "nested_type_identifier")
        ])
        .rule("import_type_member", seq![
            field("module", choice![s("import_type"), alias(s("import_type_member"), "nested_type_identifier")]), ".", field("name", type_id())
        ])
        .rule("parenthesized_type", seq!["(", ty(), ")"])
        // No precedence: a `.` here must not outweigh an expression's
        // reduction where `a < b.c` may still be a comparison.
        .rule("nested_type_identifier", seq![
            field("module", choice![s("identifier"), alias(s("nested_type_module"), "nested_identifier")]), ".", field("name", type_id())
        ])
        .rule("nested_type_module", seq![choice![s("identifier"), alias(s("nested_type_module"), "nested_identifier")], ".", s("identifier")])
        .rule("generic_type", prec(1, seq![
            field("name", choice![type_id(), s("nested_type_identifier"), alias(s("import_type_member"), "nested_type_identifier")]), field("type_arguments", s("type_arguments"))
        ]))
        // Members end with `,`, `;` or nothing (a newline).
        .rule("object_type", seq!["{", opt(choice![",", ";"]), repeat(seq![s("_object_type_member"), opt(choice![",", ";"])]), "}"])
        .rule("_object_type_member", choice![s("property_signature"), s("method_signature"), s("index_signature"), s("call_signature"), s("construct_signature")])
        .rule("property_signature", seq![
            modifiers(true), field("name", s("_property_name")), opt("?"), opt(field("type", annotation()))
        ])
        .rule("call_signature", s("_call_signature"))
        .rule("construct_signature", seq!["new", s("_call_signature")])
        // On the next line, a `[` starts a member (`[key]: T`), and so may
        // `extends` (`extends?: T`).
        .rule("_type_same_line", prec(TYPE_POSTFIX, Rule::Blank))
        .rule("_extends_same_line", Rule::Blank)
        .rule("array_type", prec(TYPE_POSTFIX, seq![s("_primary_type"), s("_type_same_line"), "[", "]"]))
        .rule("lookup_type", prec(TYPE_POSTFIX, seq![s("_primary_type"), s("_type_same_line"), "[", ty(), "]"]))
        .rule("tuple_type", seq!["[", list(choice![
            ty(), s("optional_type"), s("rest_type"),
            s("named_tuple_member")
        ]), "]"])
        .rule("optional_type", seq![ty(), "?"])
        .rule("rest_type", seq!["...", ty()])
        .rule("named_tuple_member", seq![choice![seq![field("name", s("identifier")), opt("?")], seq!["...", field("name", s("identifier"))]], ":", field("type", ty())])
        .rule("literal_type", choice![
            s("string"), s("number"), alias(s("negative_number"), "unary_expression"), s("true"), s("false"), s("null"),
            alias("undefined", "undefined")
        ])
        .rule("negative_number", seq!["-", s("number")])
        .rule("type_query", prec_right(TYPE_PREFIX, seq!["typeof", choice![
            s("identifier"), alias(s("type_query_member"), "member_expression"), s("import_type")
        ], opt(field("type_arguments", s("type_arguments")))]))
        // Same precedence as `typeof`, right-associative, so `.` shifts.
        .rule("type_query_member", prec(TYPE_PREFIX, seq![
            choice![s("identifier"), alias(s("type_query_member"), "member_expression")], ".", prop_id()
        ]))
        // `import('./x.js')`, a module's type.
        .rule("import_type", seq!["import", "(", s("string"), ")"])
        .rule("index_type_query", prec_right(TYPE_PREFIX, seq!["keyof", s("_primary_type")]))
        .rule("readonly_type", prec_right(TYPE_PREFIX, seq!["readonly", s("_primary_type")]))
        .rule("unique_symbol", seq!["unique", "symbol"])
        .rule("this_type", "this")
        .rule("infer_type", prec_right(0, seq!["infer", type_id(), opt(seq!["extends", ty()])]))
        .rule("union_type", prec_left(TYPE_UNION, seq![opt(ty()), "|", ty()]))
        .rule("intersection_type", prec_left(TYPE_INTERSECTION, seq![opt(ty()), "&", ty()]))
        .rule("conditional_type", prec_right(0, seq![
            field("left", ty()), s("_extends_same_line"), "extends", field("right", ty()), "?", field("consequence", ty()), ":", field("alternative", ty())
        ]))
        .rule("function_type", prec_right(0, seq![
            opt(field("type_parameters", s("type_parameters"))), field("parameters", s("formal_parameters")),
            "=>", field("return_type", choice![ty(), s("type_predicate"), s("asserts")])
        ]))
        .rule("constructor_type", prec_right(0, seq![
            opt("abstract"), "new", opt(field("type_parameters", s("type_parameters"))),
            field("parameters", s("formal_parameters")), "=>", field("type", ty())
        ]))
        .rule("template_literal_type", choice![
            alias(s("_template_whole"), "string_fragment"),
            seq![s("_template_head"), s("template_type"), repeat(seq![s("_template_middle"), s("template_type")]), s("_template_tail")]
        ])
        .rule("template_type", ty());
}

/// The named tokens. The on-demand ones are scanned only where the
/// parser asks for them.
pub const SCANNERS: &[TokenScanner] = &[
    ("comment", comment, |b| b == b'/'),
    ("_byte_order_mark", byte_order_mark, |b| b == 0xef),
    ("optional_chain", optional_chain, |b| b == b'?'),
    ("hash_bang_line", hash_bang, |b| b == b'#'),
    ("string", string, |b| b == b'"' || b == b'\''),
    ("_template_whole", template_whole, |b| b == b'`'),
    ("_template_head", template_head, |b| b == b'`'),
    ("_template_middle", template_middle, |b| b == b'}'),
    ("_template_tail", template_tail, |b| b == b'}'),
    ("number", number, |b| b.is_ascii_digit() || b == b'.'),
    ("identifier", identifier, ident_start),
    ("private_property_identifier", private_name, |b| b == b'#'),
    ("regex", regex, |b| b == b'/'),
    ("jsx_text", jsx_text, |_| true),
    ("jsx_string", jsx_string, |b| b == b'"' || b == b'\''),
    ("jsx_name_part", jsx_name_part, |b| b.is_ascii_digit()),
];

/// The compiled language, read from the tables `build.rs` compiled.
pub fn language() -> Arc<Language> { super::shipped!("javascript", SCANNERS) }

/// The compiled tables, as bytes (a data file's contents).
pub const TABLES: &[u8] = super::tables!("javascript");

macro_rules! js_highlights {
    () => {
        r#"
(comment) @comment
(hash_bang_line) @comment
(string) @string
(template_string) @string
(regex) @string.special
(number) @number
[(true) (false) (null)] @constant.builtin
((identifier) @constant.builtin (#match? @constant.builtin "^(undefined|NaN|Infinity)$"))
[(this) (super)] @variable.builtin
(template_substitution) @embedded

(function_declaration name: (identifier) @function)
(function_expression name: (identifier) @function)
(method_definition name: (property_identifier) @function.method)
(pair key: (property_identifier) @function.method value: [(function_expression) (arrow_function)])
(variable_declarator name: (identifier) @function value: [(function_expression) (arrow_function)])
(call_expression function: (identifier) @function)
(call_expression function: (member_expression property: (property_identifier) @function.method))
(new_expression constructor: (identifier) @constructor)
((identifier) @constructor (#match? @constructor "^[A-Z]"))

(property_identifier) @property
(shorthand_property_identifier) @property
(shorthand_property_identifier_pattern) @property
(private_property_identifier) @property
(statement_identifier) @label
(formal_parameters (identifier) @variable.parameter)
(arrow_function parameter: (identifier) @variable.parameter)
(decorator "@" @attribute)
(decorator (identifier) @attribute)
(decorator (call_expression function: (identifier) @attribute))

[
  "as" "async" "await" "break" "case" "catch" "class" "const" "continue" "debugger" "default" "delete"
  "do" "else" "export" "extends" "finally" "for" "from" "function" "get" "if" "import" "in"
  "instanceof" "let" "using" "new" "of" "return" "set" "static" "switch" "target" "meta" "throw" "try"
  "typeof" "var" "void" "while" "with" "yield"
] @keyword

[
  "-" "--" "-=" "+" "++" "+=" "*" "*=" "**" "**=" "/" "/=" "%" "%=" "<" "<=" "<<" "<<=" "="
  "==" "===" "!" "!=" "!==" "=>" ">" ">=" ">>" ">>=" ">>>" ">>>=" "~" "^" "^=" "&" "&=" "&&"
  "&&=" "|" "|=" "||" "||=" "??" "??=" "..."
] @operator
["." "," ";" ":"] @punctuation.delimiter
["(" ")" "[" "]" "{" "}"] @punctuation.bracket
"#
    };
}
pub(crate) use js_highlights;

/// Highlights, tree-sitter-javascript's names.
/// Locals: function and block scopes, the names parameters and
/// declarations bind, and the identifiers that use them.
pub const LOCALS: &str = r#"
[(statement_block) (function_declaration) (function_expression) (arrow_function) (method_definition)
 (for_in_statement) (catch_clause)] @local.scope
(formal_parameters (identifier) @local.definition)
(arrow_function parameter: (identifier) @local.definition)
(variable_declarator name: (identifier) @local.definition)
(identifier) @local.reference
"#;

pub const HIGHLIGHTS: &str = concat!(js_highlights!(), r#"
(jsx_opening_element name: (identifier) @tag)
(jsx_closing_element name: (identifier) @tag)
(jsx_self_closing_element name: (identifier) @tag)
(jsx_attribute (property_identifier) @attribute)
(jsx_text) @none
"/>" @punctuation.bracket
"#);

fn ident_start(b: u8) -> bool { b.is_ascii_alphabetic() || b == b'_' || b == b'$' || b >= 0x80 }
fn ident_char(b: u8) -> bool { b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b >= 0x80 }

fn identifier(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if !c.is(at, ident_start) || c.at(at, "\u{feff}".as_bytes()) { return c.none(at); }
    let mut i = at + 1;
    while c.is(i, ident_char) { i += 1; }
    c.ok(i)
}

fn private_name(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) != Some(b'#') || !c.is(at + 1, ident_start) { return c.none(at); }
    let mut i = at + 2;
    while c.is(i, ident_char) { i += 1; }
    c.ok(i)
}

/// U+FEFF, which editors put first in a file.
fn byte_order_mark(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.at(at, "\u{feff}".as_bytes()) { c.ok(at + 3) } else { c.none(at) }
}

/// `?.`, not before a digit (`a?.5:b` is a conditional).
fn optional_chain(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) == Some(b'?') && c.get(at + 1) == Some(b'.') && !c.is(at + 2, |b| b.is_ascii_digit()) { c.ok(at + 2) } else { c.none(at) }
}

/// `#!` to the end of the line (never JavaScript otherwise).
fn hash_bang(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if !c.at(at, b"#!") { return c.none(at); }
    let end = c.line_end(at);
    c.ok(end)
}

/// `//` to the end of the line, or `/* … */`.
fn comment(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) != Some(b'/') { return c.none(at); }
    match c.get(at + 1) {
        Some(b'/') => { let end = c.line_end(at); c.ok(end) }
        Some(b'*') => {
            let mut i = at + 2;
            loop {
                match c.get(i) {
                    None => return c.none(at),
                    Some(b'*') if c.get(i + 1) == Some(b'/') => return c.ok(i + 2),
                    Some(_) => i += 1,
                }
            }
        }
        _ => c.none(at),
    }
}

/// A quoted string: escapes, line continuations, no bare newline.
fn string(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let Some(q) = c.get(at) else { return c.none(at) };
    let mut i = at + 1;
    loop {
        match c.get(i) {
            None | Some(b'\n') => return c.none(at),
            Some(b'\\') if c.get(i + 1) == Some(b'\r') && c.get(i + 2) == Some(b'\n') => i += 3,
            Some(b'\\') => i += 2,
            Some(b) if b == q => return c.ok(i + 1),
            Some(b) => i += utf8_len(b),
        }
    }
}

/// Template characters from `i` to a closing backtick (`Some(false)`, end
/// after it) or a `${` (`Some(true)`, end after it).
fn template_chars(c: &mut Cur, mut i: usize) -> Option<(usize, bool)> {
    loop {
        match c.get(i)? {
            b'\\' => i += 2,
            b'`' => return Some((i + 1, false)),
            b'$' if c.get(i + 1) == Some(b'{') => return Some((i + 2, true)),
            b => i += utf8_len(b),
        }
    }
}

fn template_from(s: &[u8], at: usize, open: u8, subst: bool) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) != Some(open) { return c.none(at); }
    match template_chars(&mut c, at + 1) {
        Some((end, sub)) if sub == subst => c.ok(end),
        _ => c.none(at),
    }
}

/// `` `…` `` with no substitution.
fn template_whole(s: &[u8], at: usize) -> Scan { template_from(s, at, b'`', false) }
/// `` `…${ ``.
fn template_head(s: &[u8], at: usize) -> Scan { template_from(s, at, b'`', true) }
/// `}…${`, after a substitution.
fn template_middle(s: &[u8], at: usize) -> Scan { template_from(s, at, b'}', true) }
/// `` }…` ``, the end after a substitution.
fn template_tail(s: &[u8], at: usize) -> Scan { template_from(s, at, b'}', false) }

/// A number: decimal (`1_000.5e-3`, `.5`), `0x`, `0o`, `0b`, a BigInt `n`.
fn number(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let digits = |c: &mut Cur, mut i: usize, ok: fn(u8) -> bool| -> usize {
        let from = i;
        while c.is(i, ok) || (i > from && c.get(i) == Some(b'_') && c.is(i + 1, ok)) { i += 1; }
        i
    };
    if c.get(at) == Some(b'0') && matches!(c.get(at + 1), Some(b'x' | b'X' | b'o' | b'O' | b'b' | b'B')) {
        let ok: fn(u8) -> bool = match c.get(at + 1) {
            Some(b'x' | b'X') => |b| b.is_ascii_hexdigit(),
            Some(b'o' | b'O') => |b| (b'0'..=b'7').contains(&b),
            _ => |b| b == b'0' || b == b'1',
        };
        let end = digits(&mut c, at + 2, ok);
        if end == at + 2 { return c.none(at); }
        let end = if c.get(end) == Some(b'n') { end + 1 } else { end };
        return if c.is(end, ident_char) { c.none(at) } else { c.ok(end) };
    }
    let dec = |b: u8| b.is_ascii_digit();
    let mut i = digits(&mut c, at, dec);
    let int = i > at;
    if int && c.get(i) == Some(b'n') {
        return if c.is(i + 1, ident_char) { c.none(at) } else { c.ok(i + 1) };
    }
    if c.get(i) == Some(b'.') {
        let f = digits(&mut c, i + 1, dec);
        if !int && f == i + 1 { return c.none(at); }
        i = f;
    } else if !int {
        return c.none(at);
    }
    if matches!(c.get(i), Some(b'e' | b'E')) {
        let k = if matches!(c.get(i + 1), Some(b'+' | b'-')) { i + 2 } else { i + 1 };
        let e = digits(&mut c, k, dec);
        if e > k { i = e; }
    }
    if c.is(i, ident_char) { c.none(at) } else { c.ok(i) }
}

/// `/pattern/flags`: classes may hold `/`; no newline.
fn regex(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) != Some(b'/') || matches!(c.get(at + 1), Some(b'/' | b'*')) { return c.none(at); }
    let mut i = at + 1;
    let mut class = false;
    loop {
        match c.get(i) {
            None | Some(b'\n') => return c.none(at),
            Some(b'\\') => i += 2,
            Some(b'[') => { class = true; i += 1; }
            Some(b']') => { class = false; i += 1; }
            Some(b'/') if !class => break,
            Some(b) => i += utf8_len(b),
        }
    }
    i += 1;
    while c.is(i, ident_char) { i += 1; }
    c.ok(i)
}

/// An attribute's string the other scanner does not find: it may hold line
/// breaks, and a backslash is only a backslash.
fn jsx_string(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let Some(q) = c.get(at) else { return c.none(at) };
    let mut i = at + 1;
    loop {
        match c.get(i) {
            None => return c.none(at),
            Some(b) if b == q => return c.ok(i + 1),
            Some(b) => i += utf8_len(b),
        }
    }
}

/// What follows a dash in a JSX name and starts with a digit
/// (`data-1p-ignore`).
fn jsx_name_part(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let mut i = at;
    while c.is(i, ident_char) { i += 1; }
    if i == at { c.none(at) } else { c.ok(i) }
}

/// JSX text: up to a `<` or `{`.
fn jsx_text(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let mut i = at;
    while let Some(b) = c.get(i) {
        if b == b'<' || b == b'{' { break; }
        i += utf8_len(b);
    }
    // Trailing whitespace is padding of what follows.
    while i > at && s[i - 1].is_ascii_whitespace() { i -= 1; }
    if i == at { c.none(at) } else { c.ok(i) }
}
