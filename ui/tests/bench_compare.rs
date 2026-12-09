//! An inbox app, timed natively op by op, for comparing with other
//! frameworks' headless runs (the same app is in Rune's
//! `examples/craft_compare_bench.rs`): mount, edit one message's preview,
//! move the selection, mark 10% read, insert at the top, remove one,
//! filter to unread and back, resize, unmount. Medians in ms.
//!
//! `cargo test --release --features scene-layout,flat-layout --test
//! bench_compare -- --ignored --nocapture`; `CRAFT_LAYOUT` picks the engine.
#![allow(deprecated)]

use craft_ui::prelude::*;
use craft_ui::rx::{Shared, View};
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
    selected: bool,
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
        selected: i == 0,
        starred: i % 5 == 0,
    }
}

fn button<'b>(words: impl Fn(&Ctx<'b>) -> &'static str + 'b) -> craft_ui::rx::Element<'b> {
    row().h(px(24.0)).px_2().items_center().rounded_md().border_1().border_color(craft_ui::style::Sides::ALL, rgb(BORDER))
        .child(text(move |cx| Text::data(words(cx))).text_xs().font_medium())
}

fn inbox<'b>(cx: &mut Ui<'b>, store: &Shared<u32, Msg>, unread_only: HostCell<bool>) -> View<'b> {
    let msgs = cx.shared(store);
    let flag = unread_only.clone();
    let shown = cx.filter(msgs, move |cx, m| !flag.get(cx) || m.unread);
    let unread = cx.filter(msgs, |_, m| m.unread);
    let starred = cx.filter(msgs, |_, m| m.starred);
    let top = row().h(px(48.0)).px_4().gap_3().items_center().border_1().border_color(craft_ui::style::Sides::ALL, rgb(BORDER))
        .child(label(Text::data("Inbox")).text_lg().font_bold())
        .item(row().h_8().px_3().items_center().rounded_lg().bg(rgb(0xf3f4f6)).child(label(Text::data("Search mail")).text_color(rgb(MUTED))), |it| it.flex_1())
        .children(["A", "B", "C"].map(|l| column().size_8().rounded_lg().bg(rgb(0xf3f4f6)).items_center().justify_center().child(label(Text::data(l))).into()).into_iter().collect::<Vec<View<'b>>>());
    let nav = column().w(px(220.0)).p_3().gap_1().border_1().border_color(craft_ui::style::Sides::ALL, rgb(BORDER)).children(NAV.iter().enumerate().map(|(i, n)| {
        row().h_8().px_2().items_center().rounded_md().bg(if i == 0 { rgb(0xe0e7ff) } else { rgb(0xffffff) })
            .item(column().child(label(Text::data(*n)).text_sm()), |it| it.flex_1())
            .child(row().px(px(6.0)).rounded_full().bg(rgb(0xf3f4f6)).child(text(move |cx| Text::data(format!("{}", if i == 0 { unread.len(cx) } else { i * 3 }))).text_xs()))
            .into()
    }).collect::<Vec<View<'b>>>());
    let f = unread_only.clone();
    let chips = row().h_10().px_4().gap_2().items_center().children(CHIPS.iter().enumerate().map(|(i, c)| {
        let f = f.clone();
        row().h_7().px(px(10.0)).items_center().rounded_full().border_1().border_color(craft_ui::style::Sides::ALL, rgb(BORDER))
            .style_with(move |cx, s| if (i == 1) == f.get(cx) { s.bg(rgb(0xe0e7ff)) } else { s.bg(rgb(0xffffff)) })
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
        .item(stat("Messages", Box::new(move |cx| cx.len(msgs))), |it| it.flex_1())
        .item(stat("Unread", Box::new(move |cx| unread.len(cx))), |it| it.flex_1())
        .item(stat("Starred", Box::new(move |cx| starred.len(cx))), |it| it.flex_1())
        .item(stat("Today", Box::new(|_| 42)), |it| it.flex_1());
    let list = column().min_h_0().overflow_y_scroll().child(for_each_in(shown).row(|EntryRow { cx: _, item, .. }| {
        let id = *item.key();
        let tag = |b: usize| row().px(px(6.0)).rounded_sm().bg(rgb(0xeef2ff))
            .style_with(move |cx, s| if cx[item].tags & (1 << b) != 0 { s } else { s.hidden() })
            .child(label(Text::data(TAGS[b])).text_xs());
        row().p_3().gap_3().border_1().border_color(craft_ui::style::Sides::ALL, rgb(BORDER))
            .style_with(move |cx, s| s.bg(if cx[item].selected { rgb(0xeff6ff) } else { rgb(0xffffff) }))
            .child(column().size_10().rounded_full().bg(rgb(0x4f46e5 + (id % 8) * 0x101010)).items_center().justify_center()
                .child(text(move |cx| Text::data(cx[item].sender.split(' ').filter_map(|w| w.chars().next()).collect::<String>())).text_sm().font_bold().text_color(rgb(0xffffff))))
            .item(column().min_w_0().gap_1()
                .child(row().items_center().gap_2()
                    .child(column().size_2().rounded_full().bg(rgb(0x2563eb)).style_with(move |cx, s| if cx[item].unread { s } else { s.hidden() }))
                    .child(text(move |cx| Text::data(cx[item].sender)).text_sm().style_with(move |cx, s| if cx[item].unread { s.font_bold() } else { s.font_normal() }))
                    .item(column(), |it| it.flex_1())
                    .child(text(move |cx| Text::data(cx[item].time.clone())).text_xs().text_color(rgb(MUTED))))
                .child(text(move |cx| Text::data(cx[item].subject.clone())).text_sm().style_with(move |cx, s| if cx[item].unread { s.font_semibold() } else { s.font_normal() }))
                .child(text(move |cx| Text::data(cx[item].preview.clone())).text_sm().text_color(rgb(MUTED)))
                .child(row().gap_1p5().child(tag(0)).child(tag(1)).child(tag(2)))
                .child(row().gap_2().child(button(|_| "Reply")).child(button(|_| "Archive")).child(button(move |cx| if cx[item].starred { "Starred" } else { "Star" }))), |it| it.flex_1())
            .into()
    }));
    let main = column().min_w_0().min_h_0().child(chips).child(stats).item(list, |it| it.flex_1());
    column().w_full().h_full().child(top).item(row().min_h_0().child(nav).item(main, |it| it.flex_1()), |it| it.flex_1()).into()
}

fn ms(t: std::time::Instant) -> f64 { t.elapsed().as_secs_f64() * 1e3 }
fn median(mut v: Vec<f64>) -> f64 { v.sort_by(f64::total_cmp); v[v.len() / 2] }

const OPS: [&str; 9] = ["mount", "edit_text", "select", "mark_10pct", "insert_top", "remove", "filter", "resize", "unmount"];

fn case(n: usize, rounds: usize, reps: usize) {
    let mut t: Vec<Vec<f64>> = vec![vec![]; OPS.len()];
    let mut now = 0.0;
    for _ in 0..rounds {
        let store: Shared<u32, Msg> = Shared::new();
        // Keys in display order: a new message gets a smaller key (the top).
        let mut keys: Vec<u32> = (0..n as u32).map(|i| 1_000_000 + i).collect();
        for (i, &k) in keys.iter().enumerate() { store.insert(k, msg(i)); }
        let unread_only = HostCell::new(false);
        let (s, u) = (store.clone(), unread_only.clone());
        let start = std::time::Instant::now();
        let mut app = WebApp::rx(1280.0, 800.0, move |cx| inbox(cx, &s, u.clone()));
        now += 16.0;
        let _ = app.frame(now);
        t[0].push(ms(start));
        let mut frame = |app: &mut WebApp| {
            let s = std::time::Instant::now();
            now += 16.0;
            let _ = app.frame(now);
            ms(s)
        };
        let mut top = 999_999u32;
        let mut selected = 0usize;
        let mut xs: Vec<Vec<f64>> = vec![vec![]; OPS.len()];
        for r in 0..reps {
            store.update(&keys[2], |m| m.preview = format!("{} (edited {r})", SENTENCES[r % SENTENCES.len()]));
            xs[1].push(frame(&mut app));
            store.update(&keys[selected], |m| m.selected = false);
            selected = (selected + 1) % keys.len();
            store.update(&keys[selected], |m| m.selected = true);
            xs[2].push(frame(&mut app));
            for k in 0..n / 10 {
                let i = (k * 10 + r) % keys.len();
                store.update(&keys[i], |m| m.unread = !m.unread);
            }
            xs[3].push(frame(&mut app));
            let mut m = msg(r);
            m.selected = false;
            store.insert(top, m);
            keys.insert(0, top);
            top -= 1;
            selected += 1;
            xs[4].push(frame(&mut app));
            let mid = keys.len() / 2;
            if mid == selected { selected = 0; }
            store.remove(&keys[mid]);
            keys.remove(mid);
            if selected > mid { selected -= 1; }
            xs[5].push(frame(&mut app));
            unread_only.set(true);
            let a = frame(&mut app);
            unread_only.set(false);
            xs[6].push((a + frame(&mut app)) / 2.0);
            app.resize(if r & 1 == 0 { 1180.0 } else { 1280.0 }, 800.0);
            xs[7].push(frame(&mut app));
        }
        for k in 1..8 { t[k].push(median(std::mem::take(&mut xs[k]))); }
        let s = std::time::Instant::now();
        drop(app);
        t[8].push(ms(s));
    }
    let cells: Vec<String> = OPS.iter().zip(&t).map(|(op, v)| format!("{op} {:.3}", median(v.clone()))).collect();
    let engine = std::env::var("CRAFT_LAYOUT").unwrap_or_else(|_| "default".into());
    println!("craft_ui[{engine}] n={n}\t{}", cells.join("\t"));
}

#[test]
#[ignore]
fn bench_compare() {
    for n in [1000, 5000] {
        let (rounds, reps) = if n > 1000 { (3, 5) } else { (5, 15) };
        case(n, rounds, reps);
    }
}
