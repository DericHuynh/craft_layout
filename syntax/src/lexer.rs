//! The lexer: context-free, longest match, literals winning ties.
//!
//! Between two tokens the lexer has no state: a token is a function of
//! where lexing starts and of the bytes it examines. Two things follow:
//!
//! - **Parallel lexing.** A text is cut into chunks lexed at once, each
//!   from its first byte as if a token started there. Stitching walks the
//!   chunks in order: where the true token stream reaches a position the
//!   next chunk also started a token at, the two agree from there on (the
//!   same start, the same bytes); before that, the true stream is lexed
//!   again on one thread (usually a token or two: a chunk cut inside a
//!   string or a comment).
//! - **Incremental relexing.** Each token records how far the lexer looked
//!   (`peek`), so an edit invalidates exactly the tokens that examined an
//!   edited byte.
//!
//! What context-free lexing cannot tell (`>>` closing two generic lists)
//! the parser splits ([`crate::Grammar::split`]); keywords are literals
//! that win ties with the identifier scanner.

use crate::grammar::{Lowered, Scanner, Sym, END, ERROR};
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

/// A token: its kind, where lexing started (`from`: whitespace before it
/// is padding), its bytes `start..end`, and how far the lexer looked
/// (`peek`, exclusive; past the end of the text when it looked there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: Sym,
    pub from: u32,
    pub start: u32,
    pub end: u32,
    pub peek: u32,
}

/// The lexer's tables.
pub(crate) struct Lexer {
    /// Literal indices by first byte, longest first.
    by_first: Vec<Vec<u16>>,
    lits: Vec<(Sym, Box<[u8]>)>,
    /// Scanner indices by first byte, in declaration order.
    scan_by_first: Vec<Vec<u16>>,
    scanners: Vec<(Sym, Scanner)>,
    /// Scanners (indices) run only on the parser's request, not by `lex`.
    pub(crate) on_demand: Vec<u16>,
    ws: [bool; 256],
}

impl Lexer {
    pub fn new(g: &Lowered) -> Lexer {
        let lits: Vec<(Sym, Box<[u8]>)> = g.literals.iter().map(|(s, t)| (*s, t.as_bytes().into())).collect();
        let mut by_first = vec![Vec::new(); 256];
        for (i, (_, t)) in lits.iter().enumerate() {
            if let Some(&b) = t.first() { by_first[b as usize].push(i as u16); }
        }
        for v in &mut by_first { v.sort_by_key(|&i| core::cmp::Reverse(lits[i as usize].1.len())); }
        let mut scan_by_first = vec![Vec::new(); 256];
        let on_demand: Vec<u16> = g.scanners.iter().enumerate().filter(|(_, (s, _, _))| g.on_demand.contains(s)).map(|(i, _)| i as u16).collect();
        for (i, (_, _, first)) in g.scanners.iter().enumerate() {
            if on_demand.contains(&(i as u16)) { continue; }
            for b in 0..=255u8 { if first(b) { scan_by_first[b as usize].push(i as u16); } }
        }
        let mut ws = [false; 256];
        for b in 0..=255u8 { ws[b as usize] = (g.whitespace)(b); }
        Lexer { by_first, lits, scan_by_first, scanners: g.scanners.iter().map(|(s, f, _)| (*s, *f)).collect(), on_demand, ws }
    }

    /// The lexer's data; scanners by their names (`kinds`).
    pub(crate) fn encode(&self, w: &mut crate::blob::Writer, kinds: &[crate::grammar::KindInfo]) {
        w.len(self.lits.len());
        for (sym, text) in &self.lits { w.u16(*sym); w.bytes(text); }
        encode_firsts(w, &self.by_first);
        w.len(self.scanners.len());
        for (sym, _) in &self.scanners { w.u16(*sym); w.str(&kinds[*sym as usize].name); }
        encode_firsts(w, &self.scan_by_first);
        w.len(self.on_demand.len());
        for &i in &self.on_demand { w.u16(i); }
        w.bits(self.ws.iter().copied());
    }

    /// A lexer written by [`Lexer::encode`], each named token's scanner
    /// found by name in `scanners`.
    pub(crate) fn decode(r: &mut crate::blob::Reader, terminals: usize, scanners: &[crate::grammar::TokenScanner]) -> Result<Lexer, crate::blob::LoadError> {
        use crate::blob::LoadError;
        let n = r.len(6)?;
        let mut lits = Vec::with_capacity(n);
        for _ in 0..n {
            let sym = r.u16()?;
            if sym as usize >= terminals { return Err(LoadError::Corrupt("a literal's symbol")); }
            lits.push((sym, Box::from(r.bytes()?)));
        }
        let by_first = decode_firsts(r, lits.len())?;
        let n = r.len(6)?;
        let mut scans = Vec::with_capacity(n);
        for _ in 0..n {
            let sym = r.u16()?;
            if sym as usize >= terminals { return Err(LoadError::Corrupt("a token's symbol")); }
            let name = r.str()?;
            let Some(&(_, scan, _)) = scanners.iter().find(|(n, _, _)| *n == name) else { return Err(LoadError::NoScanner(name)) };
            scans.push((sym, scan));
        }
        let scan_by_first = decode_firsts(r, scans.len())?;
        let n = r.len(2)?;
        let mut on_demand = Vec::with_capacity(n);
        for _ in 0..n {
            let i = r.u16()?;
            if i as usize >= scans.len() { return Err(LoadError::Corrupt("an on-demand token")); }
            on_demand.push(i);
        }
        let ws_bits = r.bits()?;
        if ws_bits.len() != 256 { return Err(LoadError::Corrupt("whitespace")); }
        let mut ws = [false; 256];
        ws.copy_from_slice(&ws_bits);
        Ok(Lexer { by_first, lits, scan_by_first, scanners: scans, on_demand, ws })
    }

    /// The on-demand tokens, as (symbol, index for [`Lexer::scan_as`]).
    pub fn on_demand(&self) -> impl Iterator<Item = (Sym, u16)> + '_ {
        self.on_demand.iter().map(|&i| (self.scanners[i as usize].0, i))
    }

    /// The on-demand token `i` where `tok` starts (its padding kept), if
    /// its scanner finds one; it reaches as far as either looked.
    pub fn scan_as(&self, src: &[u8], tok: &Token, i: u16) -> Option<Token> {
        let (kind, scan) = self.scanners[i as usize];
        let s = scan(src, tok.start as usize);
        (s.end > tok.start as usize).then(|| Token { kind, from: tok.from, start: tok.start, end: s.end as u32, peek: tok.peek.max(s.peek as u32).max(s.end as u32) })
    }

    /// The token lexing finds from `from` (whitespace skipped first).
    #[inline]
    pub fn lex(&self, src: &[u8], from: usize) -> Token {
        let mut start = from;
        while start < src.len() && self.ws[src[start] as usize] { start += 1; }
        if start >= src.len() {
            return Token { kind: END, from: from as u32, start: src.len() as u32, end: src.len() as u32, peek: src.len() as u32 + 1 };
        }
        let b = src[start];
        let rest = &src[start..];
        let mut best: Option<(Sym, usize)> = None;
        // The first byte was examined.
        let mut peek = start + 1;
        for &li in &self.by_first[b as usize] {
            let lit = &self.lits[li as usize].1;
            let n = lit.iter().zip(rest).take_while(|(a, b)| a == b).count();
            if n < lit.len() {
                // Examined the mismatching byte, or the end.
                peek = peek.max(start + n + 1);
                continue;
            }
            peek = peek.max(start + n);
            best = Some((self.lits[li as usize].0, start + n));
            break;
        }
        for &si in &self.scan_by_first[b as usize] {
            let (sym, scan) = self.scanners[si as usize];
            let s = scan(src, start);
            peek = peek.max(s.peek);
            // Longer wins; a literal wins a tie (keywords), and of
            // scanners the first declared.
            if s.end > start && best.is_none_or(|(_, e)| s.end > e) { best = Some((sym, s.end)); }
        }
        match best {
            Some((kind, end)) => Token { kind, from: from as u32, start: start as u32, end: end as u32, peek: peek.max(end) as u32 },
            None => {
                let end = start + utf8_len(b).min(src.len() - start);
                Token { kind: ERROR, from: from as u32, start: start as u32, end: end as u32, peek: peek.max(end) as u32 }
            }
        }
    }

    /// Tokens from `from` up to the end token (included).
    pub fn lex_all(&self, src: &[u8], from: usize) -> Vec<Token> {
        let mut out = Vec::with_capacity(src.len() / 4);
        self.lex_until(src, from, usize::MAX, &mut out);
        out
    }

    /// Tokens from `from` while lexing starts before `stop` (and the end
    /// token, if reached).
    fn lex_until(&self, src: &[u8], from: usize, stop: usize, out: &mut Vec<Token>) {
        let mut at = from;
        while at < stop {
            let t = self.lex(src, at);
            out.push(t);
            if t.kind == END { break; }
            at = t.end as usize;
        }
    }

    /// Every token of `src`, lexed in `chunks` pieces at once by `run`
    /// (which maps the pieces' starts to their tokens, on any threads) and
    /// stitched: the same tokens as [`Lexer::lex_all`].
    pub fn lex_chunked(&self, src: &[u8], chunks: usize, run: impl FnOnce(&[usize], &(dyn Fn(usize, usize) -> Vec<Token> + Sync)) -> Vec<Vec<Token>>) -> Vec<Token> {
        let chunks = chunks.max(1).min(src.len() / 4096 + 1);
        if chunks == 1 { return self.lex_all(src, 0); }
        let starts: Vec<usize> = (0..chunks).map(|k| src.len() * k / chunks).collect();
        let bounds: Vec<usize> = starts.iter().skip(1).copied().chain(core::iter::once(usize::MAX)).collect();
        let lex_piece = |k: usize, start: usize| -> Vec<Token> {
            let mut out = Vec::with_capacity((bounds[k].min(src.len()) - start) / 4 + 1);
            self.lex_until(src, start, bounds[k], &mut out);
            out
        };
        let pieces = run(&starts, &lex_piece);
        stitch(self, src, pieces)
    }
}

/// Per first byte, a list of indices.
fn encode_firsts(w: &mut crate::blob::Writer, lists: &[Vec<u16>]) {
    for l in lists {
        w.len(l.len());
        for &i in l { w.u16(i); }
    }
}

fn decode_firsts(r: &mut crate::blob::Reader, bound: usize) -> Result<Vec<Vec<u16>>, crate::blob::LoadError> {
    let mut out = Vec::with_capacity(256);
    for _ in 0..256 {
        let n = r.len(2)?;
        let mut l = Vec::with_capacity(n);
        for _ in 0..n {
            let i = r.u16()?;
            if i as usize >= bound { return Err(crate::blob::LoadError::Corrupt("a first-byte list")); }
            l.push(i);
        }
        out.push(l);
    }
    Ok(out)
}

/// Joins chunks lexed apart into the true token stream.
fn stitch(lexer: &Lexer, src: &[u8], pieces: Vec<Vec<Token>>) -> Vec<Token> {
    let total: usize = pieces.iter().map(Vec::len).sum();
    let mut out: Vec<Token> = Vec::with_capacity(total + 16);
    let mut pieces = pieces.into_iter();
    out.extend(pieces.next().unwrap_or_default());
    'pieces: for piece in pieces {
        // Lex on one thread until lexing starts where the piece started a
        // token: the piece holds from there. Past the piece's last start,
        // go on to the next piece.
        loop {
            let Some(last) = out.last() else { break };
            if last.kind == END { break 'pieces; }
            let at = last.end;
            if piece.last().is_none_or(|t| at > t.from) { break; }
            match piece.binary_search_by_key(&at, |t| t.from) {
                Ok(j) => { out.extend_from_slice(&piece[j..]); break; }
                Err(_) => out.push(lexer.lex(src, at as usize)),
            }
        }
    }
    if out.last().is_none_or(|t| t.kind != END) {
        let at = out.last().map_or(0, |t| t.end as usize);
        lexer.lex_until(src, at, usize::MAX, &mut out);
    }
    out
}

fn utf8_len(b: u8) -> usize {
    match b { 0..=0x7f => 1, 0xc0..=0xdf => 2, 0xe0..=0xef => 3, 0xf0..=0xff => 4, _ => 1 }
}
