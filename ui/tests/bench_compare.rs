//! An inbox app, timed natively op by op, for comparing with other
//! frameworks' headless runs (the same app is in Rune's
//! `examples/craft_compare_bench.rs`): mount, edit one message's preview,
//! move the selection, mark 10% read, insert at the top, remove one,
//! filter to unread and back, resize, unmount. Medians in ms.
//!
//! `cargo test --release --test bench_compare -- --ignored --nocapture`.
#![allow(deprecated)]

use craft_ui::prelude::*;
use craft_ui::rx::{NamedAction, Shared, View, run_action};
use craft_ui::style::rgb;
use craft_ui::web::WebApp;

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
const BORDER: u32 = 0xe5e7eb;
const MUTED: u32 = 0x6b7280;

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

fn button<'b>(words: impl Fn(&Ctx<'b>) -> &'static str + 'b) -> craft_ui::rx::Element<'b> {
    row().h(px(24.0)).px_2().items_center().rounded_md().border_1().border_color(craft_ui::style::Sides::ALL, rgb(BORDER))
        .child(text(move |cx| Text::data(words(cx))).text_xs().font_medium())
}

/// The inbox's commands: the next message (`j`) and the unread filter.
#[name(Action)]
enum Act { Next, ToggleUnread }

impl NamedAction for Act {
    fn label(&self) -> Text { Text::data(match self { Act::Next => "Next message", Act::ToggleUnread => "Unread only" }) }
}

fn inbox<'b>(cx: &mut Ui<'b>, store: &Shared<u32, Msg>) -> View<'b> {
    let msgs = cx.shared(store);
    let unread_only = cx.input(false);
    let selected = cx.input(None::<u32>);
    let shown = cx.filter(msgs, move |cx, m| !cx[unread_only] || m.unread);
    let unread = cx.filter(msgs, |_, m| m.unread);
    let unread = cx.count(unread);
    let starred = cx.filter(msgs, |_, m| m.starred);
    let starred = cx.count(starred);
    let total = cx.count(msgs);
    let current = cx.which(move |cx| cx[selected]);
    let top = row().h(px(48.0)).px_4().gap_3().items_center().border_1().border_color(craft_ui::style::Sides::ALL, rgb(BORDER))
        .child(label(Text::data("Inbox")).text_lg().font_bold())
        .item(row().h_8().px_3().items_center().rounded_lg().bg(rgb(0xf3f4f6)).child(label(Text::data("Search mail")).text_color(rgb(MUTED))), |it| it.flex_1())
        .children(["A", "B", "C"].map(|l| column().size_8().rounded_lg().bg(rgb(0xf3f4f6)).items_center().justify_center().child(label(Text::data(l))).into()).into_iter().collect::<Vec<View<'b>>>());
    let nav = column().w(px(220.0)).p_3().gap_1().border_1().border_color(craft_ui::style::Sides::ALL, rgb(BORDER)).children(NAV.iter().enumerate().map(|(i, n)| {
        row().h_8().px_2().items_center().rounded_md().bg(if i == 0 { rgb(0xe0e7ff) } else { rgb(0xffffff) })
            .item(column().child(label(Text::data(*n)).text_sm()), |it| it.flex_1())
            .child(row().px(px(6.0)).rounded_full().bg(rgb(0xf3f4f6)).child(text(move |cx| Text::data(format!("{}", if i == 0 { cx[unread] } else { i * 3 }))).text_xs()))
            .into()
    }).collect::<Vec<View<'b>>>());
    let chips = row().h_10().px_4().gap_2().items_center().children(CHIPS.iter().enumerate().map(|(i, c)| {
        row().h_7().px(px(10.0)).items_center().rounded_full().border_1().border_color(craft_ui::style::Sides::ALL, rgb(BORDER))
            .style_with(move |cx, s| if (i == 1) == cx[unread_only] { s.bg(rgb(0xe0e7ff)) } else { s.bg(rgb(0xffffff)) })
            .child(label(Text::data(*c)).text_sm())
            .into()
    }).collect::<Vec<View<'b>>>());
    let stat = |name: &'static str, value: Box<dyn Fn(&Ctx<'b>) -> usize + 'b>| -> craft_ui::rx::Element<'b> {
        column().p_3().rounded_lg().border_1().border_color(craft_ui::style::Sides::ALL, rgb(BORDER))
            .child(label(Text::data(name)).text_xs().text_color(rgb(MUTED)))
            .child(text(move |cx| Text::data(format!("{}", value(cx)))).text_2xl().font_bold())
            .child(label(Text::data("+4.2%")).text_xs().text_color(rgb(0x16a34a)))
    };
    let stats = row().px_4().gap_3()
        .item(stat("Messages", Box::new(move |cx| cx[total])), |it| it.flex_1())
        .item(stat("Unread", Box::new(move |cx| cx[unread])), |it| it.flex_1())
        .item(stat("Starred", Box::new(move |cx| cx[starred])), |it| it.flex_1())
        .item(stat("Today", Box::new(|_| 42)), |it| it.flex_1());
    // One row over `$item`, whose key `$key` reads.
    macro_rules! message_row { ($item:ident, $key:expr) => {{
        let tag = |b: usize| row().px(px(6.0)).rounded_sm().bg(rgb(0xeef2ff))
            .style_with(move |cx, s| if cx[$item].tags & (1 << b) != 0 { s } else { s.hidden() })
            .child(label(Text::data(TAGS[b])).text_xs());
        row().p_3().gap_3().border_1().border_color(craft_ui::style::Sides::ALL, rgb(BORDER))
            .style_with(move |cx, s| s.bg(if current.is(cx, &Some($key)) { rgb(0xeff6ff) } else { rgb(0xffffff) }))
            .child(column().size_10().rounded_full().style_with(move |_cx, s| s.bg(rgb(0x4f46e5 + ($key % 8) * 0x101010))).items_center().justify_center()
                .child(text(move |cx| Text::data(cx[$item].sender.split(' ').filter_map(|w| w.chars().next()).collect::<String>())).text_sm().font_bold().text_color(rgb(0xffffff))))
            .item(column().min_w_0().gap_1()
                .child(row().items_center().gap_2()
                    .child(column().size_2().rounded_full().bg(rgb(0x2563eb)).style_with(move |cx, s| if cx[$item].unread { s } else { s.hidden() }))
                    .child(text(move |cx| Text::data(cx[$item].sender)).text_sm().style_with(move |cx, s| if cx[$item].unread { s.font_bold() } else { s.font_normal() }))
                    .item(column(), |it| it.flex_1())
                    .child(text(move |cx| Text::data(cx[$item].time.clone())).text_xs().text_color(rgb(MUTED))))
                .child(text(move |cx| Text::data(cx[$item].subject.clone())).text_sm().style_with(move |cx, s| if cx[$item].unread { s.font_semibold() } else { s.font_normal() }))
                .child(text(move |cx| Text::data(cx[$item].preview.clone())).text_sm().text_color(rgb(MUTED)))
                .child(row().gap_1p5().child(tag(0)).child(tag(1)).child(tag(2)))
                .child(row().gap_2().child(button(|_| "Reply")).child(button(|_| "Archive")).child(button(move |cx| if cx[$item].starred { "Starred" } else { "Star" }))), |it| it.flex_1())
            .into()
    }}; }
    // `BENCH_ROWS=own`: each row built on its own (`row`), not one
    // template every row shares (`template`).
    // `BENCH_ROWS=virtual`: a windowed list, only the rows near the
    // viewport mounted.
    let rows = std::env::var("BENCH_ROWS").unwrap_or_default();
    let list = if rows == "own" {
        column().min_h_0().overflow_y_scroll().child(for_each_in(shown).row(move |EntryRow { cx: _, item, .. }| { let id = *item.key(); message_row!(item, id) }))
    } else if rows == "virtual" {
        column().min_h_0().child(for_each_in(shown).virtualized(130.0).template(cx, move |Template { item, .. }| message_row!(item, item.key())).h_full())
    } else {
        column().min_h_0().overflow_y_scroll().child(for_each_in(shown).template(move |Template { item, .. }| message_row!(item, item.key())))
    };
    let main = column().min_w_0().min_h_0().child(chips).child(stats).item(list, |it| it.flex_1());
    column().w_full().h_full()
        .on(Act::Next, move |cx, _| {
            let keys = shown.keys(cx);
            let at = cx[selected].and_then(|k| keys.iter().position(|&x| x == k));
            cx[selected] = keys.get(at.map_or(0, |i| (i + 1) % keys.len())).copied();
        })
        .on(Act::ToggleUnread, move |cx, _| cx[unread_only] = !cx[unread_only])
        .child(top).item(row().min_h_0().child(nav).item(main, |it| it.flex_1()), |it| it.flex_1()).into()
}

fn ms(t: std::time::Instant) -> f64 { t.elapsed().as_secs_f64() * 1e3 }
fn median(mut v: Vec<f64>) -> f64 { v.sort_by(f64::total_cmp); v[v.len() / 2] }

const OPS: [&str; 9] = ["mount", "edit_text", "select", "mark_10pct", "insert_top", "remove", "filter", "resize", "unmount"];

static OP_COUNTS: [std::sync::atomic::AtomicUsize; 9] = [const { std::sync::atomic::AtomicUsize::new(0) }; 9];

/// One op's frame, a function per op so a profile can single it out
/// (`--toggle-collect='bench_compare::op::<2>'`).
#[inline(never)]
fn op<const K: usize>(app: &mut WebApp, now: f64) -> f64 {
    // Its own count: the copies differ, so none is merged into another and
    // a profile toggled on one sees that op alone.
    OP_COUNTS[K].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let s = std::time::Instant::now();
    let _ = app.frame(now + std::hint::black_box(K as f64) * 0.0);
    // Not a tail call: the profile sees this op return.
    std::hint::black_box(ms(s))
}

fn case(n: usize, rounds: usize, reps: usize) {
    let mut t: Vec<Vec<f64>> = vec![vec![]; OPS.len()];
    let mut now = 0.0;
    for _ in 0..rounds {
        let store: Shared<u32, Msg> = Shared::new();
        // Keys in display order: a new message gets a smaller key (the top).
        let mut keys: Vec<u32> = (0..n as u32).map(|i| 1_000_000 + i).collect();
        for (i, &k) in keys.iter().enumerate() { store.insert(k, msg(i)); }
        let s = store.clone();
        let start = std::time::Instant::now();
        // `BC_MEASURED=1`: without the inspector's records (`WebApp::measured`).
        let mut app = if std::env::var("BC_MEASURED").is_ok() { WebApp::measured(1280.0, 800.0, move |cx| inbox(cx, &s)) } else { WebApp::rx(1280.0, 800.0, move |cx| inbox(cx, &s)) };
        // `BC_SCALE=<devicePixelRatio>`: edges snapped to device pixels, as
        // the browser host sets them.
        if let Some(scale) = std::env::var("BC_SCALE").ok().and_then(|v| v.parse::<f32>().ok()) { app.set_pixel_scale(scale); }
        // `BC_CHECK=1`: each incremental frame against a full repaint.
        if std::env::var("BC_CHECK").is_ok() { app.check_frames(); }
        now += 16.0;
        let _ = app.frame(now);
        t[0].push(ms(start));
        macro_rules! frame { ($k:literal, $app:expr) => {{ now += 16.0; op::<$k>($app, now) }} }
        let mut top = 999_999u32;
        let mut xs: Vec<Vec<f64>> = vec![vec![]; OPS.len()];
        for r in 0..reps {
            store.update(&keys[2], |m| m.preview = format!("{} (edited {r})", SENTENCES[r % SENTENCES.len()]));
            xs[1].push(frame!(1, &mut app));
            run_action(Act::Next);
            xs[2].push(frame!(2, &mut app));
            // `BC_MARK=<k>`: mark k rows, spread over the list, instead of n/10.
            let marks = std::env::var("BC_MARK").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(n / 10);
            for k in 0..marks {
                let i = (k * (keys.len() / marks.max(1)) + r) % keys.len();
                store.update(&keys[i], |m| m.unread = !m.unread);
            }
            xs[3].push(frame!(3, &mut app));
            store.insert(top, msg(r));
            keys.insert(0, top);
            top -= 1;
            xs[4].push(frame!(4, &mut app));
            let mid = keys.len() / 2;
            store.remove(&keys[mid]);
            keys.remove(mid);
            xs[5].push(frame!(5, &mut app));
            run_action(Act::ToggleUnread);
            let a = frame!(6, &mut app);
            run_action(Act::ToggleUnread);
            xs[6].push((a + frame!(6, &mut app)) / 2.0);
            app.resize(if r & 1 == 0 { 1180.0 } else { 1280.0 }, 800.0);
            xs[7].push(frame!(7, &mut app));
        }
        for k in 1..8 { t[k].push(median(std::mem::take(&mut xs[k]))); }
        let s = std::time::Instant::now();
        drop(app);
        t[8].push(ms(s));
    }
    let cells: Vec<String> = OPS.iter().zip(&t).map(|(op, v)| format!("{op} {:.3}", median(v.clone()))).collect();
    println!("craft_ui n={n}\t{}", cells.join("\t"));
}

#[test]
#[ignore]
fn bench_compare() {
    // `BC_N=5000 BC_ROUNDS=1 BC_REPS=2` for a profile.
    let var = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<usize>().ok());
    let ns = var("BC_N").map_or(vec![1000, 5000], |n| vec![n]);
    for n in ns {
        let (rounds, reps) = if n > 1000 { (3, 5) } else { (5, 15) };
        case(n, var("BC_ROUNDS").unwrap_or(rounds), var("BC_REPS").unwrap_or(reps));
    }
}
