//! In-order numbering gives every node a stable address. Leaf s lives
//! at 2*s. An internal node with midpoint m lives at 2*m-1 and its
//! children are one low bit of m to either side. Doubling the range
//! makes the old root the left child without moving any cached value.
use super::{Plane, fold_address::parent, fold_tree::join};
use alloc::{boxed::Box, vec::Vec};

// The address lemmas in fold_address.rs use this page size.
const PAGE: usize = 256;

struct Pages<T>(Vec<Option<Box<[Option<T>; PAGE]>>>);

impl<T: Clone> Pages<T> {
    #[inline(always)]
    fn at(&self, i: usize) -> &Option<T> {
        if let Some(Some(page)) = self.0.get(i / PAGE) {
            return &page[i % PAGE];
        }
        &None
    }
    // A right spine can reach far beyond the last leaf. Allocate just
    // the pages touched by nonempty subtrees, leaving gaps implicit.
    #[cold]
    fn extend(&mut self, i: usize, value: Option<T>) {
        if value.is_none() {
            return;
        }
        if self.0.len() <= i / PAGE {
            self.0.resize_with(i / PAGE + 1, || None);
        }
        let mut page = Vec::with_capacity(PAGE);
        page.resize_with(PAGE, || None);
        page[i % PAGE] = value;
        self.0[i / PAGE] = Some(page.into_boxed_slice().try_into().ok().unwrap());
    }
    #[inline(always)]
    fn put(&mut self, i: usize, value: Option<T>) {
        if let Some(Some(page)) = self.0.get_mut(i / PAGE) {
            page[i % PAGE] = value;
        } else {
            self.extend(i, value);
        }
    }
    #[inline(always)]
    fn refresh(&mut self, i: usize, stride: usize, op: &impl Fn(&T, &T) -> T) {
        if stride < PAGE / 2 {
            // This entire aligned subtree fits in one page. A missing
            // page means both children and the result are absent.
            if let Some(Some(page)) = self.0.get_mut(i / PAGE) {
                let p = i % PAGE;
                page[p] = join(&page[p - stride], &page[p + stride], op);
            }
        } else {
            let v = join(self.at(i - stride), self.at(i + stride), op);
            self.put(i, v);
        }
    }
}

pub struct BatchTree<T> {
    // For logical address i, the last slot of each leaf page is
    // stored at upper[i / PAGE]. All other addresses stay in leaves.
    leaves: Pages<T>,
    upper: Pages<T>,
    cap: usize,
    marked: Plane,
    pending: Vec<u32>,
}
impl<T> Default for BatchTree<T> {
    fn default() -> Self {
        Self {
            leaves: Pages(Vec::new()),
            upper: Pages(Vec::new()),
            cap: 0,
            marked: Plane::default(),
            pending: Vec::new(),
        }
    }
}
impl<T: Clone> BatchTree<T> {
    #[cold]
    fn grow(&mut self, s: usize) {
        let old = self.cap;
        self.cap = (s + 1).next_power_of_two();
        // A gap crossing more than one level leaves the old root
        // below the new root's left child. Repair the extra left spine.
        if old > 0 && s >= 2 * old && self.marked.insert(1) {
            self.pending.push(1);
        }
    }
    #[inline(always)]
    fn at(&self, i: usize) -> &Option<T> {
        if i % PAGE == PAGE - 1 {
            self.upper.at(i / PAGE)
        } else {
            self.leaves.at(i)
        }
    }

    /// A filtered-out item or an insert followed by removal may never
    /// have contributed. Clearing such a slot must not grow the tree.
    #[inline]
    pub(crate) fn replace(&mut self, s: u32, value: Option<&T>) {
        if value.is_none() && self.leaves.at(2 * s as usize).is_none() {
            return;
        }
        self.set(s, value.cloned());
    }

    #[inline]
    pub fn set(&mut self, s: u32, v: Option<T>) {
        if s as usize >= self.cap {
            self.grow(s as usize);
        }
        self.leaves.put(2 * s as usize, v);
        if self.cap > 1 && self.marked.insert(s | 1) {
            self.pending.push(s | 1);
        }
    }
    pub fn root(&self) -> Option<&T> {
        debug_assert!(self.pending.is_empty());
        self.at(self.cap.checked_sub(1)?).as_ref()
    }
    // Every PAGEth address joins whole subtrees. Pack these summaries
    // together instead of scattering the upper path across leaf pages.
    #[inline(always)]
    fn refresh(&mut self, m: u32, stride: usize, op: &impl Fn(&T, &T) -> T) {
        let i = 2 * m as usize - 1;
        if stride < PAGE / 2 {
            self.leaves.refresh(i, stride, op);
        } else if stride == PAGE / 2 {
            let v = join(self.leaves.at(i - stride), self.leaves.at(i + stride), op);
            self.upper.put(i / PAGE, v);
        } else {
            self.upper.refresh(i / PAGE, stride / PAGE, op);
        }
    }
    pub fn finish(&mut self, op: &impl Fn(&T, &T) -> T) {
        let mut stride = 1usize;
        while self.pending.len() > 1 {
            let mut next = 0;
            for i in 0..self.pending.len() {
                let node = self.pending[i];
                self.marked.remove(node);
                self.refresh(node, stride, op);
                let parent = parent(node, stride as u32);
                if self.marked.insert(parent) {
                    self.pending[next] = parent;
                    next += 1;
                }
            }
            self.pending.truncate(next);
            stride *= 2;
        }
        if let Some(mut node) = self.pending.pop() {
            self.marked.remove(node);
            while stride < self.cap {
                self.refresh(node, stride, op);
                node = parent(node, stride as u32);
                stride *= 2;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::fold_tree::Tree;

    #[test]
    fn sparse_append_allocates_only_the_two_paths() {
        let mut batch = BatchTree::default();
        let sum = |a: &usize, b: &usize| a + b;
        batch.set(0, Some(7));
        batch.finish(&sum);
        batch.set(1 << 20, Some(3));
        batch.finish(&sum);
        assert_eq!(batch.root(), Some(&10));
        assert!(
            batch
                .leaves
                .0
                .iter()
                .chain(&batch.upper.0)
                .flatten()
                .count()
                <= 2 * 21 + 2
        );
        batch.set(1 << 20, None);
        batch.finish(&sum);
        assert_eq!(batch.root(), Some(&7));
    }

    #[test]
    fn clearing_an_absent_slot_does_not_allocate_or_enqueue() {
        let mut batch = BatchTree::<u32>::default();
        batch.replace(1 << 20, None);
        assert_eq!(batch.cap, 0);
        assert!(batch.leaves.0.is_empty() && batch.upper.0.is_empty());
        assert!(batch.pending.is_empty());
    }

    #[test]
    fn packed_summaries_preserve_order_across_both_page_boundaries() {
        let mut batch = BatchTree::default();
        let cat = |a: &Vec<u8>, b: &Vec<u8>| [a.as_slice(), b.as_slice()].concat();
        let slots = [0, 127, 128, 255, 256, 32767, 32768, 65535, 65536];
        let mut expected = Vec::new();
        for (n, &s) in slots.iter().enumerate() {
            batch.set(s, Some(alloc::vec![n as u8]));
            expected.push(n as u8);
            batch.finish(&cat);
            assert_eq!(batch.root(), Some(&expected));
        }
        for (n, &s) in slots.iter().enumerate().rev() {
            batch.set(s, (n % 2 == 1).then(|| alloc::vec![n as u8]));
        }
        batch.finish(&cat);
        assert_eq!(batch.root().unwrap().as_slice(), &[1, 3, 5, 7]);
        for s in slots {
            batch.set(s, None);
        }
        batch.finish(&cat);
        assert_eq!(batch.root(), None);
    }

    // Compare every cached subtree with the point-update kernel, including
    // holes and intermediate growth. Concatenation exposes reversed children.
    #[test]
    fn batches_match_point_updates_at_every_node() {
        let mut batch = BatchTree::default();
        let mut direct = Tree::default();
        let concat = |a: &Vec<u8>, b: &Vec<u8>| [a.as_slice(), b.as_slice()].concat();
        let mut seed = 83_u32;
        for round in 1..=400 {
            for _ in 0..1 + round % 37 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let s = (seed >> 10) as usize % round;
                let v = (seed % 3 != 0).then(|| alloc::vec![seed as u8]);
                batch.set(s as u32, v.clone());
                direct.set(s, v, &concat);
            }
            batch.finish(&concat);
            assert_eq!(batch.root(), direct.root());
            let mut width = direct.cap;
            while width > 0 {
                let stride = direct.cap / width;
                for j in 0..width {
                    assert_eq!(batch.at((2 * j + 1) * stride - 1), &direct.nodes[width + j]);
                }
                width /= 2;
            }
            assert!(batch.marked.words.iter().all(|&w| w == 0));
            assert!(batch.pending.is_empty());
        }
    }
}
