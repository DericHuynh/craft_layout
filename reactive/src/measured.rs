//! The algebra under the chains (`PIPELINES.md` §3f). Every consumer is
//! a fold: the homomorphism out of the items into some monoid. What the
//! monoid allows decides what is kept:
//! - a group (sums, counts): one running total, a change subtracted and
//!   added (the sinks in `chain`, over [`Additive`]);
//! - a monoid without inverses (`fold`, `reduce`, `product`): its value
//!   per block of items, the blocks' values combined in a segment tree
//!   ([`SegTree`]), since nothing can be taken back out;
//! - positions (sorting): counts, a group again, so blocks of sorted items
//!   with their counts in Fenwick trees ([`Tree`]), which answer prefix
//!   sums and search them.
//!
//! The block's value is the measure (Hinze and Paterson's measured trees):
//! the monoid evaluated on the block, so a structure over blocks is one
//! over monoid values, whatever the items are.

use alloc::vec::Vec;

/// A monoid: `combine` associative, `identity` neutral.
pub(crate) trait Monoid {
    type T: Clone;
    fn identity(&self) -> Self::T;
    fn combine(&self, a: &Self::T, b: &Self::T) -> Self::T;
}

/// A semigroup's operation with an identity adjoined (`None`): the free
/// way to make `op` a monoid, so `reduce` needs no identity of its own.
pub(crate) struct Adjoined<F, A>(pub(crate) F, pub(crate) core::marker::PhantomData<fn() -> A>);

impl<A: Clone, F: Fn(&A, &A) -> A> Monoid for Adjoined<F, A> {
    type T = Option<A>;
    #[inline]
    fn identity(&self) -> Option<A> { None }
    #[inline]
    fn combine(&self, a: &Option<A>, b: &Option<A>) -> Option<A> {
        match (a, b) { (Some(a), Some(b)) => Some((self.0)(a, b)), (Some(x), None) | (None, Some(x)) => Some(x.clone()), (None, None) => None }
    }
}

/// A homomorphism from the items into an abelian group, given by where
/// each item goes and applied in place: the result after a change is the
/// old total, less the old item's image, plus the new one's. The free
/// abelian group on the items is what changes live in (an entry going
/// is minus one of its item), so this is everything a group consumer
/// needs. `sum` sends an item to itself, `count` each to one, `any`/`all`
/// each to (one if yes, one).
pub(crate) trait Additive<I> {
    type T: Clone;
    type Out: PartialEq;
    fn zero(&self) -> Self::T;
    fn add(&self, total: &mut Self::T, item: &I);
    fn sub(&self, total: &mut Self::T, item: &I);
    /// Every item has the same image (counting): `n` of them at once,
    /// which turns a sweep into counting bits.
    const UNIFORM: bool = false;
    fn add_many(&self, _total: &mut Self::T, _n: usize) {}
    /// Adds another total (of other items): the group's operation, which
    /// combines totals of disjoint slot ranges (PIPELINES §6).
    fn merge(&self, total: &mut Self::T, other: &Self::T);
    fn out(&self, total: &Self::T) -> Self::Out;
}

/// A segment tree: per leaf a monoid value, each node its children's
/// combination, so a changed leaf re-combines its path, O(log n).
/// Leaves are blocks of items, not items (`chain::Folded`): the items stay
/// where they are, and the tree is the blocks' values only.
pub(crate) struct SegTree<M: Monoid> { size: usize, nodes: Vec<M::T> }

impl<M: Monoid> SegTree<M> {
    pub(crate) const fn new() -> Self { SegTree { size: 0, nodes: Vec::new() } }

    /// Leaf `leaf` is `value`.
    pub(crate) fn set(&mut self, m: &M, leaf: usize, value: M::T) {
        if leaf >= self.size {
            // Twice the room, the leaves kept, the rest combined again.
            let size = (leaf + 1).next_power_of_two();
            let mut nodes = alloc::vec![m.identity(); 2 * size];
            for i in 0..self.size { nodes[size + i] = core::mem::replace(&mut self.nodes[self.size + i], m.identity()); }
            for i in (1..size).rev() { nodes[i] = m.combine(&nodes[2 * i], &nodes[2 * i + 1]); }
            (self.size, self.nodes) = (size, nodes);
        }
        let mut i = self.size + leaf;
        self.nodes[i] = value;
        while i > 1 {
            i /= 2;
            self.nodes[i] = m.combine(&self.nodes[2 * i], &self.nodes[2 * i + 1]);
        }
    }

    /// Every leaf's value, then each node combined once, bottom-up: O(n).
    pub(crate) fn refill(&mut self, m: &M, leaves: impl ExactSizeIterator<Item = M::T>) {
        let size = leaves.len().max(1).next_power_of_two();
        let mut nodes = alloc::vec![m.identity(); 2 * size];
        for (i, value) in leaves.enumerate() { nodes[size + i] = value; }
        for i in (1..size).rev() { nodes[i] = m.combine(&nodes[2 * i], &nodes[2 * i + 1]); }
        (self.size, self.nodes) = (size, nodes);
    }

    /// Every leaf combined.
    pub(crate) fn total(&self, m: &M) -> M::T { self.nodes.get(1).cloned().unwrap_or_else(|| m.identity()) }
}

/// A Fenwick tree of counts per block (1-based): prefix sums and a search
/// over them in O(log n). Counts are a group, so a block's count changes
/// by adding the difference, and a block appended or taken off the end
/// costs O(log n) too.
#[derive(Default)]
struct Fenwick(Vec<u32>);

impl Fenwick {
    /// From each block's count.
    fn rebuild(&mut self, counts: impl ExactSizeIterator<Item = u32>) {
        let n = counts.len();
        self.0.clear();
        self.0.resize(n + 1, 0);
        for (i, c) in counts.enumerate() {
            let i = i + 1;
            self.0[i] += c;
            let parent = i + (i & i.wrapping_neg());
            if parent <= n { self.0[parent] += self.0[i]; }
        }
    }
    #[inline]
    fn add(&mut self, block: usize, delta: i32) {
        let mut i = block + 1;
        while i < self.0.len() {
            self.0[i] = (self.0[i] as i32 + delta) as u32;
            i += i & i.wrapping_neg();
        }
    }
    /// The counts of the first `i` blocks.
    #[inline]
    fn prefix(&self, mut i: usize) -> u32 {
        let mut sum = 0;
        while i > 0 { sum += self.0[i]; i -= i & i.wrapping_neg(); }
        sum
    }
    /// One more block at the end: its node is its count and those of the
    /// blocks its range covers.
    fn push(&mut self, count: u32) {
        if self.0.is_empty() { self.0.push(0); }
        let i = self.0.len();
        let covered = self.prefix(i - 1) - self.prefix(i - (i & i.wrapping_neg()));
        self.0.push(count + covered);
    }
    /// The last block gone: its node covers only blocks before it, which
    /// keep theirs.
    fn pop(&mut self) { self.0.pop(); }
}

/// What a sorted tree keeps per item besides its place: nothing (`()`,
/// no memory), or a mark (`bool`), counted per block, so the first marked
/// item is found in O(log n) (`position(p)`: the items `p` says yes to).
pub(crate) trait Mark: Copy {
    const COUNTS: bool;
    fn marked(self) -> bool;
}
impl Mark for () { const COUNTS: bool = false; #[inline] fn marked(self) -> bool { false } }
impl Mark for bool { const COUNTS: bool = true; #[inline] fn marked(self) -> bool { self } }

/// A sorted sequence of distinct items with their slots: positions in
/// O(log n) both ways.
///
/// Blocks, not a pointer tree: a change finds its block among the blocks'
/// last items (`fences`, contiguous), its place within the block, and
/// moves at most a block's items, all in contiguous memory. Both searches
/// count the items before the one sought, which for small plain items is
/// a compare and add per item with no branch: the compiler vectorizes it
/// (`count_before`). The blocks' counts (and marked counts) are Fenwick
/// trees. A key range is a contiguous run of blocks, so
/// `blocks.split_at_mut` hands disjoint key ranges to separate workers,
/// checked by the borrow checker (`PIPELINES.md`).
pub(crate) struct Tree<T, L: Mark = ()> {
    /// Non-empty, sorted, every item of one before every item of the next.
    blocks: Vec<Block<T, L>>,
    /// Each block's last item, in block order: what `block_of` searches.
    fences: Vec<T>,
    /// Items per block.
    sizes: Fenwick,
    /// Marked items per block (empty unless `L` counts).
    marked: Fenwick,
    len: usize,
}

/// A block's items and, apart, their slots and marks: the items
/// contiguous, for the counting search. (Marks of `()` take no memory.)
pub(crate) struct Block<T, L> { pub(crate) items: Vec<T>, slots: Vec<u32>, marks: Vec<L> }

/// Items per block, at most. Inserting moves up to this many; a full
/// block passes items to a neighbour, or splits (DESIGN_LOG 69).
pub(crate) const BLOCK: usize = 128;

/// Searches narrow by halving to this many items, then count them.
const WINDOW: usize = 8;

/// How many of `sorted` come before `item`: its place. Halving down to a
/// window of `WINDOW` items (a branch a step, each mispredicted half the
/// time), then, for small plain items (numbers, small tuples of them), a
/// count of compares with no branch, which vectorizes; items that own
/// memory (strings), where a compare costs more, keep halving.
#[inline]
fn count_before<T>(sorted: &[T], item: &T, cmp: &impl Fn(&T, &T) -> core::cmp::Ordering) -> usize {
    if !(core::mem::size_of::<T>() <= 16 && !core::mem::needs_drop::<T>()) {
        return sorted.partition_point(|x| cmp(x, item).is_lt());
    }
    let (mut lo, mut hi) = (0, sorted.len());
    while hi - lo > WINDOW {
        let mid = lo + (hi - lo) / 2;
        if cmp(&sorted[mid], item).is_lt() { lo = mid + 1 } else { hi = mid }
    }
    lo + sorted[lo..hi].iter().map(|x| cmp(x, item).is_lt() as usize).sum::<usize>()
}

/// How many of `marks` are marked.
#[inline]
fn marked<L: Mark>(marks: &[L]) -> u32 { if L::COUNTS { marks.iter().filter(|m| m.marked()).count() as u32 } else { 0 } }

impl<T, L: Mark> Tree<T, L> {
    pub(crate) fn new() -> Self { Tree { blocks: Vec::new(), fences: Vec::new(), sizes: Fenwick::default(), marked: Fenwick::default(), len: 0 } }

    pub(crate) fn len(&self) -> usize { self.len }

    /// The tree of `sorted` (in order, distinct): cut into blocks three
    /// quarters full, room to grow before splitting.
    pub(crate) fn from_sorted(sorted: Vec<(T, u32, L)>) -> Self where T: Clone {
        let len = sorted.len();
        let per = BLOCK * 3 / 4;
        let mut blocks = Vec::with_capacity(len.div_ceil(per));
        let mut fences = Vec::with_capacity(len.div_ceil(per));
        let mut rest = sorted.into_iter().peekable();
        while rest.peek().is_some() {
            let mut block = Block { items: Vec::with_capacity(per), slots: Vec::with_capacity(per), marks: Vec::with_capacity(if core::mem::size_of::<L>() == 0 { 0 } else { per }) };
            for (item, slot, mark) in rest.by_ref().take(per) { block.items.push(item); block.slots.push(slot); block.marks.push(mark); }
            fences.push(block.items.last().expect("a block is not empty").clone());
            blocks.push(block);
        }
        let mut tree = Tree { blocks, fences, sizes: Fenwick::default(), marked: Fenwick::default(), len };
        tree.recount();
        tree
    }

    /// The block `item` belongs in: the first whose last item is not
    /// before it, else the last block.
    fn block_of(&self, item: &T, cmp: &impl Fn(&T, &T) -> core::cmp::Ordering) -> usize {
        count_before(&self.fences, item, cmp).min(self.blocks.len().saturating_sub(1))
    }

    /// The Fenwick trees from the blocks, after blocks came or went in the
    /// middle.
    fn recount(&mut self) {
        self.sizes.rebuild(self.blocks.iter().map(|b| b.items.len() as u32));
        if L::COUNTS { self.marked.rebuild(self.blocks.iter().map(|b| marked(&b.marks))); }
    }

    /// Block `b` gained (or lost) `items` items, `marks` of them marked.
    #[inline]
    fn resize(&mut self, b: usize, items: i32, marks: i32) {
        self.sizes.add(b, items);
        if L::COUNTS && marks != 0 { self.marked.add(b, marks); }
    }

    /// A block appended, of `block`'s counts.
    fn push_block(&mut self, block: Block<T, L>) where T: Clone {
        self.fences.push(block.items.last().expect("a block is not empty").clone());
        self.sizes.push(block.items.len() as u32);
        if L::COUNTS { self.marked.push(marked(&block.marks)); }
        self.blocks.push(block);
    }

    /// Files `item` (not already in) with `slot` and its mark.
    pub(crate) fn insert(&mut self, item: T, slot: u32, mark: L, cmp: &impl Fn(&T, &T) -> core::cmp::Ordering) where T: Clone {
        self.len += 1;
        if self.blocks.is_empty() {
            self.push_block(Block { items: alloc::vec![item], slots: alloc::vec![slot], marks: alloc::vec![mark] });
            return;
        }
        let b = self.block_of(&item, cmp);
        let block = &mut self.blocks[b];
        let at = count_before(&block.items, &item, cmp);
        if at == block.items.len() { self.fences[b] = item.clone(); }
        block.items.insert(at, item);
        block.slots.insert(at, slot);
        block.marks.insert(at, mark);
        self.resize(b, 1, mark.marked() as i32);
        if self.blocks[b].items.len() > BLOCK { self.overflow(b); }
    }

    /// Block `b` holds one item too many. Moving blocks after it, and
    /// recounting, costs as many steps as there are blocks, so it is the
    /// last resort:
    /// - the last block hands its upper half to a new last block: nothing
    ///   moves, and the counts grow by a block (O(log n));
    /// - else a neighbour with room takes items, as a B-tree rotates:
    ///   no block is made, only two blocks' counts change;
    /// - else (both neighbours full) the block splits, those after it move
    ///   along, and the counts are rebuilt.
    fn overflow(&mut self, b: usize) where T: Clone {
        if b + 1 == self.blocks.len() {
            let block = &mut self.blocks[b];
            let upper = Block { items: block.items.split_off(BLOCK / 2), slots: block.slots.split_off(BLOCK / 2), marks: block.marks.split_off(BLOCK / 2) };
            self.fences[b] = block.items.last().expect("a split keeps items").clone();
            self.resize(b, -(upper.items.len() as i32), -(marked(&upper.marks) as i32));
            self.push_block(upper);
            return;
        }
        let right = self.blocks[b + 1].items.len();
        if right < BLOCK {
            // The upper part, to the front of the right neighbour.
            let (left, rest) = self.blocks.split_at_mut(b + 1);
            let (from, to) = (&mut left[b], &mut rest[0]);
            let k = (from.items.len() - right).div_ceil(2);
            let cut = from.items.len() - k;
            let moved = marked(&from.marks[cut..]) as i32;
            to.items.splice(0..0, from.items.drain(cut..));
            to.slots.splice(0..0, from.slots.drain(cut..));
            to.marks.splice(0..0, from.marks.drain(cut..));
            self.fences[b] = from.items.last().expect("half stays").clone();
            self.resize(b, -(k as i32), -moved);
            self.resize(b + 1, k as i32, moved);
            return;
        }
        if b > 0 && self.blocks[b - 1].items.len() < BLOCK {
            // The lower part, to the end of the left neighbour.
            let (left, rest) = self.blocks.split_at_mut(b);
            let (to, from) = (&mut left[b - 1], &mut rest[0]);
            let k = (from.items.len() - to.items.len()).div_ceil(2);
            let moved = marked(&from.marks[..k]) as i32;
            to.items.extend(from.items.drain(..k));
            to.slots.extend(from.slots.drain(..k));
            to.marks.extend(from.marks.drain(..k));
            self.fences[b - 1] = to.items.last().expect("items moved in").clone();
            self.resize(b - 1, k as i32, moved);
            self.resize(b, -(k as i32), -moved);
            return;
        }
        let block = &mut self.blocks[b];
        let upper = Block { items: block.items.split_off(BLOCK / 2), slots: block.slots.split_off(BLOCK / 2), marks: block.marks.split_off(BLOCK / 2) };
        self.fences[b] = block.items.last().expect("a split keeps items").clone();
        self.fences.insert(b + 1, upper.items.last().expect("a split keeps items").clone());
        self.blocks.insert(b + 1, upper);
        self.recount();
    }

    /// Takes `item` out, if in.
    pub(crate) fn remove(&mut self, item: &T, cmp: &impl Fn(&T, &T) -> core::cmp::Ordering) where T: Clone {
        if self.blocks.is_empty() { return; }
        let b = self.block_of(item, cmp);
        let block = &mut self.blocks[b];
        let at = count_before(&block.items, item, cmp);
        if at == block.items.len() || !cmp(&block.items[at], item).is_eq() { return; }
        block.items.remove(at);
        block.slots.remove(at);
        let mark = block.marks.remove(at);
        self.len -= 1;
        if block.items.is_empty() {
            self.blocks.remove(b);
            self.fences.remove(b);
            if b == self.blocks.len() {
                self.sizes.pop();
                if L::COUNTS { self.marked.pop(); }
            } else {
                self.recount();
            }
        } else {
            if at == block.items.len() { self.fences[b] = block.items[at - 1].clone(); }
            self.resize(b, -1, -(mark.marked() as i32));
        }
    }

    /// Where `item` is, if in: its block's place by the Fenwick tree, then
    /// its place in the block.
    pub(crate) fn rank(&self, item: &T, cmp: &impl Fn(&T, &T) -> core::cmp::Ordering) -> Option<usize> {
        if self.blocks.is_empty() { return None; }
        let b = self.block_of(item, cmp);
        let block = &self.blocks[b];
        let at = count_before(&block.items, item, cmp);
        if at == block.items.len() || !cmp(&block.items[at], item).is_eq() { return None; }
        Some(self.sizes.prefix(b) as usize + at)
    }

    /// The slot of the item at position `i`: the Fenwick tree finds its
    /// block, then it is an index.
    pub(crate) fn nth(&self, i: usize) -> Option<u32> {
        if i >= self.len { return None; }
        let n = self.blocks.len();
        let (mut pos, mut rest) = (0usize, i as u32);
        let mut step = n.next_power_of_two();
        while step > 0 {
            let next = pos + step;
            if next <= n && self.sizes.0[next] <= rest { pos = next; rest -= self.sizes.0[next]; }
            step >>= 1;
        }
        Some(self.blocks[pos].slots[rest as usize])
    }

    /// The position of the first marked item: the first block with a mark,
    /// found by descending the marked counts (the items before it summed
    /// on the way, the two trees having one shape), then within it.
    pub(crate) fn first_marked(&self) -> Option<usize> {
        if !L::COUNTS || self.marked.prefix(self.blocks.len()) == 0 { return None; }
        let n = self.blocks.len();
        let (mut pos, mut before) = (0usize, 0usize);
        let mut step = n.next_power_of_two();
        while step > 0 {
            let next = pos + step;
            if next <= n && self.marked.0[next] == 0 { pos = next; before += self.sizes.0[next] as usize; }
            step >>= 1;
        }
        let at = self.blocks[pos].marks.iter().position(|m| m.marked())?;
        Some(before + at)
    }

    #[cfg(test)]
    pub(crate) fn check(&self) where T: PartialEq + core::fmt::Debug {
        let mut sizes = Fenwick::default();
        sizes.rebuild(self.blocks.iter().map(|b| b.items.len() as u32));
        assert_eq!(self.sizes.0, sizes.0, "sizes as rebuilt");
        if L::COUNTS {
            let mut marks = Fenwick::default();
            marks.rebuild(self.blocks.iter().map(|b| marked(&b.marks)));
            assert_eq!(self.marked.0, marks.0, "marks as rebuilt");
        }
        assert!(self.blocks.iter().all(|b| !b.items.is_empty() && b.items.len() <= BLOCK && b.slots.len() == b.items.len() && b.marks.len() == b.items.len()));
        for (b, block) in self.blocks.iter().enumerate() { assert_eq!(&self.fences[b], block.items.last().unwrap()); }
    }
}

#[cfg(test)]
mod tests {
    use super::{Adjoined, Monoid, SegTree, Tree};
    use alloc::vec::Vec;

    fn rng(mut seed: u64) -> impl FnMut() -> u64 { move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed } }

    /// Appends (a new last block), prepends and clustered inserts
    /// (neighbours taking the overflow, then splits), and removals that
    /// empty the last block: every position right, and the counts kept
    /// without a rebuild equal to counts rebuilt from scratch.
    #[test]
    fn overflows_keep_positions_and_sizes() {
        let check = |tree: &Tree<(u32, u32)>, model: &[(u32, u32)]| {
            assert_eq!(tree.len(), model.len());
            for (i, item) in model.iter().enumerate() { assert_eq!(tree.nth(i), Some(item.1), "position {i}"); }
            tree.check();
        };
        let rounds = if cfg!(miri) { 300 } else { 5000 };
        let mut tree = Tree::new();
        let mut model: Vec<(u32, u32)> = Vec::new();
        for i in 0..rounds { let item = (1_000_000 + i, i); tree.insert(item, i, (), &Ord::cmp); model.push(item); }
        check(&tree, &model);
        for i in 0..rounds { let item = (999_999 - i, rounds + i); tree.insert(item, rounds + i, (), &Ord::cmp); model.insert(0, item); }
        check(&tree, &model);
        for i in 0..rounds { let item = (999_999 + (i % 7), 9_000_000 + i); let at = model.partition_point(|x| x < &item); tree.insert(item, 9_000_000 + i, (), &Ord::cmp); model.insert(at, item); }
        check(&tree, &model);
        for _ in 0..rounds { let item = model.pop().unwrap(); tree.remove(&item, &Ord::cmp); }
        check(&tree, &model);
    }

    /// Items that own memory (strings) search by halving, not counting:
    /// the same order either way.
    #[test]
    fn owned_items_order_as_plain_ones() {
        use alloc::string::{String, ToString};
        let mut next = rng(0x1234_5678_9abc_def1);
        let mut tree: Tree<(String, u32)> = Tree::new();
        let mut model: Vec<(String, u32)> = Vec::new();
        for _ in 0..if cfg!(miri) { 300 } else { 6000 } {
            let item = (((next() % 900) as u32).to_string(), (next() % 3) as u32);
            match model.binary_search(&item) {
                Ok(at) => { model.remove(at); tree.remove(&item, &Ord::cmp); }
                Err(at) => { model.insert(at, item.clone()); tree.insert(item, at as u32, (), &Ord::cmp); }
            }
        }
        assert_eq!(tree.len(), model.len());
        for (i, item) in model.iter().enumerate() { assert_eq!(tree.rank(item, &Ord::cmp), Some(i)); }
    }

    /// Random inserts and removals across many blocks, each item marked
    /// or not, against a sorted vector: every position, and the first
    /// marked one, agree; the counts match a rebuild.
    #[test]
    fn blocks_match_a_sorted_vector() {
        let mut next = rng(0x2545_f491_4f6c_dd1d);
        let mut tree: Tree<(u32, u32), bool> = Tree::new();
        let mut model: Vec<((u32, u32), bool)> = Vec::new();
        let rounds = if cfg!(miri) { 600 } else { 40_000 };
        for round in 0..rounds {
            let item = ((next() % 3000) as u32, (next() % 7) as u32);
            // Rarely marked, so the first mark is often deep.
            let mark = next() % 61 == 0;
            match model.binary_search_by(|(x, _)| x.cmp(&item)) {
                Ok(at) => { model.remove(at); tree.remove(&item, &Ord::cmp); }
                Err(at) => { model.insert(at, (item, mark)); tree.insert(item, item.0 * 10 + item.1, mark, &Ord::cmp); }
            }
            if round % 9000 == 8999 { for (item, _) in model.drain(..) { tree.remove(&item, &Ord::cmp); } }
            if round % 97 == 0 || model.len() < 3 {
                assert_eq!(tree.len(), model.len());
                for (i, &((a, b), _)) in model.iter().enumerate() { assert_eq!(tree.nth(i), Some(a * 10 + b), "position {i} of {}", model.len()); }
                assert_eq!(tree.nth(model.len()), None);
                assert_eq!(tree.first_marked(), model.iter().position(|(_, m)| *m), "first marked");
                tree.check();
            }
        }
        // Built from sorted items too.
        let tree = Tree::from_sorted(model.iter().map(|&(item, m)| (item, item.0 * 10 + item.1, m)).collect());
        assert_eq!(tree.first_marked(), model.iter().position(|(_, m)| *m));
        tree.check();
    }

    /// The segment tree against folding the leaves in order, for a
    /// non-commutative monoid (it keeps order among leaves).
    #[test]
    fn segment_tree_folds_in_leaf_order() {
        use alloc::string::String;
        let m = Adjoined(|a: &String, b: &String| alloc::format!("{a}{b}"), core::marker::PhantomData);
        let mut next = rng(0x5555_1234_aaaa_9999);
        let mut tree = SegTree::new();
        let mut model: Vec<Option<String>> = Vec::new();
        for _ in 0..if cfg!(miri) { 200 } else { 3000 } {
            let leaf = (next() % 40) as usize;
            let value = (next() % 4 != 0).then(|| String::from(['a', 'b', 'c', 'd'][(next() % 4) as usize]));
            if model.len() <= leaf { model.resize(leaf + 1, None); }
            model[leaf] = value.clone();
            tree.set(&m, leaf, value);
            let want = model.iter().fold(m.identity(), |acc, x| m.combine(&acc, x));
            assert_eq!(tree.total(&m), want);
        }
        let mut fresh = SegTree::new();
        fresh.refill(&m, model.clone().into_iter());
        assert_eq!(fresh.total(&m), tree.total(&m));
    }
}
