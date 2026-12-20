//! Persistent text revisions indexed by bytes, newlines, and UTF-16 units.
use alloc::{borrow::Cow, boxed::Box, string::String, sync::Arc, vec::Vec};
use core::ops::Range;

const LEAF_BYTES: usize = 4096;
type Link = Option<Arc<Node>>;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Storage {
    Rope,
    #[allow(dead_code)] // The storage replays also measure shared backing buffers.
    Pieces,
}

#[derive(Clone)]
pub(crate) struct Document {
    root: Link,
    storage: Storage,
}

impl PartialEq for Document {
    fn eq(&self, other: &Self) -> bool {
        match (&self.root, &other.root) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

impl Eq for Document {}

impl core::fmt::Debug for Document {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Document").field("bytes", &self.len()).field("lines", &self.lines()).finish()
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Summary { bytes: usize, breaks: usize, utf16: usize }

impl Summary {
    fn of(text: &str) -> Self {
        if text.is_ascii() {
            return Self { bytes: text.len(), breaks: text.matches('\n').count(), utf16: text.len() };
        }
        let mut breaks = 0;
        let mut utf16 = 0;
        for byte in text.bytes() {
            breaks += usize::from(byte == b'\n');
            // Each UTF-8 start byte contributes one unit, except a
            // four-byte scalar, which contributes two.
            utf16 += usize::from(byte & 0xc0 != 0x80) + usize::from(byte >= 0xf0);
        }
        Self { bytes: text.len(), breaks, utf16 }
    }

    fn then(self, right: Self) -> Self {
        Self { bytes: self.bytes + right.bytes, breaks: self.breaks + right.breaks, utf16: self.utf16 + right.utf16 }
    }
}

struct Node { summary: Summary, height: u8, kind: Kind }
enum Kind { Leaf(Leaf), Branch(Arc<Node>, Arc<Node>) }

enum Leaf {
    Rope(Box<str>),
    Piece { buffer: Arc<String>, range: Range<usize> },
}

impl Leaf {
    fn text(&self) -> &str {
        match self {
            Self::Rope(text) => text,
            Self::Piece { buffer, range } => &buffer[range.clone()],
        }
    }

    fn slice(&self, local: Range<usize>) -> Self {
        match self {
            Self::Rope(text) => Self::Rope(text[local].into()),
            Self::Piece { buffer, range } => Self::Piece {
                buffer: buffer.clone(),
                range: range.start + local.start..range.start + local.end,
            },
        }
    }

    fn join(&self, right: &Self) -> Option<Self> {
        if self.text().len() + right.text().len() > LEAF_BYTES { return None; }
        match (self, right) {
            (Self::Rope(a), Self::Rope(b)) => {
                let mut text = String::with_capacity(a.len() + b.len());
                text.push_str(a);
                text.push_str(b);
                Some(Self::Rope(text.into_boxed_str()))
            }
            (Self::Piece { buffer: a, range: left }, Self::Piece { buffer: b, range: right })
                if Arc::ptr_eq(a, b) && left.end == right.start => Some(Self::Piece {
                    buffer: a.clone(), range: left.start..right.end,
                }),
            _ => None,
        }
    }
}

impl Node {
    fn leaf(leaf: Leaf) -> Arc<Self> {
        Arc::new(Self { summary: Summary::of(leaf.text()), height: 1, kind: Kind::Leaf(leaf) })
    }

    fn branch(left: Arc<Self>, right: Arc<Self>) -> Arc<Self> {
        Arc::new(Self {
            summary: left.summary.then(right.summary),
            height: 1 + left.height.max(right.height),
            kind: Kind::Branch(left, right),
        })
    }

    fn children(&self) -> (&Arc<Self>, &Arc<Self>) {
        let Kind::Branch(left, right) = &self.kind else { unreachable!("a branch has height at least two") };
        (left, right)
    }
}

impl Document {
    pub(crate) fn open(text: String, storage: Storage) -> Self {
        let root = match storage {
            Storage::Rope => build(&text, |range| Leaf::Rope(text[range].into())),
            Storage::Pieces => {
                let buffer = Arc::new(text);
                build(&buffer, |range| Leaf::Piece { buffer: buffer.clone(), range })
            }
        };
        Self { root, storage }
    }

    fn summary(&self) -> Summary { self.root.as_ref().map_or(Summary::default(), |node| node.summary) }
    pub(crate) fn len(&self) -> usize { self.summary().bytes }
    pub(crate) fn lines(&self) -> usize { 1 + self.summary().breaks }

    pub(crate) fn row_at(&self, offset: usize) -> usize {
        let mut bytes = offset.min(self.len());
        let mut breaks = 0;
        let Some(mut node) = self.root.as_deref() else { return 0 };
        loop {
            match &node.kind {
                Kind::Branch(left, right) if bytes >= left.summary.bytes => {
                    bytes -= left.summary.bytes;
                    breaks += left.summary.breaks;
                    node = right;
                }
                Kind::Branch(left, _) => node = left,
                Kind::Leaf(leaf) => return breaks + leaf.text().as_bytes()[..bytes].iter().filter(|&&byte| byte == b'\n').count(),
            }
        }
    }

    pub(crate) fn matches(&self, text: &str) -> bool {
        fn matches(node: &Node, text: &[u8]) -> bool {
            match &node.kind {
                Kind::Leaf(leaf) => leaf.text().as_bytes() == text,
                Kind::Branch(left, right) => {
                    let (a, b) = text.split_at(left.summary.bytes);
                    matches(left, a) && matches(right, b)
                }
            }
        }
        self.len() == text.len() && self.root.as_deref().is_none_or(|root| matches(root, text.as_bytes()))
    }

    /// Share all unchanged subtrees with the old snapshot.
    pub(crate) fn replace(&self, range: Range<usize>, with: &str) -> Self {
        assert!(range.start <= range.end && range.end <= self.len());
        assert!(self.is_char_boundary(range.start) && self.is_char_boundary(range.end));
        let (left, rest) = split(self.root.clone(), range.start);
        let (_, right) = split(rest, range.len());
        let insert = if with.is_empty() { None } else { Self::open(String::from(with), self.storage).root };
        Self { root: concat(concat(left, insert), right), storage: self.storage }
    }

    pub(crate) fn is_char_boundary(&self, offset: usize) -> bool {
        if offset == self.len() { return true; }
        if offset > self.len() { return false; }
        let (leaf, local) = leaf_at(self.root.as_deref().unwrap(), offset);
        leaf.text().is_char_boundary(local)
    }

    pub(crate) fn line_start(&self, line: usize) -> usize {
        assert!(line < self.lines());
        if line == 0 { return 0; }
        let (mut node, mut bytes, mut remaining) = (self.root.as_deref().unwrap(), 0, line);
        loop {
            match &node.kind {
                Kind::Branch(left, right) if remaining > left.summary.breaks => {
                    bytes += left.summary.bytes;
                    remaining -= left.summary.breaks;
                    node = right;
                }
                Kind::Branch(left, _) => node = left,
                Kind::Leaf(leaf) => {
                    let (at, _) = leaf.text().match_indices('\n').nth(remaining - 1).unwrap();
                    return bytes + at + 1;
                }
            }
        }
    }

    pub(crate) fn utf16_offset(&self, offset: usize) -> usize {
        assert!(self.is_char_boundary(offset));
        if offset == self.len() { return self.summary().utf16; }
        let (mut node, mut bytes, mut units) = (self.root.as_deref().unwrap(), offset, 0);
        loop {
            match &node.kind {
                Kind::Branch(left, right) if bytes >= left.summary.bytes => {
                    bytes -= left.summary.bytes;
                    units += left.summary.utf16;
                    node = right;
                }
                Kind::Branch(left, _) => node = left,
                Kind::Leaf(leaf) => return units + leaf.text()[..bytes].encode_utf16().count(),
            }
        }
    }

    pub(crate) fn byte_of_utf16(&self, mut offset: usize) -> usize {
        if offset >= self.summary().utf16 { return self.len(); }
        let mut node = self.root.as_deref().unwrap();
        let mut bytes = 0;
        loop {
            match &node.kind {
                Kind::Branch(left, right) if offset >= left.summary.utf16 => {
                    offset -= left.summary.utf16;
                    bytes += left.summary.bytes;
                    node = right;
                }
                Kind::Branch(left, _) => node = left,
                Kind::Leaf(leaf) => return bytes + leaf.text().char_indices().find_map(|(at, ch)| {
                    if offset < ch.len_utf16() { Some(at) }
                    else { offset -= ch.len_utf16(); None }
                }).unwrap_or(leaf.text().len()),
            }
        }
    }

    pub(crate) fn slice(&self, range: Range<usize>) -> Cow<'_, str> {
        if range.is_empty() { return Cow::Borrowed(""); }
        let (leaf, at) = leaf_at(self.root.as_deref().unwrap(), range.start);
        if at + range.len() <= leaf.text().len() {
            return Cow::Borrowed(&leaf.text()[at..at + range.len()]);
        }
        let mut text = String::with_capacity(range.len());
        self.append_range(range, &mut text);
        Cow::Owned(text)
    }

    pub(crate) fn append_range(&self, range: Range<usize>, output: &mut String) {
        assert!(range.start <= range.end && range.end <= self.len());
        if !range.is_empty() { append(self.root.as_deref().unwrap(), range, output); }
    }

    #[allow(dead_code)] // Used by the standalone storage replay.
    pub(crate) fn retained_bytes(snapshots: &[Self]) -> usize {
        use alloc::collections::BTreeSet;
        let mut seen_nodes = BTreeSet::new();
        let mut seen_buffers = BTreeSet::new();
        let mut stack: Vec<_> = snapshots.iter().filter_map(|doc| doc.root.as_ref()).collect();
        let mut bytes = 0;
        while let Some(node) = stack.pop() {
            if !seen_nodes.insert(Arc::as_ptr(node)) { continue; }
            bytes += size_of::<Node>() + 2 * size_of::<usize>();
            match &node.kind {
                Kind::Branch(left, right) => { stack.push(left); stack.push(right); }
                Kind::Leaf(Leaf::Rope(text)) => bytes += text.len(),
                Kind::Leaf(Leaf::Piece { buffer, .. }) if seen_buffers.insert(Arc::as_ptr(buffer)) => {
                    bytes += buffer.capacity() + size_of::<String>() + 2 * size_of::<usize>();
                }
                Kind::Leaf(_) => {}
            }
        }
        bytes
    }
}

fn build(text: &str, make: impl Fn(Range<usize>) -> Leaf) -> Link {
    fn balanced(leaves: &[Arc<Node>]) -> Arc<Node> {
        if leaves.len() == 1 { return leaves[0].clone(); }
        let middle = leaves.len() / 2;
        Node::branch(balanced(&leaves[..middle]), balanced(&leaves[middle..]))
    }
    let mut leaves = Vec::with_capacity(text.len().div_ceil(LEAF_BYTES));
    let mut start = 0;
    while start < text.len() {
        let mut end = (start + LEAF_BYTES).min(text.len());
        while !text.is_char_boundary(end) { end -= 1; }
        leaves.push(Node::leaf(make(start..end)));
        start = end;
    }
    (!leaves.is_empty()).then(|| balanced(&leaves))
}

fn leaf_at(mut node: &Node, mut at: usize) -> (&Leaf, usize) {
    loop {
        match &node.kind {
            Kind::Branch(left, right) if at >= left.summary.bytes => {
                at -= left.summary.bytes;
                node = right;
            }
            Kind::Branch(left, _) => node = left,
            Kind::Leaf(leaf) => return (leaf, at),
        }
    }
}

fn append(node: &Node, range: Range<usize>, output: &mut String) {
    match &node.kind {
        Kind::Leaf(leaf) => output.push_str(&leaf.text()[range]),
        Kind::Branch(left, right) => {
            let split = left.summary.bytes;
            if range.start < split { append(left, range.start..range.end.min(split), output); }
            if range.end > split { append(right, range.start.saturating_sub(split)..range.end - split, output); }
        }
    }
}

fn split(node: Link, at: usize) -> (Link, Link) {
    let Some(node) = node else { return (None, None); };
    if at == 0 { return (None, Some(node)); }
    if at == node.summary.bytes { return (Some(node), None); }
    match &node.kind {
        Kind::Leaf(leaf) => (
            Some(Node::leaf(leaf.slice(0..at))),
            Some(Node::leaf(leaf.slice(at..node.summary.bytes))),
        ),
        Kind::Branch(left, right) => {
            let middle = left.summary.bytes;
            if at < middle {
                let (before, after) = split(Some(left.clone()), at);
                (before, concat(after, Some(right.clone())))
            } else {
                let (before, after) = split(Some(right.clone()), at - middle);
                (concat(Some(left.clone()), before), after)
            }
        }
    }
}

fn concat(left: Link, right: Link) -> Link {
    match (left, right) {
        (None, other) | (other, None) => other,
        (Some(left), Some(right)) => Some(join(left, right)),
    }
}

fn join(left: Arc<Node>, right: Arc<Node>) -> Arc<Node> {
    if let (Kind::Leaf(a), Kind::Leaf(b)) = (&left.kind, &right.kind)
        && let Some(leaf) = a.join(b)
    {
        return Node::leaf(leaf);
    }
    if left.height > right.height + 1 {
        let (a, b) = left.children();
        balance(a.clone(), join(b.clone(), right))
    } else if right.height > left.height + 1 {
        let (a, b) = right.children();
        balance(join(left, a.clone()), b.clone())
    } else {
        Node::branch(left, right)
    }
}

fn balance(left: Arc<Node>, right: Arc<Node>) -> Arc<Node> {
    if left.height > right.height + 1 {
        let (a, b) = left.children();
        if a.height >= b.height { return Node::branch(a.clone(), Node::branch(b.clone(), right)); }
        let (b, c) = b.children();
        Node::branch(Node::branch(a.clone(), b.clone()), Node::branch(c.clone(), right))
    } else if right.height > left.height + 1 {
        let (a, b) = right.children();
        if b.height >= a.height { return Node::branch(Node::branch(left, a.clone()), b.clone()); }
        let (a, c) = a.children();
        Node::branch(Node::branch(left, a.clone()), Node::branch(c.clone(), b.clone()))
    } else {
        Node::branch(left, right)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(node: &Node) -> Summary {
        match &node.kind {
            Kind::Leaf(leaf) => {
                assert_eq!(node.height, 1);
                assert!(!leaf.text().is_empty() && leaf.text().len() <= LEAF_BYTES);
                assert_eq!(node.summary, Summary::of(leaf.text()));
            }
            Kind::Branch(left, right) => {
                assert!(left.height.abs_diff(right.height) <= 1);
                assert_eq!(node.height, 1 + left.height.max(right.height));
                assert_eq!(node.summary, check(left).then(check(right)));
            }
        }
        node.summary
    }

    fn compare(doc: &Document, model: &str) {
        let mut all = String::new();
        doc.append_range(0..doc.len(), &mut all);
        assert_eq!(all, model);
        assert_eq!(doc.utf16_offset(doc.len()), model.encode_utf16().count());
        let lines: Vec<_> = std::iter::once(0).chain(model.match_indices('\n').map(|(i, _)| i + 1)).collect();
        assert_eq!(doc.lines(), lines.len());
        for (row, &at) in lines.iter().enumerate().step_by((lines.len() / 7).max(1)) {
            assert_eq!(doc.line_start(row), at);
            assert_eq!(doc.row_at(at), row);
            let units = model[..at].encode_utf16().count();
            assert_eq!(doc.utf16_offset(at), units);
            assert_eq!(doc.byte_of_utf16(units), at);
        }
        if let Some(root) = &doc.root { check(root); }
    }

    #[test]
    fn utf16_inside_a_surrogate_pair_points_to_the_same_character_after_split() {
        let prefix = "a".repeat(LEAF_BYTES - 2);
        let start = prefix.len();
        for storage in [Storage::Rope, Storage::Pieces] {
            let doc = Document::open(prefix.clone() + "🦀\r\nfin", storage);
            assert_eq!(doc.byte_of_utf16(start + 1), start);
            let doc = doc.replace(start..start, "é");
            assert_eq!(doc.byte_of_utf16(start + 2), start + "é".len());
            assert_eq!(doc.row_at(start + "é🦀\r\n".len()), 1);
            assert!(doc.matches(&(prefix.clone() + "é🦀\r\nfin")));
        }
    }

    #[test]
    fn both_trees_match_strings_through_fragmentation_and_undo() {
        for storage in [Storage::Rope, Storage::Pieces] {
            let initial = "é and שלום 🦀\r\nwith a second line\n".repeat(700);
            let mut model = initial.clone();
            let mut doc = Document::open(initial.clone(), storage);
            let first = doc.clone();
            let mut seed = 7_u64;
            let mut next = |limit: usize| {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                (seed >> 32) as usize % limit
            };
            let snippets = ["", "漢字", "let value = 🦀;\n", "👩\u{200d}💻", "\r\n"];
            for step in 0..1200 {
                let mut start = next(model.len() + 1);
                while !model.is_char_boundary(start) { start -= 1; }
                let mut end = (start + next(17)).min(model.len());
                while !model.is_char_boundary(end) { end -= 1; }
                let snippet = snippets[next(snippets.len())];
                let before = doc.clone();
                let old = String::from(&model[start..end]);
                doc = doc.replace(start..end, snippet);
                model.replace_range(start..end, snippet);
                if step % 31 == 0 {
                    compare(&doc, &model);
                    let mut previous = String::new();
                    before.append_range(start..end, &mut previous);
                    assert_eq!(previous, old);
                    model.replace_range(start..start + snippet.len(), &old);
                    doc = before;
                }
            }
            compare(&doc, &model);
            compare(&first, &initial);
            compare(&doc.replace(0..doc.len(), ""), "");
        }
    }
}
