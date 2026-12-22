//! The table generator: LALR(1) parse tables from lowered productions.
//!
//! LR(0) states first (kernels interned, closures computed on demand),
//! then LALR(1) lookaheads by the dragon book's method: each kernel item's
//! LR(1) closure with a stand-in lookahead `#` tells which lookaheads it
//! generates for the items it leads to (spontaneously) and which it passes
//! on (`#` reached them); passing them on to a fixed point gives every
//! kernel item its lookaheads.
//!
//! Conflicts are settled by precedence and associativity as tree-sitter
//! settles them (a reduction against the precedences of the items that
//! would shift; reductions against each other). What precedence does not
//! settle stays in the table as several actions: the parser forks there
//! (GLR) and keeps the versions that survive.

use crate::grammar::{Assoc, Lowered, Production, Sym, END};
use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

/// One parse action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Shift(u16),
    Reduce(u32),
    Accept,
    /// An extra (a comment): shifted where it is, the state unchanged.
    ShiftExtra,
}

const TAG_SHIFT: u32 = 1 << 29;
const TAG_REDUCE: u32 = 2 << 29;
const TAG_MULTI: u32 = 3 << 29;
const TAG_ACCEPT: u32 = 4 << 29;
const TAG_EXTRA: u32 = 5 << 29;
const TAG_MASK: u32 = 7 << 29;

impl Action {
    fn encode(self) -> u32 {
        match self {
            Action::Shift(s) => TAG_SHIFT | s as u32,
            Action::Reduce(p) => TAG_REDUCE | p,
            Action::Accept => TAG_ACCEPT,
            Action::ShiftExtra => TAG_EXTRA,
        }
    }
    fn decode(x: u32) -> Action {
        match x & TAG_MASK {
            TAG_SHIFT => Action::Shift((x & !TAG_MASK) as u16),
            TAG_REDUCE => Action::Reduce(x & !TAG_MASK),
            TAG_ACCEPT => Action::Accept,
            _ => Action::ShiftExtra,
        }
    }
}

/// The parse tables.
pub(crate) struct Tables {
    pub states: usize,
    pub terminals: usize,
    pub nonterminals: usize,
    /// `[state * terminals + terminal]`: 0 none, else an encoded action or
    /// an index into `multi`.
    action: Vec<u32>,
    multi: Vec<Vec<Action>>,
    /// `[state * nonterminals + (symbol - terminals)]`: the state after a
    /// nonterminal, `u16::MAX` none.
    goto: Vec<u16>,
    /// How many table cells kept more than one action.
    pub conflicts: usize,
}

/// The actions of one table cell.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Actions<'t> {
    None,
    One(Action),
    Many(&'t [Action]),
}

impl Actions<'_> {
    pub fn first(&self) -> Option<Action> {
        match *self { Actions::None => None, Actions::One(a) => Some(a), Actions::Many(m) => m.first().copied() }
    }
}

impl Tables {
    #[inline]
    pub fn actions(&self, state: u16, terminal: Sym) -> Actions<'_> {
        let x = self.action[state as usize * self.terminals + terminal as usize];
        if x == 0 { return Actions::None; }
        if x & TAG_MASK == TAG_MULTI { return Actions::Many(&self.multi[(x & !TAG_MASK) as usize]); }
        Actions::One(Action::decode(x))
    }
    #[inline]
    pub fn goto(&self, state: u16, nonterminal: Sym) -> u16 {
        self.goto[state as usize * self.nonterminals + nonterminal as usize - self.terminals]
    }
    /// Whether `terminal` has any action in `state`.
    #[inline]
    pub fn has_action(&self, state: u16, terminal: Sym) -> bool { self.action[state as usize * self.terminals + terminal as usize] != 0 }
}

impl Tables {
    /// The tables as sparse rows (each distinct row once).
    pub(crate) fn encode(&self, w: &mut crate::blob::Writer) {
        w.len(self.states);
        w.len(self.terminals);
        w.len(self.nonterminals);
        w.len(self.conflicts);
        encode_rows(w, self.states, self.terminals, |i| self.action[i], |w, x| w.u32(x), 0);
        encode_rows(w, self.states, self.nonterminals, |i| self.goto[i], |w, x| w.u16(x), u16::MAX);
        w.len(self.multi.len());
        for m in &self.multi {
            w.len(m.len());
            for a in m { w.u32(a.encode()); }
        }
    }

    /// Tables written by [`Tables::encode`].
    pub(crate) fn decode(r: &mut crate::blob::Reader) -> Result<Tables, crate::blob::LoadError> {
        use crate::blob::LoadError;
        let states = r.u32()? as usize;
        let terminals = r.u32()? as usize;
        let nonterminals = r.u32()? as usize;
        let conflicts = r.u32()? as usize;
        if states >= u16::MAX as usize || terminals + nonterminals >= 0x8000 { return Err(LoadError::Corrupt("table sizes")); }
        let action = decode_rows(r, states, terminals, |r| r.u32(), 0u32, 4)?;
        let goto = decode_rows(r, states, nonterminals, |r| r.u16(), u16::MAX, 2)?;
        let n = r.len(2)?;
        let mut multi = Vec::with_capacity(n);
        for _ in 0..n {
            let k = r.len(4)?;
            let mut m = Vec::with_capacity(k);
            for _ in 0..k { m.push(Action::decode(r.u32()?)); }
            multi.push(m);
        }
        // Every cell names a state, production or multi entry in range.
        for &x in &action {
            let ok = match x & TAG_MASK {
                0 => x == 0,
                TAG_SHIFT => ((x & !TAG_MASK) as usize) < states,
                TAG_MULTI => ((x & !TAG_MASK) as usize) < multi.len(),
                TAG_REDUCE | TAG_ACCEPT | TAG_EXTRA => true,
                _ => false,
            };
            if !ok { return Err(LoadError::Corrupt("an action")); }
        }
        if goto.iter().any(|&g| g != u16::MAX && g as usize >= states) { return Err(LoadError::Corrupt("a goto")); }
        Ok(Tables { states, terminals, nonterminals, action, multi, goto, conflicts })
    }

    /// The highest production any reduction names (checked against the
    /// productions when a language is read).
    pub(crate) fn max_production(&self) -> Option<u32> {
        let one = |a: Action| if let Action::Reduce(p) = a { Some(p) } else { None };
        let cells = self.action.iter().filter(|&&x| x & TAG_MASK == TAG_REDUCE).map(|&x| x & !TAG_MASK);
        let multi = self.multi.iter().flatten().filter_map(|&a| one(a));
        cells.chain(multi).max()
    }
}

/// A dense table (`rows × width`, `none` the empty cell) as its distinct
/// rows, each the (column, value) of its cells, and each row's index.
/// Writes a `rows` x `width` table whose empty cells hold `none`. Equal
/// rows are written once. A row is its filled columns, as a list or a
/// bitset (whichever is smaller), then its most common value, then the
/// cells that differ from it: an LALR row mostly repeats one reduction.
fn encode_rows<T: Copy + PartialEq>(w: &mut crate::blob::Writer, rows: usize, width: usize, cell: impl Fn(usize) -> T, put: impl Fn(&mut crate::blob::Writer, T), none: T) {
    let mut distinct: Vec<Vec<(u16, T)>> = Vec::new();
    let mut index: BTreeMap<Vec<u8>, u32> = BTreeMap::new();
    let mut of_row = Vec::with_capacity(rows);
    for s in 0..rows {
        let row: Vec<(u16, T)> = (0..width).filter_map(|c| { let x = cell(s * width + c); (x != none).then_some((c as u16, x)) }).collect();
        // Rows are compared by their bytes.
        let mut key = crate::blob::Writer::default();
        for &(c, x) in &row { key.u16(c); put(&mut key, x); }
        let n = distinct.len() as u32;
        let i = *index.entry(key.out).or_insert_with(|| { distinct.push(row); n });
        of_row.push(i);
    }
    w.len(distinct.len());
    for row in &distinct {
        w.len(row.len());
        let Some(&(_, first)) = row.first() else { continue };
        if row.len() * 16 <= width {
            w.u8(0);
            for &(c, _) in row { w.u16(c); }
        } else {
            w.u8(1);
            let mut filled = vec![false; width];
            for &(c, _) in row { filled[c as usize] = true; }
            w.bits(filled.into_iter());
        }
        let mut common = first;
        let mut most = 0;
        for &(_, x) in row {
            let k = row.iter().filter(|&&(_, y)| y == x).count();
            if k > most { most = k; common = x; }
        }
        put(w, common);
        let odd: Vec<(usize, T)> = row.iter().enumerate().filter(|(_, (_, x))| *x != common).map(|(i, &(_, x))| (i, x)).collect();
        w.len(odd.len());
        for (i, x) in odd { w.u16(i as u16); put(w, x); }
    }
    for i in of_row { w.u32(i); }
}

/// A table written by [`encode_rows`].
fn decode_rows<T: Copy>(r: &mut crate::blob::Reader, rows: usize, width: usize, get: impl Fn(&mut crate::blob::Reader) -> Result<T, crate::blob::LoadError>, none: T, size: usize) -> Result<Vec<T>, crate::blob::LoadError> {
    use crate::blob::LoadError;
    let n = r.len(4)?;
    let mut distinct: Vec<Vec<(u16, T)>> = Vec::with_capacity(n);
    for _ in 0..n {
        let k = r.u32()? as usize;
        if k > width { return Err(LoadError::Corrupt("a table row's length")); }
        if k == 0 { distinct.push(Vec::new()); continue; }
        let cols: Vec<u16> = match r.u8()? {
            0 => {
                let mut cols = Vec::with_capacity(k);
                for _ in 0..k {
                    let c = r.u16()?;
                    if c as usize >= width { return Err(LoadError::Corrupt("a table column")); }
                    cols.push(c);
                }
                cols
            }
            1 => {
                let bits = r.bits()?;
                if bits.len() != width { return Err(LoadError::Corrupt("a table row's width")); }
                bits.iter().enumerate().filter(|(_, b)| **b).map(|(c, _)| c as u16).collect()
            }
            _ => return Err(LoadError::Corrupt("a table row's form")),
        };
        if cols.len() != k { return Err(LoadError::Corrupt("a table row's length")); }
        let common = get(r)?;
        let mut row: Vec<(u16, T)> = cols.into_iter().map(|c| (c, common)).collect();
        let odd = r.len(2 + size)?;
        for _ in 0..odd {
            let i = r.u16()? as usize;
            let x = get(r)?;
            row.get_mut(i).ok_or(LoadError::Corrupt("a table cell"))?.1 = x;
        }
        distinct.push(row);
    }
    let mut out = vec![none; rows * width];
    for s in 0..rows {
        let i = r.u32()? as usize;
        let row = distinct.get(i).ok_or(LoadError::Corrupt("a table row"))?;
        for &(c, x) in row { out[s * width + c as usize] = x; }
    }
    Ok(out)
}

/// A set of terminals, plus one bit (`terminals`) standing for `#`.
#[derive(Clone, PartialEq, Eq)]
struct Bits(Vec<u64>);

impl Bits {
    fn new(n: usize) -> Bits { Bits(vec![0; n.div_ceil(64)]) }
    #[inline]
    fn set(&mut self, i: usize) { self.0[i / 64] |= 1 << (i % 64); }
    #[inline]
    fn has(&self, i: usize) -> bool { self.0[i / 64] & (1 << (i % 64)) != 0 }
    /// Adds `o`'s bits; whether any was new.
    fn or(&mut self, o: &Bits) -> bool {
        let mut changed = false;
        for (a, b) in self.0.iter_mut().zip(&o.0) {
            let n = *a | *b;
            changed |= n != *a;
            *a = n;
        }
        changed
    }
    /// Adds `o`'s bits but `skip`; whether any was new.
    fn or_without(&mut self, o: &Bits, skip: usize) -> bool {
        let mut changed = false;
        for (i, (a, b)) in self.0.iter_mut().zip(&o.0).enumerate() {
            let b = if i == skip / 64 { *b & !(1 << (skip % 64)) } else { *b };
            let n = *a | b;
            changed |= n != *a;
            *a = n;
        }
        changed
    }
    fn clear(&mut self) { for w in &mut self.0 { *w = 0 } }
    fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().enumerate().flat_map(|(i, &w)| {
            let mut w = w;
            core::iter::from_fn(move || {
                if w == 0 { return None; }
                let b = w.trailing_zeros() as usize;
                w &= w - 1;
                Some(i * 64 + b)
            })
        })
    }
}

/// An LR(0) item: a production and a place in it.
type Item = u32;
const DOT_BITS: u32 = 8;
fn item(prod: usize, dot: usize) -> Item { ((prod as u32) << DOT_BITS) | dot as u32 }
fn prod_of(i: Item) -> usize { (i >> DOT_BITS) as usize }
fn dot_of(i: Item) -> usize { (i & ((1 << DOT_BITS) - 1)) as usize }

struct Gen<'g> {
    g: &'g Lowered,
    t: usize,
    nsyms: usize,
    /// Productions of each nonterminal (by `symbol - t`).
    prods_of: Vec<Vec<usize>>,
    nullable: Vec<bool>,
    first: Vec<Bits>,
}

impl Gen<'_> {
    fn is_nt(&self, s: Sym) -> bool { s as usize >= self.t }
    fn next_sym(&self, i: Item) -> Option<Sym> { self.g.productions[prod_of(i)].steps.get(dot_of(i)).map(|s| s.sym) }

    /// FIRST of `steps[from..]` into `out`; whether that suffix is nullable.
    fn first_of(&self, p: &Production, from: usize, out: &mut Bits) -> bool {
        for s in &p.steps[from..] {
            let s = s.sym as usize;
            if s < self.t { out.set(s); return false; }
            out.or(&self.first[s - self.t]);
            if !self.nullable[s - self.t] { return false; }
        }
        true
    }

    fn compute_first(&mut self) {
        let n = self.nsyms - self.t;
        self.nullable = vec![false; n];
        self.first = vec![Bits::new(self.t + 1); n];
        loop {
            let mut changed = false;
            for p in &self.g.productions {
                let lhs = p.lhs as usize - self.t;
                let mut all_nullable = true;
                for s in &p.steps {
                    let s = s.sym as usize;
                    if s < self.t {
                        if !self.first[lhs].has(s) { self.first[lhs].set(s); changed = true; }
                        all_nullable = false;
                        break;
                    }
                    let f = self.first[s - self.t].clone();
                    changed |= self.first[lhs].or(&f);
                    if !self.nullable[s - self.t] { all_nullable = false; break; }
                }
                if all_nullable && !self.nullable[lhs] { self.nullable[lhs] = true; changed = true; }
            }
            if !changed { break; }
        }
    }

    /// The LR(0) closure of a kernel.
    fn closure(&self, kernel: &[Item], seen: &mut [u32], stamp: u32) -> Vec<Item> {
        let mut out: Vec<Item> = kernel.to_vec();
        let mut i = 0;
        while i < out.len() {
            if let Some(s) = self.next_sym(out[i]) && self.is_nt(s) {
                let nt = s as usize - self.t;
                if seen[nt] != stamp {
                    seen[nt] = stamp;
                    for &p in &self.prods_of[nt] { out.push(item(p, 0)); }
                }
            }
            i += 1;
        }
        out
    }

    /// The lookaheads of the closure's start items, per nonterminal, from
    /// the kernel items' lookaheads (`seeds`): `la[nt]` holds for every
    /// item `nt → . γ`. `touched` lists the nonterminals set.
    fn closure_lookaheads(&self, kernel: &[Item], seeds: &[&Bits], la: &mut [Bits], touched: &mut Vec<usize>, in_list: &mut [bool]) {
        let mut work: Vec<usize> = Vec::new();
        let mut queued = vec![false; la.len()];
        let mut tmp = Bits::new(self.t + 1);
        for (k, &it) in kernel.iter().enumerate() {
            let p = &self.g.productions[prod_of(it)];
            let d = dot_of(it);
            let Some(s) = p.steps.get(d) else { continue };
            if !self.is_nt(s.sym) { continue; }
            let nt = s.sym as usize - self.t;
            tmp.clear();
            if self.first_of(p, d + 1, &mut tmp) { tmp.or(seeds[k]); }
            if !in_list[nt] { in_list[nt] = true; touched.push(nt); }
            la[nt].or(&tmp);
            if !queued[nt] { queued[nt] = true; work.push(nt); }
        }
        while let Some(b) = work.pop() {
            queued[b] = false;
            for &pi in &self.prods_of[b] {
                let p = &self.g.productions[pi];
                let Some(s) = p.steps.first() else { continue };
                if !self.is_nt(s.sym) { continue; }
                let c = s.sym as usize - self.t;
                tmp.clear();
                if self.first_of(p, 1, &mut tmp) { let lb = la[b].clone(); tmp.or(&lb); }
                if !in_list[c] { in_list[c] = true; touched.push(c); }
                if la[c].or(&tmp) && !queued[c] { queued[c] = true; work.push(c); }
            }
        }
    }
}

/// Builds the tables; also the precedence conflicts left to forking.
pub(crate) fn build(g: &Lowered, mut report: Option<&mut alloc::string::String>) -> Result<Tables, crate::grammar::GrammarError> {
    let t = g.terminals;
    // Nonterminals: the symbols past the terminals up to the highest lhs
    // (every nonterminal has productions).
    let nts = g.productions.iter().map(|p| p.lhs as usize + 1).max().unwrap_or(t) - t;
    let nsyms = t + nts;
    let mut g8 = Gen { g, t, nsyms, prods_of: vec![Vec::new(); nts], nullable: Vec::new(), first: Vec::new() };
    for (i, p) in g.productions.iter().enumerate() {
        g8.prods_of[p.lhs as usize - t].push(i);
        if p.steps.len() >= (1 << DOT_BITS) - 1 {
            return Err(crate::grammar::GrammarError::TooLarge(alloc::format!("a production of {} steps", p.steps.len())));
        }
    }
    g8.compute_first();

    // LR(0) states.
    let mut kernels: Vec<Vec<Item>> = vec![vec![item(0, 0)]];
    let mut index: BTreeMap<Vec<Item>, u32> = BTreeMap::new();
    index.insert(kernels[0].clone(), 0);
    // Transitions: per state, (symbol, target), by symbol.
    let mut trans: Vec<Vec<(Sym, u32)>> = Vec::new();
    let mut seen = vec![0u32; nts];
    let mut s = 0;
    while s < kernels.len() {
        let closure = g8.closure(&kernels[s], &mut seen, s as u32 + 1);
        let mut by_sym: BTreeMap<Sym, Vec<Item>> = BTreeMap::new();
        for &it in &closure {
            if let Some(x) = g8.next_sym(it) { by_sym.entry(x).or_default().push(it + 1); }
        }
        let mut out = Vec::with_capacity(by_sym.len());
        for (x, mut k) in by_sym {
            k.sort_unstable();
            k.dedup();
            let target = match index.get(&k) {
                Some(&n) => n,
                None => {
                    let n = kernels.len() as u32;
                    if n >= u16::MAX as u32 - 1 { return Err(crate::grammar::GrammarError::TooLarge("over 65,000 states".into())); }
                    index.insert(k.clone(), n);
                    kernels.push(k);
                    n
                }
            };
            out.push((x, target));
        }
        trans.push(out);
        s += 1;
    }
    let states = kernels.len();
    let goto_of = |s: usize, x: Sym| -> u32 {
        let tr = &trans[s];
        tr[tr.binary_search_by_key(&x, |&(y, _)| y).expect("a transition")].1
    };

    // Kernel items numbered globally.
    let mut base = Vec::with_capacity(states + 1);
    let mut total = 0usize;
    for k in &kernels { base.push(total); total += k.len(); }
    base.push(total);
    let kidx = |s: usize, it: Item| -> usize { base[s] + kernels[s].binary_search(&it).expect("a kernel item") };

    // Spontaneous lookaheads and propagation edges.
    let hash = t; // the `#` bit
    let mut la: Vec<Bits> = vec![Bits::new(t + 1); total];
    let mut edges: Vec<Vec<u32>> = vec![Vec::new(); total];
    la[0].set(END as usize);
    let mut nt_la: Vec<Bits> = vec![Bits::new(t + 1); nts];
    let mut touched = Vec::new();
    let mut in_list = vec![false; nts];
    let mut hash_only = Bits::new(t + 1);
    hash_only.set(hash);
    for s in 0..states {
        for (ki, &kit) in kernels[s].iter().enumerate() {
            let from = base[s] + ki;
            // The kernel item itself moves on with `#`.
            if let Some(x) = g8.next_sym(kit) { edges[from].push(kidx(goto_of(s, x) as usize, kit + 1) as u32); }
            g8.closure_lookaheads(&[kit], &[&hash_only], &mut nt_la, &mut touched, &mut in_list);
            for &nt in &touched {
                let l = &nt_la[nt];
                for &pi in &g8.prods_of[nt] {
                    let p = &g.productions[pi];
                    let Some(x) = p.steps.first() else { continue };
                    let to = kidx(goto_of(s, x.sym) as usize, item(pi, 1));
                    if l.has(hash) { edges[from].push(to as u32); }
                    let mut sp = l.clone();
                    sp.0[hash / 64] &= !(1 << (hash % 64));
                    la[to].or(&sp);
                }
            }
            for &nt in &touched { nt_la[nt].clear(); in_list[nt] = false; }
            touched.clear();
        }
    }
    for e in &mut edges { e.sort_unstable(); e.dedup(); }
    // Propagate to a fixed point.
    let mut work: Vec<u32> = (0..total as u32).collect();
    let mut queued = vec![true; total];
    while let Some(i) = work.pop() {
        queued[i as usize] = false;
        let src = la[i as usize].clone();
        for &j in &edges[i as usize] {
            if la[j as usize].or_without(&src, hash) && !queued[j as usize] {
                queued[j as usize] = true;
                work.push(j);
            }
        }
    }

    // Actions.
    let mut action = vec![0u32; states * t];
    let mut multi: Vec<Vec<Action>> = Vec::new();
    let mut goto = vec![u16::MAX; states * nts];
    let mut conflicts = 0;
    let mut cell: Vec<Vec<Action>> = vec![Vec::new(); t];
    // Per terminal, the strongest precedence of the items shifting it.
    let mut shift_prec: Vec<Option<(i32, bool)>> = vec![None; t];
    for s in 0..states {
        let kernel = &kernels[s];
        let seeds: Vec<&Bits> = (0..kernel.len()).map(|k| &la[base[s] + k]).collect();
        g8.closure_lookaheads(kernel, &seeds, &mut nt_la, &mut touched, &mut in_list);
        let closure = g8.closure(kernel, &mut seen, (states + s + 1) as u32);
        for c in &mut cell { c.clear(); }
        for p in &mut shift_prec { *p = None; }
        for &(x, target) in &trans[s] {
            if (x as usize) < t {
                cell[x as usize].push(Action::Shift(target as u16));
            } else {
                goto[s * nts + x as usize - t] = target as u16;
            }
        }
        for (pos, &it) in closure.iter().enumerate() {
            let p = &g.productions[prod_of(it)];
            match p.steps.get(dot_of(it)) {
                // A shift's precedence is that of the items under way (past
                // their first step) that the token continues: directly, or
                // as the first token of the symbol after the dot.
                Some(x) if dot_of(it) > 0 => {
                    let mine = (p.prec, p.has_prec);
                    let mut note = |a: usize| {
                        let sp = &mut shift_prec[a];
                        *sp = Some(match *sp { None => mine, Some(o) => if mine.1 && (!o.1 || mine.0 > o.0) { mine } else { o } });
                    };
                    if (x.sym as usize) < t { note(x.sym as usize) } else { for a in g8.first[x.sym as usize - t].iter() { if a < t { note(a) } } }
                }
                Some(_) => {}
                None => {
                    let lookahead = if pos < kernel.len() { &la[base[s] + pos] } else { &nt_la[p.lhs as usize - t] };
                    for a in lookahead.iter() {
                        if a >= t { continue; }
                        if prod_of(it) == 0 { cell[a].push(Action::Accept); } else { cell[a].push(Action::Reduce(prod_of(it) as u32)); }
                    }
                }
            }
        }
        for &nt in &touched { nt_la[nt].clear(); in_list[nt] = false; }
        touched.clear();
        for a in 0..t {
            let c = &mut cell[a];
            if c.len() > 1 { resolve(g, c, shift_prec[a]); }
            if c.is_empty() && g.extras.contains(&(a as Sym)) { c.push(Action::ShiftExtra); }
            action[s * t + a] = match c.len() {
                0 => 0,
                1 => c[0].encode(),
                _ => {
                    conflicts += 1;
                    if let Some(out) = report.as_deref_mut() { describe(g, s, a, c, &closure, out); }
                    multi.push(c.clone());
                    TAG_MULTI | (multi.len() - 1) as u32
                }
            };
        }
    }
    Ok(Tables { states, terminals: t, nonterminals: nts, action, multi, goto, conflicts })
}

/// Settles a cell's conflicts by precedence: what is left, the parser
/// forks on. Shifts come first in a cell, then reductions in production
/// order (so forks are tried in a fixed order).
///
/// A reduction for the same line that wins stays first, before what the
/// cell holds without it: that is for the next line ([`crate::Grammar::same_line`]).
fn resolve(g: &Lowered, cell: &mut Vec<Action>, shift_prec: Option<(i32, bool)>) {
    if let Some(i) = cell.iter().position(|a| matches!(a, Action::Reduce(p) if g.productions[*p as usize].same_line)) {
        let mut rest = cell.clone();
        let q = rest.remove(i);
        settle(g, cell, shift_prec);
        let wins = cell.contains(&q);
        if rest.len() > 1 { settle(g, &mut rest, shift_prec); }
        cell.clear();
        if wins { cell.push(q); }
        cell.extend(rest);
        return;
    }
    settle(g, cell, shift_prec);
}

fn settle(g: &Lowered, cell: &mut Vec<Action>, shift_prec: Option<(i32, bool)>) {
    let shift = cell.iter().position(|a| matches!(a, Action::Shift(_)));
    let mut reduces: Vec<u32> = cell.iter().filter_map(|a| if let Action::Reduce(p) = a { Some(*p) } else { None }).collect();
    let accept = cell.contains(&Action::Accept);
    // Reductions against each other: the highest precedence wins when
    // any was given.
    if reduces.len() > 1 && reduces.iter().any(|&r| g.productions[r as usize].has_prec) {
        let best = reduces.iter().map(|&r| g.productions[r as usize].prec).max().unwrap();
        reduces.retain(|&r| g.productions[r as usize].prec == best);
    }
    let mut keep_shift = shift.is_some();
    if shift.is_some() {
        let (sp, s_has) = shift_prec.unwrap_or((0, false));
        let mut kept = Vec::new();
        for &r in &reduces {
            let p = &g.productions[r as usize];
            if !p.has_prec && !s_has { kept.push(r); continue; }
            if p.prec > sp { keep_shift = false; kept.push(r); } else if p.prec < sp {
                // The shift wins over this reduction.
            } else {
                match p.assoc {
                    Assoc::Left => { keep_shift = false; kept.push(r); }
                    Assoc::Right => {}
                    Assoc::None => kept.push(r),
                }
            }
        }
        reduces = kept;
    }
    let shift_action = shift.map(|i| cell[i]);
    cell.clear();
    if keep_shift && let Some(a) = shift_action { cell.push(a); }
    if accept { cell.push(Action::Accept); }
    for r in reduces { cell.push(Action::Reduce(r)); }
}

/// One conflict, for a report: the cell's actions and the state's items.
fn describe(g: &Lowered, state: usize, terminal: usize, cell: &[Action], closure: &[Item], out: &mut alloc::string::String) {
    use core::fmt::Write;
    let name = |s: Sym| g.kinds[s as usize].name.as_str();
    let _ = writeln!(out, "state {state} on {:?}:", name(terminal as Sym));
    for a in cell {
        match a {
            Action::Shift(t) => { let _ = writeln!(out, "  shift -> {t}"); }
            Action::Reduce(p) => {
                let pr = &g.productions[*p as usize];
                let rhs: alloc::vec::Vec<&str> = pr.steps.iter().map(|s| name(s.sym)).collect();
                let _ = writeln!(out, "  reduce {} -> {} (prec {})", name(pr.lhs), rhs.join(" "), pr.prec);
            }
            other => { let _ = writeln!(out, "  {other:?}"); }
        }
    }
    for &it in closure.iter().take(40) {
        let pr = &g.productions[prod_of(it)];
        let mut rhs: alloc::vec::Vec<&str> = pr.steps.iter().map(|s| name(s.sym)).collect();
        rhs.insert(dot_of(it), "•");
        let _ = writeln!(out, "    {} -> {}", name(pr.lhs), rhs.join(" "));
    }
}
