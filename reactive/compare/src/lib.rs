//! The models each library's benches share, and the Dioxus host.
//!
//! Every operation is written with each library's own idiomatic pieces:
//!
//! | library          | a value          | a struct's fields             | a reader            | eager observer    | transaction        |
//! |------------------|------------------|-------------------------------|---------------------|-------------------|--------------------|
//! | craft_reactive   | `cx.input`       | `model!` cells (`cx[m.a]`)    | `cx.derive`         | `cx.effect`       | `cx.transaction`   |
//! | reactive_graph   | `RwSignal`       | `RwSignal<Model>` (coarse)    | `Memo`              | `ImmediateEffect` | `effect::batch`    |
//! | reactive_stores  | `RwSignal`       | `Store<Model>` (`store.a()`)  | `Memo`              | `ImmediateEffect` | `effect::batch`    |
//! | dioxus-stores    | `Signal`         | `Store<Model>` (`store.a()`)  | `Memo`              | none synchronous  | none               |
//!
//! reactive_graph has no field-level state of its own: its column writes a
//! whole `RwSignal<Model>`, which is what a reactive_graph app without
//! stores does, and shows what stores add.

use std::sync::atomic::{AtomicUsize, Ordering};

craft_reactive::model! {
    #[derive(Clone, PartialEq, Debug, Default)]
    pub struct CraftModel: CraftModelCells { pub a: u64, pub b: u64 }
}

#[derive(Clone, PartialEq, Debug, Default, reactive_stores::Store)]
pub struct LeptosModel { pub a: u64, pub b: u64 }

#[derive(Clone, PartialEq, Debug, Default, dioxus_stores::Store)]
pub struct DioxusModel { pub a: u64, pub b: u64 }

/// A run counter that closures in any library can share.
#[derive(Default)]
pub struct Runs(AtomicUsize);

impl Runs {
    pub fn hit(&self) { self.0.fetch_add(1, Ordering::Relaxed); }
    pub fn get(&self) -> usize { self.0.load(Ordering::Relaxed) }
}

/// Dioxus signals, memos and stores live in a VirtualDom's runtime.
pub fn dioxus_app() -> dioxus_core::Element { dioxus_core::VNode::empty() }

/// A fresh VirtualDom with its root scope built.
pub fn dioxus_dom() -> dioxus_core::VirtualDom {
    let mut dom = dioxus_core::VirtualDom::new(dioxus_app);
    dom.rebuild_in_place();
    dom
}

// Four levels of nesting, each level with a sibling field beside the next.
craft_reactive::model! { #[derive(Clone, PartialEq, Debug, Default)] pub struct CraftL4: CraftL4Cells { pub x: u64, pub y: u64 } }
craft_reactive::model! { #[derive(Clone, PartialEq, Debug, Default)] pub struct CraftL3: CraftL3Cells { #[model] pub l4: CraftL4, pub z: u64 } }
craft_reactive::model! { #[derive(Clone, PartialEq, Debug, Default)] pub struct CraftL2: CraftL2Cells { #[model] pub l3: CraftL3, pub w: u64 } }
craft_reactive::model! { #[derive(Clone, PartialEq, Debug, Default)] pub struct CraftL1: CraftL1Cells { #[model] pub l2: CraftL2, pub v: u64 } }

#[derive(Clone, PartialEq, Debug, Default, reactive_stores::Store)] pub struct LeptosL4 { pub x: u64, pub y: u64 }
#[derive(Clone, PartialEq, Debug, Default, reactive_stores::Store)] pub struct LeptosL3 { pub l4: LeptosL4, pub z: u64 }
#[derive(Clone, PartialEq, Debug, Default, reactive_stores::Store)] pub struct LeptosL2 { pub l3: LeptosL3, pub w: u64 }
#[derive(Clone, PartialEq, Debug, Default, reactive_stores::Store)] pub struct LeptosL1 { pub l2: LeptosL2, pub v: u64 }

#[derive(Clone, PartialEq, Debug, Default, dioxus_stores::Store)] pub struct DioxusL4 { pub x: u64, pub y: u64 }
#[derive(Clone, PartialEq, Debug, Default, dioxus_stores::Store)] pub struct DioxusL3 { pub l4: DioxusL4, pub z: u64 }
#[derive(Clone, PartialEq, Debug, Default, dioxus_stores::Store)] pub struct DioxusL2 { pub l3: DioxusL3, pub w: u64 }
#[derive(Clone, PartialEq, Debug, Default, dioxus_stores::Store)] pub struct DioxusL1 { pub l2: DioxusL2, pub v: u64 }

/// A fixed pseudo-random sequence (xorshift), the same for every library.
pub struct Rng(pub u64);
impl Rng {
    pub fn below(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 % n as u64) as usize }
}
