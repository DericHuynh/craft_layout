//! What a node costs the prototype: live heap bytes per node, by a counting
//! allocator, as the difference between 4,000 and 2,000 nodes laid out.
//! On wasm32, from `flat/`:
//! `CARGO_TARGET_WASM32_WASIP1_RUNNER="node ../tools/wasi-run.mjs" cargo test --release --target wasm32-wasip1 --test memory -- --nocapture`

use craft_flat::{Builder, Frame, Item, Leaf, PX, Size, Spec, Stack, Text};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

struct Counting;

static LIVE: AtomicIsize = AtomicIsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.fetch_add(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        LIVE.fetch_add(size as isize - layout.size() as isize, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Live bytes of a column of `n` nodes made by `item`, laid out.
fn mounted(n: usize, item: fn(usize) -> Spec) -> isize {
    let before = LIVE.load(Ordering::Relaxed);
    let mut builder = Builder::new(Stack { frame: Frame { size: [Size::Fill, Size::Fill], ..Frame::DEFAULT }, ..Stack::DEFAULT });
    for i in 0..n {
        match item(i) {
            // A text: eight words of varying widths.
            Spec { decl: craft_flat::Decl::Text(text), item } => {
                let words: Vec<i64> = (0..8).map(|w| PX * (12 + ((i + w) % 9) as i64)).collect();
                builder.text(text, item, &words);
            }
            spec => { builder.leaf(spec); }
        }
    }
    let mut tree = builder.finish();
    tree.solve([PX * 800, PX * 600]);
    // Shed what building over-allocated, as a long-lived tree would.
    let live = LIVE.load(Ordering::Relaxed) - before;
    assert_eq!(tree.len(), n + 1);
    drop(tree);
    live
}

fn per_node(name: &str, item: fn(usize) -> Spec) {
    let (a, b) = (mounted(2000, item), mounted(4000, item));
    println!("{name}: {:.1} bytes per node", (b - a) as f64 / 2000.0);
}

#[test]
fn node_costs() {
    per_node("empty div", |_| Stack::DEFAULT.into());
    per_node("styled div (40 x 20 px)", |_| Stack { frame: Frame { size: [Size::Px(PX * 40), Size::Px(PX * 20)], ..Frame::DEFAULT }, ..Stack::DEFAULT }.into());
    per_node("text wrapping (8 words)", |_| Spec { decl: craft_flat::Decl::Text(Text::DEFAULT), item: Item::default() });
    per_node("text (fixed content, varying)", |i| Leaf { frame: Frame { size: [Size::Fit, Size::Fit], ..Frame::DEFAULT }, content: Some([PX * (10 + (i % 7) as i64), PX * 14]) }.into());
}
