//! The inbox app the benchmarks share (`tests/bench_compare.rs`, the
//! callgrind gate in `examples/bench_gate.rs`): a header, a navigation
//! column, filter chips, four stats and a list of messages, each row a
//! template use with an avatar, three lines of text, tags and buttons.

use craft_ui::prelude::*;
use craft_ui::rx::{NamedAction, Shared, View};
use craft_ui::style::rgb;

#[derive(Clone, PartialEq, Debug)]
pub struct Msg {
    pub sender: &'static str,
    pub subject: String,
    pub preview: String,
    pub time: String,
    pub tags: u8,
    pub unread: bool,
    pub starred: bool,
}

const SENDERS: [&str; 12] = ["Ada Lovelace", "Alan Turing", "Grace Hopper", "Edsger Dijkstra", "Barbara Liskov", "Donald Knuth", "Margaret Hamilton", "Ken Thompson", "Radia Perlman", "John McCarthy", "Frances Allen", "Leslie Lamport"];
const SUBJECTS: [&str; 8] = ["Quarterly planning notes", "Re: build failures on main", "Design review for the new editor", "Lunch on Thursday?", "Invoice for October", "Your pull request was merged", "Notes from the offsite", "Benchmark results"];
pub const SENTENCES: [&str; 6] = [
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

pub fn msg(i: usize) -> Msg {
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
pub enum Act { Next, ToggleUnread }

impl NamedAction for Act {
    fn label(&self) -> Text { Text::data(match self { Act::Next => "Next message", Act::ToggleUnread => "Unread only" }) }
}

#[view]
pub fn inbox<'b>(cx: &mut Ui<'b>, store: &Shared<u32, Msg>) {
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
