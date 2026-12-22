//! A document's lines in order, by key: where a key stands, which key
//! stands at a place, and edits by place, each O(log n + BLOCK).
//!
//! Keys stay with their lines through edits; places shift. The lines sit in
//! blocks of at most `2 * BLOCK`, a Fenwick tree over the blocks' lengths,
//! and a map from each key to its block. A block that grows past its limit
//! splits; one that empties goes. The order keeps a log of its splices
//! (`Splice`, the shape craft_ui's lists replay on their rows), so a view
//! of it can catch up by places instead of reading it again.

use alloc::vec::Vec;
use hashbrown::HashMap;

/// Lines per block, when made in bulk; blocks split at twice this.
const BLOCK: usize = 64;

/// A change to the order by place: the key at a place went out, or a key
/// came in at one (each place as the order is just then). craft_planes'
/// shared shape, as craft_ui's lists and craft_syntax's items report it.
pub use craft_planes::host::Splice;

struct Block<T> { keys: Vec<u64>, vals: Vec<T> }

/// Lines in order, each a key and a value.
pub struct Order<T> {
    blocks: Vec<Block<T>>,
    /// Block ids in order.
    seq: Vec<u32>,
    /// Each block id's place in `seq`.
    rank: Vec<u32>,
    /// Fenwick tree over `seq`'s lengths, from 1.
    fen: Vec<usize>,
    /// Free block ids.
    free: Vec<u32>,
    block_of: HashMap<u64, u32>,
    len: usize,
    log: Vec<Splice<u64>>,
    /// The change count after the log's last op, and the count before its
    /// first.
    count: u64,
    log_from: u64,
}

impl<T> Default for Order<T> { fn default() -> Self { Self::new() } }

impl<T> Order<T> {
    pub fn new() -> Self {
        Order { blocks: Vec::new(), seq: Vec::new(), rank: Vec::new(), fen: alloc::vec![0], free: Vec::new(), block_of: HashMap::new(), len: 0, log: Vec::new(), count: 1, log_from: 1 }
    }

    /// From lines in order, in blocks of `BLOCK`.
    pub fn from_lines(lines: impl IntoIterator<Item = (u64, T)>) -> Self {
        let mut o = Self::new();
        let mut block = Block { keys: Vec::with_capacity(BLOCK), vals: Vec::with_capacity(BLOCK) };
        for (k, v) in lines {
            block.keys.push(k);
            block.vals.push(v);
            if block.keys.len() == BLOCK { o.push_block(core::mem::replace(&mut block, Block { keys: Vec::with_capacity(BLOCK), vals: Vec::with_capacity(BLOCK) })); }
        }
        if !block.keys.is_empty() { o.push_block(block); }
        o.recount();
        o
    }

    fn push_block(&mut self, block: Block<T>) {
        let id = self.blocks.len() as u32;
        for &k in &block.keys { self.block_of.insert(k, id); }
        self.len += block.keys.len();
        self.blocks.push(block);
        self.rank.push(self.seq.len() as u32);
        self.seq.push(id);
    }

    /// Rebuilds the Fenwick tree and the ranks (after blocks split or go).
    fn recount(&mut self) {
        self.fen.clear();
        self.fen.resize(self.seq.len() + 1, 0);
        for (r, &b) in self.seq.iter().enumerate() {
            self.rank[b as usize] = r as u32;
            // In order, a node's children have added to it before it adds
            // itself to its parent.
            let i = r + 1;
            self.fen[i] += self.blocks[b as usize].keys.len();
            let up = i + (i & i.wrapping_neg());
            if up < self.fen.len() { let v = self.fen[i]; self.fen[up] += v; }
        }
    }

    fn fen_add(&mut self, r: usize, d: isize) {
        let mut i = r + 1;
        while i < self.fen.len() { self.fen[i] = (self.fen[i] as isize + d) as usize; i += i & i.wrapping_neg(); }
    }

    /// Lines in the blocks before place `r` of `seq`.
    fn before_rank(&self, r: usize) -> usize {
        let (mut i, mut s) = (r, 0);
        while i > 0 { s += self.fen[i]; i -= i & i.wrapping_neg(); }
        s
    }

    /// The block holding place `i` (`i < len`), and `i`'s offset in it.
    fn find(&self, mut i: usize) -> (u32, usize) {
        let mut pos = 0;
        let mut step = (self.fen.len() - 1).next_power_of_two();
        while step > 0 {
            if pos + step < self.fen.len() && self.fen[pos + step] <= i { pos += step; i -= self.fen[pos]; }
            step >>= 1;
        }
        (self.seq[pos], i)
    }

    pub fn len(&self) -> usize { self.len }
    pub fn is_empty(&self) -> bool { self.len == 0 }
    pub fn contains(&self, key: u64) -> bool { self.block_of.contains_key(&key) }

    /// Where `key` stands, from 0.
    pub fn place(&self, key: u64) -> Option<usize> {
        let &b = self.block_of.get(&key)?;
        let block = &self.blocks[b as usize];
        let off = block.keys.iter().position(|&k| k == key)?;
        Some(self.before_rank(self.rank[b as usize] as usize) + off)
    }

    /// The key at place `i`.
    pub fn key_at(&self, i: usize) -> Option<u64> {
        if i >= self.len { return None; }
        let (b, off) = self.find(i);
        Some(self.blocks[b as usize].keys[off])
    }

    /// The key and value at place `i`.
    pub fn at(&self, i: usize) -> Option<(u64, &T)> {
        if i >= self.len { return None; }
        let (b, off) = self.find(i);
        let block = &self.blocks[b as usize];
        Some((block.keys[off], &block.vals[off]))
    }

    pub fn get(&self, key: u64) -> Option<&T> {
        let &b = self.block_of.get(&key)?;
        let block = &self.blocks[b as usize];
        block.keys.iter().position(|&k| k == key).map(|off| &block.vals[off])
    }

    pub fn get_mut(&mut self, key: u64) -> Option<&mut T> {
        let &b = self.block_of.get(&key)?;
        let block = &mut self.blocks[b as usize];
        block.keys.iter().position(|&k| k == key).map(|off| &mut block.vals[off])
    }

    /// The lines from place `from` on, in order.
    pub fn iter_from(&self, from: usize) -> impl Iterator<Item = (u64, &T)> + '_ {
        let (start_rank, mut off) = if from >= self.len { (self.seq.len(), 0) } else { let (b, o) = self.find(from); (self.rank[b as usize] as usize, o) };
        self.seq[start_rank..].iter().flat_map(move |&b| {
            let block = &self.blocks[b as usize];
            let skip = core::mem::take(&mut off);
            block.keys[skip..].iter().copied().zip(block.vals[skip..].iter())
        })
    }

    /// Every line, in order.
    pub fn iter(&self) -> impl Iterator<Item = (u64, &T)> + '_ { self.iter_from(0) }

    /// The keys at places `a..b`.
    pub fn keys_at(&self, a: usize, b: usize) -> Vec<u64> { self.iter_from(a).take(b.saturating_sub(a)).map(|(k, _)| k).collect() }

    /// Removes the lines at places `at..at + remove` and puts `insert`
    /// there; returns the lines removed.
    pub fn splice(&mut self, at: usize, remove: usize, insert: impl IntoIterator<Item = (u64, T)>) -> Vec<(u64, T)> {
        assert!(at + remove <= self.len, "splice past the end");
        let mut out = Vec::with_capacity(remove);
        for _ in 0..remove { out.push(self.remove_at(at)); }
        for (n, (k, v)) in insert.into_iter().enumerate() { self.insert_at(at + n, k, v); }
        out
    }

    fn remove_at(&mut self, i: usize) -> (u64, T) {
        let (b, off) = self.find(i);
        let block = &mut self.blocks[b as usize];
        let k = block.keys.remove(off);
        let v = block.vals.remove(off);
        self.block_of.remove(&k);
        self.len -= 1;
        let r = self.rank[b as usize] as usize;
        if block.keys.is_empty() {
            self.seq.remove(r);
            self.free.push(b);
            self.recount();
        } else {
            self.fen_add(r, -1);
        }
        self.note(Splice::Out(i));
        (k, v)
    }

    fn insert_at(&mut self, i: usize, k: u64, v: T) {
        let (b, off) = if self.seq.is_empty() {
            let b = self.new_block(Block { keys: Vec::new(), vals: Vec::new() });
            self.seq.push(b);
            self.recount();
            (b, 0)
        } else if i == self.len {
            let b = *self.seq.last().unwrap();
            (b, self.blocks[b as usize].keys.len())
        } else {
            self.find(i)
        };
        let block = &mut self.blocks[b as usize];
        block.keys.insert(off, k);
        block.vals.insert(off, v);
        self.block_of.insert(k, b);
        self.len += 1;
        if block.keys.len() > 2 * BLOCK {
            // Split: the second half goes to a block of its own after it.
            let keys = block.keys.split_off(BLOCK);
            let vals = block.vals.split_off(BLOCK);
            let nb = self.new_block(Block { keys, vals });
            for &k in &self.blocks[nb as usize].keys { self.block_of.insert(k, nb); }
            let r = self.rank[b as usize] as usize;
            self.seq.insert(r + 1, nb);
            self.recount();
        } else {
            let r = self.rank[b as usize] as usize;
            self.fen_add(r, 1);
        }
        self.note(Splice::In(i, k));
    }

    fn new_block(&mut self, block: Block<T>) -> u32 {
        match self.free.pop() {
            Some(b) => { self.blocks[b as usize] = block; b }
            None => { self.blocks.push(block); self.rank.push(0); (self.blocks.len() - 1) as u32 }
        }
    }

    fn note(&mut self, op: Splice<u64>) {
        self.count += 1;
        self.log.push(op);
        // A reader that far behind reads the order again.
        if self.log.len() > 64 + self.len / 4 { self.log.clear(); self.log_from = self.count; }
    }

    /// The change count now.
    pub fn stamp(&self) -> u64 { self.count }

    /// The splices since count `since` (`None`: not kept, read the order
    /// whole), and the count now.
    pub fn splices(&self, since: u64) -> (Option<Vec<Splice<u64>>>, u64) {
        if since == self.count { return (Some(Vec::new()), self.count); }
        if since < self.log_from || since > self.count { return (None, self.count); }
        (Some(self.log[(since - self.log_from) as usize..].to_vec()), self.count)
    }
}
