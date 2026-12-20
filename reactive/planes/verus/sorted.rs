//! craft_planes' sorted key index (`src/sorted.rs`): blocks of keys,
//! sorted, every key of one before every key of the next, each with its
//! keys' slots apart; each block's last key in `fences`. Ported with `u64`
//! keys: `place` as written (halving down to a window of `WINDOW` keys,
//! then counting the keys before the key in a window of exactly `WINDOW`,
//! moved back to fit), `get`, `get_or_insert` (a block split in two past
//! `BLOCK` keys, a new block for a key past every other when the last is
//! full), `remove` (an emptied block goes). A block is changed in place in
//! the engine; here it is taken out of its list and put back (the same
//! contents).
//!
//! Specified against the keys and slots flattened (`flat`): the keys are
//! strictly sorted, so the pair is a map. Proved: `place` is the number of
//! keys before the key, every unchecked index it and `get` make is in
//! bounds; `get` finds a key's slot iff the key is there; `get_or_insert`
//! inserts the key and its new slot at the key's place iff it is absent,
//! and changes nothing otherwise; `remove` takes off exactly the key; all
//! keep the structure (`wf`).
use vstd::prelude::*;
use vstd::seq_lib::*;

verus! {

pub const BLOCK: usize = 128;
pub const WINDOW: usize = 8;

pub open spec fn sorted(s: Seq<u64>) -> bool { forall|i: int, j: int| 0 <= i < j < s.len() ==> s[i] < s[j] }

/// `p` is `k`'s place in `s`: every key before it is less, every key from
/// it on is not.
pub open spec fn is_place(s: Seq<u64>, k: u64, p: int) -> bool {
    &&& 0 <= p <= s.len()
    &&& forall|i: int| 0 <= i < p ==> s[i] < k
    &&& forall|i: int| p <= i < s.len() ==> s[i] >= k
}

// ------------------------------------------------------------ place

/// `place`, as written.
pub fn place(sorted_keys: &Vec<u64>, key: u64) -> (r: usize)
    requires sorted(sorted_keys@),
    ensures is_place(sorted_keys@, key, r as int),
{
    let s = sorted_keys;
    let mut lo: usize = 0;
    let mut n: usize = s.len();
    while n > WINDOW
        invariant
            sorted(s@), lo + n <= s.len(),
            forall|i: int| 0 <= i < lo ==> s@[i] < key,
            forall|i: int| lo + n <= i < s.len() ==> s@[i] >= key,
        decreases n
    {
        let half = n / 2;
        if s[lo + half] < key {
            assert forall|i: int| 0 <= i < lo + half implies s@[i] < key by {
                if i >= lo { assert(s@[i] < s@[lo + half as int] || i == lo + half); }
            }
            lo += half;
        } else {
            assert forall|i: int| lo + (n - half) <= i < s.len() implies s@[i] >= key by {
                if i < lo + n { assert(s@[lo + half as int] <= s@[i]); }
            }
        }
        n -= half;
    }
    if s.len() >= WINDOW {
        let start = if lo < s.len() - WINDOW { lo } else { s.len() - WINDOW };
        assert(start <= lo && lo + n <= start + WINDOW);
        // The window's count of keys before `key`.
        let mut c: usize = 0;
        let mut j: usize = 0;
        while j < WINDOW
            invariant
                sorted(s@), start + WINDOW <= s.len(), start <= lo, lo + n <= start + WINDOW,
                forall|i: int| 0 <= i < lo ==> s@[i] < key,
                forall|i: int| lo + n <= i < s.len() ==> s@[i] >= key,
                c <= j <= WINDOW,
                forall|i: int| start <= i < start + c ==> s@[i] < key,
                forall|i: int| start + c <= i < start + j ==> s@[i] >= key,
            decreases WINDOW - j
        {
            if s[start + j] < key {
                if c < j { assert(s@[start + c as int] < s@[start + j as int]); }
                c += 1;
            }
            j += 1;
        }
        return start + c;
    }
    let mut c: usize = 0;
    let mut j: usize = 0;
    while j < n
        invariant
            sorted(s@), lo + n <= s.len(),
            forall|i: int| 0 <= i < lo ==> s@[i] < key,
            forall|i: int| lo + n <= i < s.len() ==> s@[i] >= key,
            c <= j <= n,
            forall|i: int| lo <= i < lo + c ==> s@[i] < key,
            forall|i: int| lo + c <= i < lo + j ==> s@[i] >= key,
        decreases n - j
    {
        if s[lo + j] < key {
            if c < j { assert(s@[lo + c as int] < s@[lo + j as int]); }
            c += 1;
        }
        j += 1;
    }
    lo + c
}

/// A place is unique in a sorted sequence.
pub proof fn lemma_place_unique(s: Seq<u64>, k: u64, p: int, q: int)
    requires is_place(s, k, p), is_place(s, k, q),
    ensures p == q,
{
    if p < q { assert(s[p] < k); assert(s[p] >= k); }
    if q < p { assert(s[q] < k); assert(s[q] >= k); }
}

// ------------------------------------------------------------ flattening

/// A sequence of blocks split around block `b`.
pub proof fn lemma_split<A>(x: Seq<Seq<A>>, b: int)
    requires 0 <= b < x.len(),
    ensures x.flatten() == x.subrange(0, b).flatten() + x[b] + x.subrange(b + 1, x.len() as int).flatten(),
{
    let (p, m, q) = (x.subrange(0, b), seq![x[b]], x.subrange(b + 1, x.len() as int));
    assert(x =~= p + m + q);
    lemma_flatten_concat(p + m, q);
    lemma_flatten_concat(p, m);
    assert(m.flatten() =~= x[b]) by { m.lemma_flatten_one_element(); }
}

/// Where block `b` starts in the flattened sequence.
pub open spec fn off<A>(x: Seq<Seq<A>>, b: int) -> int { x.subrange(0, b).flatten().len() as int }

/// Element `i` of block `b` is at `off(b) + i`.
pub proof fn lemma_at<A>(x: Seq<Seq<A>>, b: int, i: int)
    requires 0 <= b < x.len(), 0 <= i < x[b].len(),
    ensures off(x, b) + i < x.flatten().len(), x.flatten()[off(x, b) + i] == x[b][i],
{
    lemma_split(x, b);
}

/// A block's start: the previous block's end.
pub proof fn lemma_off_next<A>(x: Seq<Seq<A>>, b: int)
    requires 0 <= b < x.len(),
    ensures off(x, b + 1) == off(x, b) + x[b].len(),
{
    assert(x.subrange(0, b + 1) =~= x.subrange(0, b).push(x[b]));
    x.subrange(0, b).lemma_flatten_push(x[b]);
}

/// Starts grow with the block.
pub proof fn lemma_off_mono<A>(x: Seq<Seq<A>>, a: int, b: int)
    requires 0 <= a <= b <= x.len(),
    ensures off(x, a) <= off(x, b),
    decreases b - a
{
    if a < b { lemma_off_next(x, b - 1); lemma_off_mono(x, a, b - 1); }
}

/// Blocks of the same lengths flatten to the same length.
pub proof fn lemma_same_len<A, B>(x: Seq<Seq<A>>, y: Seq<Seq<B>>)
    requires x.len() == y.len(), forall|b: int| 0 <= b < x.len() ==> #[trigger] x[b].len() == y[b].len(),
    ensures x.flatten().len() == y.flatten().len(),
    decreases x.len()
{
    if x.len() > 0 {
        lemma_same_len(x.drop_first(), y.drop_first());
    }
}

/// So their blocks start at the same places.
pub proof fn lemma_same_off<A, B>(x: Seq<Seq<A>>, y: Seq<Seq<B>>, b: int)
    requires x.len() == y.len(), 0 <= b <= x.len(), forall|c: int| 0 <= c < x.len() ==> #[trigger] x[c].len() == y[c].len(),
    ensures off(x, b) == off(y, b),
{
    lemma_same_len(x.subrange(0, b), y.subrange(0, b));
}

/// An element of the flattened sequence is an element of a block: found
/// from block `b` on (whose start is at most `j`).
pub proof fn lemma_find<A>(x: Seq<Seq<A>>, j: int, b: int) -> (r: (int, int))
    requires 0 <= b <= x.len(), off(x, b) <= j < x.flatten().len(),
    ensures 0 <= r.0 < x.len(), 0 <= r.1 < x[r.0].len(), off(x, r.0) + r.1 == j,
    decreases x.len() - b
{
    if b == x.len() {
        assert(x.subrange(0, b) =~= x);
        (0, 0)
    } else {
        lemma_off_next(x, b);
        if j < off(x, b) + x[b].len() { (b, j - off(x, b)) } else { lemma_find(x, j, b + 1) }
    }
}

pub proof fn lemma_in_block<A>(x: Seq<Seq<A>>, j: int) -> (r: (int, int))
    requires 0 <= j < x.flatten().len(),
    ensures 0 <= r.0 < x.len(), 0 <= r.1 < x[r.0].len(), off(x, r.0) + r.1 == j,
{
    assert(x.subrange(0, 0) =~= Seq::<Seq<A>>::empty());
    lemma_find(x, j, 0)
}

/// Block `b` replaced: the rest is as it was around it.
pub proof fn lemma_flat_update<A>(x: Seq<Seq<A>>, b: int, nb: Seq<A>)
    requires 0 <= b < x.len(),
    ensures x.update(b, nb).flatten() == x.subrange(0, b).flatten() + nb + x.subrange(b + 1, x.len() as int).flatten(),
{
    let y = x.update(b, nb);
    lemma_split(y, b);
    assert(y.subrange(0, b) =~= x.subrange(0, b));
    assert(y.subrange(b + 1, y.len() as int) =~= x.subrange(b + 1, x.len() as int));
}

/// Block `b` taken out.
pub proof fn lemma_flat_remove<A>(x: Seq<Seq<A>>, b: int)
    requires 0 <= b < x.len(),
    ensures x.remove(b).flatten() == x.subrange(0, b).flatten() + x.subrange(b + 1, x.len() as int).flatten(),
{
    assert(x.remove(b) =~= x.subrange(0, b) + x.subrange(b + 1, x.len() as int));
    lemma_flatten_concat(x.subrange(0, b), x.subrange(b + 1, x.len() as int));
}

/// Block `b` replaced by two.
pub proof fn lemma_flat_split<A>(x: Seq<Seq<A>>, b: int, lo: Seq<A>, hi: Seq<A>)
    requires 0 <= b < x.len(),
    ensures x.update(b, lo).insert(b + 1, hi).flatten() == x.subrange(0, b).flatten() + lo + hi + x.subrange(b + 1, x.len() as int).flatten(),
{
    let (p, q) = (x.subrange(0, b), x.subrange(b + 1, x.len() as int));
    assert(x.update(b, lo).insert(b + 1, hi) =~= p + seq![lo, hi] + q);
    lemma_flatten_concat(p + seq![lo, hi], q);
    lemma_flatten_concat(p, seq![lo, hi]);
    assert(seq![lo, hi] =~= seq![lo].push(hi));
    seq![lo].lemma_flatten_push(hi);
    seq![lo].lemma_flatten_one_element();
}

/// A sorted sequence's subsequence by removing one is sorted.
pub proof fn lemma_sorted_remove(s: Seq<u64>, j: int)
    requires sorted(s), 0 <= j < s.len(),
    ensures sorted(s.remove(j)),
{
    let t = s.remove(j);
    assert forall|a: int, b: int| 0 <= a < b < t.len() implies t[a] < t[b] by {
        let a2 = if a < j { a } else { a + 1 };
        let b2 = if b < j { b } else { b + 1 };
        assert(t[a] == s[a2] && t[b] == s[b2]);
    }
}

/// A key not at its place is nowhere.
pub proof fn lemma_absent(s: Seq<u64>, k: u64, q: int)
    requires sorted(s), is_place(s, k, q), q == s.len() || s[q] != k,
    ensures !s.contains(k),
{
    if s.contains(k) {
        let j = choose|j: int| 0 <= j < s.len() && s[j] == k;
        if j < q { assert(s[j] < k); } else if j > q { assert(s[q] < s[j]); assert(s[q] >= k); }
    }
}

/// Inserting a key at its place, absent before, keeps a sequence sorted.
pub proof fn lemma_sorted_insert(s: Seq<u64>, k: u64, q: int)
    requires sorted(s), is_place(s, k, q), !s.contains(k),
    ensures sorted(s.insert(q, k)),
{
    let t = s.insert(q, k);
    assert forall|a: int, b: int| 0 <= a < b < t.len() implies t[a] < t[b] by {
        if b < q {} else if b == q { assert(t[a] == s[a]); }
        else if a < q { assert(t[b] == s[b - 1]); assert(s[b - 1] >= k); if s[b - 1] == k { assert(s.contains(k)); } }
        else if a == q { assert(t[b] == s[b - 1]); assert(s[b - 1] >= k); if s[b - 1] == k { assert(s.contains(k)); } }
        else { assert(t[a] == s[a - 1] && t[b] == s[b - 1]); }
    }
}

// ------------------------------------------------------------ the index

pub struct Sorted { pub bk: Vec<Vec<u64>>, pub bs: Vec<Vec<u32>>, pub fences: Vec<u64> }

/// Each block non-empty, as long as its slots, its fence its last key.
pub open spec fn blocks_ok(k: Seq<Seq<u64>>, s: Seq<Seq<u32>>, f: Seq<u64>) -> bool {
    &&& k.len() == s.len() && k.len() == f.len()
    &&& forall|c: int| 0 <= c < k.len() ==> #[trigger] k[c].len() > 0 && k[c].len() == s[c].len() && f[c] == k[c].last()
}

/// A block split in two halves, its fence and the upper's: still so.
pub proof fn lemma_blocks_after_split(k0: Seq<Seq<u64>>, s0: Seq<Seq<u32>>, f0: Seq<u64>, b: int, lo: Seq<u64>, hi: Seq<u64>, los: Seq<u32>, his: Seq<u32>, k1: Seq<Seq<u64>>, s1: Seq<Seq<u32>>, f1: Seq<u64>)
    requires blocks_ok(k0, s0, f0), 0 <= b < k0.len(),
        lo.len() > 0, hi.len() > 0, lo.len() == los.len(), hi.len() == his.len(),
        k1 == k0.update(b, lo).insert(b + 1, hi), s1 == s0.update(b, los).insert(b + 1, his),
        f1 == f0.update(b, lo.last()).insert(b + 1, hi.last()),
    ensures blocks_ok(k1, s1, f1),
{
    assert forall|c: int| 0 <= c < k1.len() implies #[trigger] k1[c].len() > 0 && k1[c].len() == s1[c].len() && f1[c] == k1[c].last() by {
        if c < b { assert(k1[c] == k0[c] && s1[c] == s0[c] && f1[c] == f0[c]); }
        else if c > b + 1 { assert(k1[c] == k0[c - 1] && s1[c] == s0[c - 1] && f1[c] == f0[c - 1]); }
    }
}

impl Sorted {
    pub open spec fn kk(&self) -> Seq<Seq<u64>> { self.bk@.map_values(|v: Vec<u64>| v@) }
    pub open spec fn ss(&self) -> Seq<Seq<u32>> { self.bs@.map_values(|v: Vec<u32>| v@) }
    /// The keys and their slots, in order.
    pub open spec fn keys(&self) -> Seq<u64> { self.kk().flatten() }
    pub open spec fn slots(&self) -> Seq<u32> { self.ss().flatten() }

    pub open spec fn wf(&self) -> bool {
        &&& self.bk.len() == self.bs.len() && self.bk.len() == self.fences.len()
        &&& forall|b: int| 0 <= b < self.bk.len() ==> #[trigger] self.kk()[b].len() > 0 && self.kk()[b].len() == self.ss()[b].len() && self.fences@[b] == self.kk()[b].last()
        &&& sorted(self.keys())
    }

    /// Blocks' keys and slots line up: same start, same length.
    pub proof fn lemma_aligned(&self, b: int)
        requires self.wf(), 0 <= b <= self.bk.len(),
        ensures off(self.kk(), b) == off(self.ss(), b), self.keys().len() == self.slots().len(),
    {
        assert forall|c: int| 0 <= c < self.kk().len() implies #[trigger] self.kk()[c].len() == self.ss()[c].len() by {}
        lemma_same_off(self.kk(), self.ss(), b);
        lemma_same_len(self.kk(), self.ss());
    }

    /// A block's keys are sorted.
    pub proof fn lemma_block_sorted(&self, b: int)
        requires self.wf(), 0 <= b < self.bk.len(),
        ensures sorted(self.kk()[b]),
    {
        assert forall|i: int, j: int| 0 <= i < j < self.kk()[b].len() implies self.kk()[b][i] < self.kk()[b][j] by {
            lemma_at(self.kk(), b, i);
            lemma_at(self.kk(), b, j);
        }
    }

    /// Keys of an earlier block are less than keys of a later one.
    pub proof fn lemma_blocks_ordered(&self, a: int, i: int, b: int, j: int)
        requires self.wf(), 0 <= a < b < self.bk.len(), 0 <= i < self.kk()[a].len(), 0 <= j < self.kk()[b].len(),
        ensures self.kk()[a][i] < self.kk()[b][j],
    {
        lemma_at(self.kk(), a, i);
        lemma_at(self.kk(), b, j);
        lemma_off_next(self.kk(), a);
        lemma_off_mono(self.kk(), a + 1, b);
    }

    /// The fences are sorted.
    pub proof fn lemma_fences_sorted(&self)
        requires self.wf(),
        ensures sorted(self.fences@),
    {
        assert forall|a: int, b: int| 0 <= a < b < self.fences.len() implies self.fences@[a] < self.fences@[b] by {
            self.lemma_blocks_ordered(a, self.kk()[a].len() - 1, b, self.kk()[b].len() - 1);
        }
    }

    /// Key `k` is in no block but `b` (the first whose fence is at least
    /// `k`), and in block `b` only at its place there.
    pub proof fn lemma_only_there(&self, k: u64, b: int, i: int)
        requires self.wf(), is_place(self.fences@, k, b), b < self.bk.len(), is_place(self.kk()[b], k, i),
            i == self.kk()[b].len() || self.kk()[b][i] != k,
        ensures !self.keys().contains(k),
    {
        if self.keys().contains(k) {
            let j = choose|j: int| 0 <= j < self.keys().len() && self.keys()[j] == k;
            let (c, t) = lemma_in_block(self.kk(), j);
            lemma_at(self.kk(), c, t);
            if c < b {
                // At most the fence of block `c`, which is less than `k`.
                assert(self.fences@[c] < k);
                if t < self.kk()[c].len() - 1 { self.lemma_block_sorted(c); }
            } else if c > b {
                self.lemma_blocks_ordered(b, self.kk()[b].len() - 1, c, t);
                assert(self.fences@[b] >= k);
            } else {
                if t < i { assert(self.kk()[b][t] < k); } else if t > i { self.lemma_block_sorted(b); assert(self.kk()[b][i] >= k); assert(self.kk()[b][i] < self.kk()[b][t]); }
            }
        }
    }

    /// `get`, as written: `key`'s slot.
    pub fn get(&self, key: u64) -> (r: Option<u32>)
        requires self.wf(),
        ensures match r {
            Some(v) => exists|j: int| 0 <= j < self.keys().len() && self.keys()[j] == key && self.slots()[j] == v,
            None => !self.keys().contains(key),
        },
    {
        proof { self.lemma_fences_sorted(); }
        let b = place(&self.fences, key);
        if b >= self.bk.len() {
            proof {
                if self.keys().contains(key) {
                    let j = choose|j: int| 0 <= j < self.keys().len() && self.keys()[j] == key;
                    let (c, t) = lemma_in_block(self.kk(), j);
                    lemma_at(self.kk(), c, t);
                    assert(self.fences@[c] < key);
                    if t < self.kk()[c].len() - 1 { self.lemma_block_sorted(c); }
                }
            }
            return None;
        }
        let block = &self.bk[b];
        proof { self.lemma_block_sorted(b as int); assert(block@ == self.kk()[b as int]); }
        let i = place(block, key);
        // `key` is at most the block's last key (its fence): `i < len`.
        assert(i < block.len()) by { if i == block.len() { assert(self.kk()[b as int].last() < key); } }
        if block[i] == key {
            proof {
                lemma_at(self.kk(), b as int, i as int);
                self.lemma_aligned(b as int);
                lemma_at(self.ss(), b as int, i as int);
            }
            Some(self.bs[b][i])
        } else {
            proof { self.lemma_only_there(key, b as int, i as int); }
            None
        }
    }

    /// `remove`, as written: takes `key` off; its slot, if it had one. An
    /// emptied block goes.
    pub fn remove(&mut self, key: u64) -> (r: Option<u32>)
        requires old(self).wf(),
        ensures
            final(self).wf(),
            match r {
                Some(v) => exists|j: int| 0 <= j < old(self).keys().len() && old(self).keys()[j] == key && old(self).slots()[j] == v
                    && final(self).keys() == old(self).keys().remove(j) && final(self).slots() == old(self).slots().remove(j),
                None => !old(self).keys().contains(key) && final(self).keys() == old(self).keys() && final(self).slots() == old(self).slots(),
            },
    {
        proof { self.lemma_fences_sorted(); }
        let b = place(&self.fences, key);
        if b >= self.bk.len() {
            proof {
                if self.keys().contains(key) {
                    let j = choose|j: int| 0 <= j < self.keys().len() && self.keys()[j] == key;
                    let (c, t) = lemma_in_block(self.kk(), j);
                    lemma_at(self.kk(), c, t);
                    assert(self.fences@[c] < key);
                    if t < self.kk()[c].len() - 1 { self.lemma_block_sorted(c); }
                }
            }
            return None;
        }
        proof { self.lemma_block_sorted(b as int); }
        let i = place(&self.bk[b], key);
        if i == self.bk[b].len() || self.bk[b][i] != key {
            proof {
                assert(self.bk[b as int]@ == self.kk()[b as int]);
                self.lemma_only_there(key, b as int, i as int);
            }
            return None;
        }
        let ghost (k0, s0, f0) = (self.kk(), self.ss(), self.fences@);
        proof {
            lemma_at(k0, b as int, i as int);
            self.lemma_aligned(b as int);
            lemma_at(s0, b as int, i as int);
            lemma_split(k0, b as int);
            lemma_split(s0, b as int);
        }
        let ghost j = off(k0, b as int) + i;
        let mut ks = self.bk.remove(b);
        let mut ss = self.bs.remove(b);
        ks.remove(i);
        let slot = ss.remove(i);
        let ghost (nk, ns) = (ks@, ss@);
        assert(nk == k0[b as int].remove(i as int));
        assert(ns == s0[b as int].remove(i as int));
        // The keys and slots without `key`'s.
        proof {
            assert(k0.subrange(0, b as int).flatten() + nk + k0.subrange(b + 1, k0.len() as int).flatten() =~= k0.flatten().remove(j));
            assert(off(s0, b as int) == off(k0, b as int));
            assert(s0.subrange(0, b as int).flatten() + ns + s0.subrange(b + 1, s0.len() as int).flatten() =~= s0.flatten().remove(j));
            lemma_sorted_remove(k0.flatten(), j);
        }
        if ks.len() == 0 {
            self.fences.remove(b);
            proof {
                assert(self.kk() =~= k0.remove(b as int));
                assert(self.ss() =~= s0.remove(b as int));
                lemma_flat_remove(k0, b as int);
                lemma_flat_remove(s0, b as int);
                assert(nk =~= Seq::<u64>::empty());
                assert(ns =~= Seq::<u32>::empty());
                assert(self.keys() =~= k0.flatten().remove(j));
                assert(self.slots() =~= s0.flatten().remove(j));
            }
        } else {
            if i == ks.len() {
                let last = ks[ks.len() - 1];
                self.fences.set(b, last);
            }
            self.bk.insert(b, ks);
            self.bs.insert(b, ss);
            proof {
                assert(self.kk() =~= k0.update(b as int, nk));
                assert(self.ss() =~= s0.update(b as int, ns));
                lemma_flat_update(k0, b as int, nk);
                lemma_flat_update(s0, b as int, ns);
                assert(self.keys() =~= k0.flatten().remove(j));
                assert(self.slots() =~= s0.flatten().remove(j));
                assert forall|c: int| 0 <= c < self.bk.len() implies #[trigger] self.kk()[c].len() > 0 && self.kk()[c].len() == self.ss()[c].len() && self.fences@[c] == self.kk()[c].last() by {
                    if c == b as int { if (i as int) < nk.len() { assert(nk.last() == k0[c].last()); } }
                }
            }
        }
        Some(slot)
    }

    /// `key`'s place in the keys, from its block's: every key before
    /// block `b`'s place `i` is less, every key from it on is not.
    pub proof fn lemma_flat_place(&self, k: u64, b: int, i: int)
        requires self.wf(), 0 <= b < self.bk.len(), is_place(self.kk()[b], k, i),
            b == 0 || self.fences@[b - 1] < k,
            b == self.bk.len() - 1 || self.fences@[b] >= k,
        ensures is_place(self.keys(), k, off(self.kk(), b) + i),
    {
        let kk = self.kk();
        let q = off(kk, b) + i;
        lemma_split(kk, b);
        assert forall|j: int| 0 <= j < q implies self.keys()[j] < k by {
            let (c, t) = lemma_in_block(kk, j);
            lemma_at(kk, c, t);
            if c < b {
                if c < b - 1 { self.lemma_blocks_ordered(c, t, b - 1, kk[b - 1].len() - 1); }
                else if t < kk[c].len() - 1 { self.lemma_block_sorted(c); }
            } else if c > b {
                lemma_off_next(kk, b);
                lemma_off_mono(kk, b + 1, c);
            }
        }
        assert forall|j: int| q <= j < self.keys().len() implies self.keys()[j] >= k by {
            let (c, t) = lemma_in_block(kk, j);
            lemma_at(kk, c, t);
            if c > b {
                self.lemma_blocks_ordered(b, kk[b].len() - 1, c, t);
            } else if c < b {
                lemma_off_next(kk, c);
                lemma_off_mono(kk, c + 1, b);
            }
        }
    }

    /// Key `k` not at block `b`'s place `i` (its place in the keys, `b`
    /// the block its fences pick or the last): absent, and the keys with it
    /// inserted there are sorted; at the end of the last block, past every
    /// key.
    pub proof fn lemma_insert_point(&self, k: u64, b: int, i: int)
        requires self.wf(), 0 <= b < self.bk.len(), is_place(self.kk()[b], k, i), is_place(self.keys(), k, off(self.kk(), b) + i),
            b == self.bk.len() - 1 || self.fences@[b] >= k,
            !(i < self.kk()[b].len() && self.kk()[b][i] == k),
        ensures !self.keys().contains(k), sorted(self.keys().insert(off(self.kk(), b) + i, k)),
            i == self.kk()[b].len() ==> b == self.bk.len() - 1 && off(self.kk(), b) + i == self.keys().len(),
    {
        let kk = self.kk();
        let q = off(kk, b) + i;
        if i < kk[b].len() { lemma_at(kk, b, i); }
        else {
            lemma_off_next(kk, b);
            if b + 1 < kk.len() { assert(kk[b].last() >= k); assert(kk[b][kk[b].len() - 1] < k); }
            assert(kk.subrange(0, kk.len() as int) =~= kk);
        }
        lemma_absent(self.keys(), k, q);
        lemma_sorted_insert(self.keys(), k, q);
    }

    /// A new last block holding `key`, past every key.
    fn push_block(&mut self, key: u64, fresh: u32)
        requires old(self).wf(), forall|j: int| 0 <= j < old(self).keys().len() ==> old(self).keys()[j] < key,
        ensures final(self).wf(),
            final(self).keys() == old(self).keys().insert(old(self).keys().len() as int, key),
            final(self).slots() == old(self).slots().insert(old(self).keys().len() as int, fresh),
    {
        let ghost (k0, s0) = (self.kk(), self.ss());
        proof { if k0.len() > 0 { self.lemma_aligned(k0.len() as int); } else { assert(k0.flatten().len() == 0 && s0.flatten().len() == 0); } }
        let nk = vec![key];
        let ns = vec![fresh];
        assert(nk@ =~= seq![key]);
        assert(ns@ =~= seq![fresh]);
        self.fences.push(key);
        self.bk.push(nk);
        self.bs.push(ns);
        proof {
            assert(self.kk() =~= k0.push(seq![key]));
            assert(self.ss() =~= s0.push(seq![fresh]));
            k0.lemma_flatten_push(seq![key]);
            s0.lemma_flatten_push(seq![fresh]);
            assert(self.keys() =~= k0.flatten().insert(k0.flatten().len() as int, key));
            assert(self.slots() =~= s0.flatten().insert(k0.flatten().len() as int, fresh));
            assert(sorted(self.keys())) by {
                assert forall|x: int, y: int| 0 <= x < y < self.keys().len() implies self.keys()[x] < self.keys()[y] by {
                    if y < k0.flatten().len() { assert(self.keys()[x] == k0.flatten()[x] && self.keys()[y] == k0.flatten()[y]); }
                }
            }
            assert forall|c: int| 0 <= c < self.bk.len() implies #[trigger] self.kk()[c].len() > 0 && self.kk()[c].len() == self.ss()[c].len() && self.fences@[c] == self.kk()[c].last() by {
                if c < k0.len() { assert(self.kk()[c] == k0[c]); }
            }
        }
    }

    /// `key` and `fresh` put in block `b` at `i` (the key's place in the
    /// keys), absent before; the fence follows a new last key.
    #[verifier::rlimit(30)]
    fn insert_in(&mut self, b: usize, i: usize, key: u64, fresh: u32)
        requires old(self).wf(), b < old(self).bk.len(), is_place(old(self).kk()[b as int], key, i as int),
            sorted(old(self).keys().insert(off(old(self).kk(), b as int) + i, key)),
        ensures final(self).wf(), final(self).bk.len() == old(self).bk.len(),
            final(self).keys() == old(self).keys().insert(off(old(self).kk(), b as int) + i, key),
            final(self).slots() == old(self).slots().insert(off(old(self).kk(), b as int) + i, fresh),
    {
        let ghost (k0, s0, f0) = (self.kk(), self.ss(), self.fences@);
        let ghost q = off(k0, b as int) + i;
        proof { self.lemma_aligned(b as int); lemma_split(k0, b as int); lemma_split(s0, b as int); }
        let mut ks = self.bk.remove(b);
        let mut ss = self.bs.remove(b);
        if i == ks.len() { self.fences.set(b, key); }
        ks.insert(i, key);
        ss.insert(i, fresh);
        let ghost (nk, ns) = (ks@, ss@);
        self.bk.insert(b, ks);
        self.bs.insert(b, ss);
        proof {
            assert(self.kk() =~= k0.update(b as int, nk));
            assert(self.ss() =~= s0.update(b as int, ns));
            lemma_flat_update(k0, b as int, nk);
            lemma_flat_update(s0, b as int, ns);
            assert(self.keys() =~= k0.flatten().insert(q, key));
            assert(self.slots() =~= s0.flatten().insert(q, fresh));
            assert forall|c: int| 0 <= c < self.bk.len() implies #[trigger] self.kk()[c].len() > 0 && self.kk()[c].len() == self.ss()[c].len() && self.fences@[c] == self.kk()[c].last() by {
                if c == b as int { if (i as int) < k0[c].len() { assert(nk.last() == k0[c].last()); } } else { assert(self.kk()[c] == k0[c]); }
            }
        }
    }

    /// Block `b` (past `BLOCK` keys) split in two halves: the keys and
    /// slots as they were.
    #[verifier::rlimit(30)]
    fn split_block(&mut self, b: usize)
        requires old(self).wf(), b < old(self).bk.len(), old(self).kk()[b as int].len() > BLOCK,
        ensures final(self).wf(), final(self).keys() == old(self).keys(), final(self).slots() == old(self).slots(),
    {
        let ghost (k0, s0, f0) = (self.kk(), self.ss(), self.fences@);
        proof { lemma_split(k0, b as int); lemma_split(s0, b as int); }
        let mut ks = self.bk.remove(b);
        let mut ss = self.bs.remove(b);
        let ghost (ok, os) = (ks@, ss@);
        let hk = ks.split_off(BLOCK / 2);
        let hs = ss.split_off(BLOCK / 2);
        let lo_last = ks[ks.len() - 1];
        let hi_last = hk[hk.len() - 1];
        self.fences.set(b, lo_last);
        self.fences.insert(b + 1, hi_last);
        self.bk.insert(b, ks);
        self.bs.insert(b, ss);
        self.bk.insert(b + 1, hk);
        self.bs.insert(b + 1, hs);
        proof {
            assert(ok =~= ks@ + hk@);
            assert(os =~= ss@ + hs@);
            assert(self.kk() =~= k0.update(b as int, ks@).insert(b + 1, hk@));
            assert(self.ss() =~= s0.update(b as int, ss@).insert(b + 1, hs@));
            lemma_flat_split(k0, b as int, ks@, hk@);
            lemma_flat_split(s0, b as int, ss@, hs@);
            lemma_flat_update(k0, b as int, ok);
            assert(k0.update(b as int, ok) =~= k0);
            assert(s0.update(b as int, os) =~= s0);
            lemma_flat_update(s0, b as int, os);
            assert(self.keys() =~= k0.flatten());
            assert(self.slots() =~= s0.flatten());
            assert(hk@.last() == ok.last());
            lemma_blocks_after_split(k0, s0, f0, b as int, ks@, hk@, ss@, hs@, self.kk(), self.ss(), self.fences@);
        }
    }

    /// `get_or_insert`, as written (`make` gives `fresh`): `key`'s slot,
    /// made if it has none; whether it was made.
    pub fn get_or_insert(&mut self, key: u64, fresh: u32) -> (r: (u32, bool))
        requires old(self).wf(),
        ensures
            final(self).wf(),
            r.1 ==> !old(self).keys().contains(key) && r.0 == fresh && exists|q: int| 0 <= q <= old(self).keys().len()
                && final(self).keys() == old(self).keys().insert(q, key) && final(self).slots() == old(self).slots().insert(q, fresh),
            !r.1 ==> final(self).keys() == old(self).keys() && final(self).slots() == old(self).slots()
                && exists|j: int| 0 <= j < old(self).keys().len() && old(self).keys()[j] == key && old(self).slots()[j] == r.0,
    {
        let ghost (k0, s0, f0, o) = (self.kk(), self.ss(), self.fences@, *self);
        if self.bk.len() == 0 {
            proof { assert(k0 =~= Seq::<Seq<u64>>::empty()); assert(k0.flatten().len() == 0); }
            self.push_block(key, fresh);
            return (fresh, true);
        }
        proof { self.lemma_fences_sorted(); }
        let p = place(&self.fences, key);
        // Past every key: the last block.
        let b = if p < self.bk.len() { p } else { self.bk.len() - 1 };
        let last = b + 1 == self.bk.len();
        proof { self.lemma_block_sorted(b as int); }
        let i = place(&self.bk[b], key);
        proof {
            assert(self.bk[b as int]@ == k0[b as int]);
            if b > 0 { assert(f0[b - 1] < key); }
            self.lemma_flat_place(key, b as int, i as int);
        }
        let ghost q = off(k0, b as int) + i;
        if i < self.bk[b].len() && self.bk[b][i] == key {
            proof {
                lemma_at(k0, b as int, i as int);
                self.lemma_aligned(b as int);
                lemma_at(s0, b as int, i as int);
            }
            return (self.bs[b][i], false);
        }
        proof { self.lemma_insert_point(key, b as int, i as int); }
        // Past every key, the last block full: a new block.
        if i == self.bk[b].len() && last && self.bk[b].len() == BLOCK {
            proof { assert forall|j: int| 0 <= j < self.keys().len() implies self.keys()[j] < key by {} }
            self.push_block(key, fresh);
            return (fresh, true);
        }
        self.insert_in(b, i, key, fresh);
        if self.bk[b].len() > BLOCK {
            proof { assert(self.bk[b as int]@ == self.kk()[b as int]); }
            self.split_block(b);
        }
        (fresh, true)
    }
}

} // verus!
