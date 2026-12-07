//! A prototype of layout stored as its topology (`STORAGE.md` §6c): what an
//! element keeps is what its position and kind do not determine.
//!
//! - **Topology:** nodes in preorder, each with its subtree size and its
//!   parent. The first child of `i` is `i + 1`, its next sibling
//!   `i + size(i)`, its subtree the interval `[i, i + size(i))`.
//! - **Typed nodes:** each node is of a [`Kind`], a layout combinator with
//!   its own equations (a stack folds its children along an axis; a leaf
//!   has its own size or content). A node names its declaration by an id
//!   interned per kind: nodes built alike share one, and id 0 of each kind
//!   is its default.
//! - **Attached properties:** what a child declares about its place in its
//!   parent (its alignment across a stack) means something only to the
//!   parent's kind. Children that declare nothing pay nothing: a presence
//!   bit, and an interned id for those that do.
//! - **Solved sizes:** kept only for nodes whose size is computed (a fill
//!   share, a content size); every other size follows from the node's
//!   declaration and its parent's size, and every position from its
//!   siblings' sizes, so neither is stored.
//!
//! Lengths are in units of 1/65536 px, as `craft_layout`'s `Lu`.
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
    /// Its content's size plus padding: a stack's children laid end to end
    /// along its axis and the largest across it, a leaf's content. Children
    /// that fill count as nothing.
    Fit,
}

/// Where a stack puts its children along its axis when they leave room.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Arrange {
    Start,
    Center,
    End,
    /// The room divided equally between the children, none at the edges.
    SpaceBetween,
}

/// Where a child sits across its stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// What every kind declares: its size and padding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Frame {
    /// Its size along x and y.
    pub size: [Size; 2],
    /// Its padding, `[x, y]` each `[start, end]`.
    pub padding: [[Len; 2]; 2],
}

impl Frame {
    /// Fills its parent's width and fits its content's height, as
    /// craft_ui's `div`.
    pub const DEFAULT: Frame = Frame { size: [Size::Fill, Size::Fit], padding: [[0; 2]; 2] };
}

/// A stack: its children laid along an axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Stack {
    pub frame: Frame,
    /// The axis its children are laid along.
    pub axis: Axis,
    /// Between consecutive children.
    pub gap: Len,
    pub arrange: Arrange,
}

impl Stack {
    /// A column, as craft_ui's `div`.
    pub const DEFAULT: Stack = Stack { frame: Frame::DEFAULT, axis: 1, gap: 0, arrange: Arrange::Start };
}

/// A leaf: a box with no children, sized by its frame or its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Leaf {
    pub frame: Frame,
    /// Fixed content (as a text that does not wrap): its size.
    pub content: Option<[Len; 2]>,
}

impl Leaf {
    pub const DEFAULT: Leaf = Leaf { frame: Frame::DEFAULT, content: None };
}

/// A text that wraps: words broken greedily into lines no wider than its
/// content box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Text {
    pub frame: Frame,
    /// The height of a line.
    pub line: Len,
    /// The width of a space between words.
    pub space: Len,
}

impl Text {
    pub const DEFAULT: Text = Text { frame: Frame::DEFAULT, line: 14 * PX, space: 4 * PX };
}

/// A node's declaration, by kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decl {
    Stack(Stack),
    Leaf(Leaf),
    Text(Text),
}

/// What a child declares about its place in its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Item {
    /// Across a stack.
    pub align: Align,
}

/// A node to build: its declaration and its place in its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    pub decl: Decl,
    pub item: Item,
}

impl From<Decl> for Spec {
    fn from(decl: Decl) -> Self { Spec { decl, item: Item::default() } }
}

impl From<Stack> for Spec {
    fn from(stack: Stack) -> Self { Decl::Stack(stack).into() }
}

impl From<Leaf> for Spec {
    fn from(leaf: Leaf) -> Self { Decl::Leaf(leaf).into() }
}

impl From<Text> for Spec {
    fn from(text: Text) -> Self { Decl::Text(text).into() }
}

/// One step of a text's staircase: from wrap width `from` on, until the
/// next step, the text breaks into `lines` lines, the widest `widest`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub from: Len,
    pub lines: u32,
    pub widest: Len,
}

/// The lines of `words` broken greedily at `wrap`: each line takes words
/// while they fit, a word too wide alone on its own. Their count and the
/// widest; and the least wrap width at which some line would take one more
/// word (`Len::MAX` when it is one line).
pub fn break_lines(words: &[Len], space: Len, wrap: Len) -> (u32, Len, Len) {
    let (mut lines, mut widest, mut next) = (0u32, 0, Len::MAX);
    let mut width: Option<Len> = None;
    for &word in words {
        match width {
            Some(w) if w + space + word <= wrap => width = Some(w + space + word),
            Some(w) => {
                widest = widest.max(w);
                next = next.min(w + space + word);
                lines += 1;
                width = Some(word);
            }
            None => width = Some(word),
        }
    }
    if let Some(w) = width {
        widest = widest.max(w);
        lines += 1;
    }
    (lines, widest, next)
}

/// The staircase of `words`: every way greedy breaking breaks them, from
/// wrap width 0 to one line, each with the least width at which it holds.
/// The measurement of the text as a function of its wrap width, kept once
/// (`STORAGE.md` §6b): no width needs remembering.
pub fn staircase(words: &[Len], space: Len) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut wrap = 0;
    loop {
        let (lines, widest, next) = break_lines(words, space, wrap);
        if steps.last().is_none_or(|last: &Step| last.lines != lines || last.widest != widest) {
            steps.push(Step { from: wrap, lines, widest });
        }
        if next == Len::MAX { break; }
        wrap = next;
    }
    steps
}

/// Interned values of one type; id 0 is the default.
struct Table<T> {
    list: Vec<T>,
    ids: BTreeMap<T, u32>,
}

impl<T: Ord + Copy> Table<T> {
    fn new(default: T) -> Self {
        let mut ids = BTreeMap::new();
        ids.insert(default, 0);
        Table { list: alloc::vec![default], ids }
    }

    fn intern(&mut self, value: T) -> u32 {
        if let Some(&id) = self.ids.get(&value) {
            return id;
        }
        let id = self.list.len() as u32;
        self.list.push(value);
        self.ids.insert(value, id);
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

    fn push(&mut self, n: usize, bit: bool) {
        if n % 64 == 0 { self.words.push(0); }
        if bit { self.words[n / 64] |= 1 << (n % 64); }
    }

    fn set(&mut self, i: usize) {
        self.words[i / 64] |= 1 << (i % 64);
    }

    fn get(&self, i: usize) -> bool {
        self.words.get(i / 64).is_some_and(|word| word >> (i % 64) & 1 != 0)
    }

    /// Counts the bits before each word, after the bits are set.
    fn seal(&mut self) {
        self.before.clear();
        self.before.reserve_exact(self.words.len());
        let mut total = 0;
        for word in &self.words {
            self.before.push(total);
            total += word.count_ones();
        }
        self.words.shrink_to_fit();
    }

    /// The set bits before `i`.
    fn rank(&self, i: usize) -> usize {
        let word = i / 64;
        let below = self.words[word] & ((1u64 << (i % 64)) - 1);
        self.before[word] as usize + below.count_ones() as usize
    }
}

/// A node's kind, a byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Stack = 0,
    Leaf = 1,
    Text = 2,
}

/// A tree in preorder.
pub struct Tree {
    /// Each node's subtree size, itself included.
    size: Vec<u32>,
    /// Each node's parent; the root's is itself.
    parent: Vec<u32>,
    /// Each node's kind.
    kind: Vec<Kind>,
    /// Each node's declaration id, in its kind's table.
    decl: Vec<u32>,
    stacks: Table<Stack>,
    leaves: Table<Leaf>,
    text_table: Table<Text>,
    /// Which nodes are texts; each text's first word, in preorder, and the
    /// words' widths (units of 1/65536 px): its content, from which its
    /// lines are broken when a solve asks, nothing derived kept.
    texts: Plane,
    text_words: Vec<u32>,
    words: Vec<u32>,
    /// Which nodes declare an [`Item`]; their ids, packed in preorder.
    placed: Plane,
    items: Vec<u32>,
    item_table: Table<Item>,
    /// Along each axis, which nodes keep a solved length, and the lengths,
    /// in preorder.
    kept: [Plane; 2],
    sizes: [Vec<Len>; 2],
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
    /// A tree whose root is `root`.
    pub fn new(root: impl Into<Spec>) -> Self {
        let tree = Tree {
            size: Vec::new(), parent: Vec::new(), kind: Vec::new(), decl: Vec::new(),
            stacks: Table::new(Stack::DEFAULT), leaves: Table::new(Leaf::DEFAULT), text_table: Table::new(Text::DEFAULT),
            texts: Plane::default(), text_words: Vec::new(), words: Vec::new(),
            placed: Plane::default(), items: Vec::new(), item_table: Table::new(Item::default()),
            kept: [Plane::default(), Plane::default()], sizes: [Vec::new(), Vec::new()], window: [0; 2],
        };
        let mut builder = Builder { tree, open: Vec::new() };
        builder.push(root.into(), 0);
        builder.open.push(0);
        builder
    }

    fn push(&mut self, spec: Spec, parent: u32) -> u32 {
        let tree = &mut self.tree;
        let index = tree.size.len() as u32;
        let (kind, decl) = match spec.decl {
            Decl::Stack(stack) => (Kind::Stack, tree.stacks.intern(stack)),
            Decl::Leaf(leaf) => (Kind::Leaf, tree.leaves.intern(leaf)),
            Decl::Text(text) => (Kind::Text, tree.text_table.intern(text)),
        };
        tree.texts.push(index as usize, kind == Kind::Text);
        tree.size.push(1);
        tree.parent.push(parent);
        tree.kind.push(kind);
        tree.decl.push(decl);
        let declared = spec.item != Item::default();
        tree.placed.push(index as usize, declared);
        if declared { tree.items.push(tree.item_table.intern(spec.item)); }
        index
    }

    /// Opens a child of the innermost open node: the next node in preorder.
    /// Its index.
    pub fn open(&mut self, spec: impl Into<Spec>) -> u32 {
        let parent = *self.open.last().expect("the root is open");
        let index = self.push(spec.into(), parent);
        self.open.push(index);
        index
    }

    /// Closes the innermost open node: its subtree is complete.
    pub fn close(&mut self) {
        let index = self.open.pop().expect("a node is open") as usize;
        self.tree.size[index] = (self.tree.size.len() - index) as u32;
    }

    /// A text of `words` (their widths): a leaf with its staircase.
    pub fn text(&mut self, text: Text, item: Item, words: &[Len]) -> u32 {
        let index = self.open(Spec { decl: Decl::Text(text), item });
        self.close();
        let tree = &mut self.tree;
        tree.text_words.push(tree.words.len() as u32);
        tree.words.extend(words.iter().map(|&w| u32::try_from(w).expect("a word narrower than 65,536 px")));
        index
    }

    /// A leaf: [`open`](Self::open) then [`close`](Self::close).
    pub fn leaf(&mut self, spec: impl Into<Spec>) -> u32 {
        let index = self.open(spec);
        self.close();
        index
    }

    /// The tree, every node closed.
    pub fn finish(mut self) -> Tree {
        while !self.open.is_empty() {
            self.close();
        }
        let tree = &mut self.tree;
        tree.placed.seal();
        tree.texts.seal();
        tree.text_words.push(tree.words.len() as u32);
        tree.text_words.shrink_to_fit();
        tree.words.shrink_to_fit();
        for column in [&mut tree.size, &mut tree.parent, &mut tree.decl, &mut tree.items] {
            column.shrink_to_fit();
        }
        tree.kind.shrink_to_fit();
        self.tree
    }
}

/// `a / b` for `b > 0`, rounded to the nearest, ties to even.
fn nearest_even(a: Len, b: Len) -> Len {
    let (q, r) = (a.div_euclid(b), a.rem_euclid(b));
    match (2 * r).cmp(&b) {
        core::cmp::Ordering::Less => q,
        core::cmp::Ordering::Greater => q + 1,
        core::cmp::Ordering::Equal => q + (q & 1),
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

    /// `i`'s kind.
    pub fn kind(&self, i: usize) -> Kind {
        self.kind[i]
    }

    /// `i`'s declaration.
    pub fn decl(&self, i: usize) -> Decl {
        match self.kind[i] {
            Kind::Stack => Decl::Stack(self.stacks.list[self.decl[i] as usize]),
            Kind::Leaf => Decl::Leaf(self.leaves.list[self.decl[i] as usize]),
            Kind::Text => Decl::Text(self.text_table.list[self.decl[i] as usize]),
        }
    }

    /// Text `i`'s words: their widths.
    pub fn words(&self, i: usize) -> Vec<Len> {
        if !self.texts.get(i) { return Vec::new(); }
        let at = self.texts.rank(i);
        self.words[self.text_words[at] as usize..self.text_words[at + 1] as usize].iter().map(|&w| Len::from(w)).collect()
    }

    /// Text `i`'s staircase ([`staircase`]): how it breaks at every width.
    pub fn steps(&self, i: usize) -> Vec<Step> {
        match self.decl(i) {
            Decl::Text(text) => staircase(&self.words(i), text.space),
            _ => Vec::new(),
        }
    }

    /// Text `i` wrapped at `wrap` (`None`: one line): its widest line and
    /// its line count, broken from its words.
    fn wrapped(&self, i: usize, wrap: Option<Len>) -> (Len, u32) {
        let Decl::Text(text) = self.decl(i) else { return (0, 0) };
        let at = self.texts.rank(i);
        let words = &self.words[self.text_words[at] as usize..self.text_words[at + 1] as usize];
        let (mut lines, mut widest, mut width) = (0u32, 0, None::<Len>);
        for &word in words {
            let word = Len::from(word);
            width = Some(match width {
                Some(w) if wrap.is_none_or(|wrap| w + text.space + word <= wrap) => w + text.space + word,
                Some(w) => { widest = widest.max(w); lines += 1; word }
                None => word,
            });
        }
        if let Some(w) = width { widest = widest.max(w); lines += 1; }
        (widest, lines)
    }

    /// `i`'s frame: its size and padding.
    pub fn frame(&self, i: usize) -> &Frame {
        match self.kind[i] {
            Kind::Stack => &self.stacks.list[self.decl[i] as usize].frame,
            Kind::Leaf => &self.leaves.list[self.decl[i] as usize].frame,
            Kind::Text => &self.text_table.list[self.decl[i] as usize].frame,
        }
    }

    /// `i`'s place in its parent.
    pub fn item(&self, i: usize) -> Item {
        if self.placed.get(i) { self.item_table.list[self.items[self.placed.rank(i)] as usize] } else { Item::default() }
    }

    /// The stack `i` is, if it is one.
    fn stack(&self, i: usize) -> Option<&Stack> {
        (self.kind[i] == Kind::Stack).then(|| &self.stacks.list[self.decl[i] as usize])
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

    /// The number of distinct declarations (stacks, leaves) and items.
    pub fn table_sizes(&self) -> [usize; 3] {
        [self.stacks.list.len(), self.leaves.list.len(), self.item_table.list.len()]
    }

    /// The number of lengths kept, both axes.
    pub fn kept(&self) -> usize {
        self.sizes[0].len() + self.sizes[1].len()
    }

    /// The main axis of `i`'s parent, if it has one.
    fn parent_axis(&self, i: usize) -> Option<Axis> {
        self.parent(i).and_then(|parent| self.stack(parent)).map(|stack| stack.axis)
    }

    /// Whether `i`'s length along `axis` follows from its declaration and
    /// its parent's size alone, so it is not kept: a fixed length, filling
    /// across its parent's axis, or fitting nothing.
    fn derived(&self, i: usize, axis: Axis) -> bool {
        match self.frame(i).size[axis] {
            Size::Px(_) => true,
            Size::Fill => i == 0 || self.parent_axis(i) != Some(axis),
            Size::Fit => self.size[i] == 1 && !matches!(self.decl(i), Decl::Leaf(Leaf { content: Some(_), .. }) | Decl::Text(_)),
        }
    }

    /// `i`'s length along `axis` where it is [`derived`](Self::derived),
    /// from its parent's content box.
    fn derived_length(&self, i: usize, axis: Axis, room: Len) -> Len {
        let frame = self.frame(i);
        match frame.size[axis] {
            Size::Px(length) => length,
            Size::Fill => room,
            Size::Fit => frame.padding[axis][0] + frame.padding[axis][1],
        }
    }

    /// `size` less `i`'s padding: its content box.
    fn room(&self, i: usize, size: [Len; 2]) -> [Len; 2] {
        let padding = self.frame(i).padding;
        core::array::from_fn(|axis| (size[axis] - padding[axis][0] - padding[axis][1]).max(0))
    }

    /// What a child gives its parent's content size: its fixed or content
    /// size, nothing where it fills.
    fn contribution(&self, child: usize, fit: &[[Len; 2]]) -> [Len; 2] {
        let frame = self.frame(child);
        core::array::from_fn(|axis| match frame.size[axis] {
            Size::Px(length) => length,
            Size::Fit => fit[child][axis],
            Size::Fill => 0,
        })
    }

    /// Lays the tree out in `window`: keeps the sizes that are computed.
    /// Widths first, then heights: a text's height follows its width.
    pub fn solve(&mut self, window: [Len; 2]) {
        let n = self.len();
        self.window = window;
        // Content sizes bottom up and final sizes top down, by axis:
        // transient, freed after the solve.
        let mut fit = alloc::vec![[0 as Len; 2]; n];
        let mut size = alloc::vec![[0 as Len; 2]; n];
        for axis in 0..2 {
            for i in (0..n).rev() {
                let content = match self.decl(i) {
                    Decl::Leaf(leaf) => leaf.content.map_or(0, |content| content[axis]),
                    Decl::Text(text) => {
                        if axis == 0 {
                            // Unwrapped: one line.
                            self.wrapped(i, None).0
                        } else {
                            let padding = text.frame.padding[0];
                            let wrap = (size[i][0] - padding[0] - padding[1]).max(0);
                            text.line * self.wrapped(i, Some(wrap)).1 as Len
                        }
                    }
                    Decl::Stack(stack) => {
                        let (mut content, mut count) = (0 as Len, 0);
                        for child in self.children(i) {
                            let outer = self.contribution(child, &fit)[axis];
                            content = if axis == stack.axis { content + outer } else { content.max(outer) };
                            count += 1;
                        }
                        if axis == stack.axis && count > 1 { content += stack.gap * (count - 1); }
                        content
                    }
                };
                let padding = self.frame(i).padding[axis];
                fit[i][axis] = content + padding[0] + padding[1];
            }
            size[0][axis] = match self.frame(0).size[axis] {
                Size::Px(length) => length,
                Size::Fill => window[axis],
                Size::Fit => fit[0][axis],
            };
            for i in 0..n {
                let Some(&stack) = self.stack(i) else { continue };
                let room = self.room(i, size[i])[axis];
                let share = if axis == stack.axis {
                    let (taken, fills) = self.main_use(i, &stack, &fit);
                    if fills > 0 { nearest_even((room - taken).max(0), fills) } else { 0 }
                } else { 0 };
                for child in self.children(i) {
                    size[child][axis] = match self.frame(child).size[axis] {
                        Size::Px(length) => length,
                        Size::Fit => fit[child][axis],
                        Size::Fill if axis == stack.axis => share,
                        Size::Fill => room,
                    };
                }
            }
        }
        // Kept where not derived, axis by axis.
        for axis in 0..2 {
            let mut kept = Plane::with_len(n);
            let mut lengths = Vec::new();
            for (i, s) in size.iter().enumerate() {
                if !self.derived(i, axis) {
                    kept.set(i);
                    lengths.push(s[axis]);
                }
            }
            kept.seal();
            lengths.shrink_to_fit();
            self.kept[axis] = kept;
            self.sizes[axis] = lengths;
        }
    }

    /// Along stack `i`'s axis: the length its children that do not fill
    /// take, gaps included, and how many fill.
    fn main_use(&self, i: usize, stack: &Stack, fit: &[[Len; 2]]) -> (Len, Len) {
        let (mut taken, mut fills, mut count) = (0, 0, 0);
        for child in self.children(i) {
            match self.frame(child).size[stack.axis] {
                Size::Fill => fills += 1,
                _ => taken += self.contribution(child, fit)[stack.axis],
            }
            count += 1;
        }
        if count > 1 { taken += stack.gap * (count - 1); }
        (taken, fills)
    }

    /// `i`'s solved size, kept or derived from its parent's.
    pub fn size_of(&self, i: usize) -> [Len; 2] {
        let mut room = None;
        core::array::from_fn(|axis| {
            if self.kept[axis].get(i) {
                return self.sizes[axis][self.kept[axis].rank(i)];
            }
            let room = *room.get_or_insert_with(|| match self.parent(i) {
                None => self.window,
                Some(parent) => self.room(parent, self.size_of(parent)),
            });
            self.derived_length(i, axis, room[axis])
        })
    }

    /// Every node's rectangle, `[x0, x1, y0, y1]` in window coordinates,
    /// in preorder: positions from the sizes, by one walk.
    pub fn walk(&self, mut visit: impl FnMut(usize, [Len; 4])) {
        // Each open stack: its index, its content origin, its content box
        // as children fill it (never negative) and as they are placed in it
        // (negative when padding exceeds its size), where its next child
        // goes along its axis, and the extra between children.
        struct Open { node: usize, origin: [Len; 2], room: [Len; 2], inner: [Len; 2], next: Len, between: Len }
        let mut stack: Vec<Open> = Vec::new();
        let mut cursor = [usize::from(self.kept[0].get(0)), usize::from(self.kept[1].get(0))];
        let root = self.size_of(0);
        for i in 0..self.len() {
            while stack.last().is_some_and(|open| i >= open.node + self.size[open.node] as usize) {
                stack.pop();
            }
            let size = if i == 0 {
                root
            } else {
                let room = stack.last().map_or(self.window, |open| open.room);
                core::array::from_fn(|axis| {
                    if self.kept[axis].get(i) {
                        cursor[axis] += 1;
                        self.sizes[axis][cursor[axis] - 1]
                    } else {
                        self.derived_length(i, axis, room[axis])
                    }
                })
            };
            let origin = match stack.last_mut() {
                None => [0, 0],
                Some(open) => {
                    let parent = self.stack(open.node).expect("an open node is a stack");
                    let (main, cross) = (parent.axis, 1 - parent.axis);
                    let mut at = open.origin;
                    at[main] += open.next;
                    open.next += size[main] + parent.gap + open.between;
                    let slack = open.inner[cross] - size[cross];
                    at[cross] += match self.item(i).align {
                        Align::Start => 0,
                        Align::Center => nearest_even(slack, 2),
                        Align::End => slack,
                    };
                    at
                }
            };
            visit(i, [origin[0], origin[0] + size[0], origin[1], origin[1] + size[1]]);
            if let Some(&decl) = self.stack(i) {
                let padding = decl.frame.padding;
                let room = self.room(i, size);
                // Arranged in its content box unclamped: with padding larger
                // than the box, the room is negative.
                let inner: [Len; 2] = core::array::from_fn(|axis| size[axis] - padding[axis][0] - padding[axis][1]);
                let (lead, between) = self.arrangement(i, &decl, inner);
                stack.push(Open { node: i, origin: [origin[0] + padding[0][0], origin[1] + padding[1][0]], room, inner, next: lead, between });
            }
        }
    }

    /// Where stack `i`'s first child goes along its axis, and the extra
    /// between children, from the room its children leave.
    fn arrangement(&self, i: usize, stack: &Stack, room: [Len; 2]) -> (Len, Len) {
        if stack.arrange == Arrange::Start {
            return (0, 0);
        }
        let main = stack.axis;
        let (mut used, mut count) = (0, 0);
        for child in self.children(i) {
            used += self.size_of(child)[main];
            count += 1;
        }
        if count > 1 { used += stack.gap * (count - 1); }
        let free = room[main] - used;
        match stack.arrange {
            Arrange::Start => (0, 0),
            Arrange::Center => (nearest_even(free, 2), 0),
            Arrange::End => (free, 0),
            // Overflowing, space between falls back to the start.
            Arrange::SpaceBetween if count > 1 && free > 0 => (0, nearest_even(free, count - 1)),
            Arrange::SpaceBetween => (0, 0),
        }
    }
}
