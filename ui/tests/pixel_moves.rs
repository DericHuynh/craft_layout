//! Pixel moves (`Frame::moves`): rows that only moved by whole device
//! pixels over one solid color are copied on the canvas instead of
//! repainted. Every frame is checked against a fresh full paint
//! (`WebApp::check_frames`): outside the damage, a pixel a move lands on
//! must show the old frame's stack one move back, unit for unit moved, and
//! every other pixel the old one (`proofs/repaint.rs`,
//! `moved_repaint_is_full_repaint`). The inbox of `bench_compare.rs`, at
//! three scales.
#![allow(dead_code)]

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

#[view]
fn inbox<'b>(cx: &mut Ui<'b>, store: &Shared<u32, Msg>) {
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
        .child(label(Text::untranslated("Inbox")).text_lg().font_bold())
        .child(row().h_8().px_3().items_center().rounded_lg().bg(rgb(0xf3f4f6)).child(label(Text::untranslated("Search mail")).text_color(rgb(MUTED))).flex_1())
        .children(["A", "B", "C"].map(|l| column().size_8().rounded_lg().bg(rgb(0xf3f4f6)).items_center().justify_center().child(label(Text::data(l))).into()).into_iter().collect::<Vec<View<'b>>>());
    let nav = column().w(px(220.0)).p_3().gap_1().border_1().border_color(craft_ui::style::Sides::ALL, rgb(BORDER)).children(NAV.iter().enumerate().map(|(i, n)| {
        row().h_8().px_2().items_center().rounded_md().bg(if i == 0 { rgb(0xe0e7ff) } else { rgb(0xffffff) })
            .child(column().child(label(Text::data(*n)).text_sm()).flex_1())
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
        .child(stat("Messages", Box::new(move |cx| cx[total])).flex_1())
        .child(stat("Unread", Box::new(move |cx| cx[unread])).flex_1())
        .child(stat("Starred", Box::new(move |cx| cx[starred])).flex_1())
        .child(stat("Today", Box::new(|_| 42)).flex_1());
    // One row over `$item`, whose key `$key` reads.
    macro_rules! message_row { ($item:ident, $key:expr) => {{
        let tag = |b: usize| row().px(px(6.0)).rounded_sm().bg(rgb(0xeef2ff))
            .style_with(move |cx, s| if cx[$item].tags & (1 << b) != 0 { s } else { s.hidden() })
            .child(label(Text::data(TAGS[b])).text_xs());
        row().p_3().gap_3().border_1().border_color(craft_ui::style::Sides::ALL, rgb(BORDER))
            .style_with(move |cx, s| s.bg(if current.is(cx, &Some($key)) { rgb(0xeff6ff) } else { rgb(0xffffff) }))
            .child(column().size_10().rounded_full().style_with(move |_cx, s| s.bg(rgb(0x4f46e5 + ($key % 8) * 0x101010))).items_center().justify_center()
                .child(text(move |cx| Text::data(cx[$item].sender.split(' ').filter_map(|w| w.chars().next()).collect::<String>())).text_sm().font_bold().text_color(rgb(0xffffff))))
            .child(column().min_w_0().gap_1()
                .child(row().items_center().gap_2()
                    .child(column().size_2().rounded_full().bg(rgb(0x2563eb)).style_with(move |cx, s| if cx[$item].unread { s } else { s.hidden() }))
                    .child(text(move |cx| Text::data(cx[$item].sender)).text_sm().style_with(move |cx, s| if cx[$item].unread { s.font_bold() } else { s.font_normal() }))
                    .child(column().flex_1())
                    .child(text(move |cx| Text::data(cx[$item].time.clone())).text_xs().text_color(rgb(MUTED))))
                .child(text(move |cx| Text::data(cx[$item].subject.clone())).text_sm().style_with(move |cx, s| if cx[$item].unread { s.font_semibold() } else { s.font_normal() }))
                .child(text(move |cx| Text::data(cx[$item].preview.clone())).text_sm().text_color(rgb(MUTED)))
                .child(row().gap_1p5().child(tag(0)).child(tag(1)).child(tag(2)))
                .child(row().gap_2().child(button(|_| "Reply")).child(button(|_| "Archive")).child(button(move |cx| if cx[$item].starred { "Starred" } else { "Star" }))).flex_1())
            .into()
    }}; }
    // `BENCH_ROWS=own`: each row built on its own (`row`), not one
    // template every row shares (`template`).
    let list = if std::env::var("BENCH_ROWS").is_ok_and(|r| r == "own") {
        for_each_in(shown).row(move |EntryRow { cx: _, item, .. }| { let id = *item.key(); message_row!(item, id) })
    } else {
        for_each_in(shown).template(move |Template { item, .. }| message_row!(item, item.key()))
    };
    let list = column().min_h_0().overflow_y_scroll().child(list);
    let main = column().min_w_0().min_h_0().child(chips).child(stats).child(list.flex_1());
    column().w_full().h_full()
        .on(Act::Next, move |cx, _| {
            let keys = shown.keys(cx);
            let at = cx[selected].and_then(|k| keys.iter().position(|&x| x == k));
            cx[selected] = keys.get(at.map_or(0, |i| (i + 1) % keys.len())).copied();
        })
        .on(Act::ToggleUnread, move |cx, _| cx[unread_only] = !cx[unread_only])
        .child(top).child(row().min_h_0().child(nav).child(main.flex_1()).flex_1())
}



fn area(rects: &[craft_ui::render::damage::IRect]) -> i64 {
    rects.iter().map(|r| i64::from((r.x1 - r.x0).max(0)) * i64::from((r.y1 - r.y0).max(0))).sum()
}

/// Per op: (repainted pixels, moved pixels, moves).
fn run(moves: bool, scale: f32, n: usize) -> Vec<(&'static str, i64, i64, usize)> {
    craft_ui::debug::set_pixel_moves(moves);
    let store: Shared<u32, Msg> = Shared::new();
    let mut keys: Vec<u32> = (0..n as u32).map(|i| 1_000_000 + i).collect();
    for (i, &k) in keys.iter().enumerate() {
        store.insert(k, msg(i));
    }
    let s = store.clone();
    let mut app = WebApp::rx(1280.0, 800.0, move |cx| inbox(cx, &s));
    app.set_pixel_scale(scale);
    app.check_frames();
    let mut now = 0.0;
    let mut out = Vec::new();
    let mut step = |app: &mut WebApp, name: &'static str, out: &mut Vec<_>| {
        now += 16.0;
        let (damage, moved, count) = match app.frame_passes(now) {
            Some((frame, _)) => (area(&frame.damage), area(&frame.moves.iter().map(|m| m.dst()).collect::<Vec<_>>()), frame.moves.len()),
            None => (0, 0, 0),
        };
        out.push((name, damage, moved, count));
    };
    step(&mut app, "mount", &mut out);
    for r in 0..3 {
        store.update(&keys[2], |m| m.preview = format!("{} {}", SENTENCES[r % SENTENCES.len()], SENTENCES[(r + 1) % SENTENCES.len()].repeat(r + 1)));
        step(&mut app, "edit_text", &mut out);
        store.update(&keys[3], |m| m.starred = !m.starred);
        step(&mut app, "star", &mut out);
        run_action(Act::Next);
        step(&mut app, "select", &mut out);
        for k in 0..n / 10 {
            let i = (k * 10 + r) % keys.len();
            store.update(&keys[i], |m| m.unread = !m.unread);
        }
        step(&mut app, "mark_10pct", &mut out);
        store.insert(999_000 - r as u32, msg(r));
        keys.insert(0, 999_000 - r as u32);
        step(&mut app, "insert_top", &mut out);
        let mid = 5;
        store.remove(&keys[mid]);
        keys.remove(mid);
        step(&mut app, "remove_vis", &mut out);
        app.harness().scroll(craft_ui::app::Target::from((640.0, 500.0)), 120.0);
        step(&mut app, "scroll", &mut out);
    }
    craft_ui::debug::set_pixel_moves(false);
    out
}

#[test]
fn moved_rows_are_copied_not_repainted_at_1x() {
    moved_rows_are_copied(1.0);
}

#[test]
fn moved_rows_are_copied_not_repainted_at_2x() {
    moved_rows_are_copied(2.0);
}

#[test]
fn moved_rows_are_copied_not_repainted_at_1_5x() {
    moved_rows_are_copied(1.5);
}

fn moved_rows_are_copied(scale: f32) {
    let n = std::env::var("PM_N").ok().and_then(|v| v.parse().ok()).unwrap_or(150usize);
    {
        // The two runs side by side: each thread has its own graph.
        let without = std::thread::spawn(move || run(false, scale, n));
        let moved = run(true, scale, n);
        let flat = without.join().unwrap();
        let mut moved_any = 0;
        for ((name, before, _, _), (_, after, copied, count)) in flat.iter().zip(&moved) {
            println!("@{scale} {name:11} repainted {before:8} -> {after:8} px, moved {copied:8} px in {count} moves");
            if *count > 0 {
                moved_any += 1;
            }
        }
        assert!(moved_any > 0, "@{scale}: some frame moves pixels");
        let total = |runs: &[(&str, i64, i64, usize)], op: &str| runs.iter().filter(|r| r.0 == op).map(|r| r.1).sum::<i64>();
        for op in ["insert_top", "edit_text", "remove_vis", "select", "star", "mark_10pct", "scroll"] {
            assert!(total(&moved, op) <= total(&flat, op), "@{scale}: {op} repaints no more with moves: {} vs {}", total(&moved, op), total(&flat, op));
        }
        // At a fractional scale rows' edges fall between pixels, and the
        // damage widens around them (`Graph::widened`) to the canvas.
        if scale.fract() == 0.0 {
            for op in ["insert_top", "edit_text"] {
                assert!(total(&moved, op) < total(&flat, op), "@{scale}: {op} repaints less with moves: {} vs {}", total(&moved, op), total(&flat, op));
            }
        }
    }
}

/// A window whose last device row is a partial one, which hosts may leave
/// out of their canvas (`canvas.height` is rounded): nothing moves from it.
#[test]
fn nothing_moves_from_a_partial_last_row() {
    craft_ui::debug::set_compositing(false);
    craft_ui::debug::set_pixel_moves(true);
    let mut app = WebApp::rx(100., 100.3, |_| {
        let rows = (0..50u32).fold(column().w_full().flex_shrink_0(), |rows, i| rows.child(column().h(px(20.)).flex_shrink_0().bg(rgb(i * 0x050505))));
        column().size_full().overflow_y_scroll().bg(rgb(0xffffff)).child(rows).into()
    });
    app.set_pixel_scale(2.0);
    app.check_frames();
    app.frame_passes(0.0);
    app.harness().scroll(craft_ui::app::Target::Point(50., 50.), 20.);
    let (frame, _) = app.frame_passes(16.0).expect("scroll frame");
    craft_ui::debug::set_pixel_moves(false);
    assert!(!frame.moves.is_empty(), "scrolling moves pixels");
    let (last, damaged) = (frame.moves.iter().map(|m| m.src.y1).max(), frame.damage.iter().map(|r| r.y1).max());
    assert_eq!((last, damaged), (Some(200), Some(201)));
}
