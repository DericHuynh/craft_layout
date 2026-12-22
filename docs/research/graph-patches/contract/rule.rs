//! Experimental ABI for one chunk of the Tasks rule. Bit i in present
//! means row i exists, and the corresponding bit in done marks completion.
//! A partial final chunk has zeros for all missing rows.

// SAFETY: this standalone test library owns the single export of this name.
#[unsafe(no_mangle)]
pub extern "C" fn craft_tasks_count_v1(done: u64, present: u64) -> u32 {
    (done & present).count_ones()
}
