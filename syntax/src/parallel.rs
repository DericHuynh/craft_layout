//! Parsing on several threads, to exactly the tree one thread makes.
//!
//! 1. **Lex** the text in chunks at once and stitch them ([`crate::lexer`]).
//! 2. **Skeleton.** One pass over the tokens finds *boundaries*: places
//!    after a closing token or separator (Rust: `}` or `;` at depth 0;
//!    JSON: `,` at depth 1) where, in well-formed text, one item ends and
//!    the next begins. A boundary's *class* is the opening token around it.
//! 3. **Probe.** A parse of a short prefix records the parse state at each
//!    boundary it passes: the guess for every boundary of the same class.
//! 4. **Speculate.** The boundaries are cut into runs, one task each. A
//!    task parses from each of its boundaries in the guessed state, with a
//!    stack whose bottom is unknown: the parse ends where a reduction
//!    reaches below that bottom (the item is complete), leaving the nodes
//!    it made. An error, or forking at the end, abandons that boundary.
//!    Each task builds in an arena of its own.
//! 5. **Join** the tasks' arenas into one (slots and children offset).
//! 6. **Stitch.** One parse of the whole text on this thread, taking the
//!    speculated nodes whole where it reaches their place in their state,
//!    as a reparse takes an old tree's (see `parser.rs`): a node made from
//!    the same state over the same tokens, with one version, is the node
//!    parsing them again makes. A wrong guess costs only the reuse.
//!
//! The stitch parses only between the items (it pushes each whole), so
//! its cost is in the number of items, not their size.

use crate::grammar::{END, Sym};
use crate::language::Language;
use crate::lexer::Token;
use crate::parser::{Array, Outcome, Parser, Reuse};
use crate::tree::*;
use crate::doc::{settle, Changes, Document};
use alloc::sync::Arc;
use alloc::vec::Vec;
use alloc::string::String;
use craft_planes::Pool;
use std::sync::Mutex;

/// Texts shorter than this are parsed on one thread.
pub const MIN_PARALLEL_BYTES: usize = 64 * 1024;

/// What a parallel parse did, for tuning and benchmarks.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub tokens: usize,
    pub boundaries: usize,
    pub tasks: usize,
    /// Boundaries parsed from, and those abandoned.
    pub speculated: usize,
    pub abandoned: usize,
    /// Speculated nodes the stitch took.
    pub reused: usize,
    /// Microseconds in each phase.
    pub lex_us: u64,
    pub probe_us: u64,
    pub speculate_us: u64,
    pub join_us: u64,
    pub stitch_us: u64,
    pub settle_us: u64,
}

/// Parses `text` over `pool`'s threads: the tree [`Document::parse`] makes.
pub fn parse(lang: &Arc<Language>, text: &str, pool: &Pool) -> Tree { parse_with_stats(lang, text, pool).0 }

/// A document parsed over `pool`'s threads.
pub fn document(lang: Arc<Language>, text: String, pool: &Pool) -> Document {
    let tree = parse(&lang, &text, pool);
    Document::from_tree(text, tree)
}

/// [`parse`], with what it did.
pub fn parse_with_stats(lang: &Arc<Language>, text: &str, pool: &Pool) -> (Tree, Stats) {
    let mut stats = Stats::default();
    if pool.threads() < 2 || text.len() < MIN_PARALLEL_BYTES || lang.skeleton.is_none() {
        return (crate::doc::parse_fresh(lang, text), stats);
    }
    let src = text.as_bytes();
    let mut clock = std::time::Instant::now();
    // Microseconds since the last lap.
    let mut lap = || { let us = clock.elapsed().as_micros() as u64; clock = std::time::Instant::now(); us };

    // 1. Lex.
    let tokens = lex(lang, src, pool);
    stats.tokens = tokens.len();
    stats.lex_us = lap();

    // 2. Skeleton: boundaries (where a token starts) and their classes.
    let boundaries = skeleton(lang, &tokens);
    stats.boundaries = boundaries.len();

    // 3. Probe: the state at the boundaries of a prefix, by class.
    let tasks = (pool.threads() * 4).min(boundaries.len() / 2).max(1);
    // A prefix with enough boundaries to see the usual states: the stitch
    // parses it again, so short.
    let probe_end = (src.len() / (tasks + 1)).min(boundaries.get(64).map_or(usize::MAX, |b| b.at as usize));
    let guesses = probe(lang, src, &tokens, &boundaries, probe_end);
    stats.probe_us = lap();

    // 4. Speculate, in runs of boundaries of about equal bytes.
    let firsts = boundaries.partition_point(|b| (b.at as usize) < probe_end);
    let todo = &boundaries[firsts..];
    let mut runs: Vec<&[Boundary]> = Vec::new();
    let mut start = 0;
    for k in 1..=tasks {
        let until = probe_end + (src.len() - probe_end) * k / tasks;
        let end = if k == tasks { todo.len() } else { todo.partition_point(|b| (b.at as usize) < until) };
        if end > start { runs.push(&todo[start..end]); }
        start = end.max(start);
    }
    stats.tasks = runs.len();
    let results: Vec<Speculated> = pool.map(&runs, 1, |run| speculate(lang, src, &tokens, run, &guesses));
    stats.speculate_us = lap();
    stats.speculated = results.iter().map(|r| r.tried).sum();
    stats.abandoned = results.iter().map(|r| r.abandoned).sum();

    // 5. Join the arenas.
    let (mut arena, mut candidates) = join(results, pool);
    stats.join_us = lap();

    // 6. Stitch.
    candidates.sort_unstable_by_key(|c| c.0);
    let mut parser = Parser::new(lang);
    let mut source = Array { lang, src, tokens: &tokens, i: 0 };
    let mut reuse = Candidates { list: &candidates, i: 0, taken: Vec::new() };
    let root = match parser.run(&mut arena, &mut source, &mut reuse, 0, 0, false) {
        Outcome::Done(r) => r,
        _ => unreachable!("a whole parse ends with a root"),
    };
    stats.reused = reuse.taken.len();
    let mut taken = reuse.taken;
    stats.stitch_us = lap();
    settle(&mut arena, root, None, &mut Changes::default());
    // Candidates not taken, with all under them.
    taken.sort_unstable();
    for &(_, n) in &candidates {
        if taken.binary_search(&n).is_err() && arena.rec(n).flags & F_DEAD == 0 { arena.free_tree(n); }
    }
    stats.settle_us = lap();
    (Tree { lang: lang.clone(), arena, root }, stats)
}

/// The tokens of `src`, lexed in chunks over the pool.
pub(crate) fn lex(lang: &Language, src: &[u8], pool: &Pool) -> Vec<Token> {
    lang.lexer.lex_chunked(src, pool.threads() * 4, |starts, piece| {
        let jobs: Vec<(usize, usize)> = starts.iter().copied().enumerate().collect();
        pool.map(&jobs, 1, |&(k, at)| piece(k, at))
    })
}

/// A place a parse may start from: a token's `from`, and the opening
/// token around it (its class).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Boundary {
    at: u32,
    class: Sym,
}

/// The boundaries of a token stream, by the language's skeleton tokens.
pub(crate) fn skeleton(lang: &Language, tokens: &[Token]) -> Vec<Boundary> {
    let sk = lang.skeleton.as_ref().expect("a skeleton");
    let mut out = Vec::new();
    // The open tokens around the place.
    let mut open: Vec<Sym> = Vec::new();
    for (i, t) in tokens.iter().enumerate() {
        let k = t.kind as usize;
        match sk.depth.get(k).copied().unwrap_or(0) {
            1 => open.push(t.kind),
            -1 => { open.pop(); }
            _ => {}
        }
        if sk.after.get(k).copied().unwrap_or(false) && open.len() == sk.at_depth as usize
            && let Some(next) = tokens.get(i + 1) && next.kind != END
        {
            let class = if sk.at_depth == 0 { END } else { *open.last().unwrap() };
            out.push(Boundary { at: next.from, class });
        }
    }
    out
}

/// The parse state at boundaries, learned from a parse of `src[..end]`:
/// per class, the state seen most often at its boundaries there (the
/// first item of a list is often parsed in a state of its own).
fn probe(lang: &Language, src: &[u8], tokens: &[Token], boundaries: &[Boundary], end: usize) -> Vec<(Sym, u16)> {
    struct Record<'a> { boundaries: &'a [Boundary], i: usize, end: u32, seen: Vec<(Sym, u16, usize)> }
    impl Reuse for Record<'_> {
        fn take(&mut self, _: &Arena, at: u32, state: u16, la: &Token) -> Option<u32> {
            while self.i < self.boundaries.len() && self.boundaries[self.i].at < at { self.i += 1; }
            // The state there depends on the text up to how far the
            // lookahead looked: only within the prefix.
            if let Some(b) = self.boundaries.get(self.i) && b.at == at && la.peek <= self.end {
                match self.seen.iter_mut().find(|(c, s, _)| *c == b.class && *s == state) {
                    Some(x) => x.2 += 1,
                    None => self.seen.push((b.class, state, 1)),
                }
            }
            None
        }
    }
    let cut = tokens.partition_point(|t| (t.end as usize) <= end);
    let prefix = &src[..tokens.get(cut).map_or(src.len(), |t| t.from as usize)];
    let mut arena = Arena::default();
    let mut parser = Parser::new(lang);
    let mut source = Array { lang, src: prefix, tokens: &tokens[..cut], i: 0 };
    let mut record = Record { boundaries, i: 0, end: prefix.len() as u32, seen: Vec::new() };
    let _ = parser.run(&mut arena, &mut source, &mut record, 0, 0, false);
    let mut best: Vec<(Sym, u16, usize)> = Vec::new();
    for (c, s, n) in record.seen {
        match best.iter_mut().find(|x| x.0 == c) {
            Some(x) => if n > x.2 { *x = (c, s, n) },
            None => best.push((c, s, n)),
        }
    }
    best.into_iter().map(|(c, s, _)| (c, s)).collect()
}

/// One task's speculation: its arena and the nodes it made, each with
/// where its padding starts.
struct Speculated {
    arena: Arena,
    nodes: Vec<(u32, u32)>,
    tried: usize,
    abandoned: usize,
}

fn speculate(lang: &Language, src: &[u8], tokens: &[Token], run: &[Boundary], guesses: &[(Sym, u16)]) -> Speculated {
    // About a node per three bytes, for the vectors to grow seldom.
    let bytes = match (run.first(), run.last()) { (Some(a), Some(b)) => (b.at - a.at) as usize, _ => 0 };
    let mut arena = Arena { recs: Vec::with_capacity(bytes / 3), kids: Vec::with_capacity(bytes / 3), fields: Vec::with_capacity(bytes / 3), ..Arena::default() };
    let mut parser = Parser::new(lang);
    let mut out = Speculated { arena: Arena::default(), nodes: Vec::new(), tried: 0, abandoned: 0 };
    let mut covered = 0u32;
    let mut source = Array { lang, src, tokens, i: 0 };
    let sk = lang.skeleton.as_ref().expect("a skeleton");
    let last = run.last().map_or(0, |b| b.at);
    for b in run {
        if b.at < covered { continue; }
        let Some(&(_, state)) = guesses.iter().find(|(c, _)| *c == b.class) else { continue };
        // From the boundary, and on from where each item ends: an item
        // can end where the skeleton sees no boundary (after an
        // attribute, `#[test]`), and the next starts in the same state.
        let mut at = b.at;
        loop {
            out.tried += 1;
            match parser.run(&mut arena, &mut source, &mut crate::parser::NoReuse, state, at, true) {
                Outcome::Complete(nodes) if !nodes.is_empty() => {
                    for &(n, start) in &nodes {
                        covered = covered.max(start + arena.rec(n).total());
                        out.nodes.push((n, start));
                    }
                }
                _ => { out.abandoned += 1; break; }
            }
            // Go on unless a boundary of the run, or a separator, is next.
            let next = run.partition_point(|x| x.at < covered);
            let token = tokens.get(tokens.partition_point(|t| t.from < covered));
            let separator = token.is_none_or(|t| t.from != covered || t.kind == END || sk.after[t.kind as usize]);
            if covered >= last || separator || run.get(next).is_some_and(|x| x.at == covered) || covered <= at { break; }
            at = covered;
        }
    }
    // What the outputs do not reach is garbage (aborted parses, lists'
    // copies); the outputs' subtrees are linked here, on this thread.
    let roots: Vec<u32> = out.nodes.iter().map(|&(n, _)| n).collect();
    arena.retain_reached(&roots);
    for &n in &roots { arena.prelink(n); }
    arena.born.clear();
    out.arena = arena;
    out
}

/// One arena of the tasks' (slots and children offset, in task order),
/// and the speculated nodes as (padding start, slot). Each task's part is
/// offset and copied into place on a thread of its own.
fn join(results: Vec<Speculated>, pool: &Pool) -> (Arena, Vec<(u32, u32)>) {
    let mut rec_at = Vec::with_capacity(results.len());
    let mut kid_at = Vec::with_capacity(results.len());
    let (mut recs, mut kids) = (0usize, 0usize);
    for r in &results {
        rec_at.push(recs);
        kid_at.push(kids);
        recs += r.arena.recs.len();
        kids += r.arena.kids.len();
    }
    let mut arena = Arena { recs: Vec::with_capacity(recs), kids: Vec::with_capacity(kids), fields: Vec::with_capacity(kids), ..Arena::default() };
    {
        // Each part's places in the three vectors.
        let mut rec_parts = Vec::with_capacity(results.len());
        let mut kid_parts = Vec::with_capacity(results.len());
        let mut field_parts = Vec::with_capacity(results.len());
        let (mut r_rest, mut k_rest, mut f_rest) = (&mut arena.recs.spare_capacity_mut()[..recs], &mut arena.kids.spare_capacity_mut()[..kids], &mut arena.fields.spare_capacity_mut()[..kids]);
        for p in &results {
            let (a, b) = r_rest.split_at_mut(p.arena.recs.len());
            rec_parts.push(Mutex::new(a));
            r_rest = b;
            let (a, b) = k_rest.split_at_mut(p.arena.kids.len());
            kid_parts.push(Mutex::new(a));
            k_rest = b;
            let (a, b) = f_rest.split_at_mut(p.arena.fields.len());
            field_parts.push(Mutex::new(a));
            f_rest = b;
        }
        pool.run(results.len(), &|k| {
            let p = &results[k].arena;
            let (ro, ko) = (rec_at[k] as u32, kid_at[k] as u32);
            for (d, r) in rec_parts[k].lock().unwrap().iter_mut().zip(&p.recs) {
                let mut r = *r;
                r.kids += ko;
                if r.parent != NONE { r.parent += ro; }
                d.write(r);
            }
            for (d, &x) in kid_parts[k].lock().unwrap().iter_mut().zip(&p.kids) { d.write(x + ro); }
            for (d, &x) in field_parts[k].lock().unwrap().iter_mut().zip(&p.fields) { d.write(x); }
        });
    }
    // SAFETY: the parts cover the first `recs` (and `kids`) places of the
    // spare capacity, each written in full by its run (the zips are as
    // long as both sides: a part is as long as its arena's vector), and
    // `run` returned, so every run ended (a run's panic is `run`'s, before
    // this).
    unsafe {
        arena.recs.set_len(recs);
        arena.kids.set_len(kids);
        arena.fields.set_len(kids);
    }
    let mut candidates = Vec::new();
    for (k, p) in results.iter().enumerate() {
        let ro = rec_at[k] as u32;
        arena.free.extend(p.arena.free.iter().map(|&x| x + ro));
        arena.kid_garbage += p.arena.kid_garbage;
        candidates.extend(p.nodes.iter().map(|&(n, at)| (at, n + ro)));
    }
    // The speculated subtrees are linked already: the stitch's settle
    // links only what the stitch makes (and the candidates it takes).
    (arena, candidates)
}

/// Speculated nodes, by place, as a reuse source.
struct Candidates<'a> {
    list: &'a [(u32, u32)],
    i: usize,
    taken: Vec<u32>,
}

impl Reuse for Candidates<'_> {
    fn take(&mut self, arena: &Arena, at: u32, state: u16, _la: &Token) -> Option<u32> {
        while self.i < self.list.len() && self.list[self.i].0 < at { self.i += 1; }
        let mut j = self.i;
        while j < self.list.len() && self.list[j].0 == at {
            let n = self.list[j].1;
            let r = arena.rec(n);
            if r.state == state && r.flags & (F_FRAGILE | F_ERROR | F_MISSING | F_HAS_ERROR | F_EXTRA | F_SPLIT) == 0 {
                self.taken.push(n);
                return Some(n);
            }
            j += 1;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunked_lexing_gives_the_tokens_of_one_pass() {
        let lang = crate::langs::rust::language();
        let mut text = String::new();
        for i in 0..3000 {
            text.push_str(&alloc::format!("/* {i} */ fn f{i}() -> &'static str {{ \"a}}b\\\"c\" }} // x{i}\nconst C{i}: f64 = 1.5e3; 'x'; r#\"q\"#;\n"));
        }
        for threads in [2, 3, 4] {
            let pool = Pool::of(threads);
            let a = lex(&lang, text.as_bytes(), pool);
            let b = lang.lexer.lex_all(text.as_bytes(), 0);
            assert_eq!(a, b, "{threads} threads");
        }
    }
}
