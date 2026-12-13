//! How batch shaping scales with threads: `cargo run --release --example shape_scale`.
fn main() {
    let n: usize = std::env::var("N").ok().and_then(|v| v.parse().ok()).unwrap_or(20_000);
    craft_ui::debug::set_stages(true);
    for threads in [1, 2, 4] {
        craft_scene::set_threads(threads);
        let mut best = f64::MAX;
        let _ = craft_ui::debug::take_stages();
        let _ = craft_ui::debug::__shape_batch_ms(n); let _ = craft_ui::debug::take_stages(); for _ in 0..5 { best = best.min(craft_ui::debug::__shape_batch_ms(n)); }
        let par = craft_ui::debug::take_stages().into_iter().find(|s| s.0 == "shape.par").map_or(0.0, |s| s.1 / 5.0);
        println!("threads {threads}: {best:.1} ms, parallel part {par:.1} ms");
    }
}
