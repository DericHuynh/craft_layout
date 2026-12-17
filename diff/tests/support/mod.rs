//! Shared by the tests: a small deterministic random source and texts.
#![allow(dead_code)]

pub mod lazygit;
pub mod corpus;

pub struct Rng(pub u64);
impl Rng {
    pub fn new(seed: u64) -> Self { Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1) }
    pub fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    pub fn below(&mut self, n: u64) -> u64 { self.next() % n.max(1) }
    pub fn chance(&mut self, percent: u64) -> bool { self.below(100) < percent }
}

/// How many seeds to run (`SEEDS=` overrides).
pub fn seeds(normal: u64) -> u64 { std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(normal) }

/// A random line: often a shared one (blank, braces, a few repeated
/// statements), else one of `unique` numbered lines (most occur once).
pub fn line(rng: &mut Rng, unique: u64) -> Vec<u8> {
    match rng.below(10) {
        0 => b"\n".to_vec(),
        1 => b"}\n".to_vec(),
        2 => format!("    return x{};\n", rng.below(3)).into_bytes(),
        _ => format!("let value_{} = compute({});\n", rng.below(unique), rng.below(4)).into_bytes(),
    }
}

pub fn text(rng: &mut Rng, lines: usize, unique: u64) -> Vec<Vec<u8>> { (0..lines).map(|_| line(rng, unique)).collect() }

pub fn join(lines: &[Vec<u8>]) -> Vec<u8> { lines.concat() }
