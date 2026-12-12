//! What an element costs: live heap bytes per element, measured by a
//! counting allocator over two tree sizes (fixed costs cancel).
use craft_ui::prelude::*;
use craft_ui::rx::components::{Checkbox, Switch};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Row(u32);
impl Names<kind::Id> for Row {}
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};

struct Counting;
static LIVE: AtomicIsize = AtomicIsize::new(0);
static COUNT: AtomicIsize = AtomicIsize::new(0);
/// Live allocations by size class (powers of two up to 4 KiB), while tracking.
static SMALL: [AtomicIsize; 13] = [const { AtomicIsize::new(0) }; 13];
static EXACT: [AtomicIsize; 4096] = [const { AtomicIsize::new(0) }; 4096];

fn class(size: usize) -> Option<usize> {
    (size < 4096).then(|| (usize::BITS - size.max(1).leading_zeros()) as usize)
}

// Large live allocations (pointer, size), for attributing the bytes.
const SLOTS: usize = 4096;
static BIG: [AtomicUsize; SLOTS * 2] = [const { AtomicUsize::new(0) }; SLOTS * 2];
static TRACK: AtomicUsize = AtomicUsize::new(0);
const BIG_FROM: usize = if option_env!("MEMORY_SMALL").is_some() { 1 } else { 8192 };

thread_local! {
    static INSIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
static SITES: std::sync::Mutex<Vec<(usize, usize, String)>> = std::sync::Mutex::new(Vec::new());

/// The first frames of the caller inside the two crates.
fn site() -> String {
    let trace = std::backtrace::Backtrace::force_capture().to_string();
    let mut frames = Vec::new();
    for line in trace.lines() {
        let line = line.trim();
        if let Some(name) = line.split_once(": ").map(|(_, name)| name) {
            if std::env::var_os("MEMORY_RAW").is_some() && !name.starts_with("memory::") && !name.contains("backtrace") && !name.contains("GlobalAlloc") && !name.starts_with("__rust") && !name.starts_with("std::") && !name.contains("Counting") {
                frames.push(name.split("::h").next().unwrap_or(name).chars().take(110).collect());
                if frames.len() == 7 { break; }
                continue;
            }
            if std::env::var_os("MEMORY_TYPES").is_some() && (name.contains("RawVec<") || name.contains("hashbrown") ) && name.contains("craft_") && frames.is_empty() {
                frames.push(name.split("::h").next().unwrap_or(name).chars().take(150).collect());
                continue;
            }
            if (name.starts_with("craft_layout::") || name.starts_with("craft_ui::") || name.starts_with("craft_scene::") || name.starts_with("craft_planes::") || name.starts_with("craft_flat::")) && !name.contains("alloc") {
                frames.push(name.split("::h").next().unwrap_or(name).to_string());
                if frames.len() == 4 {
                    break;
                }
            }
        }
    }
    frames.join(" < ")
}

fn note(ptr: *mut u8, size: usize) {
    if TRACK.load(Ordering::Relaxed) == 0 || size < BIG_FROM {
        return;
    }
    if TRACK.load(Ordering::Relaxed) == 2 && !INSIDE.with(|inside| inside.replace(true)) {
        let where_ = site();
        if let Ok(mut sites) = SITES.lock() {
            sites.retain(|(p, _, _)| *p != ptr as usize);
            sites.push((ptr as usize, size, where_));
        }
        INSIDE.with(|inside| inside.set(false));
    }
    for i in 0..SLOTS {
        if BIG[i * 2].compare_exchange(0, ptr as usize, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
            BIG[i * 2 + 1].store(size, Ordering::Relaxed);
            return;
        }
    }
}

fn forget(ptr: *mut u8) {
    if TRACK.load(Ordering::Relaxed) == 2 && !INSIDE.with(|inside| inside.get()) {
        INSIDE.with(|inside| inside.set(true));
        if let Ok(mut sites) = SITES.lock() {
            sites.retain(|(p, _, _)| *p != ptr as usize);
        }
        INSIDE.with(|inside| inside.set(false));
    }
    for i in 0..SLOTS {
        if BIG[i * 2].load(Ordering::Relaxed) == ptr as usize {
            BIG[i * 2].store(0, Ordering::Relaxed);
            return;
        }
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.fetch_add(layout.size() as isize, Ordering::Relaxed);
        COUNT.fetch_add(1, Ordering::Relaxed);
        if TRACK.load(Ordering::Relaxed) != 0 && let Some(c) = class(layout.size()) {
            SMALL[c].fetch_add(1, Ordering::Relaxed);
            EXACT[layout.size()].fetch_add(1, Ordering::Relaxed);
        }
        let ptr = unsafe { System.alloc(layout) };
        note(ptr, layout.size());
        ptr
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        COUNT.fetch_sub(1, Ordering::Relaxed);
        if TRACK.load(Ordering::Relaxed) != 0 && let Some(c) = class(layout.size()) {
            SMALL[c].fetch_sub(1, Ordering::Relaxed);
            EXACT[layout.size()].fetch_sub(1, Ordering::Relaxed);
        }
        if layout.size() >= BIG_FROM {
            forget(ptr);
        }
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        LIVE.fetch_add(size as isize - layout.size() as isize, Ordering::Relaxed);
        if layout.size() >= BIG_FROM {
            forget(ptr);
        }
        let new = unsafe { System.realloc(ptr, layout, size) };
        note(new, size);
        new
    }
}

/// The large live allocations, as bytes per node of a tree of `n` nodes.
fn big_report(_n: usize) {
    let mut sizes: Vec<usize> = (0..SLOTS).filter(|&i| BIG[i * 2].load(Ordering::Relaxed) != 0).map(|i| BIG[i * 2 + 1].load(Ordering::Relaxed)).collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    let line: Vec<String> = sizes.iter().take(40).map(|&size| format!("{}", size)).collect();
    println!("  large allocations, bytes per node: {}", line.join(" "));
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn live() -> isize {
    LIVE.load(Ordering::Relaxed)
}

/// The larger of the two counts an element's bytes are measured between
/// (the smaller is half): the bytes grow linearly, so their difference over
/// the difference in count is an element's.
const LARGE: usize = 2000;

/// Live bytes after mounting, laying out and painting `n` elements built
/// by `item`, each a child of one column.
fn mounted(n: usize, item: for<'x> fn(&mut Ui<'x>, usize) -> View<'x>) -> isize {
    let before = live();
    let blocks = COUNT.load(Ordering::Relaxed);
    TRACK.store(usize::from(n == LARGE), Ordering::Relaxed);
    let mut app = Harness::measured(800.0, 600.0, move |cx| {
        let mut column = column();
        for i in 0..n {
            column = column.child(item(cx, i));
        }
        column.into()
    });
    let _ = app.frame();
    TRACK.store(0, Ordering::Relaxed);
    if n == LARGE {
        big_report(n);
        println!("  live allocations per element: {:.2}", (COUNT.load(Ordering::Relaxed) - blocks) as f64 / n as f64);
        let classes: Vec<String> = (0..13).filter_map(|c| {
            let live = SMALL[c].swap(0, Ordering::Relaxed);
            (live.abs() as usize >= n / 4).then(|| format!("<{}B: {:.2}", 1usize << c, live as f64 / n as f64))
        }).collect();
        println!("  small live allocations per element by size: {}", classes.join(", "));
        let exact: Vec<String> = (0..4096).filter_map(|size| {
            let live = EXACT[size].swap(0, Ordering::Relaxed);
            (live.abs() as usize >= n / 4).then(|| format!("{size}B: {:.2}", live as f64 / n as f64))
        }).collect();
        println!("  exact sizes: {}", exact.join(", "));
    }
    let after = live();
    drop(app);
    after - before
}

fn per_element(name: &str, item: for<'x> fn(&mut Ui<'x>, usize) -> View<'x>) -> f64 {
    // `MEMORY_ONLY=<part of a name>`: that kind alone (for a heap profiler).
    if std::env::var("MEMORY_ONLY").is_ok_and(|only| !name.contains(&only)) { return 0.0; }
    let (small, large) = (LARGE / 2, LARGE);
    // Warm caches (fonts, shaping) so they count as fixed.
    let _ = mounted(10, item);
    let count = COUNT.load(Ordering::Relaxed);
    let a = mounted(small, item);
    let _ = count;
    let b = mounted(large, item);
    let per = (b - a) as f64 / (large - small) as f64;
    println!("{name}: {per:.1} bytes per element");
    per
}

fn per_layout_node() -> f64 {
    let count = |n: usize| {
        let before = live();
        let mut tree: craft_layout::LayoutTree = craft_layout::LayoutTree::new();
        let root = tree.root();
        for _ in 0..n {
            tree.add_node(&root, craft_layout::LayoutParams::DEFAULT).unwrap();
        }
        let built = live();
        TRACK.store(usize::from(n == 4000), Ordering::Relaxed);
        let stats = tree.solve_layout(craft_layout::Xy::new(craft_layout::Lu::px(800), craft_layout::Lu::px(600))).unwrap();
        TRACK.store(0, Ordering::Relaxed);
        println!("  n={n}: scheduled slots per node {:.2}, edges per node {:.2}", stats.slots as f64 / n as f64, stats.edges as f64 / n as f64);
        if n == 4000 {
            big_report(n);
        }
        let after = live();
        println!("  n={n}: tree {} solve {}", built - before, after - built);
        drop(tree);
        after - before
    };
    let per = (count(4000) - count(2000)) as f64 / 2000.0;
    println!("craft_layout node: {per:.1} bytes per node");
    per
}

/// Where the large live allocations of `n` empty divs come from.
#[test]
fn attribution() {
    let n = 4000;
    TRACK.store(2, Ordering::Relaxed);
    // `MEMORY_ROW=inbox`: of inbox rows, not empty divs.
    let inbox = std::env::var("MEMORY_ROW").is_ok_and(|r| r == "inbox");
    let n = if inbox { n / 4 } else { n };
    let mut app = Harness::measured(800.0, 600.0, move |cx| {
        let mut list = column();
        for i in 0..n {
            list = list.child(if inbox { inbox_row(cx, i) } else { column().into() });
        }
        list.into()
    });
    let _ = app.frame();
    TRACK.store(0, Ordering::Relaxed);
    // By site: bytes per element (per row), and how many blocks.
    let sites = SITES.lock().unwrap().clone();
    let mut by: std::collections::BTreeMap<String, (usize, usize)> = Default::default();
    for (_, size, site) in &sites { let e = by.entry(site.clone()).or_default(); e.0 += size; e.1 += 1; }
    let mut by: Vec<_> = by.into_iter().collect();
    by.sort_by(|a, b| b.1.0.cmp(&a.1.0));
    for (site, (size, count)) in by.iter().take(25) {
        println!("{:9.1} x{count:<3} {site}", *size as f64 / n as f64);
    }
    drop(app);
}


/// An inbox row as `bench_compare` builds it: ~25 elements, a dozen
/// bindings.
fn inbox_row<'x>(cx: &mut Ui<'x>, i: usize) -> View<'x> {
        let unread = cx.input(i % 3 == 0);
        let tags = cx.input(i as u32 % 8);
        let starred = cx.input(i % 5 == 0);
        let tag = move |b: u32| row().px(px(6.0)).rounded_sm().bg(rgb(0xeef2ff))
            .style_with(move |cx, s| if cx[tags] & (1 << b) != 0 { s } else { s.hidden() })
            .child(label(Text::data("tag")).text_xs());
        let button = |w: &'static str| row().px_2().rounded_md().border_1().child(label(Text::data(w)).text_xs());
        row().p_3().gap_3().border_1()
            .style_with(move |cx, s| s.bg(if cx[starred] { rgb(0xeff6ff) } else { rgb(0xffffff) }))
            .child(column().size_10().rounded_full().bg(rgb(0x4f46e5)).items_center().justify_center()
                .child(text(move |_| Text::data(format!("S{}", i % 26))).text_sm().font_bold()))
            .child(column().min_w_0().gap_1()
                .child(row().items_center().gap_2()
                    .child(column().size_2().rounded_full().bg(rgb(0x2563eb)).style_with(move |cx, s| if cx[unread] { s } else { s.hidden() }))
                    .child(text(move |_| Text::data(format!("Sender {i}"))).text_sm().style_with(move |cx, s| if cx[unread] { s.font_bold() } else { s.font_normal() }))
                    .child(column())
                    .child(text(move |_| Text::data(format!("{}:00", i % 24))).text_xs()))
                .child(text(move |_| Text::data(format!("Subject {i}"))).text_sm())
                .child(text(move |_| Text::data(format!("Preview of message {i}"))).text_sm())
                .child(row().gap_1p5().child(tag(0)).child(tag(1)).child(tag(2)))
                .child(row().gap_2().child(button("Reply")).child(button("Archive")).child(button("Star"))))
            .into()
    }

/// A message of an inbox list ([`list_costs`]).
#[derive(Clone, PartialEq)]
struct Msg { sender: String, subject: String, preview: String, time: String, unread: bool, starred: bool, tags: u32 }

/// Bytes per row of `n` inbox rows over a keyed collection, each built on
/// its own (`row`) or one template they share (`template`).
/// How a list's rows are mounted (`mounted_list`).
#[derive(Clone, Copy, PartialEq)]
enum Rows { Each, Template, Windowed, None }

fn mounted_list(n: usize, rows: Rows) -> isize {
    let before = live();
    TRACK.store(if std::env::var_os("MEMORY_SITES").is_some() { 2 } else { usize::from(n == 4000) }, Ordering::Relaxed);
    let mut app = Harness::measured(800.0, 600.0, move |cx| {
        let msgs = cx.keyed::<u32, Msg>();
        for i in 0..n as u32 {
            cx.insert(msgs, i, Msg { sender: format!("Sender {i}"), subject: format!("Subject {i}"), preview: format!("Preview of message {i}"), time: format!("{}:00", i % 24), unread: i % 3 == 0, starred: i % 5 == 0, tags: i % 8 });
        }
        let shown = cx.filter(msgs, |_, _| true);
        macro_rules! message_row { ($item:ident) => {{
            let tag = move |b: u32| row().px(px(6.0)).rounded_sm().bg(rgb(0xeef2ff))
                .style_with(move |cx, s| if cx[$item].tags & (1 << b) != 0 { s } else { s.hidden() })
                .child(label(Text::data("tag")).text_xs());
            let button = |w: &'static str| row().px_2().rounded_md().border_1().child(label(Text::data(w)).text_xs());
            row().p_3().gap_3().border_1()
                .style_with(move |cx, s| s.bg(if cx[$item].starred { rgb(0xeff6ff) } else { rgb(0xffffff) }))
                .child(column().size_10().rounded_full().bg(rgb(0x4f46e5)).items_center().justify_center()
                    .child(text(move |cx| Text::data(format!("S{}", cx[$item].tags))).text_sm().font_bold()))
                .child(column().min_w_0().gap_1()
                    .child(row().items_center().gap_2()
                        .child(column().size_2().rounded_full().bg(rgb(0x2563eb)).style_with(move |cx, s| if cx[$item].unread { s } else { s.hidden() }))
                        .child(text(move |cx| Text::data(cx[$item].sender.clone())).text_sm().style_with(move |cx, s| if cx[$item].unread { s.font_bold() } else { s.font_normal() }))
                        .child(column())
                        .child(text(move |cx| Text::data(cx[$item].time.clone())).text_xs()))
                    .child(text(move |cx| Text::data(cx[$item].subject.clone())).text_sm())
                    .child(text(move |cx| Text::data(cx[$item].preview.clone())).text_sm())
                    .child(row().gap_1p5().child(tag(0)).child(tag(1)).child(tag(2)))
                    .child(row().gap_2().child(button("Reply")).child(button("Archive")).child(button("Star"))))
                .into()
        }}; }
        let list = match rows {
            Rows::Template => for_each_in(shown).template(move |Template { item, .. }| message_row!(item)),
            Rows::Each => for_each_in(shown).row(move |EntryRow { item, .. }| message_row!(item)),
            Rows::Windowed => for_each_in(shown).virtualized(120.0).template(cx, move |Template { item, .. }| message_row!(item)).h(px(600.0)).into(),
            // The data alone: the collection and its selection, read once.
            Rows::None => { let count = cx.derive(move |cx| shown.len(cx)); text(move |cx| Text::data(format!("{}", cx[count]))).into() }
        };
        column().child(list).into()
    });
    let _ = app.frame();
    TRACK.store(0, Ordering::Relaxed);
    if std::env::var_os("MEMORY_SITES").is_some() {
        let sites = SITES.lock().unwrap().clone();
        let mut by: std::collections::BTreeMap<String, (usize, usize)> = Default::default();
        for (_, size, site) in &sites { let e = by.entry(site.clone()).or_default(); e.0 += size; e.1 += 1; }
        let mut by: Vec<_> = by.into_iter().collect();
        by.sort_by(|a, b| b.1.0.cmp(&a.1.0));
        for (site, (size, count)) in by.iter().take(std::env::var("MEMORY_TOP").ok().and_then(|n| n.parse().ok()).unwrap_or(45)) { println!("{:9.1} x{:<6.1} {site}", *size as f64 / n as f64, *count as f64 / n as f64); }
    }
    // `MEMORY_PEAK=1`: a large block now, so a heap profiler's peak is
    // here, the rows mounted (its bytes at the peak are what they hold,
    // and the block).
    if std::env::var_os("MEMORY_PEAK").is_some() { std::hint::black_box(vec![1u8; 256 << 20]); }
    let after = live();
    drop(app);
    after - before
}

/// Inbox rows of a list: each its own rules, or its template's.
#[test]
fn list_costs() {
    for (rows, name) in [(Rows::Each, "inbox list row (row)"), (Rows::Template, "inbox list row (template)"), (Rows::Windowed, "inbox list row (windowed template, 600 px shown)"), (Rows::None, "inbox data alone (collection and selection, no rows)")] {
        if std::env::var("MEMORY_ONLY").is_ok_and(|only| !name.contains(&only)) { continue; }
        // `MEMORY_LIST_N=<n>`: n rows alone (for a heap profiler).
        if let Some(n) = std::env::var("MEMORY_LIST_N").ok().and_then(|n| n.parse().ok()) { let _ = mounted_list(n, rows); continue; }
        let _ = mounted_list(10, rows);
        if std::env::var_os("MEMORY_LIST_SIZES").is_some() && matches!(rows, Rows::Windowed | Rows::None) {
            let base = mounted_list(10, rows);
            for n in [1000usize, 3000, 6000, 10000, 20000] { println!("  {name} n={n}: {:.1} bytes per row over 10 rows", (mounted_list(n, rows) - base) as f64 / (n - 10) as f64); }
        }
        let pair = |v: &str, d: usize| std::env::var(v).ok().and_then(|n| n.parse().ok()).unwrap_or(d);
        let (na, nb) = (pair("MEMORY_LIST_A", 500), pair("MEMORY_LIST_B", 1000));
        let (a, b) = if rows == Rows::Each || rows == Rows::Template { (mounted_list(na, rows), mounted_list(nb, rows)) } else { (mounted_list(5000, rows), mounted_list(5500, rows)) };
        println!("{name}: {:.1} bytes per row", (b - a) as f64 / if rows == Rows::Each || rows == Rows::Template { (nb - na) as f64 } else { 500.0 });
    }
}

#[test]
fn element_costs() {
    if std::env::var_os("MEMORY_ONLY").is_none() { per_layout_node(); }
    per_element("empty div", |_, _| column().into());
    per_element("styled div", |_, _| column().w(px(40.0)).h(px(20.0)).bg(rgb(0x336699)).into());
    per_element("text", |_, i| label(Text::data(&format!("row {i}"))).into());
    per_element("div with id", |_, i| column().id(Row(i as u32)).into());
    // Reactive rows: what their bindings cost (`reactive/FAMILIES.md` §7,
    // step 1b's measure).
    per_element("bound text", |cx, i| { let n = cx.input(i as u32); text(move |cx| Text::data(format!("{}", cx[n]))).into() });
    // An inbox row (`bench_compare`'s): ~25 elements, a dozen bindings.
    per_element("inbox row", inbox_row);
    per_element("settings row (label, checkbox, switch)", |cx, i| {
        let (on, wifi) = (cx.input(i % 2 == 0), cx.input(false));
        row().child(label(Text::data(&format!("setting {i}")))).child(Checkbox::new(on).label(Text::untranslated("on"))).child(Switch::new(wifi).label(Text::untranslated("wifi"))).into()
    });
}

#[test]
fn template_sites() {
    if std::env::var_os("MEMORY_SITES").is_none() { return; }
    let n = std::env::var("MEMORY_SITES_N").ok().and_then(|n| n.parse().ok()).unwrap_or(2000);
    let _ = mounted_list(n, Rows::Template);
}
