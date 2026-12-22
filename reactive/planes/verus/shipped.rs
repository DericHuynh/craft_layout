//! craft_planes' shipped kernels, verified as they are compiled: each
//! module is the crate's own source file (`#[path]`), its specs and proofs
//! in `cfg_attr(verus_keep_ghost, ..)` and `#[cfg(verus_keep_ghost)]`
//! items, which an ordinary build leaves out. An edit to a kernel that
//! breaks its spec fails this root.
#![allow(unexpected_cfgs, dead_code)]
#![feature(proc_macro_hygiene)]
#![no_std]

#[path = "../src/chunk_place.rs"]
pub mod chunk_place;
extern crate alloc;
#[path = "../src/fold_tree.rs"]
pub mod fold_tree;
#[path = "../src/hold_groups.rs"]
pub mod hold_groups;
#[path = "../src/level_cuts.rs"]
pub mod level_cuts;
#[path = "../src/rank_step.rs"]
mod rank_step;
#[path = "../src/fold_address.rs"]
mod fold_address;

#[path = "../src/effect_bits.rs"]
mod effect_bits;
mod delivery;
