//! A prototype of layout stored as its topology (`STORAGE.md` §6c): what an
//! element keeps is what its position and kind do not determine.
//!
//! - **Topology:** nodes in stable slots with their links (parent, first
//!   child, next sibling) and a generation, so a handle ([`Node`]) survives
//!   edits and a removed node's handle finds nothing.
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
    /// A free slot.
    Free = 3,
}

/// A node: its slot and the slot's generation when it was made. A handle to
/// a removed node finds nothing, even after its slot is reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Node {
    slot: u32,
    generation: u32,
}

impl Node {
    /// Its slot: an index below the tree's slot count, stable while it lives.
    pub fn slot(self) -> usize { self.slot as usize }
}

/// No link.
const NONE: u32 = u32::MAX;

/// A text node's record: its declaration and where its words are.
#[derive(Clone, Copy)]
struct TextNode {
    decl: u32,
    words: u32,
    count: u32,
}

/// A tree of typed nodes in stable slots.
///
/// Each slot keeps its links (parent, first child, next sibling), its kind,
/// a payload (its declaration's id in its kind's table, or its text record)
/// and a generation. A child's attached [`Item`], when it declares one, is
/// in a sorted list; lengths a solve computes are kept per axis, packed by
/// slot behind a presence plane.
pub struct Tree {
    parent: Vec<u32>,
    first: Vec<u32>,
    next: Vec<u32>,
    kind: Vec<Kind>,
    payload: Vec<u32>,
    generation: Vec<u32>,
    free: Vec<u32>,
    stacks: Table<Stack>,
    leaves: Table<Leaf>,
    text_table: Table<Text>,
    /// Text nodes' records, by payload; freed ones listed.
    texts: Vec<TextNode>,
    free_texts: Vec<u32>,
    /// The texts' words (widths, units of 1/65536 px): their content, from
    /// which lines are broken when a solve asks, nothing derived kept.
    words: Vec<u32>,
    /// The children that declare an [`Item`], by slot: (slot, item id).
    items: Vec<(u32, u32)>,
    item_table: Table<Item>,
    /// Along each axis, which slots keep a solved length, and the lengths,
    /// packed by slot.
    kept: [Plane; 2],
    sizes: [Vec<Len>; 2],
    /// The window of the last solve.
    window: [Len; 2],
    /// Whether a solve has published the kept lengths.
    solved: bool,
    /// Slots edited since the last solve: each changed what its parent
    /// lays out.
    dirty: Vec<u32>,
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
    /// A tree of one node, the root.
    pub fn new(root: impl Into<Spec>) -> (Tree, Node) {
        let mut tree = Tree {
            parent: Vec::new(), first: Vec::new(), next: Vec::new(), kind: Vec::new(), payload: Vec::new(), generation: Vec::new(), free: Vec::new(),
            stacks: Table::new(Stack::DEFAULT), leaves: Table::new(Leaf::DEFAULT), text_table: Table::new(Text::DEFAULT),
            texts: Vec::new(), free_texts: Vec::new(), words: Vec::new(),
            items: Vec::new(), item_table: Table::new(Item::default()),
            kept: [Plane::default(), Plane::default()], sizes: [Vec::new(), Vec::new()], window: [0; 2],
            solved: false, dirty: Vec::new(),
        };
        let root = tree.make(root.into(), &[]);
        (tree, root)
    }

    /// The root.
    pub fn root(&self) -> Node {
        Node { slot: 0, generation: self.generation[0] }
    }

    /// Whether `node` is in the tree.
    pub fn contains(&self, node: Node) -> bool {
        self.generation.get(node.slot()).is_some_and(|&g| g == node.generation) && self.kind[node.slot()] != Kind::Free
    }

    fn handle(&self, slot: u32) -> Option<Node> {
        (slot != NONE).then(|| Node { slot, generation: self.generation[slot as usize] })
    }

    /// A detached node of `spec` (and `words`, for a text): its handle.
    fn make(&mut self, spec: Spec, words: &[Len]) -> Node {
        let (kind, payload) = match spec.decl {
            Decl::Stack(stack) => (Kind::Stack, self.stacks.intern(stack)),
            Decl::Leaf(leaf) => (Kind::Leaf, self.leaves.intern(leaf)),
            Decl::Text(text) => {
                let record = TextNode { decl: self.text_table.intern(text), words: self.words.len() as u32, count: words.len() as u32 };
                self.words.extend(words.iter().map(|&w| u32::try_from(w).expect("a word narrower than 65,536 px")));
                let at = match self.free_texts.pop() {
                    Some(at) => { self.texts[at as usize] = record; at }
                    None => { self.texts.push(record); (self.texts.len() - 1) as u32 }
                };
                (Kind::Text, at)
            }
        };
        let slot = match self.free.pop() {
            Some(slot) => {
                let s = slot as usize;
                self.generation[s] = self.generation[s].wrapping_add(1);
                (self.parent[s], self.first[s], self.next[s], self.kind[s], self.payload[s]) = (NONE, NONE, NONE, kind, payload);
                slot
            }
            None => {
                self.parent.push(NONE);
                self.first.push(NONE);
                self.next.push(NONE);
                self.kind.push(kind);
                self.payload.push(payload);
                self.generation.push(0);
                (self.kind.len() - 1) as u32
            }
        };
        self.set_item(slot, spec.item);
        Node { slot, generation: self.generation[slot as usize] }
    }

    fn set_item(&mut self, slot: u32, item: Item) {
        let at = self.items.binary_search_by_key(&slot, |entry| entry.0);
        match (at, item == Item::default()) {
            (Ok(at), true) => { self.items.remove(at); }
            (Ok(at), false) => self.items[at].1 = self.item_table.intern(item),
            (Err(_), true) => {}
            (Err(at), false) => { let id = self.item_table.intern(item); self.items.insert(at, (slot, id)); }
        }
    }

    /// Links detached `slot` under `parent`, before `before` (one of its
    /// children) or last.
    fn attach(&mut self, slot: u32, parent: u32, before: Option<u32>) {
        self.parent[slot as usize] = parent;
        let before = before.unwrap_or(NONE);
        if self.first[parent as usize] == before {
            self.next[slot as usize] = before;
            self.first[parent as usize] = slot;
            return;
        }
        let mut at = self.first[parent as usize];
        while self.next[at as usize] != before {
            at = self.next[at as usize];
        }
        self.next[slot as usize] = before;
        self.next[at as usize] = slot;
    }

    /// Unlinks `slot` from its parent.
    fn detach(&mut self, slot: u32) {
        let parent = self.parent[slot as usize];
        let after = self.next[slot as usize];
        if self.first[parent as usize] == slot {
            self.first[parent as usize] = after;
        } else {
            let mut at = self.first[parent as usize];
            while self.next[at as usize] != slot {
                at = self.next[at as usize];
            }
            self.next[at as usize] = after;
        }
        self.parent[slot as usize] = NONE;
        self.next[slot as usize] = NONE;
    }

    /// Whether `before` is a child of `parent` (or `None`, for last).
    fn is_child(&self, before: Option<Node>, parent: Node) -> bool {
        before.is_none_or(|b| self.contains(b) && self.parent[b.slot()] == parent.slot)
    }

    /// A new node of `spec` under `parent`, before `before` (one of its
    /// children) or last. `None` when `parent` is not a stack of the tree.
    pub fn add(&mut self, parent: Node, before: Option<Node>, spec: impl Into<Spec>) -> Option<Node> {
        self.add_with(parent, before, spec.into(), &[])
    }

    /// A new text of `words` (their widths) under `parent`, as [`add`](Self::add).
    pub fn add_text(&mut self, parent: Node, before: Option<Node>, text: Text, item: Item, words: &[Len]) -> Option<Node> {
        self.add_with(parent, before, Spec { decl: Decl::Text(text), item }, words)
    }

    fn add_with(&mut self, parent: Node, before: Option<Node>, spec: Spec, words: &[Len]) -> Option<Node> {
        if !self.contains(parent) || self.kind[parent.slot()] != Kind::Stack || !self.is_child(before, parent) {
            return None;
        }
        let node = self.make(spec, words);
        self.attach(node.slot, parent.slot, before.map(|b| b.slot));
        self.dirty.push(node.slot);
        Some(node)
    }

    /// Removes `node` and its subtree. `false` for the root or a node not in
    /// the tree.
    pub fn remove(&mut self, node: Node) -> bool {
        if !self.contains(node) || node.slot == 0 {
            return false;
        }
        self.dirty.push(self.parent[node.slot()]);
        self.detach(node.slot);
        let mut stack = alloc::vec![node.slot];
        while let Some(slot) = stack.pop() {
            let s = slot as usize;
            let mut child = self.first[s];
            while child != NONE {
                stack.push(child);
                child = self.next[child as usize];
            }
            if self.kind[s] == Kind::Text { self.free_texts.push(self.payload[s]); }
            self.set_item(slot, Item::default());
            (self.kind[s], self.first[s], self.next[s], self.parent[s]) = (Kind::Free, NONE, NONE, NONE);
            self.free.push(slot);
        }
        true
    }

    /// Moves `node` under `parent`, before `before` (one of its children) or
    /// last. `false` when any is not in the tree, `node` is the root,
    /// `parent` is not a stack, or `parent` is in `node`'s subtree.
    pub fn move_to(&mut self, node: Node, parent: Node, before: Option<Node>) -> bool {
        if !self.contains(node) || node.slot == 0 || !self.contains(parent) || self.kind[parent.slot()] != Kind::Stack || before == Some(node) || !self.is_child(before, parent) {
            return false;
        }
        let mut at = parent.slot;
        while at != NONE {
            if at == node.slot { return false; }
            at = self.parent[at as usize];
        }
        self.dirty.push(self.parent[node.slot()]);
        self.detach(node.slot);
        self.attach(node.slot, parent.slot, before.map(|b| b.slot));
        self.dirty.push(node.slot);
        true
    }

    /// Gives `node` a new declaration and item, of the same kind (a stack
    /// stays a stack, so its children keep a parent). `false` otherwise.
    pub fn set(&mut self, node: Node, spec: impl Into<Spec>) -> bool {
        let spec = spec.into();
        if !self.contains(node) {
            return false;
        }
        let s = node.slot();
        match (self.kind[s], spec.decl) {
            (Kind::Stack, Decl::Stack(stack)) => self.payload[s] = self.stacks.intern(stack),
            (Kind::Leaf, Decl::Leaf(leaf)) => self.payload[s] = self.leaves.intern(leaf),
            (Kind::Text, Decl::Text(text)) => { let decl = self.text_table.intern(text); self.texts[self.payload[s] as usize].decl = decl; }
            _ => return false,
        }
        self.set_item(node.slot, spec.item);
        self.dirty.push(node.slot);
        true
    }

    /// Gives text `node` new words. `false` when it is not a text.
    pub fn set_words(&mut self, node: Node, words: &[Len]) -> bool {
        if !self.contains(node) || self.kind[node.slot()] != Kind::Text {
            return false;
        }
        let record = &mut self.texts[self.payload[node.slot()] as usize];
        // In place when they fit, else appended (the old range is dropped).
        if words.len() as u32 > record.count {
            record.words = self.words.len() as u32;
            self.words.extend(words.iter().map(|_| 0));
        }
        record.count = words.len() as u32;
        let at = record.words as usize;
        for (k, &w) in words.iter().enumerate() {
            self.words[at + k] = u32::try_from(w).expect("a word narrower than 65,536 px");
        }
        self.dirty.push(node.slot);
        true
    }

    /// The number of slots, free ones included.
    pub fn slots(&self) -> usize {
        self.kind.len()
    }

    /// `node`'s kind.
    pub fn kind(&self, node: Node) -> Kind {
        self.kind[node.slot()]
    }

    /// `node`'s declaration.
    pub fn decl(&self, node: Node) -> Decl {
        self.decl_of(node.slot())
    }

    fn decl_of(&self, s: usize) -> Decl {
        match self.kind[s] {
            Kind::Stack | Kind::Free => Decl::Stack(self.stacks.list[self.payload[s] as usize]),
            Kind::Leaf => Decl::Leaf(self.leaves.list[self.payload[s] as usize]),
            Kind::Text => Decl::Text(self.text_table.list[self.texts[self.payload[s] as usize].decl as usize]),
        }
    }

    /// `node`'s place in its parent.
    pub fn item(&self, node: Node) -> Item {
        self.item_of(node.slot)
    }

    fn item_of(&self, slot: u32) -> Item {
        match self.items.binary_search_by_key(&slot, |entry| entry.0) {
            Ok(at) => self.item_table.list[self.items[at].1 as usize],
            Err(_) => Item::default(),
        }
    }

    /// `node`'s parent; `None` for the root.
    pub fn parent(&self, node: Node) -> Option<Node> {
        self.handle(self.parent[node.slot()])
    }

    /// `node`'s children, in order.
    pub fn children(&self, node: Node) -> impl Iterator<Item = Node> + '_ {
        self.child_slots(node.slot()).map(|slot| Node { slot, generation: self.generation[slot as usize] })
    }

    fn child_slots(&self, s: usize) -> impl Iterator<Item = u32> + '_ {
        let mut at = self.first[s];
        core::iter::from_fn(move || {
            if at == NONE { return None; }
            let child = at;
            at = self.next[child as usize];
            Some(child)
        })
    }

    /// The number of distinct declarations (stacks, leaves, texts) and items.
    pub fn table_sizes(&self) -> [usize; 4] {
        [self.stacks.list.len(), self.leaves.list.len(), self.text_table.list.len(), self.item_table.list.len()]
    }

    /// The number of lengths kept, both axes.
    pub fn kept(&self) -> usize {
        self.sizes[0].len() + self.sizes[1].len()
    }

    fn frame(&self, s: usize) -> Frame {
        match self.decl_of(s) {
            Decl::Stack(stack) => stack.frame,
            Decl::Leaf(leaf) => leaf.frame,
            Decl::Text(text) => text.frame,
        }
    }

    fn stack(&self, s: usize) -> Option<Stack> {
        match (self.kind[s], self.decl_of(s)) {
            (Kind::Stack, Decl::Stack(stack)) => Some(stack),
            _ => None,
        }
    }

    /// Text `node`'s words: their widths.
    pub fn words(&self, node: Node) -> Vec<Len> {
        if self.kind[node.slot()] != Kind::Text { return Vec::new(); }
        let record = self.texts[self.payload[node.slot()] as usize];
        self.words[record.words as usize..(record.words + record.count) as usize].iter().map(|&w| Len::from(w)).collect()
    }

    /// Text `node`'s staircase ([`staircase`]): how it breaks at every width.
    pub fn steps(&self, node: Node) -> Vec<Step> {
        match self.decl(node) {
            Decl::Text(text) => staircase(&self.words(node), text.space),
            _ => Vec::new(),
        }
    }

    /// Text slot `s` wrapped at `wrap` (`None`: one line): its widest line
    /// and its line count, broken from its words.
    fn wrapped(&self, s: usize, wrap: Option<Len>) -> (Len, u32) {
        let Decl::Text(text) = self.decl_of(s) else { return (0, 0) };
        let record = self.texts[self.payload[s] as usize];
        let words = &self.words[record.words as usize..(record.words + record.count) as usize];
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

    /// The main axis of slot `s`'s parent, if it has one.
    fn parent_axis(&self, s: usize) -> Option<Axis> {
        let parent = self.parent[s];
        if parent == NONE { return None; }
        self.stack(parent as usize).map(|stack| stack.axis)
    }

    /// Whether slot `s`'s length along `axis` follows from its declaration
    /// and its parent's size alone, so it is not kept: a fixed length,
    /// filling across its parent's axis, or fitting nothing.
    fn derived(&self, s: usize, axis: Axis) -> bool {
        match self.frame(s).size[axis] {
            Size::Px(_) => true,
            Size::Fill => s == 0 || self.parent_axis(s) != Some(axis),
            Size::Fit => self.first[s] == NONE && !matches!(self.decl_of(s), Decl::Leaf(Leaf { content: Some(_), .. }) | Decl::Text(_)),
        }
    }

    /// Slot `s`'s length along `axis` where it is [`derived`](Self::derived),
    /// from its parent's content box.
    fn derived_length(&self, s: usize, axis: Axis, room: Len) -> Len {
        let frame = self.frame(s);
        match frame.size[axis] {
            Size::Px(length) => length,
            Size::Fill => room,
            Size::Fit => frame.padding[axis][0] + frame.padding[axis][1],
        }
    }

    /// `size` less slot `s`'s padding: its content box.
    fn room(&self, s: usize, size: [Len; 2]) -> [Len; 2] {
        let padding = self.frame(s).padding;
        core::array::from_fn(|axis| (size[axis] - padding[axis][0] - padding[axis][1]).max(0))
    }

    /// `root`'s subtree's slots in preorder.
    fn preorder(&self, root: u32) -> Vec<u32> {
        let mut order = Vec::new();
        let mut stack = alloc::vec![root];
        while let Some(slot) = stack.pop() {
            order.push(slot);
            let at = stack.len();
            stack.extend(self.child_slots(slot as usize));
            stack[at..].reverse();
        }
        order
    }

    /// Lays the tree out in `window`: keeps the lengths that are computed.
    /// After edits in the same window, only what they can change is laid
    /// out again ([`solve_edits`](Self::solve_edits)). The number of nodes
    /// whose lengths were laid out.
    pub fn solve(&mut self, window: [Len; 2]) -> usize {
        if !self.solved || window != self.window {
            return self.solve_all(window);
        }
        self.solve_edits()
    }

    /// Lays out what the edits since the last solve can change, axis by
    /// axis (widths first: a text's height follows its width):
    ///
    /// - up: the content sizes of the edited nodes and their ancestors,
    ///   each from its children's (an unaffected child gives its kept
    ///   length: the lengths kept are the state);
    /// - down: from the root, each affected node, or one whose length its
    ///   parent changed, places its children; an unaffected child whose
    ///   length did not change is not visited, nor its subtree.
    fn solve_edits(&mut self) -> usize {
        let n = self.kind.len();
        let mut dirty = core::mem::take(&mut self.dirty);
        dirty.retain(|&slot| self.kind[slot as usize] != Kind::Free && (slot == 0 || self.parent[slot as usize] != NONE));
        dirty.sort_unstable();
        dirty.dedup();
        let edited = |slot: u32| dirty.binary_search(&slot).is_ok();
        // The new lengths, by axis.
        let mut new: [BTreeMap<u32, Len>; 2] = [BTreeMap::new(), BTreeMap::new()];
        for axis in 0..2 {
            // The affected nodes: the edited ones and their ancestors (along
            // y, also the texts whose width changed, and theirs).
            let mut affected = alloc::collections::BTreeSet::new();
            let mut seeds = dirty.clone();
            if axis == 1 {
                seeds.extend(new[0].keys().copied().filter(|&s| self.kind[s as usize] == Kind::Text));
            }
            let mut up: Vec<(u32, u32)> = Vec::new();
            for seed in seeds {
                let mut at = seed;
                while at != NONE && affected.insert(at) {
                    let mut depth = 0;
                    let mut p = self.parent[at as usize];
                    while p != NONE { depth += 1; p = self.parent[p as usize]; }
                    up.push((depth, at));
                    at = self.parent[at as usize];
                }
            }
            // Up: deepest first.
            up.sort_unstable_by(|a, b| b.cmp(a));
            let mut fit: BTreeMap<u32, Len> = BTreeMap::new();
            for &(_, slot) in &up {
                let length = self.content_length(slot as usize, axis, &fit, &new);
                fit.insert(slot, length);
            }
            // Down, from the root.
            let length = |tree: &Tree, s: usize, new: &[BTreeMap<u32, Len>; 2], axis: Axis| new[axis].get(&(s as u32)).copied().unwrap_or_else(|| tree.size_at(s)[axis]);
            let root = match self.frame(0).size[axis] {
                Size::Px(px) => px,
                Size::Fill => self.window[axis],
                Size::Fit => fit.get(&0).copied().unwrap_or_else(|| self.size_at(0)[axis]),
            };
            new[axis].insert(0, root);
            // Each queued node, and whether its room changed: its length
            // changed, or its own declaration was edited (its padding).
            let mut queue = alloc::vec![(0u32, edited(0))];
            while let Some((slot, room_changed)) = queue.pop() {
                let s = slot as usize;
                let Some(stack) = self.stack(s) else { continue };
                let padding = stack.frame.padding[axis];
                let room = (new[axis][&slot] - padding[0] - padding[1]).max(0);
                let contribution = |tree: &Tree, c: usize| match tree.frame(c).size[axis] {
                    Size::Px(px) => px,
                    Size::Fit => fit.get(&(c as u32)).copied().unwrap_or_else(|| length(tree, c, &new, axis)),
                    Size::Fill => 0,
                };
                let share = if axis == stack.axis {
                    let (mut taken, mut fills, mut count) = (0, 0, 0);
                    for child in self.child_slots(s) {
                        match self.frame(child as usize).size[axis] {
                            Size::Fill => fills += 1,
                            _ => taken += contribution(self, child as usize),
                        }
                        count += 1;
                    }
                    if count > 1 { taken += stack.gap * (count - 1); }
                    if fills > 0 { nearest_even((room - taken).max(0), fills) } else { 0 }
                } else { 0 };
                let givens: Vec<(u32, Len)> = self.child_slots(s).map(|child| {
                    let c = child as usize;
                    let given = match self.frame(c).size[axis] {
                        Size::Px(px) => px,
                        Size::Fit => contribution(self, c),
                        Size::Fill if axis == stack.axis => share,
                        Size::Fill => room,
                    };
                    (child, given)
                }).collect();
                for (child, given) in givens {
                    let c = child as usize;
                    // Its length changed: a kept one compared with what was
                    // kept; a derived one (not kept, so with no earlier value)
                    // when what it follows changed: this node's room, or its
                    // own declaration. Or it became kept, or stopped being
                    // (its parent's axis changed).
                    let kept = self.kept[axis].get(c);
                    let status = kept != !self.derived(c, axis);
                    let changed = status || edited(child) || if kept {
                        given != self.sizes[axis][self.kept[axis].rank(c)]
                    } else {
                        room_changed && self.frame(c).size[axis] == Size::Fill
                    };
                    if affected.contains(&child) || changed {
                        new[axis].insert(child, given);
                        queue.push((child, changed || edited(child)));
                    }
                }
            }
        }
        // Keep the new lengths.
        let touched: Vec<u32> = new[0].keys().chain(new[1].keys()).copied().collect::<alloc::collections::BTreeSet<u32>>().into_iter().collect();
        let visited = touched.len();
        let mut size = alloc::vec![[0 as Len; 2]; n];
        for &slot in &touched {
            let s = slot as usize;
            let old = self.size_at(s);
            size[s] = core::array::from_fn(|axis| new[axis].get(&slot).copied().unwrap_or(old[axis]));
        }
        self.keep(&touched, &size);
        visited
    }

    /// Slot `s`'s length along `axis` from its content: its children's
    /// (new where `fit` or `new` has them, else as kept), a leaf's content,
    /// a text's lines at its width; plus padding.
    fn content_length(&self, s: usize, axis: Axis, fit: &BTreeMap<u32, Len>, new: &[BTreeMap<u32, Len>; 2]) -> Len {
        let current = |slot: usize, axis: Axis| new[axis].get(&(slot as u32)).copied().unwrap_or_else(|| self.size_at(slot)[axis]);
        let content = match self.decl_of(s) {
            Decl::Leaf(leaf) => leaf.content.map_or(0, |content| content[axis]),
            Decl::Text(text) => {
                if axis == 0 {
                    self.wrapped(s, None).0
                } else {
                    let padding = text.frame.padding[0];
                    let width = current(s, 0);
                    let wrap = (width - padding[0] - padding[1]).max(0);
                    text.line * self.wrapped(s, Some(wrap)).1 as Len
                }
            }
            Decl::Stack(stack) => {
                let (mut content, mut count) = (0 as Len, 0);
                for child in self.child_slots(s) {
                    let c = child as usize;
                    let outer = match self.frame(c).size[axis] {
                        Size::Px(px) => px,
                        Size::Fit => fit.get(&child).copied().unwrap_or_else(|| current(c, axis)),
                        Size::Fill => 0,
                    };
                    content = if axis == stack.axis { content + outer } else { content.max(outer) };
                    count += 1;
                }
                if axis == stack.axis && count > 1 { content += stack.gap * (count - 1); }
                content
            }
        };
        let padding = self.frame(s).padding[axis];
        content + padding[0] + padding[1]
    }

    /// Keeps the lengths of the subtree `order` laid out as `size`: in place
    /// where the same lengths stay kept; else the columns are rebuilt, a copy
    /// of the others' kept lengths (none laid out again).
    fn keep(&mut self, order: &[u32], size: &[[Len; 2]]) {
        let n = self.kind.len();
        for axis in 0..2 {
            let kept = |tree: &Tree, s: usize| tree.kind[s] != Kind::Free && !tree.derived(s, axis);
            let same = order.iter().all(|&slot| self.kept[axis].get(slot as usize) == kept(self, slot as usize))
                && self.kept[axis].words.len() >= n.div_ceil(64);
            if same {
                for &slot in order {
                    if self.kept[axis].get(slot as usize) {
                        let at = self.kept[axis].rank(slot as usize);
                        self.sizes[axis][at] = size[slot as usize][axis];
                    }
                }
                continue;
            }
            let mut inside = Plane::with_len(n);
            for &slot in order { inside.set(slot as usize); }
            let mut plane = Plane::with_len(n);
            let mut lengths = Vec::new();
            for s in 0..n {
                if inside.get(s) {
                    if kept(self, s) { plane.set(s); lengths.push(size[s][axis]); }
                } else if self.kind[s] != Kind::Free && self.kept[axis].get(s) && kept(self, s) {
                    plane.set(s);
                    lengths.push(self.sizes[axis][self.kept[axis].rank(s)]);
                }
            }
            plane.seal();
            lengths.shrink_to_fit();
            self.kept[axis] = plane;
            self.sizes[axis] = lengths;
        }
    }

    /// Lays the whole tree out in `window`, as if nothing were known: for
    /// checking incremental solves.
    #[doc(hidden)]
    pub fn solve_from_scratch(&mut self, window: [Len; 2]) -> usize {
        self.solve_all(window)
    }

    /// Lays the whole tree out in `window`.
    fn solve_all(&mut self, window: [Len; 2]) -> usize {
        let n = self.kind.len();
        self.window = window;
        self.dirty.clear();
        let order = self.preorder(0);
        let size = self.lay_out(&order, 0, [None, None]);
        // Kept where not derived, axis by axis, packed by slot.
        for axis in 0..2 {
            let mut kept = Plane::with_len(n);
            let mut lengths = Vec::new();
            for (s, length) in size.iter().enumerate() {
                if self.kind[s] != Kind::Free && !self.derived(s, axis) {
                    kept.set(s);
                    lengths.push(length[axis]);
                }
            }
            kept.seal();
            lengths.shrink_to_fit();
            self.kept[axis] = kept;
            self.sizes[axis] = lengths;
        }
        self.solved = true;
        order.len()
    }

    /// The sizes of the subtree `order` (in preorder, from `root`), given
    /// `root`'s length along each axis, or by its rule (its content's size,
    /// a fixed length, the window's). Widths first,
    /// then heights: a text's height follows its width. By slot; the scratch
    /// is freed after the solve.
    fn lay_out(&self, order: &[u32], root: u32, root_size: [Option<Len>; 2]) -> Vec<[Len; 2]> {
        let n = self.kind.len();
        let mut fit = alloc::vec![[0 as Len; 2]; n];
        let mut size = alloc::vec![[0 as Len; 2]; n];
        let contribution = |tree: &Tree, child: usize, fit: &[[Len; 2]], axis: Axis| match tree.frame(child).size[axis] {
            Size::Px(length) => length,
            Size::Fit => fit[child][axis],
            Size::Fill => 0,
        };
        for axis in 0..2 {
            for &slot in order.iter().rev() {
                let s = slot as usize;
                let content = match self.decl_of(s) {
                    Decl::Leaf(leaf) => leaf.content.map_or(0, |content| content[axis]),
                    Decl::Text(text) => {
                        if axis == 0 {
                            self.wrapped(s, None).0
                        } else {
                            let padding = text.frame.padding[0];
                            let wrap = (size[s][0] - padding[0] - padding[1]).max(0);
                            text.line * self.wrapped(s, Some(wrap)).1 as Len
                        }
                    }
                    Decl::Stack(stack) => {
                        let (mut content, mut count) = (0 as Len, 0);
                        for child in self.child_slots(s) {
                            let outer = contribution(self, child as usize, &fit, axis);
                            content = if axis == stack.axis { content + outer } else { content.max(outer) };
                            count += 1;
                        }
                        if axis == stack.axis && count > 1 { content += stack.gap * (count - 1); }
                        content
                    }
                };
                let padding = self.frame(s).padding[axis];
                fit[s][axis] = content + padding[0] + padding[1];
            }
            let r = root as usize;
            size[r][axis] = match root_size[axis] {
                Some(given) => given,
                None => match self.frame(r).size[axis] {
                    Size::Px(length) => length,
                    Size::Fill => self.window[axis],
                    Size::Fit => fit[r][axis],
                },
            };
            for &slot in order {
                let s = slot as usize;
                let Some(stack) = self.stack(s) else { continue };
                let room = self.room(s, size[s])[axis];
                let share = if axis == stack.axis {
                    let (mut taken, mut fills, mut count) = (0, 0, 0);
                    for child in self.child_slots(s) {
                        match self.frame(child as usize).size[axis] {
                            Size::Fill => fills += 1,
                            _ => taken += contribution(self, child as usize, &fit, axis),
                        }
                        count += 1;
                    }
                    if count > 1 { taken += stack.gap * (count - 1); }
                    if fills > 0 { nearest_even((room - taken).max(0), fills) } else { 0 }
                } else { 0 };
                for child in self.child_slots(s) {
                    let c = child as usize;
                    size[c][axis] = match self.frame(c).size[axis] {
                        Size::Px(length) => length,
                        Size::Fit => fit[c][axis],
                        Size::Fill if axis == stack.axis => share,
                        Size::Fill => room,
                    };
                }
            }
        }
        size
    }

    /// `node`'s solved size, kept or derived from its parent's.
    pub fn size_of(&self, node: Node) -> [Len; 2] {
        self.size_at(node.slot())
    }

    fn size_at(&self, s: usize) -> [Len; 2] {
        let mut room = None;
        core::array::from_fn(|axis| {
            if self.kept[axis].get(s) {
                return self.sizes[axis][self.kept[axis].rank(s)];
            }
            let room = *room.get_or_insert_with(|| match self.parent[s] {
                NONE => self.window,
                parent => self.room(parent as usize, self.size_at(parent as usize)),
            });
            self.derived_length(s, axis, room[axis])
        })
    }

    /// Every node's rectangle, `[x0, x1, y0, y1]` in window coordinates,
    /// in preorder: positions from the sizes, by one walk.
    pub fn walk(&self, mut visit: impl FnMut(Node, [Len; 4])) {
        // The walk's position: each open stack's slot, its content origin,
        // its content box as children fill it (never negative) and as they
        // are placed in it (negative when padding exceeds its size), where
        // its next child goes along its axis, and the extra between them.
        struct Open { slot: u32, origin: [Len; 2], room: [Len; 2], inner: [Len; 2], next: Len, between: Len, child: u32 }
        let mut path: Vec<Open> = Vec::new();
        let mut at = 0u32;
        loop {
            let s = at as usize;
            let size = if s == 0 { self.size_at(0) } else {
                let room = path.last().map_or(self.window, |open| open.room);
                core::array::from_fn(|axis| if self.kept[axis].get(s) { self.sizes[axis][self.kept[axis].rank(s)] } else { self.derived_length(s, axis, room[axis]) })
            };
            let origin = match path.last_mut() {
                None => [0, 0],
                Some(open) => {
                    let parent = self.stack(open.slot as usize).expect("an open node is a stack");
                    let (main, cross) = (parent.axis, 1 - parent.axis);
                    let mut origin = open.origin;
                    origin[main] += open.next;
                    open.next += size[main] + parent.gap + open.between;
                    let slack = open.inner[cross] - size[cross];
                    origin[cross] += match self.item_of(at).align {
                        Align::Start => 0,
                        Align::Center => nearest_even(slack, 2),
                        Align::End => slack,
                    };
                    origin
                }
            };
            visit(Node { slot: at, generation: self.generation[s] }, [origin[0], origin[0] + size[0], origin[1], origin[1] + size[1]]);
            if let Some(stack) = self.stack(s).filter(|_| self.first[s] != NONE) {
                let padding = stack.frame.padding;
                let room = self.room(s, size);
                // Arranged in its content box unclamped: with padding larger
                // than the box, the room is negative.
                let inner: [Len; 2] = core::array::from_fn(|axis| size[axis] - padding[axis][0] - padding[axis][1]);
                let (lead, between) = self.arrangement(s, &stack, inner);
                path.push(Open { slot: at, origin: [origin[0] + padding[0][0], origin[1] + padding[1][0]], room, inner, next: lead, between, child: self.first[s] });
            }
            // The next node in preorder: the next child of the innermost open
            // stack that has one left.
            loop {
                let Some(open) = path.last_mut() else { return };
                if open.child != NONE {
                    at = open.child;
                    open.child = self.next[at as usize];
                    break;
                }
                path.pop();
            }
        }
    }

    /// Where stack slot `s`'s first child goes along its axis, and the extra
    /// between children, from the room its children leave.
    fn arrangement(&self, s: usize, stack: &Stack, room: [Len; 2]) -> (Len, Len) {
        if stack.arrange == Arrange::Start {
            return (0, 0);
        }
        let main = stack.axis;
        let (mut used, mut count) = (0, 0);
        for child in self.child_slots(s) {
            used += self.size_at(child as usize)[main];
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
