//! The inbox app of craft_ui's `tests/bench_compare.rs`, ported to egui and
//! timed the same way: mount, edit one message's preview, move the selection,
//! mark 10% read, insert at the top, remove one, filter to unread and back,
//! resize, unmount. Medians in ms, one line per list size, in the format
//! craft_ui's bench prints (`compare-zgui` prints the same).
//!
//! egui is immediate mode: there is no tree to mount or update, and every
//! frame runs the whole UI function, lays out every row and paints. So an
//! op here is the write and then frames until egui asks for no immediate
//! repaint (it asks for one when a layout changed size, as its multi-pass
//! sizing does), each frame tessellated into meshes, egui's display list.
//! Nothing is rasterized on either side. Mount is making the context with
//! Inter loaded and its first frames (the font atlas built there).
//!
//! The rows are every row laid out, in a `ScrollArea`, as craft_ui mounts
//! every row: egui's `show_rows` needs rows of one height, which these
//! (previews of one to four sentences, wrapped) are not.
//!
//! The look follows the same classes (sizes, padding, borders, fills) with
//! egui's own widgets. egui has no font weights: bold and semibold text is
//! drawn in the regular face.
//!
//! A counting global allocator reports the heap each list holds, as the
//! others: `MEM n=… live_mount=… peak_mount=… live_after_ops=…
//! live_after_unmount=…`. `EXTRA` times input with no model write: an idle
//! turn (egui draws nothing without input or a repaint request, so it is a
//! frame only if one was requested), a wheel step over the list with the
//! frames after it, and the pointer moving between rows.
//!
//! Environment: `BC_N` (one size), `BC_ROUNDS`, `BC_REPS`, `BC_MARK`,
//! `BC_VERIFY` (frames and shapes per op). `cargo run --release`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use egui::{Color32, CornerRadius, Event, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, Pos2, RawInput, Rect, RichText, Sense, Stroke, Vec2};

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

/// What the bench writes and the UI reads: egui keeps the app's state,
/// as immediate mode does.
struct Inbox {
    keys: Vec<u32>,
    msgs: std::collections::HashMap<u32, Msg>,
    unread_only: bool,
    selected: Option<u32>,
}

impl Inbox {
    fn shown(&self) -> Vec<u32> {
        if !self.unread_only {
            return self.keys.clone();
        }
        self.keys.iter().copied().filter(|k| self.msgs[k].unread).collect()
    }
}

// --- the look: the same classes, in egui ------------------------------------

const BORDER: Color32 = Color32::from_rgb(0xe5, 0xe7, 0xeb);
const GRAY: Color32 = Color32::from_rgb(0xf3, 0xf4, 0xf6);
const MUTED: Color32 = Color32::from_rgb(0x6b, 0x72, 0x80);
const INDIGO: Color32 = Color32::from_rgb(0xe0, 0xe7, 0xff);
const SELECTED: Color32 = Color32::from_rgb(0xef, 0xf6, 0xff);
const TAG: Color32 = Color32::from_rgb(0xee, 0xf2, 0xff);
const DOT: Color32 = Color32::from_rgb(0x25, 0x63, 0xeb);
const GREEN: Color32 = Color32::from_rgb(0x16, 0xa3, 0x4a);

fn sm(s: impl Into<String>) -> RichText { RichText::new(s).size(14.0).color(Color32::BLACK) }
fn xs(s: impl Into<String>) -> RichText { RichText::new(s).size(12.0).color(Color32::BLACK) }

fn avatar(key: u32) -> Color32 {
    let v = 0x4f46e5 + (key % 8) * 0x101010;
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn initials(sender: &str) -> String {
    sender.split(' ').filter_map(|w| w.chars().next()).collect()
}

fn button(ui: &mut egui::Ui, words: &str) {
    Frame::new().stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(8, 4)).show(ui, |ui| {
        ui.label(xs(words));
    });
}

fn row(ui: &mut egui::Ui, key: u32, m: &Msg, selected: bool) {
    Frame::new()
        .fill(if selected { SELECTED } else { Color32::WHITE })
        .stroke(Stroke::new(1.0, BORDER))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(12.0, 4.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 20.0, avatar(key));
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, initials(m.sender), FontId::proportional(14.0), Color32::WHITE);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                    ui.horizontal(|ui| {
                        if m.unread {
                            let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                            ui.painter().circle_filled(rect.center(), 4.0, DOT);
                        }
                        ui.label(sm(m.sender));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(xs(&m.time).color(MUTED));
                        });
                    });
                    ui.label(sm(&m.subject));
                    ui.add(egui::Label::new(sm(&m.preview).color(MUTED)).wrap());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (bit, tag) in TAGS.iter().enumerate() {
                            if m.tags & (1 << bit) != 0 {
                                Frame::new().fill(TAG).corner_radius(CornerRadius::same(4)).inner_margin(Margin::symmetric(6, 0)).show(ui, |ui| {
                                    ui.label(xs(*tag));
                                });
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        button(ui, "Reply");
                        button(ui, "Archive");
                        button(ui, if m.starred { "Starred" } else { "Star" });
                    });
                });
            });
        });
}

fn stat(ui: &mut egui::Ui, name: &str, value: usize, width: f32) {
    Frame::new().stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(12)).show(ui, |ui| {
        ui.set_width(width);
        ui.vertical(|ui| {
            ui.label(xs(name).color(MUTED));
            ui.label(RichText::new(value.to_string()).size(24.0).color(Color32::BLACK));
            ui.label(xs("+4.2%").color(GREEN));
        });
    });
}

fn ui(root: &mut egui::Ui, inbox: &Inbox) {
    // The counts, as craft_ui's and zgui's memos give them, each frame.
    let unread = inbox.keys.iter().filter(|k| inbox.msgs[k].unread).count();
    let starred = inbox.keys.iter().filter(|k| inbox.msgs[k].starred).count();
    let panel = Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1.0, BORDER));
    egui::Panel::top("top").exact_size(48.0).frame(panel.inner_margin(Margin::symmetric(16, 0))).show(root, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.label(RichText::new("Inbox").size(18.0).color(Color32::BLACK));
            let search = ui.available_width() - 3.0 * 44.0;
            Frame::new().fill(GRAY).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
                ui.set_width(search - 24.0);
                ui.label(RichText::new("Search mail").size(16.0).color(MUTED));
            });
            for l in ["A", "B", "C"] {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                ui.painter().rect_filled(rect, 8.0, GRAY);
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, l, FontId::proportional(16.0), Color32::BLACK);
            }
        });
    });
    egui::Panel::left("nav").exact_size(220.0).resizable(false).frame(panel.inner_margin(Margin::same(12))).show(root, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        for (i, n) in NAV.iter().enumerate() {
            Frame::new().fill(if i == 0 { INDIGO } else { Color32::WHITE }).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(sm(*n));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        Frame::new().fill(GRAY).corner_radius(CornerRadius::same(255)).inner_margin(Margin::symmetric(6, 0)).show(ui, |ui| {
                            ui.label(xs(if i == 0 { unread.to_string() } else { (i * 3).to_string() }));
                        });
                    });
                });
            });
        }
    });
    egui::CentralPanel::default().frame(Frame::new().fill(Color32::WHITE)).show(root, |ui| {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            ui.spacing_mut().item_spacing.x = 8.0;
            for (i, c) in CHIPS.iter().enumerate() {
                let on = (i == 1) == inbox.unread_only;
                Frame::new().fill(if on { INDIGO } else { Color32::WHITE }).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(255)).inner_margin(Margin::symmetric(10, 4)).show(ui, |ui| {
                    ui.label(sm(*c));
                });
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            ui.spacing_mut().item_spacing.x = 12.0;
            let width = ((ui.available_width() - 16.0 - 3.0 * 12.0) / 4.0 - 24.0).max(0.0);
            stat(ui, "Messages", inbox.keys.len(), width);
            stat(ui, "Unread", unread, width);
            stat(ui, "Starred", starred, width);
            stat(ui, "Today", 42, width);
        });
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for key in inbox.shown() {
                row(ui, key, &inbox.msgs[&key], inbox.selected == Some(key));
            }
        });
    });
}

// --- the window -------------------------------------------------------------

const WIDTH: f32 = 1280.0;
const HEIGHT: f32 = 800.0;
static INTER: &[u8] = include_bytes!("../../assets/fonts/Inter.ttf");

/// The context and what the host feeds it: egui has no window of its own.
struct Window {
    ctx: egui::Context,
    size: Vec2,
    time: f64,
    events: Vec<Event>,
    /// Shapes tessellated by the last frame, as a renderer would get them.
    meshes: usize,
}

impl Window {
    fn open(inbox: &Inbox) -> Window {
        let ctx = egui::Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert("Inter".into(), std::sync::Arc::new(FontData::from_static(INTER)));
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "Inter".into());
        ctx.set_fonts(fonts);
        let mut w = Window { ctx, size: Vec2::new(WIDTH, HEIGHT), time: 0.0, events: Vec::new(), meshes: 0 };
        w.settle(inbox);
        w
    }

    /// One frame: input, the UI, then its shapes tessellated. Whether egui
    /// asked to be run again at once.
    fn frame(&mut self, inbox: &Inbox) -> bool {
        self.time += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events: std::mem::take(&mut self.events),
            ..Default::default()
        };
        let out = self.ctx.run_ui(input, |root| ui(root, inbox));
        let again = out.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.repaint_delay.is_zero());
        let meshes = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        self.meshes = std::hint::black_box(meshes.len());
        again
    }

    /// Frames until egui asks for none at once (at most 8). How many.
    fn settle(&mut self, inbox: &Inbox) -> usize {
        let mut frames = 1;
        while self.frame(inbox) && frames < 8 {
            frames += 1;
        }
        frames
    }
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
fn op(w: &mut Window, inbox: &mut Inbox, change: impl FnOnce(&mut Inbox)) -> f64 {
    let s = Instant::now();
    change(inbox);
    let frames = w.settle(inbox);
    let t = std::hint::black_box(ms(s));
    if std::env::var_os("BC_VERIFY").is_some() {
        println!("  {t:.3} ms frames {frames} meshes {}", w.meshes);
    }
    t
}

fn case(n: usize, rounds: usize, reps: usize) {
    let mut t: Vec<Vec<f64>> = vec![vec![]; OPS.len()];
    let (mut live_mount, mut peak_mount, mut live_ops, mut live_unmount, mut rss) = (vec![], vec![], vec![], vec![], vec![]);
    let mut ex: [Vec<f64>; 3] = [vec![], vec![], vec![]];
    for _ in 0..rounds {
        let base = LIVE.load(Relaxed);
        PEAK.store(base, Relaxed);
        let keys: Vec<u32> = (0..n as u32).map(|i| 1_000_000 + i).collect();
        let mut inbox = Inbox { msgs: keys.iter().enumerate().map(|(i, &k)| (k, msg(i))).collect(), keys, unread_only: false, selected: None };
        let start = Instant::now();
        let mut w = Window::open(&inbox);
        t[0].push(ms(start));
        live_mount.push(LIVE.load(Relaxed) as f64 - base as f64);
        peak_mount.push(PEAK.load(Relaxed) as f64 - base as f64);
        rss.push(rss_kib() as f64);
        let mut top = 999_999u32;
        let mut xs: Vec<Vec<f64>> = vec![vec![]; OPS.len()];
        let marks = std::env::var("BC_MARK").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(n / 10);
        for r in 0..reps {
            let edited = format!("{} (edited {r})", SENTENCES[r % SENTENCES.len()]);
            xs[1].push(op(&mut w, &mut inbox, |b| { let k = b.keys[2]; b.msgs.get_mut(&k).unwrap().preview = edited; }));
            xs[2].push(op(&mut w, &mut inbox, |b| {
                let keys = b.shown();
                let at = b.selected.and_then(|k| keys.iter().position(|&x| x == k));
                b.selected = keys.get(at.map_or(0, |i| (i + 1) % keys.len())).copied();
            }));
            xs[3].push(op(&mut w, &mut inbox, |b| {
                for k in 0..marks {
                    let i = (k * (b.keys.len() / marks.max(1)) + r) % b.keys.len();
                    let key = b.keys[i];
                    let m = b.msgs.get_mut(&key).unwrap();
                    m.unread = !m.unread;
                }
            }));
            xs[4].push(op(&mut w, &mut inbox, |b| {
                b.msgs.insert(top, msg(r));
                b.keys.insert(0, top);
            }));
            top -= 1;
            xs[5].push(op(&mut w, &mut inbox, |b| {
                let mid = b.keys.len() / 2;
                let gone = b.keys.remove(mid);
                b.msgs.remove(&gone);
            }));
            let a = op(&mut w, &mut inbox, |b| b.unread_only = !b.unread_only);
            let c = op(&mut w, &mut inbox, |b| b.unread_only = !b.unread_only);
            xs[6].push((a + c) / 2.0);
            let width = if r & 1 == 0 { 1180.0 } else { 1280.0 };
            let s = Instant::now();
            w.size = Vec2::new(width, HEIGHT);
            w.settle(&inbox);
            xs[7].push(ms(s));
        }
        for k in 1..8 {
            t[k].push(median(std::mem::take(&mut xs[k])));
        }
        // Input with no model write: an idle turn (no frame unless egui
        // asked for one), a wheel step over the list with the frames after
        // it, the pointer moving between rows.
        for r in 0..reps.max(5) {
            let s = Instant::now();
            if w.ctx.has_requested_repaint() {
                w.settle(&inbox);
            }
            ex[0].push(ms(s));
            let s = Instant::now();
            w.events.push(Event::PointerMoved(Pos2::new(800.0, 500.0)));
            w.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, if r & 1 == 0 { -120.0 } else { 120.0 }), modifiers: Default::default(), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel });
            let mut f1 = w.settle(&inbox);
            // A smooth scroll's tail: frames while egui asks for one soon.
            while f1 < 240 && w.ctx.has_requested_repaint() {
                f1 += w.settle(&inbox);
            }
            ex[1].push(ms(s));
            let s = Instant::now();
            w.events.push(Event::PointerMoved(Pos2::new(800.0, 300.0 + (r % 10) as f32 * 37.0)));
            let f2 = w.settle(&inbox);
            ex[2].push(ms(s));
            if std::env::var_os("BC_VERIFY").is_some() {
                println!("  scroll frames {f1}, hover frames {f2}");
            }
        }
        live_ops.push(LIVE.load(Relaxed) as f64 - base as f64);
        let s = Instant::now();
        drop(w);
        t[8].push(ms(s));
        drop(inbox);
        live_unmount.push(LIVE.load(Relaxed) as f64 - base as f64);
    }
    let cells: Vec<String> = OPS.iter().zip(&t).map(|(op, v)| format!("{op} {:.3}", median(v.clone()))).collect();
    println!("egui n={n}\t{}", cells.join("\t"));
    println!("EXTRA egui n={n}\tidle {:.3}\tscroll {:.3}\thover {:.3}", median(ex[0].clone()), median(ex[1].clone()), median(ex[2].clone()));
    println!(
        "MEM egui n={n}\tlive_mount={:.0}\tpeak_mount={:.0}\tlive_after_ops={:.0}\tlive_after_unmount={:.0}\trss_kib={:.0}",
        median(live_mount), median(peak_mount), median(live_ops), median(live_unmount), median(rss)
    );
}

fn main() {
    let var = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<usize>().ok());
    let ns = var("BC_N").map_or(vec![1000, 5000], |n| vec![n]);
    let s = Instant::now();
    let one = Inbox { keys: vec![1], msgs: [(1, msg(1))].into(), unread_only: false, selected: None };
    let first = Window::open(&one);
    let opened = ms(s);
    drop(first);
    println!("COLD egui\tfirst_window {opened:.3}\tfirst_window_and_close {:.3}\trss_kib {}", ms(s), rss_kib());
    for n in ns {
        let (rounds, reps) = if n > 1000 { (3, 5) } else { (5, 15) };
        case(n, var("BC_ROUNDS").unwrap_or(rounds), var("BC_REPS").unwrap_or(reps));
    }
}
