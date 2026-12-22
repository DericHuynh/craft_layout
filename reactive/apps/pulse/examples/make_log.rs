//! A made-up log: three services for ten minutes, with an outage of
//! `checkout` and a slow spell of `search`.
//!
//! `cargo run --release --example make_log -- 200 > log.txt` (requests a second)

use std::io::Write;

fn main() {
    let rate: u64 = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(50);
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let mut x = 88_172_645_463_325_252u64;
    let mut random = move |n: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x % n
    };
    for i in 0..600 * rate {
        let at = i as f64 / rate as f64;
        let (service, route) = [("web", "/"), ("web", "/product/"), ("checkout", "/cart/"), ("checkout", "/pay"), ("search", "/find")][random(5) as usize];
        let route = if route.ends_with('/') && route.len() > 1 { format!("{route}{}", random(100_000)) } else { route.to_string() };
        let outage = service == "checkout" && (200.0..260.0).contains(&at);
        let status = if random(1000) < if outage { 300 } else { 5 } { 503 } else { 200 };
        let slow = if service == "search" && (400.0..450.0).contains(&at) { 40 } else { 1 };
        let ms = (5 + random(60)) * slow;
        // The reader of a pipe may go away.
        if writeln!(out, "ts={:.3} svc={service} route={route} status={status} ms={ms}", 1_766_361_600.0 + at).is_err() {
            return;
        }
    }
}
