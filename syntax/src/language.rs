//! A compiled grammar: kinds, productions, parse tables and the lexer.

use crate::grammar::{Grammar, GrammarError, KindInfo, Step, Sym};
use crate::lexer::Lexer;
use crate::table::{self, Tables};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// A production as the parser needs it.
pub(crate) struct Prod {
    pub lhs: Sym,
    pub len: u16,
    pub dynamic: i32,
    /// Its steps' fields and aliases: `steps[at..at + len]`.
    pub at: u32,
}

/// The skeleton pass's tokens, by symbol.
pub(crate) struct SkeletonTokens {
    /// +1 opens, -1 closes, 0 neither.
    pub depth: Vec<i8>,
    pub after: Vec<bool>,
    pub at_depth: u32,
}

/// A grammar compiled to tables: what a parser runs.
pub struct Language {
    pub(crate) name: String,
    pub(crate) kinds: Vec<KindInfo>,
    pub(crate) fields: Vec<String>,
    pub(crate) terminals: usize,
    pub(crate) prods: Vec<Prod>,
    pub(crate) steps: Vec<Step>,
    pub(crate) tables: Tables,
    pub(crate) lexer: Lexer,
    /// Per terminal: an extra.
    pub(crate) extra: Vec<bool>,
    /// Per terminal: split into (first, second, the first's length).
    pub(crate) splits: Vec<Option<(Sym, Sym, u32)>>,
    pub(crate) skeleton: Option<SkeletonTokens>,
    /// Per symbol: makes a node (else its children go to the parent).
    pub(crate) visible: Vec<bool>,
}

impl Grammar {
    /// Compiles the grammar: productions, LALR(1) tables, lexer.
    pub fn build(&self) -> Result<Language, GrammarError> {
        let low = self.lower()?;
        let tables = table::build(&low, None)?;
        let lexer = Lexer::new(&low);
        let mut steps = Vec::new();
        let prods = low.productions.iter().map(|p| {
            let at = steps.len() as u32;
            steps.extend_from_slice(&p.steps);
            Prod { lhs: p.lhs, len: p.steps.len() as u16, dynamic: p.dynamic, at }
        }).collect();
        let t = low.terminals;
        let mut extra = vec![false; t];
        for &e in &low.extras { if (e as usize) < t { extra[e as usize] = true; } }
        let mut splits = vec![None; t];
        for &(tok, a, b) in &low.splits {
            let len = low.literals.iter().find(|(s, _)| *s == a).map_or(1, |(_, text)| text.len() as u32);
            splits[tok as usize] = Some((a, b, len));
        }
        let skeleton = low.skeleton.as_ref().map(|(open, close, d, after)| {
            let mut depth = vec![0i8; t];
            for &o in open { depth[o as usize] = 1; }
            for &c in close { depth[c as usize] = -1; }
            let mut aft = vec![false; t];
            for &a in after { aft[a as usize] = true; }
            SkeletonTokens { depth, after: aft, at_depth: *d }
        });
        let nsyms = t + tables.nonterminals;
        let visible = (0..nsyms).map(|s| low.kinds[s].visible).collect();
        Ok(Language { name: low.name, kinds: low.kinds, fields: low.fields, terminals: t, prods, steps, tables, lexer, extra, splits, skeleton, visible })
    }
}

impl Grammar {
    /// The table cells precedence did not settle, each with its state's
    /// items: for tuning a grammar.
    pub fn conflict_report(&self) -> Result<String, GrammarError> {
        let low = self.lower()?;
        let mut out = String::new();
        table::build(&low, Some(&mut out))?;
        Ok(out)
    }
}

impl Language {
    /// The grammar's name.
    pub fn name(&self) -> &str { &self.name }
    /// How many node kinds (symbols, then aliases).
    pub fn kind_count(&self) -> usize { self.kinds.len() }
    /// A kind's name.
    pub fn kind_name(&self, kind: u16) -> &str { &self.kinds[kind as usize].name }
    /// Whether a kind is named (a rule or named token) rather than a
    /// literal.
    pub fn is_named(&self, kind: u16) -> bool { self.kinds[kind as usize].named }
    /// Whether a kind shows in trees.
    pub fn is_visible(&self, kind: u16) -> bool { self.kinds[kind as usize].visible }
    /// The visible kind of a name: named kinds when `named`, else
    /// literals.
    pub fn kind_id(&self, name: &str, named: bool) -> Option<u16> {
        self.kinds.iter().position(|k| k.name == name && k.named == named && k.visible).map(|i| i as u16)
    }
    /// Every visible kind of a name (rules shown as another's name share
    /// it).
    pub fn kind_ids(&self, name: &str, named: bool) -> alloc::vec::Vec<u16> {
        self.kinds.iter().enumerate().filter(|(_, k)| k.name == name && k.named == named && k.visible).map(|(i, _)| i as u16).collect()
    }
    /// A field's number (from 1).
    pub fn field_id(&self, name: &str) -> Option<u16> { self.fields.iter().position(|f| f == name).map(|i| i as u16 + 1) }
    /// A field's name (`0`: none).
    pub fn field_name(&self, field: u16) -> Option<&str> { if field == 0 { None } else { self.fields.get(field as usize - 1).map(String::as_str) } }
    /// How many parse states.
    pub fn states(&self) -> usize { self.tables.states }
    /// How many table cells precedence left with several actions (where
    /// the parser forks).
    pub fn conflicts(&self) -> usize { self.tables.conflicts }
    /// How many productions.
    pub fn productions(&self) -> usize { self.prods.len() }
    /// Whether the grammar has a skeleton (parallel parsing splits it).
    pub fn has_skeleton(&self) -> bool { self.skeleton.is_some() }
    pub(crate) fn prod_steps(&self, p: &Prod) -> &[Step] { &self.steps[p.at as usize..p.at as usize + p.len as usize] }
}
