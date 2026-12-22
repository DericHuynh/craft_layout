// Each bit represents one task. Ignore padding in the last block.
fn selected(done: u64, present: u64) -> u64 {
    done & present
}

pub fn count(done: u64, present: u64) -> u64 {
    selected(done, present).count_ones() as u64
}

// The host keeps ownership of text and applies the requested transformation.
pub fn uppercase(_bytes: u64, _rows: u64) -> u64 {
    0
}
