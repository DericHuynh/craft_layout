//! A tree's items as it shows them: depth first, each open folder's
//! children under it (React Aria's `TreeCollection`, and the rows of
//! `useTreeState`), with where each stands among its siblings and how
//! deep.
//!
//! A [`TreeOutline`] keeps the items shown ranked (`Ranked`: O(log n) to
//! place a key or find the key at a place), each by its path from the
//! top (its place among its siblings at each level), so that depth-first
//! order is the paths' order. Opening a folder puts in the items it
//! shows and closing one takes them out: the work is the subtree's, each
//! item O(log n), and every row that comes in or goes out is logged
//! ([`TreeOutline::splices`]) for a windowed list to replay. Which
//! folders are open is a set of keys ([`TreeOutline::set_expanded`]
//! follows a new one by what changed); a folder inside a closed one may
//! be open, and shows its children once its parents do.
//!
//! [`TreeDelegate`] moves focus through what shows, as React Aria's
//! `ListKeyboardDelegate` over a tree's rows, and says what Left and
//! Right do ([`TreeDelegate::arrow`]): open a folder or go into it, close
//! it or go to its parent, the other way round right to left.

use super::delegate::{self, Delegate, Paging};
use super::selection::{DisabledBehavior, OrderOf};
use crate::rx::Splice;
use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::string::String;
use alloc::vec::Vec;
use craft_planes::host::Ranked;

/// An item's place among its siblings at each level, from the top.
type Path = Vec<u32>;

#[derive(Clone, Debug, PartialEq)]
struct Node<K> {
    parent: Option<K>,
    children: Vec<K>,
    path: Path,
}

/// A tree's items as it shows them (see the [module](self)).
#[derive(Clone, Debug)]
pub struct TreeOutline<K> {
    nodes: BTreeMap<K, Node<K>>,
    roots: Vec<K>,
    expanded: BTreeSet<K>,
    shown: Ranked<(Path, K)>,
    /// One more for each change.
    stamp: u64,
    /// Where rows went out and came in, each with its change's stamp.
    log: VecDeque<(u64, Splice<K>)>,
    /// No splices are kept from before this stamp.
    floor: u64,
}

impl<K: Ord + Clone> Default for TreeOutline<K> {
    fn default() -> Self {
        TreeOutline { nodes: BTreeMap::new(), roots: Vec::new(), expanded: BTreeSet::new(), shown: Ranked::new(), stamp: 0, log: VecDeque::new(), floor: 0 }
    }
}

/// What Left or Right does in a tree ([`TreeDelegate::arrow`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeMove<K> {
    /// Open this folder.
    Expand(K),
    /// Close this folder.
    Collapse(K),
    /// Move focus to this item (into a folder, or to the parent).
    Focus(K),
}

impl<K: Ord + Clone> TreeOutline<K> {
    /// No items.
    pub fn new() -> Self { Self::default() }

    /// Its items to be `nodes`, each key with the key of the folder it is
    /// in (`None` at the top), depth first: a folder's children in the
    /// order given. The open folders stay open. A reader of its splices
    /// reads the rows whole. Whether anything changed: not if these are the
    /// items it had.
    pub fn rebuild(&mut self, nodes: impl IntoIterator<Item = (K, Option<K>)>) -> bool {
        let mut built: BTreeMap<K, Node<K>> = BTreeMap::new();
        let mut roots = Vec::new();
        for (key, parent) in nodes {
            let siblings = match &parent {
                Some(p) => match built.get_mut(p) { Some(n) => &mut n.children, None => continue },
                None => &mut roots,
            };
            let at = siblings.len() as u32;
            siblings.push(key.clone());
            let mut path = parent.as_ref().and_then(|p| built.get(p)).map(|n| n.path.clone()).unwrap_or_default();
            path.push(at);
            built.insert(key, Node { parent, children: Vec::new(), path });
        }
        // The same tree: nothing changed, and its readers keep their rows.
        if roots == self.roots && built == self.nodes { return false; }
        self.nodes = built;
        self.roots = roots;
        let mut shown = Vec::new();
        let mut stack: Vec<&K> = self.roots.iter().rev().collect();
        while let Some(k) = stack.pop() {
            let node = &self.nodes[k];
            shown.push((node.path.clone(), k.clone()));
            if self.expanded.contains(k) { stack.extend(node.children.iter().rev()); }
        }
        self.shown = Ranked::from_sorted(shown);
        self.stamp += 1;
        self.log.clear();
        self.floor = self.stamp;
        true
    }

    /// Opens `key`: when it shows, the items it shows come in under it.
    /// Whether it was closed.
    pub fn expand(&mut self, key: &K) -> bool {
        if !self.expanded.insert(key.clone()) { return false; }
        if self.is_shown(key) {
            self.stamp += 1;
            self.reveal(key);
            self.trim();
        }
        true
    }

    /// Closes `key`: when it shows, the items under it go. Whether it was
    /// open.
    pub fn collapse(&mut self, key: &K) -> bool {
        if !self.expanded.remove(key) { return false; }
        if let Some(i) = self.place(key) {
            let path = self.nodes[key].path.clone();
            self.stamp += 1;
            while let Some((p, k)) = self.shown.nth(i + 1).cloned() {
                if p.len() <= path.len() || !p.starts_with(&path) { break; }
                self.shown.remove(&(p, k));
                self.log.push_back((self.stamp, Splice::Out(i + 1)));
            }
            self.trim();
        }
        true
    }

    /// The open folders to be `open`: those closed since close, those
    /// opened open, the rest stay (O(what changed), and the rows each
    /// brings or takes).
    pub fn set_expanded(&mut self, open: &BTreeSet<K>) {
        let closed: Vec<K> = self.expanded.difference(open).cloned().collect();
        let opened: Vec<K> = open.difference(&self.expanded).cloned().collect();
        for k in &closed { self.collapse(k); }
        for k in &opened { self.expand(k); }
    }

    /// The children of `key` in, under it, and theirs where open.
    fn reveal(&mut self, key: &K) {
        let mut stack: Vec<K> = self.nodes.get(key).map(|n| n.children.iter().rev().cloned().collect()).unwrap_or_default();
        while let Some(k) = stack.pop() {
            let node = &self.nodes[&k];
            let at = (node.path.clone(), k.clone());
            if self.expanded.contains(&k) { stack.extend(node.children.iter().rev().cloned()); }
            let i = self.shown.rank_before(&at);
            self.shown.insert(at);
            self.log.push_back((self.stamp, Splice::In(i, k)));
        }
    }

    /// Keeps at most a share of the rows' count of splices: past that, a
    /// reader rebuilding its rows costs less than replaying.
    fn trim(&mut self) {
        let keep = 64 + self.shown.len() / 4;
        while self.log.len() > keep {
            let (stamp, _) = self.log.pop_front().expect("over the share kept");
            self.floor = stamp;
        }
        while self.log.front().is_some_and(|(s, _)| *s <= self.floor) { self.log.pop_front(); }
    }

    // The tree.

    /// Whether `key` is an item of the tree, shown or not.
    pub fn contains(&self, key: &K) -> bool { self.nodes.contains_key(key) }

    /// The folder `key` is in.
    pub fn parent(&self, key: &K) -> Option<&K> { self.nodes.get(key)?.parent.as_ref() }

    /// The root of the branch containing `key`.
    pub(crate) fn branch_root(&self, key: &K) -> Option<&K> {
        self.roots.get(*self.nodes.get(key)?.path.first()? as usize)
    }

    /// The items under `key`, in order.
    pub fn children(&self, key: &K) -> &[K] { self.nodes.get(key).map_or(&[], |n| &n.children) }

    /// All items in depth-first order, even those under closed folders.
    pub(crate) fn all_keys(&self) -> Vec<K> {
        let mut keys = Vec::with_capacity(self.nodes.len());
        let mut stack: Vec<_> = self.roots.iter().rev().collect();
        while let Some(key) = stack.pop() {
            keys.push(key.clone());
            stack.extend(self.children(key).iter().rev());
        }
        keys
    }

    /// Whether `key` has items under it.
    pub fn is_folder(&self, key: &K) -> bool { !self.children(key).is_empty() }

    /// `key` and the items beside it, in order: its parent's children.
    pub fn siblings(&self, key: &K) -> &[K] {
        match self.parent(key) { Some(p) => self.children(p), None => &self.roots }
    }

    /// How deep `key` is, from 1 at the top (`aria-level`).
    pub fn level(&self, key: &K) -> Option<usize> { self.nodes.get(key).map(|n| n.path.len()) }

    /// Where `key` stands among its siblings and how many they are, from
    /// 1 (`aria-posinset`, `aria-setsize`).
    pub fn position(&self, key: &K) -> Option<(usize, usize)> {
        let n = self.nodes.get(key)?;
        Some((*n.path.last()? as usize + 1, self.siblings(key).len()))
    }

    /// The folders `key` is in, outermost first.
    pub fn ancestors(&self, key: &K) -> Vec<K> {
        let mut out = Vec::new();
        let mut at = self.parent(key);
        while let Some(p) = at {
            out.push(p.clone());
            at = self.parent(p);
        }
        out.reverse();
        out
    }

    /// The open folders' keys.
    pub fn expanded(&self) -> &BTreeSet<K> { &self.expanded }

    /// Whether `key` is open: a folder whose children show when it does.
    pub fn is_expanded(&self, key: &K) -> bool { self.expanded.contains(key) && self.is_folder(key) }

    // What shows.

    /// How many items show.
    pub fn len(&self) -> usize { self.shown.len() }

    /// Whether none shows.
    pub fn is_empty(&self) -> bool { self.shown.is_empty() }

    /// Whether `key` shows: each folder it is in is open.
    pub fn is_shown(&self, key: &K) -> bool { self.place(key).is_some() }

    /// Where `key` shows, from 0. O(log n).
    pub fn place(&self, key: &K) -> Option<usize> {
        let n = self.nodes.get(key)?;
        self.shown.rank_of(&(n.path.clone(), key.clone()))
    }

    /// The item shown at place `i`. O(log n).
    pub fn key_at(&self, i: usize) -> Option<&K> { self.shown.nth(i).map(|(_, k)| k) }

    /// The items shown at places `a..b`.
    pub fn keys_at(&self, a: usize, b: usize) -> Vec<K> {
        self.shown.iter_from(a).take(b.saturating_sub(a)).map(|(_, k)| k.clone()).collect()
    }

    /// The items shown, in order.
    pub fn keys(&self) -> Vec<K> { self.shown.iter().map(|(_, k)| k.clone()).collect() }

    /// The item shown after `key`.
    pub fn next(&self, key: &K) -> Option<&K> { self.key_at(self.place(key)? + 1) }

    /// The item shown before `key`.
    pub fn prev(&self, key: &K) -> Option<&K> { self.key_at(self.place(key)?.checked_sub(1)?) }

    /// The first item.
    pub fn first(&self) -> Option<&K> { self.key_at(0) }

    /// The last item shown.
    pub fn last(&self) -> Option<&K> { self.key_at(self.len().checked_sub(1)?) }

    // Changes by row.

    /// The count of its changes.
    pub fn stamp(&self) -> u64 { self.stamp }

    /// Where rows went out and came in since stamp `since`, in turn:
    /// replayed on the rows as they were then, they give the rows now.
    /// `None` when not kept (too far behind, or built whole since).
    pub fn splices(&self, since: u64) -> Option<Vec<Splice<K>>> {
        if since < self.floor || since > self.stamp { return None; }
        let from = self.log.partition_point(|(s, _)| *s <= since);
        Some(self.log.range(from..).map(|(_, op)| op.clone()).collect())
    }
}

impl<K: Ord + Clone> OrderOf<K> for TreeOutline<K> {
    fn place(&self, key: &K) -> Option<usize> { TreeOutline::place(self, key) }
    fn keys_at(&self, a: usize, b: usize) -> Vec<K> { TreeOutline::keys_at(self, a, b) }
    fn len(&self) -> usize { TreeOutline::len(self) }
}

/// Where keys move focus in a tree: down and up what shows, to either
/// end, a page on, by typing (React Aria's `ListKeyboardDelegate` over
/// the tree's rows), and what Left and Right do ([`arrow`](Self::arrow)).
/// Disabled items are passed over under [`DisabledBehavior::All`].
pub struct TreeDelegate<'a, K> {
    outline: &'a TreeOutline<K>,
    off: Option<&'a dyn Fn(&K) -> bool>,
    skip_off: bool,
    text: Option<&'a dyn Fn(&K) -> String>,
    paging: Paging<'a, K>,
}

impl<'a, K: Ord + Clone> TreeDelegate<'a, K> {
    /// Over what `outline` shows, none disabled, paging to the ends.
    pub fn new(outline: &'a TreeOutline<K>) -> Self { TreeDelegate { outline, off: None, skip_off: true, text: None, paging: Paging::Ends } }
    /// Items `off` holds disabled, passed over or not as `behavior` says.
    pub fn disabled(mut self, off: &'a dyn Fn(&K) -> bool, behavior: DisabledBehavior) -> Self {
        self.off = Some(off);
        self.skip_off = behavior == DisabledBehavior::All;
        self
    }
    /// Each item's text, as typing finds it.
    pub fn text(mut self, text: &'a dyn Fn(&K) -> String) -> Self { self.text = Some(text); self }
    /// How Page Up and Page Down move.
    pub fn paging(mut self, paging: Paging<'a, K>) -> Self { self.paging = paging; self }

    fn stop(&self, key: &K) -> bool { !(self.skip_off && self.off.is_some_and(|off| off(key))) }

    fn from(&self, key: Option<K>, step: impl Fn(&K) -> Option<K>) -> Option<K> {
        let mut at = key;
        while let Some(k) = at {
            if self.stop(&k) { return Some(k); }
            at = step(&k);
        }
        None
    }

    fn next(&self, key: &K) -> Option<K> { self.from(self.outline.next(key).cloned(), |k| self.outline.next(k).cloned()) }
    fn prev(&self, key: &K) -> Option<K> { self.from(self.outline.prev(key).cloned(), |k| self.outline.prev(k).cloned()) }

    /// What Left (`right` false) or Right does with focus on `key`, the
    /// keys swapped right to left (`rtl`), as the APG's tree view has it:
    /// the key that opens opens a closed folder and goes into an open one
    /// (its first child, when that is a stop); the other closes an open
    /// folder, and from a closed one or an item goes to the parent.
    /// `None`: nothing to do.
    pub fn arrow(&self, key: &K, right: bool, rtl: bool) -> Option<TreeMove<K>> {
        let o = self.outline;
        let folder = o.is_folder(key);
        if right != rtl {
            if !folder { return None; }
            if !o.is_expanded(key) { return Some(TreeMove::Expand(key.clone())); }
            let below = o.next(key).filter(|c| o.parent(c) == Some(key))?;
            return self.stop(below).then(|| TreeMove::Focus(below.clone()));
        }
        if folder && o.is_expanded(key) { return Some(TreeMove::Collapse(key.clone())); }
        let parent = o.parent(key)?;
        self.stop(parent).then(|| TreeMove::Focus(parent.clone()))
    }

    /// The folders `*` opens with focus on `key` (the APG's tree view):
    /// the closed folders beside it, `key`'s among them, that are stops.
    pub fn expand_all(&self, key: &K) -> Vec<K> {
        let o = self.outline;
        o.siblings(key).iter().filter(|k| o.is_folder(k) && !o.is_expanded(k) && self.stop(k)).cloned().collect()
    }
}

impl<K: Ord + Clone> Delegate<K> for TreeDelegate<'_, K> {
    fn below(&self, key: &K) -> Option<K> { self.next(key) }
    fn above(&self, key: &K) -> Option<K> { self.prev(key) }
    fn first(&self) -> Option<K> { self.from(self.outline.first().cloned(), |k| self.outline.next(k).cloned()) }
    fn last(&self) -> Option<K> { self.from(self.outline.last().cloned(), |k| self.outline.prev(k).cloned()) }
    fn page_below(&self, key: &K) -> Option<K> { delegate::page(key, true, self.paging, |k| self.next(k), || self.last()) }
    fn page_above(&self, key: &K) -> Option<K> { delegate::page(key, false, self.paging, |k| self.prev(k), || self.first()) }
    fn for_search(&self, search: &str, from: Option<&K>) -> Option<K> {
        let text = self.text?;
        let search = crate::intl::fold(search);
        let mut at = match from { Some(k) => self.next(k), None => self.first() };
        while let Some(k) = at {
            if crate::intl::fold(&text(&k)).starts_with(&search) { return Some(k); }
            at = self.next(&k);
        }
        None
    }
}
