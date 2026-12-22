//! A compiled grammar: kinds, productions, parse tables and the lexer.

use crate::grammar::{Grammar, GrammarError, KindInfo, Step, Sym};
use crate::lexer::Lexer;
use crate::table::{self, Action, Actions, Tables};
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
    /// A repeat's `A → A A`.
    pub merge: bool,
    /// Reduced only before a token on the same line ([`Grammar::same_line`]).
    pub same_line: bool,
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
    /// Per terminal: split into (first, second, the first's length), the
    /// second [`crate::grammar::ERROR`] to be lexed where it stands, and
    /// whether also where the whole fits ([`Grammar::split_either`]).
    pub(crate) splits: Vec<Option<(Sym, Sym, u32, bool)>>,
    pub(crate) skeleton: Option<SkeletonTokens>,
    /// Per symbol: makes a node (else its children go to the parent).
    pub(crate) visible: Vec<bool>,
    /// The identifier token keywords may be read as ([`crate::Grammar::word`]).
    pub(crate) word: Option<Sym>,
    /// Per terminal: 0, a keyword (1), a contextual keyword (2).
    pub(crate) keywords: Vec<u8>,
    /// The automatic semicolon's symbol, and per terminal: whether it may
    /// precede it on one line ([`crate::Grammar::automatic_semicolon`]).
    pub(crate) asi: Option<Sym>,
    pub(crate) asi_closers: Vec<bool>,
    /// Whether line breaks matter: some rule asks for one, or for none.
    pub(crate) lines: bool,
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
            Prod { lhs: p.lhs, len: p.steps.len() as u16, dynamic: p.dynamic, at, merge: p.merge, same_line: p.same_line }
        }).collect();
        let lines = low.asi.is_some() || low.productions.iter().any(|p| p.same_line);
        let t = low.terminals;
        let mut extra = vec![false; t];
        for &e in &low.extras { if (e as usize) < t { extra[e as usize] = true; } }
        let mut splits = vec![None; t];
        for &(tok, a, b, either) in &low.splits {
            let len = low.literals.iter().find(|(s, _)| *s == a).map_or(1, |(_, text)| text.len() as u32);
            splits[tok as usize] = Some((a, b, len, either));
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
        let mut asi_closers = vec![false; t];
        for &c in low.asi.iter().flat_map(|(_, cs)| cs) { asi_closers[c as usize] = true; }
        let asi = low.asi.as_ref().map(|(a, _)| *a);
        Ok(Language { name: low.name, kinds: low.kinds, fields: low.fields, terminals: t, prods, steps, tables, lexer, extra, splits, skeleton, visible, word: low.word, keywords: low.keywords, asi, asi_closers, lines })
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
    /// The actions on `terminal` in `state` where it stands: a reduction
    /// for the same line (first in its cell) is all there is on that line,
    /// and is not there after a line break.
    #[inline]
    pub(crate) fn actions_here(&self, state: u16, terminal: Sym, newline: bool) -> Actions<'_> {
        let acts = self.tables.actions(state, terminal);
        let Some(Action::Reduce(p)) = acts.first() else { return acts };
        if !self.prods[p as usize].same_line { return acts; }
        if !newline { return Actions::One(Action::Reduce(p)); }
        match acts {
            Actions::Many([_, a]) => Actions::One(*a),
            Actions::Many(m) => Actions::Many(&m[1..]),
            _ => Actions::None,
        }
    }

    /// The compiled language as bytes ([`crate::blob`]): what `build.rs`
    /// writes for the shipped grammars, and what a grammar shipped as a
    /// data file holds. [`Language::from_bytes`] reads it back.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = crate::blob::Writer::default();
        w.out.extend_from_slice(crate::blob::MAGIC);
        w.u32(crate::blob::VERSION);
        w.str(&self.name);
        w.len(self.kinds.len());
        for k in &self.kinds { w.str(&k.name); w.u8(k.named as u8 | (k.visible as u8) << 1); }
        w.len(self.fields.len());
        for f in &self.fields { w.str(f); }
        w.len(self.terminals);
        w.len(self.prods.len());
        for p in &self.prods { w.u16(p.lhs); w.u16(p.len); w.i32(p.dynamic); w.u32(p.at); w.u8(p.merge as u8 | (p.same_line as u8) << 1); }
        w.len(self.steps.len());
        for s in &self.steps { w.u16(s.sym); w.u16(s.field); w.u16(s.alias); }
        self.tables.encode(&mut w);
        self.lexer.encode(&mut w, &self.kinds);
        w.bits(self.extra.iter().copied());
        w.len(self.splits.len());
        for sp in &self.splits {
            match sp {
                None => w.u8(0),
                Some((a, b, n, either)) => { w.u8(1 + *either as u8); w.u16(*a); w.u16(*b); w.u32(*n); }
            }
        }
        match &self.skeleton {
            None => w.u8(0),
            Some(sk) => {
                w.u8(1);
                w.len(sk.depth.len());
                for &d in &sk.depth { w.u8(d as u8); }
                w.bits(sk.after.iter().copied());
                w.u32(sk.at_depth);
            }
        }
        w.bits(self.visible.iter().copied());
        w.u16(self.word.unwrap_or(u16::MAX));
        w.bytes(&self.keywords);
        w.u16(self.asi.unwrap_or(u16::MAX));
        w.bits(self.asi_closers.iter().copied());
        w.out
    }

    /// A language from [`Language::to_bytes`]' bytes, its named tokens
    /// scanned by `scanners` (found by name): no table is built. Damaged
    /// bytes fail here, not in a parse.
    pub fn from_bytes(bytes: &[u8], scanners: &[crate::grammar::TokenScanner]) -> Result<Language, crate::blob::LoadError> {
        use crate::blob::{LoadError, Reader, VERSION};
        if bytes.get(..4) != Some(&crate::blob::MAGIC[..]) { return Err(LoadError::NotALanguage); }
        let mut r = Reader::new(&bytes[4..]);
        let version = r.u32()?;
        if version != VERSION { return Err(LoadError::Version(version)); }
        let name = r.str()?;
        let n = r.len(5)?;
        let mut kinds = Vec::with_capacity(n);
        for _ in 0..n {
            let name = r.str()?;
            let f = r.u8()?;
            kinds.push(KindInfo { name, named: f & 1 != 0, visible: f & 2 != 0 });
        }
        let n = r.len(4)?;
        let mut fields = Vec::with_capacity(n);
        for _ in 0..n { fields.push(r.str()?); }
        let terminals = r.u32()? as usize;
        let n = r.len(13)?;
        let mut prods = Vec::with_capacity(n);
        for _ in 0..n {
            let (lhs, len, dynamic, at, f) = (r.u16()?, r.u16()?, r.i32()?, r.u32()?, r.u8()?);
            prods.push(Prod { lhs, len, dynamic, at, merge: f & 1 != 0, same_line: f & 2 != 0 });
        }
        let n = r.len(6)?;
        let mut steps = Vec::with_capacity(n);
        for _ in 0..n { steps.push(Step { sym: r.u16()?, field: r.u16()?, alias: r.u16()? }); }
        let tables = Tables::decode(&mut r)?;
        let lexer = Lexer::decode(&mut r, terminals, scanners)?;
        let extra = r.bits()?;
        let n = r.len(1)?;
        let mut splits = Vec::with_capacity(n);
        for _ in 0..n {
            splits.push(match r.u8()? {
                0 => None,
                f => Some((r.u16()?, r.u16()?, r.u32()?, f == 2)),
            });
        }
        let skeleton = match r.u8()? {
            0 => None,
            _ => {
                let n = r.len(1)?;
                let mut depth = Vec::with_capacity(n);
                for _ in 0..n { depth.push(r.u8()? as i8); }
                let after = r.bits()?;
                Some(SkeletonTokens { depth, after, at_depth: r.u32()? })
            }
        };
        let visible = r.bits()?;
        let word = match r.u16()? { u16::MAX => None, w => Some(w) };
        let keywords = r.bytes()?.to_vec();
        let asi = match r.u16()? { u16::MAX => None, a => Some(a) };
        let asi_closers = r.bits()?;
        if !r.done() { return Err(LoadError::Corrupt("bytes after the end")); }
        let lines = asi.is_some() || prods.iter().any(|p| p.same_line);
        // Everything the parser indexes by is in range.
        let nsyms = terminals + tables.nonterminals;
        let ok = terminals == tables.terminals
            && kinds.len() >= nsyms
            && visible.len() == nsyms
            && extra.len() == terminals
            && splits.len() == terminals
            && keywords.len() == terminals && keywords.iter().all(|&k| k <= 2)
            && word.is_none_or(|w| (w as usize) < terminals)
            && asi.is_none_or(|a| (a as usize) < nsyms && a as usize >= terminals)
            && asi_closers.len() == terminals
            && splits.iter().flatten().all(|&(a, b, ..)| (a as usize) < terminals && (b as usize) < terminals)
            && skeleton.as_ref().is_none_or(|sk| sk.depth.len() == terminals && sk.after.len() == terminals)
            && prods.iter().all(|p| (p.lhs as usize) < nsyms && p.lhs as usize >= terminals && p.at as usize + p.len as usize <= steps.len())
            && steps.iter().all(|s| (s.sym as usize) < nsyms && (s.alias as usize) < kinds.len() && (s.field as usize) <= fields.len())
            && tables.max_production().is_none_or(|p| (p as usize) < prods.len());
        if !ok { return Err(LoadError::Corrupt("an index out of range")); }
        Ok(Language { name, kinds, fields, terminals, prods, steps, tables, lexer, extra, splits, skeleton, visible, word, keywords, asi, asi_closers, lines })
    }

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
    /// A table cell's actions, for debugging a grammar.
    #[doc(hidden)]
    pub fn debug_cell(&self, state: u16, token: &str) -> alloc::string::String {
        let Some(sym) = self.kind_id(token, false).or_else(|| self.kind_id(token, true)) else { return "no such token".into() };
        alloc::format!("{:?}", self.tables.actions(state, sym))
    }

    /// Whether the grammar has a skeleton (parallel parsing splits it).
    pub fn has_skeleton(&self) -> bool { self.skeleton.is_some() }
    pub(crate) fn prod_steps(&self, p: &Prod) -> &[Step] { &self.steps[p.at as usize..p.at as usize + p.len as usize] }
}
