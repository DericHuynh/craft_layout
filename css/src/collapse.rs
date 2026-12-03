//! Margin collapsing in one block container (CSS 2.2 §8.3.1), from the
//! engine's former block flow kernel: positions are offsets in the column,
//! which here count every item's height as zero.

use craft_layout::Lu;

/// A collapsed margin: the largest positive margin and the most negative
/// one meeting there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Collapsed {
    positive: Lu,
    negative: Lu,
}

impl Collapsed {
    pub(crate) fn new(value: Lu) -> Self {
        if value >= Lu::ZERO { Self { positive: value, negative: Lu::ZERO } } else { Self { positive: Lu::ZERO, negative: value } }
    }

    fn merge(&mut self, other: Self) {
        self.positive = self.positive.max(other.positive);
        self.negative = self.negative.min(other.negative);
    }

    fn size(self) -> Lu {
        self.positive + self.negative
    }
}

/// The margins a container passes out through its edges, and whether all of
/// its children let theirs through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BlockMargins {
    pub before: Collapsed,
    pub after: Collapsed,
    pub all_through: bool,
}

/// One in-flow item: its collapsible margins and whether it lets them
/// through.
pub(crate) struct BlockItem {
    before: Collapsed,
    after: Collapsed,
    through: bool,
}

impl BlockItem {
    /// Its own margins, merged with those passing out of its children
    /// (`nested`); it lets them through when nothing separates its edges and
    /// its children all do (or it has none).
    pub(crate) fn new(top: Lu, bottom: Lu, adjoins: bool, children_empty: bool, nested: Option<BlockMargins>) -> Self {
        let mut before = Collapsed::new(top);
        let mut after = Collapsed::new(bottom);
        let children_through = match nested {
            Some(nested) => {
                before.merge(nested.before);
                after.merge(nested.after);
                nested.all_through
            }
            None => children_empty,
        };
        Self { before, after, through: adjoins && children_through }
    }
}

/// The flow of one container's items.
pub(crate) struct Flow {
    end: Lu,
    pending: Collapsed,
    outgoing: BlockMargins,
    collapse_top: bool,
    collapse_bottom: bool,
}

impl Flow {
    /// A container whose top and bottom edges let margins through.
    pub(crate) fn new(collapse_top: bool, collapse_bottom: bool) -> Self {
        let blank = Collapsed::default();
        Self { end: Lu::ZERO, pending: blank, outgoing: BlockMargins { before: blank, after: blank, all_through: true }, collapse_top, collapse_bottom }
    }

    /// Place `item`: where it starts.
    pub(crate) fn push(&mut self, item: BlockItem) -> Lu {
        self.pending.merge(item.before);
        let top_adjoins_parent = self.outgoing.all_through && self.collapse_top;
        let start = self.end + if top_adjoins_parent { Lu::ZERO } else { self.pending.size() };
        if item.through {
            self.pending.merge(item.after);
        } else {
            if top_adjoins_parent {
                self.outgoing.before = self.pending;
            }
            self.outgoing.all_through = false;
            self.end = start;
            self.pending = item.after;
        }
        start
    }

    /// Where the content ends, and the margins passing out.
    pub(crate) fn finish(mut self) -> (Lu, BlockMargins) {
        if self.outgoing.all_through && self.collapse_top {
            self.outgoing.before = self.pending;
        } else if self.collapse_bottom {
            self.outgoing.after = self.pending;
        } else {
            self.end += self.pending.size();
        }
        (self.end, self.outgoing)
    }
}
