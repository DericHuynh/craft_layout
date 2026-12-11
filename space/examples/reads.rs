//! What a link read costs: a walk of every slot's parent, in a space and in
//! a plain `Vec`. `cargo run --release --example reads`
use craft_space::Space;
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let n = 1_000_000u32;
    let space = Space::new();
    let root = space.make();
    let mut plain = vec![u32::MAX; n as usize];
    for i in 1..n { let s = space.make(); let p = (i - 1) / 8; space.attach(s, p.max(root), None); plain[s as usize] = p; }
    for round in 0..3 {
        let t = Instant::now();
        let mut sum = 0u64;
        for _ in 0..20 { for s in 0..n { sum = sum.wrapping_add(black_box(space.link(s)).parent as u64); } }
        let a = t.elapsed().as_secs_f64() * 1e9 / (20.0 * n as f64);
        let t = Instant::now();
        let mut sum2 = 0u64;
        for _ in 0..20 { for s in 0..n { sum2 = sum2.wrapping_add(black_box(plain[s as usize]) as u64); } }
        let b = t.elapsed().as_secs_f64() * 1e9 / (20.0 * n as f64);
        println!("round {round}: space {a:.2} ns a read, vec {b:.2} ns ({sum} {sum2}); {} bytes", space.bytes());
    }
}
