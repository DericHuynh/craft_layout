//! The grammar DSL: rules written as Rust values, in the shape of
//! tree-sitter's `grammar.js` (`seq`, `choice`, `repeat`, `optional`,
//! `field`, `prec`, `alias`), lowered here to plain productions for the
//! table generator (`table.rs`).
//!
//! - A string is a literal token (`"{"`, `"fn"`); [`s`] names a rule or a
//!   named token. Names starting with `_` are hidden: they make no node,
//!   their children go to the parent.
//! - Named tokens are scanned by a Rust function ([`Scanner`]), not a
//!   regular expression: the scanner says where the token ends and how far
//!   it looked (what an incremental reparse must treat as read).
//! - Lowering flattens `choice` and `optional` into alternatives and turns
//!   each `repeat` into a hidden helper rule `A → A A | x`, as tree-sitter's
//!   `prepare_grammar` does. `A A` reduces left first, so a parse reads the
//!   items left to right; the parser keeps a long list as a balanced tree
//!   of hidden runs, and a run of the old tree (a node of symbol `A`) can
//!   be pushed wherever an `A` is on top (`parser.rs`).

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

/// What a scanner found: the token ends at `end` (exclusive; `end <= at`:
/// no token), and the scanner examined bytes up to `peek` (exclusive;
/// `src.len() + 1` when it looked at the end of the text). A scan that
/// finds nothing still says how far it looked: an edit there may make it
/// find a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scan {
    pub end: usize,
    pub peek: usize,
}

/// A named token's scanner: given the text and a start, what is there.
/// It must examine nothing before `at`.
pub type Scanner = fn(src: &[u8], at: usize) -> Scan;

/// A named token: its name, its scanner, and which bytes it may start
/// with. A shipped grammar lists its tokens so (the grammar and the
/// loading of its compiled tables share the list).
pub type TokenScanner = (&'static str, Scanner, fn(u8) -> bool);

/// How a rule's operators group when precedences tie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Assoc {
    None,
    Left,
    Right,
}

/// A grammar rule, as written.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    /// Nothing.
    Blank,
    /// A literal token, by its text.
    Lit(String),
    /// A rule or named token, by name.
    Sym(String),
    Seq(Vec<Rule>),
    Choice(Vec<Rule>),
    /// Zero or more.
    Repeat(Box<Rule>),
    /// One or more.
    Repeat1(Box<Rule>),
    Optional(Box<Rule>),
    /// The nodes this rule makes are the parent's children under `name`.
    Field(String, Box<Rule>),
    /// The productions this rule makes win shift/reduce and reduce/reduce
    /// conflicts by precedence, then associativity.
    Prec(i32, Assoc, Box<Rule>),
    /// When forked versions of the parse meet, the one whose tree has the
    /// greater sum of these wins.
    Dynamic(i32, Box<Rule>),
    /// The node is shown under another kind (`named`: a named node).
    Alias(String, bool, Box<Rule>),
}

impl From<&str> for Rule {
    fn from(text: &str) -> Rule { Rule::Lit(text.to_string()) }
}

impl From<&String> for Rule {
    fn from(text: &String) -> Rule { Rule::Lit(text.clone()) }
}

/// A rule or named token, by name.
pub fn s(name: &str) -> Rule { Rule::Sym(name.to_string()) }
/// The rules one after the other.
pub fn seq(rules: impl IntoIterator<Item = Rule>) -> Rule { Rule::Seq(rules.into_iter().collect()) }
/// One of the rules.
pub fn choice(rules: impl IntoIterator<Item = Rule>) -> Rule { Rule::Choice(rules.into_iter().collect()) }
/// Zero or more of the rule.
pub fn repeat(rule: impl Into<Rule>) -> Rule { Rule::Repeat(Box::new(rule.into())) }
/// One or more of the rule.
pub fn repeat1(rule: impl Into<Rule>) -> Rule { Rule::Repeat1(Box::new(rule.into())) }
/// The rule or nothing.
pub fn opt(rule: impl Into<Rule>) -> Rule { Rule::Optional(Box::new(rule.into())) }
/// The rule's nodes under a field name.
pub fn field(name: &str, rule: impl Into<Rule>) -> Rule { Rule::Field(name.to_string(), Box::new(rule.into())) }
/// A precedence, no associativity.
pub fn prec(n: i32, rule: impl Into<Rule>) -> Rule { Rule::Prec(n, Assoc::None, Box::new(rule.into())) }
/// A precedence, grouping to the left.
pub fn prec_left(n: i32, rule: impl Into<Rule>) -> Rule { Rule::Prec(n, Assoc::Left, Box::new(rule.into())) }
/// A precedence, grouping to the right.
pub fn prec_right(n: i32, rule: impl Into<Rule>) -> Rule { Rule::Prec(n, Assoc::Right, Box::new(rule.into())) }
/// A dynamic precedence, for forked parses.
pub fn prec_dynamic(n: i32, rule: impl Into<Rule>) -> Rule { Rule::Dynamic(n, Box::new(rule.into())) }
/// The rule's node shown as a named node of kind `name`.
pub fn alias(rule: impl Into<Rule>, name: &str) -> Rule { Rule::Alias(name.to_string(), true, Box::new(rule.into())) }
/// `rule` separated by `sep`, at least one.
pub fn sep1(rule: impl Into<Rule>, sep: &str) -> Rule {
    let rule = rule.into();
    seq([rule.clone(), repeat(seq([Rule::from(sep), rule]))])
}
/// `rule` separated by `sep`, possibly none.
pub fn sep(rule: impl Into<Rule>, sep: &str) -> Rule { opt(sep1(rule, sep)) }

/// `seq` of anything that converts to a rule (string literals included).
#[macro_export]
macro_rules! seq {
    ($($r:expr),* $(,)?) => { $crate::grammar::Rule::Seq(::alloc::vec![$($crate::grammar::Rule::from($r)),*]) };
}

/// `choice` of anything that converts to a rule.
#[macro_export]
macro_rules! choice {
    ($($r:expr),* $(,)?) => { $crate::grammar::Rule::Choice(::alloc::vec![$($crate::grammar::Rule::from($r)),*]) };
}

/// A named token: its scanner, and which bytes it may start with.
#[derive(Clone)]
pub(crate) struct NamedToken {
    pub name: String,
    pub scanner: Scanner,
    pub first: fn(u8) -> bool,
}

/// How the fast skeleton pass splits a text into regions parsed apart:
/// brackets that nest, and the tokens after which, at `depth`, a region
/// may start.
#[derive(Clone, Debug, Default)]
pub struct Skeleton {
    pub open: Vec<String>,
    pub close: Vec<String>,
    pub depth: u32,
    pub after: Vec<String>,
}

/// A grammar being written. [`Grammar::build`] compiles it.
pub struct Grammar {
    pub(crate) name: String,
    pub(crate) rules: Vec<(String, Rule)>,
    /// Rules whose nodes show under another kind's name (a copy of a rule
    /// for another context: `binary_expression_ns` shown as
    /// `binary_expression`).
    pub(crate) shown_as: BTreeMap<String, String>,
    pub(crate) tokens: Vec<NamedToken>,
    pub(crate) extras: Vec<String>,
    pub(crate) whitespace: fn(u8) -> bool,
    pub(crate) splits: Vec<(String, String, String, bool)>,
    pub(crate) skeleton: Option<Skeleton>,
    /// Named tokens shown as anonymous (keywords found by a scanner).
    pub(crate) anonymous: Vec<String>,
    /// Named tokens scanned only where the parser asks for them.
    pub(crate) on_demand: Vec<String>,
    /// The identifier token keywords may be read as, and the keywords
    /// read both ways.
    pub(crate) word: Option<(String, Vec<String>)>,
    /// The automatic semicolon rule, and the tokens it may precede on
    /// one line.
    pub(crate) asi: Option<(String, Vec<String>)>,
    /// The empty rules that hold only where no line break follows.
    pub(crate) same_line: Vec<String>,
}

fn ascii_whitespace(b: u8) -> bool { matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0c) }

impl Grammar {
    /// An empty grammar. The first rule given is the start rule.
    pub fn new(name: &str) -> Grammar {
        Grammar { name: name.to_string(), rules: Vec::new(), shown_as: BTreeMap::new(), tokens: Vec::new(), extras: Vec::new(), whitespace: ascii_whitespace, splits: Vec::new(), skeleton: None, anonymous: Vec::new(), on_demand: Vec::new(), word: None, asi: None, same_line: Vec::new() }
    }
    /// A rule.
    pub fn rule(&mut self, name: &str, rule: impl Into<Rule>) -> &mut Self {
        self.rules.push((name.to_string(), rule.into()));
        self
    }
    /// A rule whose nodes show as kind `kind` (another rule's name): two
    /// rules for one construct in different contexts.
    pub fn rule_as(&mut self, name: &str, kind: &str, rule: impl Into<Rule>) -> &mut Self {
        self.shown_as.insert(name.to_string(), kind.to_string());
        self.rule(name, rule)
    }
    /// Every literal token the rules name so far, in order of first use.
    pub fn literals(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (_, r) in &self.rules { collect_literals(r, &mut out); }
        out
    }
    /// Every named token so far.
    pub fn token_names(&self) -> Vec<String> { self.tokens.iter().map(|t| t.name.clone()).collect() }
    /// A named token, scanned by `scanner` where its first byte passes
    /// `first`.
    pub fn token(&mut self, name: &str, scanner: Scanner, first: fn(u8) -> bool) -> &mut Self {
        self.tokens.push(NamedToken { name: name.to_string(), scanner, first });
        self
    }
    /// Named tokens from a list.
    pub fn tokens(&mut self, list: &[TokenScanner]) -> &mut Self {
        for &(name, scanner, first) in list { self.token(name, scanner, first); }
        self
    }
    /// Named tokens that show as anonymous ones, as keywords do: a
    /// contextual keyword is a scanner that looks past the word for what
    /// follows it (`union` before a name), and is a keyword to queries.
    pub fn anonymous(&mut self, names: &[&str]) -> &mut Self {
        self.anonymous.extend(names.iter().map(|n| n.to_string()));
        self
    }
    /// Named tokens the lexer never finds by itself: where no parse can
    /// take the token lexed but one can take such a token, the parser
    /// scans for it there (a regular expression where `/` cannot divide,
    /// JSX text, the rest of a template string after `}`). Context-free
    /// lexing cannot tell these; the parser's state can.
    pub fn on_demand(&mut self, names: &[&str]) -> &mut Self {
        self.on_demand.extend(names.iter().map(|n| n.to_string()));
        self
    }
    /// The identifier token `name`: a keyword (a literal this token's
    /// scanner reads whole) the parser cannot take is read as `name`
    /// (`x.default`, `{ class: 1 }`). The `contextual` keywords are read
    /// both ways wherever both fit, the parse forking (`get`, `of`,
    /// `async`: names as often as keywords).
    pub fn word(&mut self, name: &str, contextual: &[&str]) -> &mut Self {
        self.word = Some((name.to_string(), contextual.iter().map(|c| c.to_string()).collect()));
        self
    }
    /// The automatic semicolon: `rule` is an empty rule ending a statement
    /// in place of a `;`, which the parser reduces only before a token on
    /// a later line, before one of `closers` (`}`), or at the end.
    pub fn automatic_semicolon(&mut self, rule: &str, closers: &[&str]) -> &mut Self {
        self.asi = Some((rule.to_string(), closers.iter().map(|c| c.to_string()).collect()));
        self
    }
    /// Empty rules the parser reduces only where the next token is on the
    /// same line, and there before anything else that fits: what may go on
    /// with a construct on its line but not on the next (`break label`, a
    /// type's `[]`).
    pub fn same_line(&mut self, rules: &[&str]) -> &mut Self {
        self.same_line.extend(rules.iter().map(|r| r.to_string()));
        self
    }
    /// Tokens that may appear anywhere (comments): each is a leaf of
    /// whatever node is being built around it.
    pub fn extras(&mut self, names: &[&str]) -> &mut Self {
        self.extras.extend(names.iter().map(|n| n.to_string()));
        self
    }
    /// The bytes skipped between tokens (ASCII whitespace by default).
    pub fn whitespace(&mut self, f: fn(u8) -> bool) -> &mut Self {
        self.whitespace = f;
        self
    }
    /// Where `token` is not expected but `first` is, the parser reads it
    /// as `first` then `second` (`>>` closing two generic lists), or, where
    /// `second` is empty, then as what the lexer finds after `first`.
    pub fn split(&mut self, token: &str, first: &str, second: &str) -> &mut Self {
        self.splits.push((token.to_string(), first.to_string(), second.to_string(), false));
        self
    }
    /// As [`Grammar::split`], and read both ways where both fit, the parse
    /// forking (`f<A<B>>(c)`: a call, or a shift between two comparisons).
    pub fn split_either(&mut self, token: &str, first: &str, second: &str) -> &mut Self {
        self.splits.push((token.to_string(), first.to_string(), second.to_string(), true));
        self
    }
    /// The skeleton pass's brackets and region starts (parallel parsing).
    pub fn skeleton(&mut self, open: &[&str], close: &[&str], depth: u32, after: &[&str]) -> &mut Self {
        let v = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect();
        self.skeleton = Some(Skeleton { open: v(open), close: v(close), depth, after: v(after) });
        self
    }
}

/// A grammar that does not compile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GrammarError {
    /// A name used but neither a rule nor a named token.
    Undefined(String),
    /// Two rules or tokens of one name.
    Duplicate(String),
    /// No rules.
    Empty,
    /// More states or symbols than the tables hold.
    TooLarge(String),
}

/// A symbol: terminals first (0 the end of input, 1 an error), then
/// nonterminals (the first of them the augmented start).
pub type Sym = u16;

/// The end of input.
pub const END: Sym = 0;
/// An error: an unknown byte's token, and the kind of error nodes.
pub const ERROR: Sym = 1;

/// One step of a production: its symbol, field (0: none) and alias kind
/// (0: none).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Step {
    pub sym: Sym,
    pub field: u16,
    pub alias: u16,
}

/// A production, lowered.
#[derive(Clone, Debug)]
pub(crate) struct Production {
    pub lhs: Sym,
    pub steps: Vec<Step>,
    pub prec: i32,
    pub assoc: Assoc,
    /// Whether a precedence was given (else `prec` is 0 and loses to any).
    pub has_prec: bool,
    pub dynamic: i32,
    /// A repeat's `A → A A`: the parser joins the two lists (`parser.rs`).
    pub merge: bool,
    /// Reduced only before a token on the same line ([`Grammar::same_line`]).
    pub same_line: bool,
}

/// A node kind: a symbol, or an alias's name.
#[derive(Clone, Debug)]
pub struct KindInfo {
    pub name: String,
    /// Named (a rule or named token) rather than anonymous (a literal).
    pub named: bool,
    /// Shown in trees (not a hidden rule).
    pub visible: bool,
}

/// A grammar lowered to symbols and productions.
pub(crate) struct Lowered {
    pub name: String,
    pub terminals: usize,
    pub kinds: Vec<KindInfo>,
    pub fields: Vec<String>,
    pub productions: Vec<Production>,
    /// Literal tokens: (symbol, text).
    pub literals: Vec<(Sym, String)>,
    /// Named tokens: (symbol, scanner, first byte test).
    pub scanners: Vec<(Sym, Scanner, fn(u8) -> bool)>,
    /// Named tokens scanned only on the parser's request.
    pub on_demand: Vec<Sym>,
    /// The word token, and per terminal: 0, a keyword (1), or a
    /// contextual one (2).
    pub word: Option<Sym>,
    pub keywords: Vec<u8>,
    /// The automatic semicolon rule, and the tokens it may precede on one
    /// line.
    pub asi: Option<(Sym, Vec<Sym>)>,
    pub extras: Vec<Sym>,
    pub whitespace: fn(u8) -> bool,
    pub splits: Vec<(Sym, Sym, Sym, bool)>,
    pub skeleton: Option<(Vec<Sym>, Vec<Sym>, u32, Vec<Sym>)>,
}

/// An alternative of a rule while it is expanded.
#[derive(Clone, Debug)]
struct Alt {
    steps: Vec<Step>,
    prec: Option<(i32, Assoc)>,
    dynamic: i32,
    merge: bool,
}

struct Lowering {
    syms: BTreeMap<String, Sym>,
    /// Each nonterminal's kind, by provisional number.
    nt_kinds: Vec<KindInfo>,
    /// Alias names (and namedness); a step's alias is an index here plus 1.
    alias_kinds: Vec<(String, bool)>,
    fields: Vec<String>,
    literals: Vec<(Sym, String)>,
    rule_of: Vec<Option<Rule>>,
    /// Repeat helpers made, by the rule repeated, so a repeat written
    /// twice makes one helper.
    aux: BTreeMap<Rule, Sym>,
    /// Nonterminal symbols get numbers after every terminal is known; until
    /// then, rules carry provisional numbers from `NT_BASE`.
    pending: Vec<(Sym, Vec<Alt>)>,
}

impl Lowering {
    fn field(&mut self, name: &str) -> u16 {
        if let Some(i) = self.fields.iter().position(|f| f == name) { return i as u16 + 1; }
        self.fields.push(name.to_string());
        self.fields.len() as u16
    }

    fn kind_for_alias(&mut self, name: &str, named: bool) -> u16 {
        if let Some(i) = self.alias_kinds.iter().position(|(n, m)| n == name && *m == named) { return i as u16 + 1; }
        self.alias_kinds.push((name.to_string(), named));
        self.alias_kinds.len() as u16
    }

    fn expand(&mut self, rule: &Rule, owner: &str) -> Result<Vec<Alt>, GrammarError> {
        Ok(match rule {
            Rule::Blank => vec![Alt { steps: Vec::new(), prec: None, dynamic: 0, merge: false }],
            Rule::Lit(text) => {
                let sym = self.syms[&lit_key(text)];
                vec![Alt { steps: vec![Step { sym, field: 0, alias: 0 }], prec: None, dynamic: 0, merge: false }]
            }
            Rule::Sym(name) => {
                let sym = *self.syms.get(name).ok_or_else(|| GrammarError::Undefined(name.clone()))?;
                vec![Alt { steps: vec![Step { sym, field: 0, alias: 0 }], prec: None, dynamic: 0, merge: false }]
            }
            Rule::Seq(parts) => {
                let mut alts = vec![Alt { steps: Vec::new(), prec: None, dynamic: 0, merge: false }];
                for part in parts {
                    let next = self.expand(part, owner)?;
                    let mut out = Vec::with_capacity(alts.len() * next.len());
                    for a in &alts {
                        for b in &next {
                            let mut steps = a.steps.clone();
                            steps.extend_from_slice(&b.steps);
                            // The strongest precedence of the parts holds for the whole.
                            let prec = match (a.prec, b.prec) {
                                (Some(x), Some(y)) => Some(if y.0.abs() > x.0.abs() { y } else { x }),
                                (x, y) => x.or(y),
                            };
                            out.push(Alt { steps, prec, dynamic: a.dynamic + b.dynamic, merge: false });
                        }
                    }
                    alts = out;
                    if alts.len() > 4096 {
                        return Err(GrammarError::TooLarge(format!("rule {owner} expands to over 4096 alternatives")));
                    }
                }
                alts
            }
            Rule::Choice(options) => {
                let mut out = Vec::new();
                for o in options { out.extend(self.expand(o, owner)?); }
                out
            }
            Rule::Optional(inner) => {
                let mut out = self.expand(inner, owner)?;
                out.push(Alt { steps: Vec::new(), prec: None, dynamic: 0, merge: false });
                out
            }
            Rule::Repeat(inner) => self.expand(&Rule::Optional(Box::new(Rule::Repeat1(inner.clone()))), owner)?,
            Rule::Repeat1(inner) => {
                let sym = match self.aux.get(&**inner) {
                    Some(&sym) => sym,
                    None => {
                        let n = self.aux.len();
                        let name = format!("{owner}_repeat{n}");
                        let sym = NT_BASE + self.rule_of.len() as Sym;
                        self.rule_of.push(None);
                        self.syms.insert(name.clone(), sym);
                        self.nt_kinds.push(KindInfo { name, named: false, visible: false });
                        self.aux.insert((**inner).clone(), sym);
                        let body = self.expand(inner, owner)?;
                        // A → A A, reduced first where an item could also
                        // start: the items are read left to right.
                        let mut alts = vec![Alt { steps: vec![Step { sym, field: 0, alias: 0 }; 2], prec: Some((0, Assoc::Left)), dynamic: 0, merge: true }];
                        // A → x
                        alts.extend(body.iter().cloned());
                        self.pending.push((sym, alts));
                        sym
                    }
                };
                vec![Alt { steps: vec![Step { sym, field: 0, alias: 0 }], prec: None, dynamic: 0, merge: false }]
            }
            Rule::Field(name, inner) => {
                let f = self.field(name);
                let mut alts = self.expand(inner, owner)?;
                for a in &mut alts { for s in &mut a.steps { if s.field == 0 { s.field = f; } } }
                alts
            }
            Rule::Prec(n, assoc, inner) => {
                let mut alts = self.expand(inner, owner)?;
                for a in &mut alts { a.prec = Some((*n, *assoc)); }
                alts
            }
            Rule::Dynamic(n, inner) => {
                let mut alts = self.expand(inner, owner)?;
                for a in &mut alts { a.dynamic += *n; }
                alts
            }
            Rule::Alias(name, named, inner) => {
                let k = self.kind_for_alias(name, *named);
                let mut alts = self.expand(inner, owner)?;
                for a in &mut alts { for s in &mut a.steps { s.alias = k; } }
                alts
            }
        })
    }
}

/// Nonterminals are numbered from here while terminals are still being
/// found, then renumbered.
const NT_BASE: Sym = 0x8000;

fn lit_key(text: &str) -> String { format!("\u{0}lit:{text}") }

fn collect_literals(rule: &Rule, out: &mut Vec<String>) {
    match rule {
        Rule::Lit(t) => if !out.contains(t) { out.push(t.clone()) },
        Rule::Blank | Rule::Sym(_) => {}
        Rule::Seq(rs) | Rule::Choice(rs) => for r in rs { collect_literals(r, out) },
        Rule::Repeat(r) | Rule::Repeat1(r) | Rule::Optional(r) | Rule::Field(_, r) | Rule::Prec(_, _, r) | Rule::Dynamic(_, r) | Rule::Alias(_, _, r) => collect_literals(r, out),
    }
}

impl Grammar {
    /// The grammar as symbols and productions.
    pub(crate) fn lower(&self) -> Result<Lowered, GrammarError> {
        if self.rules.is_empty() { return Err(GrammarError::Empty); }
        let mut kinds = vec![
            KindInfo { name: "end".to_string(), named: false, visible: false },
            KindInfo { name: "ERROR".to_string(), named: true, visible: true },
        ];
        let mut syms = BTreeMap::new();
        // Terminals: literals in order of first use, named tokens, and
        // the literals only extras, splits or the skeleton name.
        let mut lits = Vec::new();
        for (_, r) in &self.rules { collect_literals(r, &mut lits); }
        for (_, a, b, _) in &self.splits {
            for t in [a, b] { if !t.is_empty() && !lits.contains(t) && !self.tokens.iter().any(|n| &n.name == t) { lits.push(t.clone()) } }
        }
        let mut literals = Vec::new();
        for t in &lits {
            let sym = kinds.len() as Sym;
            kinds.push(KindInfo { name: t.clone(), named: false, visible: true });
            syms.insert(lit_key(t), sym);
            literals.push((sym, t.clone()));
        }
        // Split tokens not used in rules (`>>` may be an operator, or
        // only ever split) are terminals too.
        for (t, ..) in &self.splits {
            if !syms.contains_key(&lit_key(t)) && !self.tokens.iter().any(|n| &n.name == t) {
                let sym = kinds.len() as Sym;
                kinds.push(KindInfo { name: t.clone(), named: false, visible: true });
                syms.insert(lit_key(t), sym);
                literals.push((sym, t.clone()));
            }
        }
        let mut scanners = Vec::new();
        for tok in &self.tokens {
            if syms.contains_key(&tok.name) { return Err(GrammarError::Duplicate(tok.name.clone())); }
            let sym = kinds.len() as Sym;
            kinds.push(KindInfo { name: tok.name.clone(), named: !tok.name.starts_with('_') && !self.anonymous.contains(&tok.name), visible: true });
            syms.insert(tok.name.clone(), sym);
            scanners.push((sym, tok.scanner, tok.first));
        }
        let terminals = kinds.len();
        // Rules: provisional numbers.
        let mut low = Lowering { syms, nt_kinds: Vec::new(), alias_kinds: Vec::new(), fields: Vec::new(), literals, rule_of: Vec::new(), aux: BTreeMap::new(), pending: Vec::new() };
        // The augmented start.
        low.rule_of.push(None);
        low.nt_kinds.push(KindInfo { name: "start".to_string(), named: false, visible: false });
        for (name, rule) in &self.rules {
            if low.syms.contains_key(name) { return Err(GrammarError::Duplicate(name.clone())); }
            let sym = NT_BASE + low.rule_of.len() as Sym;
            low.syms.insert(name.clone(), sym);
            low.rule_of.push(Some(rule.clone()));
            let shown = self.shown_as.get(name).unwrap_or(name);
            low.nt_kinds.push(KindInfo { name: shown.clone(), named: true, visible: !name.starts_with('_') });
        }
        let rule_count = low.rule_of.len();
        let mut alts_of: Vec<(Sym, Vec<Alt>)> = Vec::new();
        alts_of.push((NT_BASE, vec![Alt { steps: vec![Step { sym: NT_BASE + 1, field: 0, alias: 0 }], prec: None, dynamic: 0, merge: false }]));
        for i in 1..rule_count {
            let rule = low.rule_of[i].clone().unwrap();
            let owner = self.rules[i - 1].0.trim_start_matches('_').to_string();
            let alts = low.expand(&rule, &owner)?;
            alts_of.push((NT_BASE + i as Sym, alts));
        }
        alts_of.extend(core::mem::take(&mut low.pending));
        let nonterminals = low.rule_of.len();
        let total_syms = terminals + nonterminals;
        if total_syms + low.alias_kinds.len() >= 0x7000 { return Err(GrammarError::TooLarge("too many symbols".to_string())); }
        let renumber = |s: Sym| -> Sym { if s >= NT_BASE { terminals as Sym + (s - NT_BASE) } else { s } };
        // Kinds: the symbols', then aliases' that name no visible symbol.
        let mut final_kinds = kinds;
        final_kinds.extend(low.nt_kinds.iter().cloned());
        let mut alias_final = Vec::with_capacity(low.alias_kinds.len());
        for (name, named) in &low.alias_kinds {
            match final_kinds.iter().position(|f| &f.name == name && f.named == *named && f.visible) {
                Some(i) => alias_final.push(i as u16),
                None => {
                    final_kinds.push(KindInfo { name: name.clone(), named: *named, visible: true });
                    alias_final.push((final_kinds.len() - 1) as u16);
                }
            }
        }
        let alias_of = |a: u16| -> u16 { if a == 0 { 0 } else { alias_final[a as usize - 1] } };
        let mut productions = Vec::new();
        alts_of.sort_by_key(|(s, _)| *s);
        for (lhs, alts) in alts_of {
            for a in alts {
                let (prec, assoc, has_prec) = match a.prec { Some((p, s)) => (p, s, true), None => (0, Assoc::None, false) };
                productions.push(Production {
                    lhs: renumber(lhs),
                    steps: a.steps.iter().map(|s| Step { sym: renumber(s.sym), field: s.field, alias: alias_of(s.alias) }).collect(),
                    prec,
                    assoc,
                    has_prec,
                    dynamic: a.dynamic,
                    merge: a.merge,
                    same_line: false,
                });
            }
        }
        let resolve = |name: &str| -> Result<Sym, GrammarError> {
            low.syms.get(name).or_else(|| low.syms.get(&lit_key(name))).copied().map(renumber).ok_or_else(|| GrammarError::Undefined(name.to_string()))
        };
        let extras = self.extras.iter().map(|e| resolve(e)).collect::<Result<Vec<_>, _>>()?;
        let lit = |name: &str| -> Result<Sym, GrammarError> {
            low.syms.get(&lit_key(name)).or_else(|| low.syms.get(name)).copied().map(renumber).ok_or_else(|| GrammarError::Undefined(name.to_string()))
        };
        let splits = self.splits.iter().map(|(t, a, b, either)| Ok((lit(t)?, lit(a)?, if b.is_empty() { ERROR } else { lit(b)? }, *either))).collect::<Result<Vec<_>, GrammarError>>()?;
        let skeleton = match &self.skeleton {
            None => None,
            Some(sk) => {
                let v = |xs: &Vec<String>| xs.iter().map(|x| lit(x)).collect::<Result<Vec<_>, _>>();
                Some((v(&sk.open)?, v(&sk.close)?, sk.depth, v(&sk.after)?))
            }
        };
        let on_demand = self.on_demand.iter().map(|n| {
            if !self.tokens.iter().any(|t| &t.name == n) { return Err(GrammarError::Undefined(n.clone())); }
            resolve(n)
        }).collect::<Result<Vec<_>, _>>()?;
        let mut keywords = vec![0u8; terminals];
        let word = match &self.word {
            None => None,
            Some((name, contextual)) => {
                let w = resolve(name)?;
                let tok = self.tokens.iter().find(|t| &t.name == name).ok_or_else(|| GrammarError::Undefined(name.clone()))?;
                for (sym, text) in &low.literals {
                    let sym = renumber(*sym);
                    if (sym as usize) < terminals && (tok.scanner)(text.as_bytes(), 0).end == text.len() {
                        keywords[sym as usize] = if contextual.contains(text) { 2 } else { 1 };
                    }
                }
                for c in contextual {
                    if !low.literals.iter().any(|(_, t)| t == c) { return Err(GrammarError::Undefined(c.clone())); }
                }
                Some(w)
            }
        };
        let asi = match &self.asi {
            None => None,
            Some((rule, closers)) => Some((resolve(rule)?, closers.iter().map(|c| lit(c)).collect::<Result<Vec<_>, _>>()?)),
        };
        for name in &self.same_line {
            let sym = resolve(name)?;
            for p in productions.iter_mut().filter(|p| p.lhs == sym) { p.same_line = true; }
        }
        Ok(Lowered {
            name: self.name.clone(),
            terminals,
            kinds: final_kinds,
            fields: low.fields,
            productions,
            literals: low.literals,
            scanners,
            on_demand,
            word,
            keywords,
            asi,
            extras,
            whitespace: self.whitespace,
            splits,
            skeleton,
        })
    }
}
