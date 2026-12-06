//! A prototype of layout stored as its topology (`STORAGE.md` §6c): what an
//! element keeps is what its position and kind do not determine.
//!
//! - **Topology:** nodes in preorder, each with its subtree size and its
//!   parent. The first child of `i` is `i + 1`, its next sibling
//!   `i + size(i)`, its subtree the interval `[i, i + size(i))`.
//! - **Declarations:** each node names a [`Patch`] by id, interned: nodes
//!   built alike share one, and id 0 is the default (a column that fills
//!   its parent's width and fits its content's height, as craft_ui's `div`).
//! - **Solved sizes:** kept only for nodes whose size is computed (a fill
//!   share, a content size); every other size follows from the node's patch
//!   and its parent's size, and every position from its siblings' sizes, so
//!   neither is stored. A presence bit per node says which sizes are kept;
//!   they are packed in preorder.
//!
//! The solver covers stacks (a main axis, start arrangement, a gap) of
//! boxes sized in pixels, filling their parent or fitting their content,
//! with padding, and leaves of fixed content. Lengths are in units of
//! 1/65536 px, as `craft_layout`'s `Lu`.
#![no_std]
extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

/// A length in units of 1/65536 px.
pub type Len = i64;

/// One pixel.
pub const PX: Len = 1 << 16;

/// An axis: 0 is x, 1 is y.
pub type Axis = usize;

/// How a node is sized along one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Size {
    /// A fixed length.
    Px(Len),
    /// Along its parent's main axis, an equal share of the room its
    /// siblings leave; across it, the parent's content box.
    Fill,
    /// Its content's size: its children laid end to end along its own
    /// axis, the largest across it, or its fixed content; plus padding.
    /// Children that fill count as nothing.
    Fit,
}

/// A node's declarations: everything about it that is not its place in
/// the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Patch {
    /// The axis its children are laid along.
    pub axis: Axis,
    /// Between consecutive children.
    pub gap: Len,
    /// Its size along x and y.
    pub size: [Size; 2],
    /// Its padding, `[x, y]` each `[start, end]`.
    pub padding: [[Len; 2]; 2],
    /// Fixed content of a leaf (as a text's measured size).
    pub content: Option<[Len; 2]>,
}

impl Patch {
    /// The default: a column filling its parent's width and fitting its
    /// content's height.
    pub const DEFAULT: Patch = Patch { axis: 1, gap: 0, size: [Size::Fill, Size::Fit], padding: [[0; 2]; 2], content: None };
}

/// Interned patches; id 0 is [`Patch::DEFAULT`].
struct Patches {
    list: Vec<Patch>,
    ids: BTreeMap<Patch, u32>,
}

impl Patches {
    fn new() -> Self {
        let mut ids = BTreeMap::new();
        ids.insert(Patch::DEFAULT, 0);
        Patches { list: alloc::vec![Patch::DEFAULT], ids }
    }

    fn intern(&mut self, patch: Patch) -> u32 {
        if let Some(&id) = self.ids.get(&patch) {
            return id;
        }
        let id = self.list.len() as u32;
        self.list.push(patch);
        self.ids.insert(patch, id);
        id
    }
}

/// One bit per node, with the count of set bits before each word: rank in
/// O(1), about 1.5 bits a node.
#[derive(Default)]
struct Plane {
    words: Vec<u64>,
    /// Set bits before each word.
    before: Vec<u32>,
}

impl Plane {
    fn with_len(n: usize) -> Self {
        Plane { words: alloc::vec![0; n.div_ceil(64)], before: Vec::new() }
    }

    fn set(&mut self, i: usize) {
        self.words[i / 64] |= 1 << (i % 64);
    }

    fn get(&self, i: usize) -> bool {
        self.words.get(i / 64).is_some_and(|word| word >> (i % 64) & 1 != 0)
    }

    /// Counts the bits before each word, after the bits are set.
    fn seal(&mut self) {
        self.before = Vec::with_capacity(self.words.len());
        let mut total = 0;
        for word in &self.words {
            self.before.push(total);
            total += word.count_ones();
        }
    }

    /// The set bits before `i`.
    fn rank(&self, i: usize) -> usize {
        let word = i / 64;
        let below = self.words[word] & ((1u64 << (i % 64)) - 1);
        self.before[word] as usize + below.count_ones() as usize
    }
}

/// `a / b` for `a ≥ 0, b > 0`, rounded to the nearest, ties to even.
fn nearest_even(a: Len, b: Len) -> Len {
    let (q, r) = (a / b, a % b);
    match (2 * r).cmp(&b) {
        core::cmp::Ordering::Less => q,
        core::cmp::Ordering::Greater => q + 1,
        core::cmp::Ordering::Equal => q + (q & 1),
    }
}

/// A tree in preorder.
pub struct Tree {
    /// Each node's subtree size, itself included.
    size: Vec<u32>,
    /// Each node's parent; the root's is itself.
    parent: Vec<u32>,
    /// Each node's patch id.
    patch: Vec<u32>,
    patches: Patches,
    /// Which nodes keep a solved size.
    kept: Plane,
    /// The kept sizes, in preorder.
    sizes: Vec<[Len; 2]>,
    /// The window of the last solve.
    window: [Len; 2],
}

/// Builds a tree in preorder: [`open`](Self::open) a node, add its
/// children, [`close`](Self::close) it.
pub struct Builder {
    tree: Tree,
    open: Vec<u32>,
}

impl Builder {
    /// A tree whose root has `root`.
    pub fn new(root: Patch) -> Self {
        let mut patches = Patches::new();
        let id = patches.intern(root);
        let tree = Tree { size: alloc::vec![1], parent: alloc::vec![0], patch: alloc::vec![id], patches, kept: Plane::default(), sizes: Vec::new(), window: [0; 2] };
        Builder { tree, open: alloc::vec![0] }
    }

    /// Opens a child of the innermost open node: the next node in preorder.
    /// Its index.
    pub fn open(&mut self, patch: Patch) -> u32 {
        let id = self.tree.patches.intern(patch);
        let index = self.tree.size.len() as u32;
        let parent = *self.open.last().expect("the root is open");
        self.tree.size.push(1);
        self.tree.parent.push(parent);
        self.tree.patch.push(id);
        self.open.push(index);
        index
    }

    /// Closes the innermost open node: its subtree is complete.
    pub fn close(&mut self) {
        let index = self.open.pop().expect("a node is open") as usize;
        let end = self.tree.size.len();
        self.tree.size[index] = (end - index) as u32;
    }

    /// A leaf: [`open`](Self::open) then [`close`](Self::close).
    pub fn leaf(&mut self, patch: Patch) -> u32 {
        let index = self.open(patch);
        self.close();
        index
    }

    /// The tree, every node closed.
    pub fn finish(mut self) -> Tree {
        while self.open.len() > 1 {
            self.close();
        }
        self.tree.size[0] = self.tree.size.len() as u32;
        self.tree
    }
}

impl Tree {
    /// The number of nodes.
    pub fn len(&self) -> usize {
        self.size.len()
    }

    /// Whether the tree is only its root.
    pub fn is_empty(&self) -> bool {
        self.size.len() <= 1
    }

    /// `i`'s patch.
    pub fn patch(&self, i: usize) -> &Patch {
        &self.patches.list[self.patch[i] as usize]
    }

    /// `i`'s children, in order.
    pub fn children(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let end = i + self.size[i] as usize;
        let mut next = i + 1;
        core::iter::from_fn(move || {
            if next >= end { return None; }
            let child = next;
            next += self.size[child] as usize;
            Some(child)
        })
    }

    /// `i`'s parent; `None` for the root.
    pub fn parent(&self, i: usize) -> Option<usize> {
        (i != 0).then(|| self.parent[i] as usize)
    }

    /// The number of distinct patches.
    pub fn patch_count(&self) -> usize {
        self.patches.list.len()
    }

    /// The number of nodes whose size is kept.
    pub fn kept(&self) -> usize {
        self.sizes.len()
    }

    /// Whether `i`'s size follows from its patch and its parent's size
    /// alone, so it is not kept: a fixed length, filling across its
    /// parent's axis, or fitting nothing (a box with no children or
    /// content is its padding).
    fn derived(&self, i: usize) -> bool {
        let p = self.patch(i);
        let parent_axis = self.parent(i).map(|parent| self.patch(parent).axis);
        (0..2).all(|axis| match p.size[axis] {
            Size::Px(_) => true,
            Size::Fill => i == 0 || parent_axis != Some(axis),
            Size::Fit => self.size[i] == 1 && p.content.is_none(),
        })
    }

    /// `i`'s size from its patch and its parent's content box, where it
    /// is [`derived`](Self::derived).
    fn derived_size(&self, i: usize, room: [Len; 2]) -> [Len; 2] {
        let p = self.patch(i);
        core::array::from_fn(|axis| match p.size[axis] {
            Size::Px(length) => length,
            Size::Fill => room[axis],
            Size::Fit => p.padding[axis][0] + p.padding[axis][1],
        })
    }

    /// Lays the tree out in `window`: keeps the sizes that are computed.
    pub fn solve(&mut self, window: [Len; 2]) {
        let n = self.len();
        self.window = window;
        // Content sizes, bottom up: transient, freed after the solve.
        let mut fit = alloc::vec![[0 as Len; 2]; n];
        for i in (0..n).rev() {
            let p = *self.patch(i);
            let mut content = p.content.unwrap_or([0; 2]);
            if p.content.is_none() {
                let mut count = 0;
                for child in self.children(i) {
                    let c = self.patch(child);
                    // A child that fills takes the room its parent has: it
                    // gives the parent's content size nothing.
                    let outer: [Len; 2] = core::array::from_fn(|axis| match c.size[axis] {
                        Size::Px(length) => length,
                        Size::Fit => fit[child][axis],
                        Size::Fill => 0,
                    });
                    content[p.axis] += outer[p.axis];
                    content[1 - p.axis] = content[1 - p.axis].max(outer[1 - p.axis]);
                    count += 1;
                }
                if count > 1 { content[p.axis] += p.gap * (count - 1); }
            }
            fit[i] = core::array::from_fn(|axis| content[axis] + p.padding[axis][0] + p.padding[axis][1]);
        }
        // Final sizes, top down; kept where not derived.
        let mut kept = Plane::with_len(n);
        let mut sizes = Vec::new();
        let mut size = alloc::vec![[0 as Len; 2]; n];
        size[0] = core::array::from_fn(|axis| match self.patch(0).size[axis] {
            Size::Px(length) => length,
            Size::Fill => window[axis],
            Size::Fit => fit[0][axis],
        });
        for i in 0..n {
            let p = *self.patch(i);
            let room: [Len; 2] = core::array::from_fn(|axis| (size[i][axis] - p.padding[axis][0] - p.padding[axis][1]).max(0));
            let main = p.axis;
            // The main-axis room the children that do not fill leave.
            let (mut taken, mut fills, mut count) = (0, 0, 0);
            for child in self.children(i) {
                match self.patch(child).size[main] {
                    Size::Px(length) => taken += length,
                    Size::Fit => taken += fit[child][main],
                    Size::Fill => fills += 1,
                }
                count += 1;
            }
            if count > 1 { taken += p.gap * (count - 1); }
            // Each share rounded to the nearest unit, ties to even, as
            // craft_layout's.
            let free = (room[main] - taken).max(0);
            let share = if fills > 0 { nearest_even(free, fills) } else { 0 };
            for child in self.children(i) {
                let c = self.patch(child);
                size[child] = core::array::from_fn(|axis| match c.size[axis] {
                    Size::Px(length) => length,
                    Size::Fit => fit[child][axis],
                    Size::Fill if axis == main => share,
                    Size::Fill => room[axis],
                });
            }
        }
        for (i, s) in size.iter().enumerate() {
            if !self.derived(i) {
                kept.set(i);
                sizes.push(*s);
            }
        }
        kept.seal();
        self.kept = kept;
        self.sizes = sizes;
    }

    /// `i`'s solved size, kept or derived from its parent's.
    pub fn size_of(&self, i: usize) -> [Len; 2] {
        if self.kept.get(i) {
            return self.sizes[self.kept.rank(i)];
        }
        let room = match self.parent(i) {
            None => self.window,
            Some(parent) => {
                let s = self.size_of(parent);
                let p = self.patch(parent);
                core::array::from_fn(|axis| (s[axis] - p.padding[axis][0] - p.padding[axis][1]).max(0))
            }
        };
        self.derived_size(i, room)
    }

    /// Every node's rectangle, `[x0, x1, y0, y1]` in window coordinates,
    /// in preorder: positions from the sizes, by one walk.
    pub fn walk(&self, mut visit: impl FnMut(usize, [Len; 4])) {
        // Each open node's content origin and the next child's offset.
        let mut stack: Vec<(usize, [Len; 2], Len)> = Vec::new();
        let mut cursor = 0;
        let root_size = self.size_of(0);
        if self.kept.get(0) { cursor = 1; }
        let mut sizes: Vec<[Len; 2]> = Vec::new();
        for i in 0..self.len() {
            while let Some(&(open, _, _)) = stack.last() {
                if i < open + self.size[open] as usize { break; }
                stack.pop();
                sizes.pop();
            }
            let size = if i == 0 {
                root_size
            } else if self.kept.get(i) {
                let s = self.sizes[cursor];
                cursor += 1;
                s
            } else {
                let parent = stack.last().map_or(0, |entry| entry.0);
                let p = self.patch(parent);
                let s = sizes.last().copied().unwrap_or(root_size);
                let room = core::array::from_fn(|axis| (s[axis] - p.padding[axis][0] - p.padding[axis][1]).max(0));
                self.derived_size(i, room)
            };
            let origin = match stack.last_mut() {
                None => [0, 0],
                Some((parent, content, next)) => {
                    let p = self.patch(*parent);
                    let mut at = *content;
                    at[p.axis] += *next;
                    *next += size[p.axis] + p.gap;
                    at
                }
            };
            visit(i, [origin[0], origin[0] + size[0], origin[1], origin[1] + size[1]]);
            let p = self.patch(i);
            stack.push((i, [origin[0] + p.padding[0][0], origin[1] + p.padding[1][0]], 0));
            sizes.push(size);
        }
    }
}
