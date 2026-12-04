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
