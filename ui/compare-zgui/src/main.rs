//! The inbox app of craft_ui's `tests/bench_compare.rs`, ported to zgui and
//! timed the same way: mount, edit one message's preview, move the selection,
//! mark 10% read, insert at the top, remove one, filter to unread and back,
//! resize, unmount. Medians in ms, one line per list size, in the format
//! craft_ui's bench prints.
//!
//! The port is idiomatic zgui for a big list, as its own `mem-probe` builds
//! one: the records in a `KeyedFields` table read through lenses, the order a
//! signal of keys, the rows a keyed `for`, the selection a `Selector`, the
//! look a style sheet. Each op is the write and then `settle` (frames until
//! the window rests), the same span as craft_ui's write and `frame`.
//!
//! The window draws through a renderer that keeps nothing (`NullRenderer`, as
//! `mem-probe --no-gpu` has it): no GPU, as craft_ui's side has none. Text is
//! Inter, registered over the shipped fonts, as craft_ui shapes Inter.
//!
//! A counting global allocator reports the heap each list holds:
//! `MEM n=… live_mount=… peak_mount=… live_after_ops=… live_after_unmount=…`.
//! `EXTRA` times input with no model write (a turn with nothing to do, a
//! wheel step over the list with the frames it asks for after, the pointer
//! moving between rows) and `COLD` the process's first window.
//!
//! Environment: `BC_N` (one size), `BC_ROUNDS`, `BC_REPS`, `BC_MARK`,
//! `BC_ROWS=virtual` (a `KeyedVirtualList` instead of a keyed `for`),
//! `BC_VERIFY` (frames, nodes, heap growth and, with the `counters` feature,
//! zgui's work counters per op), `ZGUI_THREADS` (style and layout pool
//! width; 0, single-threaded, by default).
//!
//! `cargo run --release` (in `ui/compare-zgui`); zgui needs libxkbcommon and
//! libwayland headers to build.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use zgui::geom::{DevicePx, Size};
use zgui::platform::{Surface, SurfaceEvent};
use zgui::prelude::*;
use zgui::reactive::{KeyedFields, Lens, Selector};
use zgui::render::{RenderTarget, Renderer};
use zgui::runtime::{AppError, Runtime};
use zgui::view::{Anchor, BuildCx};
use zgui_platform_headless::Harness;
use zgui_ui::{KeyedVirtualList, KeyedVirtualListProps};

// --- the heap, counted -------------------------------------------------------

struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            let now = LIVE.fetch_add(layout.size(), Relaxed) + layout.size();
            PEAK.fetch_max(now, Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) };
        LIVE.fetch_sub(layout.size(), Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, layout, new) };
        if !q.is_null() {
            if new >= layout.size() {
                let now = LIVE.fetch_add(new - layout.size(), Relaxed) + new - layout.size();
                PEAK.fetch_max(now, Relaxed);
            } else {
                LIVE.fetch_sub(layout.size() - new, Relaxed);
            }
        }
        q
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

fn rss_kib() -> usize {
    std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|s| s.split_whitespace().nth(1).and_then(|v| v.parse::<usize>().ok()))
        .map_or(0, |pages| pages * 4)
}

// --- the data, as craft_ui's bench makes it ---------------------------------

#[derive(Clone, PartialEq, Debug)]
struct Msg {
    sender: &'static str,
    subject: String,
    preview: String,
    time: String,
    tags: u8,
    unread: bool,
    starred: bool,
}

const SENDERS: [&str; 12] = ["Ada Lovelace", "Alan Turing", "Grace Hopper", "Edsger Dijkstra", "Barbara Liskov", "Donald Knuth", "Margaret Hamilton", "Ken Thompson", "Radia Perlman", "John McCarthy", "Frances Allen", "Leslie Lamport"];
const SUBJECTS: [&str; 8] = ["Quarterly planning notes", "Re: build failures on main", "Design review for the new editor", "Lunch on Thursday?", "Invoice for October", "Your pull request was merged", "Notes from the offsite", "Benchmark results"];
const SENTENCES: [&str; 6] = [
    "Thanks for sending this over, I had a look this morning.",
    "The numbers look better than last quarter but the tail latency is still high.",
    "Can we move the meeting to after lunch so the team in Berlin can join?",
    "I've attached the revised draft with comments inline.",
    "Let me know if anything is unclear and I'll walk you through it.",
    "We should decide by Friday so the release isn't blocked.",
];
const TAGS: [&str; 3] = ["work", "urgent", "follow up"];
const NAV: [&str; 12] = ["Inbox", "Starred", "Snoozed", "Sent", "Drafts", "Archive", "Spam", "Trash", "Work", "Personal", "Travel", "Receipts"];
const CHIPS: [&str; 5] = ["All", "Unread", "Starred", "Attachments", "From people"];

fn msg(i: usize) -> Msg {
    let n = 1 + i % 4;
    Msg {
        sender: SENDERS[i % SENDERS.len()],
        subject: format!("{} #{i}", SUBJECTS[i % SUBJECTS.len()]),
        preview: (0..n).map(|k| SENTENCES[(i + k) % SENTENCES.len()]).collect::<Vec<_>>().join(" "),
        time: format!("{}:{:02}", 8 + i % 10, (i * 7) % 60),
        tags: (i % 7) as u8 & 7,
        unread: i % 3 == 0,
        starred: i % 5 == 0,
    }
}

const SENDER: Lens<Msg, &'static str> = Lens::new(0, |m| &m.sender, |m| &mut m.sender);
const SUBJECT: Lens<Msg, String> = Lens::new(1, |m| &m.subject, |m| &mut m.subject);
const PREVIEW: Lens<Msg, String> = Lens::new(2, |m| &m.preview, |m| &mut m.preview);
const TIME: Lens<Msg, String> = Lens::new(3, |m| &m.time, |m| &mut m.time);
const TAGBITS: Lens<Msg, u8> = Lens::new(4, |m| &m.tags, |m| &mut m.tags);
const UNREAD: Lens<Msg, bool> = Lens::new(5, |m| &m.unread, |m| &mut m.unread);
const STARRED: Lens<Msg, bool> = Lens::new(6, |m| &m.starred, |m| &mut m.starred);

/// What the bench writes and the view reads.
#[derive(Clone, Copy)]
struct Ctx {
    msgs: KeyedFields<u32, Msg>,
    order: RwSignal<Vec<u32>>,
    unread_only: RwSignal<bool>,
    selected: RwSignal<Option<u32>>,
}

/// The keys the list shows: all, or the unread ones.
fn shown(ctx: Ctx) -> Vec<u32> {
    let only = ctx.unread_only.get();
    ctx.order.with(|keys| {
        if !only {
            return keys.clone();
        }
        keys.iter().copied().filter(|k| ctx.msgs.get(k, UNREAD).unwrap_or(false)).collect()
    })
}

// --- the look: craft_ui's tailwind classes, in CSS --------------------------

const SHEET: &str = zgui::css!(
    ":root { font-family: Inter; font-size: 16px; line-height: 24px; color: #000000; background-color: #ffffff }
     .app { width: 100%; height: 100% }
     .bordered { border: 1px solid #e5e7eb }
     .top { height: 48px; padding: 0 16px; gap: 12px; align-items: center; flex-shrink: 0 }
     .title { font-size: 18px; line-height: 28px; font-weight: 700 }
     .search { flex: 1; height: 32px; padding: 0 12px; align-items: center; border-radius: 8px; background-color: #f3f4f6 }
     .muted { color: #6b7280 }
     .square { width: 32px; height: 32px; border-radius: 8px; background-color: #f3f4f6; align-items: center; justify-content: center }
     .body { flex: 1; min-height: 0 }
     .nav { width: 220px; padding: 12px; gap: 4px; flex-shrink: 0 }
     .nav-item { height: 32px; padding: 0 8px; align-items: center; border-radius: 6px; background-color: #ffffff }
     .nav-item.first { background-color: #e0e7ff }
     .grow { flex: 1 }
     .sm { font-size: 14px; line-height: 20px }
     .xs { font-size: 12px; line-height: 16px }
     .badge { padding: 0 6px; border-radius: 9999px; background-color: #f3f4f6 }
     .main { flex: 1; min-width: 0; min-height: 0 }
     .chips { height: 40px; padding: 0 16px; gap: 8px; align-items: center; flex-shrink: 0 }
     .chip { height: 28px; padding: 0 10px; align-items: center; border-radius: 9999px; border: 1px solid #e5e7eb; background-color: #ffffff }
     .chip.on { background-color: #e0e7ff }
     .stats { padding: 0 16px; gap: 12px; flex-shrink: 0 }
     .stat { flex: 1; padding: 12px; border-radius: 8px; border: 1px solid #e5e7eb }
     .big { font-size: 24px; line-height: 32px; font-weight: 700 }
     .green { color: #16a34a }
     .list { flex: 1; min-height: 0; overflow-y: scroll }
     .msg { padding: 12px; gap: 12px; border: 1px solid #e5e7eb; background-color: #ffffff; flex-shrink: 0 }
     .msg.sel { background-color: #eff6ff }
     .avatar { width: 40px; height: 40px; border-radius: 9999px; align-items: center; justify-content: center; flex-shrink: 0 }
     .initials { font-size: 14px; line-height: 20px; font-weight: 700; color: #ffffff }
     .lines { flex: 1; min-width: 0; gap: 4px }
     .head { align-items: center; gap: 8px }
     .dot { width: 8px; height: 8px; border-radius: 9999px; background-color: #2563eb }
     .hidden { display: none }
     .bold { font-weight: 700 }
     .semibold { font-weight: 600 }
     .tags { gap: 6px }
     .tag { padding: 0 6px; border-radius: 4px; background-color: #eef2ff }
     .buttons { gap: 8px }
     .button { height: 24px; padding: 0 8px; align-items: center; border-radius: 6px; border: 1px solid #e5e7eb }
     .button-text { font-size: 12px; line-height: 16px; font-weight: 500 }"
);

fn avatar(key: u32) -> String {
    format!("#{:06x}", 0x4f46e5 + (key % 8) * 0x101010)
}

fn initials(sender: &str) -> String {
    sender.split(' ').filter_map(|w| w.chars().next()).collect()
}

#[component]
fn Button(words: Signal<&'static str>) -> impl IntoView {
    view! {
        row(class = "button") {
            text(class = "button-text") {{move || words.get()}}
        }
    }
}

#[component]
fn Tag(key: u32, bit: u8, msgs: KeyedFields<u32, Msg>) -> impl IntoView {
    view! {
        row(class = "tag", class:hidden = move || msgs.get(&key, TAGBITS).unwrap_or(0) & (1 << bit) == 0) {
            text(class = "xs") {{TAGS[bit as usize]}}
        }
    }
}

#[component]
fn MessageRow(key: u32, msgs: KeyedFields<u32, Msg>, selected: Selector<Option<u32>>) -> impl IntoView {
    let some = Some(key);
    let unread = move || msgs.get(&key, UNREAD).unwrap_or(false);
    let starred = Signal::derive(move || if msgs.get(&key, STARRED).unwrap_or(false) { "Starred" } else { "Star" });
    view! {
        row(class = "msg", class:sel = move || selected.is_selected(&some)) {
            column(class = "avatar", style:background-color = avatar(key)) {
                text(class = "initials") {{move || initials(msgs.get(&key, SENDER).unwrap_or(""))}}
            }
            column(class = "lines") {
                row(class = "head") {
                    column(class = "dot", class:hidden = move || !unread())
                    text(class = "sm", class:bold = unread) {{move || msgs.get(&key, SENDER).unwrap_or("")}}
                    column(class = "grow")
                    text(class = "xs muted") {{move || msgs.get(&key, TIME).unwrap_or_default()}}
                }
                text(class = "sm", class:semibold = unread) {{move || msgs.get(&key, SUBJECT).unwrap_or_default()}}
                text(class = "sm muted") {{move || msgs.get(&key, PREVIEW).unwrap_or_default()}}
                row(class = "tags") {
                    Tag(key = key, bit = 0, msgs = msgs)
                    Tag(key = key, bit = 1, msgs = msgs)
                    Tag(key = key, bit = 2, msgs = msgs)
                }
                row(class = "buttons") {
                    Button(words = Signal::derive(|| "Reply"))
                    Button(words = Signal::derive(|| "Archive"))
                    Button(words = starred)
                }
            }
        }
    }
}

#[component]
fn Stat(name: &'static str, value: Signal<usize>) -> impl IntoView {
    view! {
        column(class = "stat") {
            text(class = "xs muted") {{name}}
            text(class = "big") {{move || value.get().to_string()}}
            text(class = "xs green") {"+4.2%"}
        }
    }
}

#[component]
fn Inbox(ctx: Ctx) -> impl IntoView {
    let msgs = ctx.msgs;
    // A memo per count, read by the badge and the stat. `BC_NO_COUNTS=1`
    // leaves them out (each scans every key, as a zgui count must), to see
    // what the rest of an op costs.
    let counting = std::env::var_os("BC_NO_COUNTS").is_none();
    let count = move |lens: Lens<Msg, bool>| -> Signal<usize> {
        if !counting {
            return Signal::derive(|| 0);
        }
        Memo::new(move |_| ctx.order.with(|keys| keys.iter().filter(|k| msgs.get(k, lens).unwrap_or(false)).count())).into()
    };
    let unread = count(UNREAD);
    let starred = count(STARRED);
    let total = Signal::derive(move || ctx.order.with(Vec::len));
    let selected = Selector::new(move || ctx.selected.get());
    let unread_only = ctx.unread_only;
    view! {
        column(class = "app") {
            row(class = "top bordered") {
                text(class = "title") {"Inbox"}
                row(class = "search") {
                    text(class = "muted") {"Search mail"}
                }
                {["A", "B", "C"].map(|l| view! { column(class = "square") { text() {{l}} } }.into_view()).into_iter().collect::<Vec<_>>()}
            }
            row(class = "body") {
                column(class = "nav bordered") {
                    {NAV.iter().enumerate().map(|(i, n)| view! {
                        row(class = if i == 0 { "nav-item first" } else { "nav-item" }) {
                            column(class = "grow") { text(class = "sm") {{*n}} }
                            row(class = "badge") {
                                text(class = "xs") {{move || if i == 0 { unread.get().to_string() } else { (i * 3).to_string() }}}
                            }
                        }
                    }.into_view()).collect::<Vec<_>>()}
                }
                column(class = "main") {
                    row(class = "chips") {
                        {CHIPS.iter().enumerate().map(|(i, c)| view! {
                            row(class = "chip", class:on = move || (i == 1) == unread_only.get()) {
                                text(class = "sm") {{*c}}
                            }
                        }.into_view()).collect::<Vec<_>>()}
                    }
                    row(class = "stats") {
                        Stat(name = "Messages", value = total)
                        Stat(name = "Unread", value = unread)
                        Stat(name = "Starred", value = starred)
                        Stat(name = "Today", value = Signal::derive(|| 42))
                    }
                    {list(ctx, selected.clone())}
                }
            }
        }
    }
}

/// The message list: every row mounted (`For`), or with `BC_ROWS=virtual`
/// only the rows near the port (`KeyedVirtualList`, rows measured).
fn list(ctx: Ctx, selected: Selector<Option<u32>>) -> impl IntoView {
    let msgs = ctx.msgs;
    if std::env::var("BC_ROWS").as_deref() == Ok("virtual") {
        let items = Signal::derive_local(move || shown(ctx));
        zgui::view::Either::Right(view! {
            KeyedVirtualList(
                items = items,
                key = |key: &u32| *key,
                row = move |key: u32| view! { MessageRow(key = key, msgs = msgs, selected = selected.clone()) },
                estimate = 130.0,
                class = "list"
            )
        }.into_view())
    } else {
        zgui::view::Either::Left(view! {
            scroll(class = "list") {
                column() {
                    for key in move || shown(ctx), key = |key: &u32| *key {
                        MessageRow(key = key, msgs = msgs, selected = selected.clone())
                    }
                }
            }
        }.into_view())
    }
}

// --- the window -------------------------------------------------------------

struct NullSink;

impl zgui::atlas::TextureSink for NullSink {
    fn create_texture(&mut self, _: zgui::atlas::TextureId, _: Size<i32, zgui::geom::Device>, _: zgui::atlas::TextureFormat) -> Result<(), zgui::atlas::SinkError> {
        Ok(())
    }
    fn write_texture(&mut self, _: zgui::atlas::TextureId, _: zgui::geom::Rect<i32, zgui::geom::Device>, _: zgui::atlas::TextureFormat, _: &[u8]) -> Result<(), zgui::atlas::SinkError> {
        Ok(())
    }
    fn destroy_texture(&mut self, _: zgui::atlas::TextureId) {}
}

/// A renderer that accepts each frame and keeps nothing of it.
struct NullRenderer {
    target: Option<RenderTarget>,
    sink: NullSink,
    next: u64,
}

impl Renderer for NullRenderer {
    fn capabilities(&self) -> zgui::render::RenderCapabilities {
        zgui::render::RenderCapabilities::MINIMAL
    }
    fn configure(&mut self, target: RenderTarget) {
        self.target = Some(target);
    }
    fn target(&self) -> Option<RenderTarget> {
        self.target
    }
    fn draw(&mut self, _: &zgui::scene::Scene, _: &zgui::bits::DamageSet) -> zgui::render::FrameOutcome {
        zgui::render::FrameOutcome::Presented(zgui::render::FrameStats::default())
    }
    fn register_external(&mut self, _: zgui::render::ExternalTexture) -> zgui::render::TextureHandle {
        self.next += 1;
        zgui::render::TextureHandle(self.next)
    }
    fn release_external(&mut self, _: zgui::render::TextureHandle) {}
    fn memory(&self) -> zgui::render::MemoryReport {
        zgui::render::MemoryReport::ZERO
    }
    fn texture_sink(&mut self) -> &mut dyn zgui::atlas::TextureSink {
        &mut self.sink
    }
}

const WIDTH: f32 = 1280.0;
const HEIGHT: f32 = 800.0;
static INTER: &[u8] = include_bytes!("../../assets/fonts/Inter.ttf");

fn fonts() -> zgui::app::Fonts {
    thread_local! {
        static FONTS: zgui::app::Fonts = {
            let fonts = zgui::app::Fonts::shipped_only();
            fonts.register(std::sync::Arc::new(INTER), Some("Inter")).expect("Inter loads");
            fonts
        };
    }
    FONTS.with(Clone::clone)
}

fn threads() -> usize {
    std::env::var("ZGUI_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// Opens the inbox over `rows` and settles its first frames.
fn open(rows: &[(u32, Msg)]) -> (Harness<Runtime>, Ctx) {
    let fonts = fonts();
    let (metrics, shaping, raster) = (fonts.clone(), fonts.clone(), fonts);
    let cell: Rc<RefCell<Option<Ctx>>> = Rc::new(RefCell::new(None));
    let for_view = Rc::clone(&cell);
    let runtime = zgui::runtime::App::new()
        .with_title("inbox")
        .with_size(WIDTH, HEIGHT)
        .with_stylesheet(SHEET)
        .with_style_threads(threads())
        .with_layout_threads(threads())
        .with_renderer(Box::new(|_: &Arc<dyn Surface>, target: RenderTarget| -> Result<Box<dyn Renderer>, AppError> {
            Ok(Box::new(NullRenderer { target: Some(target), sink: NullSink, next: 0 }))
        }))
        .with_metrics(Box::new(move || metrics.metrics()))
        .with_text_engine(Box::new(move || Box::new(zgui_layout::Paragraphs::new(shaping.shaper()))))
        .with_glyph_raster(Box::new(move || raster.raster()))
        .into_handler(move |cx: &mut BuildCx<'_>| -> Box<dyn Anchor> {
            let ctx = for_view.borrow().expect("the context is made before the window opens");
            Box::new(view! { Inbox(ctx = ctx) }.into_view().build(cx))
        })
        .expect("zgui runtime");
    let ctx = runtime.scope().with(|| Ctx {
        msgs: KeyedFields::from_values(rows.iter().cloned()),
        order: RwSignal::new(rows.iter().map(|(k, _)| *k).collect()),
        unread_only: RwSignal::new(false),
        selected: RwSignal::new(None),
    });
    *cell.borrow_mut() = Some(ctx);
    let mut harness = Harness::new(runtime);
    harness.deliver_to_first(SurfaceEvent::Resized(Size::new(DevicePx(WIDTH), DevicePx(HEIGHT))));
    harness.settle(256);
    if let Some(error) = harness.app().failure().take() {
        panic!("zgui runtime: {error:?}");
    }
    (harness, ctx)
}

fn wheel(pixels: f32) -> SurfaceEvent {
    use zgui::geom::{CssPx, Point};
    use zgui::vocab::{Modifiers, PointerId, PointerKind, ScrollDelta, ScrollPhase, Timestamp, WheelEvent};
    SurfaceEvent::Wheel {
        event: WheelEvent {
            delta: ScrollDelta::Pixels(zgui::geom::Size::new(CssPx(0.0), CssPx(pixels))),
            phase: ScrollPhase::Discrete,
            position: Point::new(CssPx(800.0), CssPx(500.0)),
            id: PointerId::MOUSE,
            kind: PointerKind::Mouse,
        },
        modifiers: Modifiers::NONE,
        timestamp: Timestamp::ORIGIN,
    }
}

fn pointer(y: f32) -> SurfaceEvent {
    use zgui::geom::{CssPx, Point};
    use zgui::vocab::{Modifiers, PointerAction, PointerEvent, Timestamp};
    SurfaceEvent::Pointer {
        action: PointerAction::Moved,
        event: PointerEvent::mouse(Point::new(CssPx(800.0), CssPx(y))),
        modifiers: Modifiers::NONE,
        timestamp: Timestamp::ORIGIN,
    }
}

/// Frames until none is due within 100 ms of clock (a scroll's follow-up
/// frames; not the 2 s housekeeping timer every op leaves).
fn quiet(harness: &mut Harness<Runtime>) -> u64 {
    let mut frames = 0;
    for _ in 0..240 {
        match harness.parked_deadline().map(|d| d.saturating_duration_since(harness.now())) {
            Some(d) if d <= std::time::Duration::from_millis(100) => {
                harness.advance(d);
                frames += harness.settle(256);
            }
            _ => break,
        }
    }
    frames
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

const OPS: [&str; 9] = ["mount", "edit_text", "select", "mark_10pct", "insert_top", "remove", "filter", "resize", "unmount"];

/// The write `change`, then frames until the window rests.
fn op(harness: &mut Harness<Runtime>, change: impl FnOnce()) -> f64 {
    let before = zgui_profile::counter::snapshot();
    let live = LIVE.load(Relaxed);
    let s = Instant::now();
    change();
    let frames = harness.settle(256);
    let t = std::hint::black_box(ms(s));
    if std::env::var_os("BC_VERIFY").is_some() {
        let grew = LIVE.load(Relaxed) as i64 - live as i64;
        println!("  {t:.3} ms frames {frames} nodes {} live {grew:+} parked {:?}", nodes(harness), harness.parked_deadline().map(|d| d.saturating_duration_since(harness.now())));
        if cfg!(feature = "counters") {
            println!("    {:?}", before.delta(&zgui_profile::counter::snapshot()));
        }
    }
    t
}

fn nodes(harness: &Harness<Runtime>) -> usize {
    harness.app().windows()[0].document().borrow().len()
}

fn case(n: usize, rounds: usize, reps: usize) {
    let mut t: Vec<Vec<f64>> = vec![vec![]; OPS.len()];
    let (mut live_mount, mut peak_mount, mut live_ops, mut live_unmount, mut rss) = (vec![], vec![], vec![], vec![], vec![]);
    let mut ex: [Vec<f64>; 3] = [vec![], vec![], vec![]];
    for _ in 0..rounds {
        let rows: Vec<(u32, Msg)> = (0..n).map(|i| (1_000_000 + i as u32, msg(i))).collect();
        let base = LIVE.load(Relaxed);
        PEAK.store(base, Relaxed);
        let start = Instant::now();
        let (mut harness, ctx) = open(&rows);
        t[0].push(ms(start));
        if std::env::var_os("BC_VERIFY").is_some() {
            println!("  mounted nodes {}", nodes(&harness));
        }
        live_mount.push(LIVE.load(Relaxed) as f64 - base as f64);
        peak_mount.push(PEAK.load(Relaxed) as f64 - base as f64);
        rss.push(rss_kib() as f64);
        let mut keys: Vec<u32> = rows.iter().map(|(k, _)| *k).collect();
        drop(rows);
        let mut top = 999_999u32;
        let mut xs: Vec<Vec<f64>> = vec![vec![]; OPS.len()];
        let marks = std::env::var("BC_MARK").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(n / 10);
        for r in 0..reps {
            let edited = format!("{} (edited {r})", SENTENCES[r % SENTENCES.len()]);
            xs[1].push(op(&mut harness, || { ctx.msgs.set(&keys[2], PREVIEW, edited); }));
            xs[2].push(op(&mut harness, || {
                let keys = shown(ctx);
                let at = ctx.selected.get_untracked().and_then(|k| keys.iter().position(|&x| x == k));
                ctx.selected.set(keys.get(at.map_or(0, |i| (i + 1) % keys.len())).copied());
            }));
            xs[3].push(op(&mut harness, || {
                for k in 0..marks {
                    let i = (k * (keys.len() / marks.max(1)) + r) % keys.len();
                    ctx.msgs.update(&keys[i], UNREAD, |u| *u = !*u);
                }
            }));
            xs[4].push(op(&mut harness, || {
                ctx.msgs.insert(top, msg(r));
                ctx.order.update(|o| o.insert(0, top));
            }));
            keys.insert(0, top);
            top -= 1;
            let mid = keys.len() / 2;
            let gone = keys.remove(mid);
            xs[5].push(op(&mut harness, || {
                ctx.msgs.remove(&gone);
                ctx.order.update(|o| { o.retain(|&k| k != gone); });
            }));
            let a = op(&mut harness, || ctx.unread_only.update(|u| *u = !*u));
            let b = op(&mut harness, || ctx.unread_only.update(|u| *u = !*u));
            xs[6].push((a + b) / 2.0);
            let width = if r & 1 == 0 { 1180.0 } else { 1280.0 };
            let s = Instant::now();
            harness.deliver_to_first(SurfaceEvent::Resized(Size::new(DevicePx(width), DevicePx(HEIGHT))));
            harness.settle(256);
            xs[7].push(ms(s));
        }
        for k in 1..8 {
            t[k].push(median(std::mem::take(&mut xs[k])));
        }
        // Input with no model write: a turn with nothing to do, a wheel
        // step over the list (down and back, in pixels, with the frames it
        // asks for after), the
        // pointer moving between rows (hit testing; no hover style).
        for r in 0..reps.max(5) {
            let s = Instant::now();
            harness.settle(256);
            ex[0].push(ms(s));
            let s = Instant::now();
            harness.deliver_to_first(wheel(if r & 1 == 0 { 120.0 } else { -120.0 }));
            let f1 = harness.settle(256) + quiet(&mut harness);
            ex[1].push(ms(s));
            let s = Instant::now();
            harness.deliver_to_first(pointer(300.0 + (r % 10) as f32 * 37.0));
            let f2 = harness.settle(256) + quiet(&mut harness);
            ex[2].push(ms(s));
            if std::env::var_os("BC_VERIFY").is_some() {
                println!("  scroll frames {f1}, hover frames {f2}");
            }
        }
        live_ops.push(LIVE.load(Relaxed) as f64 - base as f64);
        if let Some(error) = harness.app().failure().take() {
            panic!("zgui runtime: {error:?}");
        }
        let s = Instant::now();
        drop(harness);
        t[8].push(ms(s));
        live_unmount.push(LIVE.load(Relaxed) as f64 - base as f64);
    }
    let cells: Vec<String> = OPS.iter().zip(&t).map(|(op, v)| format!("{op} {:.3}", median(v.clone()))).collect();
    println!("zgui n={n}\t{}", cells.join("\t"));
    println!("EXTRA zgui n={n}\tidle {:.3}\tscroll {:.3}\thover {:.3}", median(ex[0].clone()), median(ex[1].clone()), median(ex[2].clone()));
    println!(
        "MEM zgui n={n}\tlive_mount={:.0}\tpeak_mount={:.0}\tlive_after_ops={:.0}\tlive_after_unmount={:.0}\trss_kib={:.0}",
        median(live_mount), median(peak_mount), median(live_ops), median(live_unmount), median(rss)
    );
}

fn main() {
    let var = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<usize>().ok());
    let ns = var("BC_N").map_or(vec![1000, 5000], |n| vec![n]);
    // Warm: the fonts registered and the process's first window gone.
    let s = Instant::now();
    let first = open(&[(1, msg(1))]);
    let opened = ms(s);
    drop(first);
    println!("COLD zgui\tfirst_window {opened:.3}\tfirst_window_and_close {:.3}\trss_kib {}", ms(s), rss_kib());
    for n in ns {
        let (rounds, reps) = if n > 1000 { (3, 5) } else { (5, 15) };
        case(n, var("BC_ROUNDS").unwrap_or(rounds), var("BC_REPS").unwrap_or(reps));
    }
}
