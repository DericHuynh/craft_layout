//! The performance gate's workload (`tools/bench_gate.sh`, ROADMAP §2): the
//! benchmark inbox (`tests/support/inbox.rs`) with every row mounted, and
//! each measured operation in a function of its own, so callgrind counts
//! the instructions of each one alone (`--toggle-collect=*gate_*`).
//!
//! Instruction counts, unlike times, repeat from run to run on one build,
//! so the gate can fail on a 5% regression without flaking. One thread
//! (`CRAFT_THREADS=1`), so the counts do not depend on the pool.
//!
//! `cargo run --release --example bench_gate [rows]` runs it plainly.

#[path = "../tests/support/inbox.rs"]
#[allow(dead_code)]
mod inbox;

use craft_ui::rx::{Shared, run_action};
use craft_ui::web::WebApp;
use inbox::{Act, Msg, SENTENCES, inbox, msg};

struct Bench {
    app: Option<WebApp>,
    store: Shared<u32, Msg>,
    keys: Vec<u32>,
    now: f64,
    top: u32,
    rows: usize,
}

impl Bench {
    fn frame(&mut self) {
        self.now += 16.0;
        let _ = self.app.as_mut().expect("mounted").frame(self.now);
    }
}

macro_rules! gate {
    ($($name:ident => |$b:ident| $body:block)*) => {
        $(
            #[inline(never)]
            fn $name($b: &mut Bench) { $body }
        )*
        const GATES: &[(&str, fn(&mut Bench))] = &[$((stringify!($name), $name)),*];
    };
}

gate! {
    gate_mount => |b| {
        let s = b.store.clone();
        b.app = Some(WebApp::measured(1280.0, 800.0, move |cx| inbox(cx, &s)));
        b.frame();
    }
    gate_edit_text => |b| {
        let key = b.keys[2];
        b.store.update(&key, |m| m.preview = format!("{} (edited)", SENTENCES[1]));
        b.frame();
    }
    gate_select => |b| {
        run_action(Act::Next);
        b.frame();
    }
    gate_mark_10pct => |b| {
        let marks = b.rows / 10;
        for k in 0..marks {
            let key = b.keys[k * (b.keys.len() / marks)];
            b.store.update(&key, |m| m.unread = !m.unread);
        }
        b.frame();
    }
    gate_insert_top => |b| {
        b.store.insert(b.top, msg(7));
        b.keys.insert(0, b.top);
        b.top -= 1;
        b.frame();
    }
    gate_remove => |b| {
        let mid = b.keys.len() / 2;
        b.store.remove(&b.keys[mid]);
        b.keys.remove(mid);
        b.frame();
    }
    gate_filter => |b| {
        run_action(Act::ToggleUnread);
        b.frame();
        run_action(Act::ToggleUnread);
        b.frame();
    }
    gate_unmount => |b| {
        b.app = None;
    }
}

fn main() {
    let rows = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(1000);
    let store: Shared<u32, Msg> = Shared::new();
    let keys: Vec<u32> = (0..rows as u32).map(|i| 1_000_000 + i).collect();
    for (i, &k) in keys.iter().enumerate() { store.insert(k, msg(i)); }
    let mut bench = Bench { app: None, store, keys, now: 0.0, top: 999_999, rows };
    for (name, gate) in GATES {
        let start = std::time::Instant::now();
        gate(&mut bench);
        // Settle what the operation left (a second frame), outside its count.
        if bench.app.is_some() { bench.frame(); }
        println!("{name} {:.3} ms", start.elapsed().as_secs_f64() * 1e3);
    }
}
