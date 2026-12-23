//! Solid 2.0's newer primitives on craft_ui: an action with optimistic
//! values, a row's index, `for_each` over a range, the `show` error boundary and
//! `on_settled`.

use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;
use craft_ui::components::{IconName, Size};
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::tasks::sleep;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
pub enum Rx {
    Draft,
    Add,
    Fails,
    Shuffle,
    Star(usize),
    More,
    Fewer,
    Break,
    Retry,
    Measured,
}

impl Names<kind::Id> for Rx {}

/// What the Reactivity page says.
#[messages]
pub enum ReactiveMsg {
    #[text("Reactivity")] Title,
    #[text("Solid 2.0's newer primitives: actions with optimistic values, a row's index, repeat, error boundaries and on_settled.")] Subtitle,
    #[text("Action + optimistic")] ActionTitle,
    #[text("Added items show at once, dimmed until the server has them. They stay through the save and the reload that follows, then give way to the server's list in one step, with no flash back to the old one. With the server failing, the item rolls back.")] ActionNote,
    #[text("Saving…")] Saving,
    #[text("Synced")] Synced,
    #[text("New item")] NewItem,
    #[text("Something to buy")] WhatToAdd,
    #[text("Add")] Add,
    #[text("Server fails")] ServerFails,
    #[text("Rolled back: {0}")] Rejected(String),
    #[text("the server refused it")] Refused,
    #[text("Row index")] IndexTitle,
    #[text("Each row's rank is a cell that follows its place, as Solid's For index: a row re-renders its rank only when its own place changes.")] IndexNote,
    #[text("Shuffle scores")] Shuffle,
    #[text("{0} pts")] Points(u32),
    #[text("#{0}")] Rank(u32),
    #[text("Repeat")] RepeatTitle,
    #[text("Rows by position, with no keys or diffing: a rating and a skeleton list.")] RepeatNote,
    #[text("{0} of 5")] Rating(usize),
    #[text("More")] More,
    #[text("Fewer")] Fewer,
    #[text("Errored boundary")] ErroredTitle,
    #[text("Errors are values: the boundary shows the failure with a retry, and the content again once a retry succeeds.")] ErroredNote,
    #[text("Break the server")] BreakServer,
    #[text("Fetching…")] Fetching,
    #[text("Profile loaded (attempt {0})")] Profile(u32),
    #[text("503: profile service unavailable")] Unavailable,
    #[text("Retry")] Retry,
    #[text("On settled")] SettledTitle,
    #[text("Runs once, after the layout that placed the card: it reads the box's width then. Resize the window: the live width moves, the measured one does not.")] SettledNote,
    #[text("Measured after first layout: {0} px")] MeasuredAt(u32),
    #[text("Not measured yet")] NotYet,
    #[text("Width now: {0} px")] LiveWidth(u32),
    // Starter data.
    #[text("Milk")] Milk,
    #[text("Bread")] Bread,
    #[text("Ada")] Ada,
    #[text("Grace")] Grace,
    #[text("Alan")] Alan,
    #[text("Edsger")] Edsger,
    #[text("Barbara")] Barbara,
}

use ReactiveMsg as M;
use crate::round;

/// Simulated network latency, in milliseconds.
const LATENCY: f64 = 900.0;

#[view]
pub fn page<'b>(cx: &mut rx::Ui<'b>) {
    use crate::ui::rx::heading;
    let action = optimistic_list(cx);
    let index = leaderboard(cx);
    let repeat = repeat_card(cx);
    let errored = errored_card(cx);
    let settled = settled_card(cx);
    let column = |a: rx::Element<'b>, b: rx::Element<'b>| rx::div().gap_4().child(a).child(b);
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Subtitle))
        .child(rx::row().gap_4().items_start().flex_wrap()
            .child(column(action, repeat).flex_1().flex_basis(px(340.0)))
            .child(column(index, errored).child(settled).flex_1().flex_basis(px(340.0))))
}

/// A shopping list on a slow server: `Ui::action` with `Ui::optimistic`.
fn optimistic_list<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Button, Switch, spinner};
    use rx::components::TextInput;
    // The server's copy, and the resource that reads it.
    let server: &'b RefCell<Vec<String>> = cx.alloc_owned(RefCell::new(vec![craft_ui::strings::text(&M::Milk), craft_ui::strings::text(&M::Bread)]));
    let list = cx.resource(|_| (), move |()| async move { sleep(LATENCY / 2.0).await; server.borrow().clone() });
    // What shows: the server's list, or an action's optimistic one.
    let shown = cx.optimistic(move |cx| cx[list.value].clone().unwrap_or_default());
    // A flag the action co-writes: true while it runs, back by itself after.
    let saving = cx.optimistic(|_| false);
    let draft = cx.input(String::new());
    let fails = cx.input(false);
    let rejected = cx.input(None::<String>);
    let add = move |cx: &mut rx::Ui<'b>| {
        let text = cx[draft].trim().to_string();
        if text.is_empty() { return; }
        cx[draft] = String::new();
        cx[rejected] = None;
        let failing = cx[fails];
        cx.action(move |cx| {
            let mut next = cx[shown].clone();
            next.push(text.clone());
            cx.set_optimistic(shown, next);
            cx.set_optimistic(saving, true);
            async move {
                sleep(LATENCY).await;
                if failing { return Err(craft_ui::strings::text(&M::Refused)); }
                server.borrow_mut().push(text);
                Ok(())
            }
        }, move |cx, saved: Result<(), String>| match saved {
            // The action waits for the reload: the list goes straight from
            // the optimistic one to the server's.
            Ok(()) => list.reload(cx),
            Err(why) => cx[rejected] = Some(why),
        });
    };
    let rows = rx::div().gap_1().child(for_each(move |cx| cx[shown].clone()).key(|item: &String| item.clone()).row(move |rx::Row { item, .. }| {
        // Not on the server yet: dimmed.
        macro_rules! on_server { ($cx:ident) => { $cx[list.value].as_ref().is_some_and(|items| items.contains(&$cx[item])) } }
        rx::row().items_center().gap_2().py_1()
            .style_with(move |cx, s| s.opacity(if on_server!(cx) { 1.0 } else { 0.5 }))
            .child(rx::icon(IconName::CircleCheck).size_4().style_with(move |cx, s| if on_server!(cx) { s.text_color(colors().success) } else { s.text_color(colors().muted_foreground) }))
            .child(rx::div().text_sm().child(rx::text(move |cx| Text::data(cx[item].clone()))))
            .into()
    }));
    card()
        .child(card_title(M::ActionTitle, rx::row().items_center().gap_2()
            .child(rx::show(move |cx| cx[saving]).then_element(|_| spinner().size(Axes::BOTH, px(14.0))))
            .child(caption(rx::text(move |cx| if cx[saving] { M::Saving } else { M::Synced })))))
        .child(rows)
        .child(rx::row().items_center().gap_2()
            .child(rx::div().min_w_0().flex_1().child(TextInput::new(draft).id(Rx::Draft)
                .placeholder(M::WhatToAdd).label(M::NewItem).with_size(Size::Large).on_submit(move |cx| add(cx))))
            .child(Button::new(M::Add).id(Rx::Add).icon(IconName::Plus).primary().with_size(Size::Large).on_click(add)))
        .child(Switch::new(fails).id(Rx::Fails).label(M::ServerFails))
        .child(rx::show(move |cx| cx[rejected].is_some()).then_element(move |_| rx::row().items_center().gap_2()
            .child(rx::icon(IconName::CircleAlert).size_4().text_color(colors().danger))
            .child(rx::div().text_sm().child(rx::text(move |cx| M::Rejected(cx[rejected].clone().unwrap_or_default()))))))
        .child(caption(rx::label(M::ActionNote)))
}

/// A leaderboard sorted by score: each row's rank is its `Row::index`.
fn leaderboard<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Avatar, Button};
    let players = cx.input(vec![(craft_ui::strings::text(&M::Ada), 920u32), (craft_ui::strings::text(&M::Grace), 870), (craft_ui::strings::text(&M::Alan), 810), (craft_ui::strings::text(&M::Edsger), 760), (craft_ui::strings::text(&M::Barbara), 700)]);
    let round = cx.input(0u32);
    let shuffle = move |cx: &mut rx::Ui<'b>| {
        // New scores each round (the same round gives the same scores), and
        // the last player jumps to the lead: the order and the points change.
        cx[round] += 1;
        let r = cx[round];
        let n = cx[players].len();
        for (i, player) in cx[players].iter_mut().enumerate() {
            let noise = (r.wrapping_mul(2654435761) ^ (i as u32).wrapping_mul(40503)) % 120;
            player.1 = 500 + noise * 3 + i as u32;
        }
        let last = cx[players].iter().enumerate().min_by_key(|(_, p)| p.1).map_or(n - 1, |(i, _)| i);
        cx[players][last].1 = 900 + r % 90;
    };
    let ranked = move |cx: &rx::Ctx<'b>| { let mut v = cx[players].clone(); v.sort_by(|a, b| b.1.cmp(&a.1)); v };
    let rows = rx::div().gap_1().child(for_each(ranked).key(|p: &(String, u32)| p.0.clone()).row_element(move |rx::Row { cx, item, index, .. }| {
        let name = cx.untracked(item).0.clone();
        rx::row().items_center().gap_2().px_2().py_1p5().rounded_md()
            .style_with(move |cx, s| if cx[index] == 0 { s.bg(colors().primary.opacity(0.10)) } else { s })
            .child(rx::div().w(px(28.0)).text_sm().font_semibold().tabular_nums()
                .style_with(move |cx, s| if cx[index] == 0 { s.text_color(colors().foreground).font_semibold() } else { s.text_color(colors().muted_foreground) })
                .child(rx::text(move |cx| M::Rank(cx[index] as u32 + 1))))
            .child(Avatar::new().name(Text::data(&name)).with_size(Size::Small))
            .child(rx::label(Text::data(&name)).text_sm().font_medium().min_w_0().flex_1())
            .child(rx::text(move |cx| M::Points(cx[item].1)).text_sm().font_medium().tabular_nums())
    }));
    card()
        .child(card_title(M::IndexTitle, Button::new(M::Shuffle).id(Rx::Shuffle).outline().with_size(Size::Small).on_click(shuffle)))
        .child(rows)
        .child(caption(rx::label(M::IndexNote)))
}

/// A star rating and a skeleton list, both lists by position (`for_each` over `0..n`).
fn repeat_card<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Button, skeleton};
    let rating = cx.input(3usize);
    let bars = cx.input(3usize);
    let stars = rx::row().items_center().gap_1().child(rx::for_each(|_| 0..5usize).row_element(move |rx::Row { cx, item, .. }| {
        let i = *cx.untracked(item);
        rx::button().id(Rx::Star(i)).size_8().items_center().justify_center().rounded_md()
            .hover(|s| s.bg(colors().accent))
            .aria_label(M::Rating(i + 1))
            .on(Click, move |cx, _| cx[rating] = i + 1)
            .child(rx::icon(IconName::Star).size(Axes::BOTH, px(22.0))
                .style_with(move |cx, s| if i < cx[rating] { s.text_color(colors().warning) } else { s.text_color(colors().muted_foreground) }))
    }));
    let skeletons = rx::div().gap_2().child(rx::for_each(move |cx| 0..cx[bars]).row(|rx::Row { cx, item, .. }| {
        let i = *cx.untracked(item);
        // Each a little shorter than the one above.
        skeleton().h_3().w(relative(1.0 - (i % 4) as f32 * 0.15)).into()
    }));
    card()
        .child(card_title(M::RepeatTitle, rx::div().text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::Rating(cx[rating])))))
        .child(stars)
        .child(skeletons)
        .child(rx::row().gap_2()
            .child(Button::new(M::Fewer).id(Rx::Fewer).outline().with_size(Size::Small).disabled(move |cx| cx[bars] == 0).on_click(move |cx| cx[bars] = cx[bars].saturating_sub(1)))
            .child(Button::new(M::More).id(Rx::More).outline().with_size(Size::Small).disabled(move |cx| cx[bars] >= 8).on_click(move |cx| cx[bars] += 1)))
        .child(caption(rx::label(M::RepeatNote)))
}

/// A profile fetch behind `show` over a `Result`, which a switch can break.
fn errored_card<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Button, Switch, spinner};
    let broken = cx.input(true);
    let attempt = cx.input(1u32);
    let profile = cx.resource(move |cx| (cx[attempt], cx[broken]), |(attempt, broken)| async move {
        sleep(LATENCY).await;
        if broken { Err(Text::from(M::Unavailable)) } else { Ok(Text::from(M::Profile(attempt))) }
    });
    let pending = profile.pending;
    let value = profile.value;
    let body = rx::show(move |cx| cx[value].clone().unwrap_or_else(|| Ok(Text::from(M::Fetching))))
        .then_element(move |rx::Row { item, .. }| rx::row().items_center().gap_2()
            .child(rx::show(move |cx| cx[value].is_some())
                .then_element(|_| rx::icon(IconName::CircleCheck).size_4().text_color(colors().success)))
            .child(rx::text(move |cx| cx[item].clone()).text_sm()))
        .otherwise_element(move |rx::Row { item, .. }| rx::div().gap_2()
            .child(rx::row().items_center().gap_2()
                .child(rx::icon(IconName::CircleAlert).size_4().text_color(colors().danger))
                .child(rx::text(move |cx| cx[item].clone()).text_sm()))
            .child(rx::row().child(Button::new(M::Retry).id(Rx::Retry).outline().with_size(Size::Small)
                .loading_by(pending).on_click(move |cx| cx[attempt] += 1))));
    card()
        .child(card_title(M::ErroredTitle, rx::show(move |cx| cx[pending]).then_element(|_| spinner().size(Axes::BOTH, px(14.0)))))
        .child(body)
        .child(Switch::new(broken).id(Rx::Break).label(M::BreakServer))
        .child(caption(rx::label(M::ErroredNote)))
}

/// A box measured once, after the layout that placed it.
fn settled_card<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    let bounds = cx.bounds_cell();
    let measured = cx.input(None::<f32>);
    cx.on_settled(move |cx| { let width = cx[bounds].width; cx[measured] = Some(width); });
    card()
        .child(card_title(M::SettledTitle, rx::View::empty()))
        .child(rx::div().id(Rx::Measured).h(px(36.0)).rounded_md()
            .bg(linear_gradient(90.0, colors().primary, colors().info)).bounds(bounds))
        .child(rx::div().text_sm().font_medium().child(rx::text(move |cx| match cx[measured] {
            Some(width) => Text::from(M::MeasuredAt(round(width) as u32)),
            None => Text::from(M::NotYet),
        })))
        .child(rx::div().text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::LiveWidth(round(cx[bounds].width) as u32))))
        .child(caption(rx::label(M::SettledNote)))
}
