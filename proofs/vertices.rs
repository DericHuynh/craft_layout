//! Verus root for the batch scheduler's vertex numbering
//! (`src/layout_tree/batch/vertices.rs`).
#![feature(proc_macro_hygiene)]
#![allow(unexpected_cfgs)]
extern crate alloc;
use vstd::prelude::*;

verus! {
pub const N_SLOTS: usize = 10;

pub enum BatchLayoutError { Cycle, InvalidGraph, Capacity, CheckMismatch }
}

#[path = "../src/layout_tree/batch/vertices.rs"]
pub mod vertices;

fn main() {}
