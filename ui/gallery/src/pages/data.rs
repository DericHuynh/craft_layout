//! Async data, after Solid 2.0: a paginated fetch held by `loading` until
//! its first page lands, refetches shown with `is_pending`, a flaky request
//! caught by `show(..).otherwise(..)` over a `Result`, with a retry, and an optimistic "like".

use craft_ui::tasks::sleep;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use craft_ui::components::{IconName, Size};
use craft_ui::prelude::*;
use craft_ui::rx;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Prev,
    Next,
    Reload,
    Retry,
    Fail,
    Like,
}

impl Names<kind::Id> for Ids {}

/// What the Async data page says, and the people its server sends.
#[messages]
pub enum DataMsg {
    #[text("Async data")] Title,
    #[text("Values that arrive later: the first load waits behind a boundary, refetches keep the old data on screen, and failures fall back.")] Subtitle,
    #[text("Contributors")] Contributors,
    #[text("Page {0}")] Page(usize),
    #[text("Refresh")] Refresh,
    #[text("{0} commits")] Commits(u32),
    #[text("the server answered 503")] ServerError,
    #[text("Attempt {0} succeeded")] Succeeded(u32),
    #[text("Flaky endpoint")] Flaky,
    #[text("50% errors")] HalfErrors,
    #[text("Requesting…")] Requesting,
    #[text("Retry")] Retry,
    #[text("Request again")] RequestAgain,
    #[text("Optimistic update")] Optimistic,
    #[text("Saving…")] Saving,
    #[text("Saved")] Saved,
    #[text("Like")] Like,
    #[text("{0}")] Count(u32),
    #[text("The number moves before the server answers; the button waits for it.")] MovesFirst,
    #[text("Ada Lovelace")] Ada,
    #[text("Alan Turing")] Alan,
    #[text("Grace Hopper")] Grace,
    #[text("Edsger Dijkstra")] Edsger,
    #[text("Barbara Liskov")] Barbara,
    #[text("Donald Knuth")] Donald,
    #[text("Margaret Hamilton")] Margaret,
    #[text("Ken Thompson")] Ken,
    #[text("Frances Allen")] Frances,
    #[text("John McCarthy")] John,
    #[text("Radia Perlman")] Radia,
    #[text("Leslie Lamport")] Leslie,
}

use DataMsg as M;


/// Simulated network latency, in milliseconds.
const LATENCY: f64 = 700.0;

const NAMES: [DataMsg; 12] = [M::Ada, M::Alan, M::Grace, M::Edsger, M::Barbara, M::Donald, M::Margaret, M::Ken, M::Frances, M::John, M::Radia, M::Leslie];

#[derive(Clone, Debug, Default, PartialEq)]
struct Person {
    name: String,
    commits: u32,
}

/// A page of people, as a server would send it.
async fn fetch_people(page: usize) -> Vec<Person> {
    sleep(LATENCY).await;
    (0..4).map(|i| page * 4 + i).map(|n| Person { name: craft_ui::strings::text(&NAMES[n % NAMES.len()].clone()), commits: (n as u32 * 37 + 11) % 400 }).collect()
}

/// The page on the new API (`craft_ui::rx`): server state is a resource
/// (a value cell and a pending cell, refetched when its key changes), and
/// an optimistic update a handler writing the cell before its task lands.
pub fn page<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    use crate::ui::rx::heading;
    let people = people(cx);
    let side = rx::div().gap_4().child(flaky(cx)).child(likes(cx));
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Subtitle))
        // Side by side, or stacked on a narrow screen.
        // Beside each other the side column keeps about its 340 px (the list
        // takes nearly all the room left); stacked, each fills its line.
        .child(rx::row().gap_4().items_start().flex_wrap().item(people.min_w(px(300.0)), |it| it.grow(1000.0)).item(side, |it| it.flex_1().flex_basis(px(340.0))))
        .into()
}

fn people<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Button, skeleton, spinner};
    let page = cx.input(0usize);
    let people = cx.resource(move |cx| cx[page], fetch_people);
    let (value, pending) = (people.value, people.pending);
    // Until the first page lands: placeholders.
    let fallback = rx::show(move |cx| cx[value].is_none()).then(|_| {
        let mut rows = rx::div().gap_3();
        for _ in 0..4 {
            rows = rows.child(rx::row().items_center().gap_3().child(skeleton().size_8().rounded_full()).item(skeleton().h_4(), |it| it.flex_1()));
        }
        rows.into()
    });
    let list = rx::div().gap_1()
        // A refetch keeps the old page on screen, dimmed.
        .style_with(move |cx, s| s.opacity(if cx[pending] { 0.5 } else { 1.0 }))
        .child(for_each(move |cx| cx[value].clone().unwrap_or_default()).key(|person: &Person| person.name.clone()).row(|row| person_row(row.cx[row.item].clone(), row.item)));
    card()
        .child(card_title(M::Contributors, rx::show(move |cx| cx[pending]).then(|_| spinner().size(Axes::BOTH, px(14.0)).into())))
        .child(fallback)
        .child(list)
        .child(
            rx::row().items_center()
                .justify_between()
                .child(caption(rx::text(move |cx| M::Page(cx[page] + 1))))
                .child(
                    rx::row().items_center()
                        .gap_2()
                        .child(Button::icon_only(IconName::ChevronLeft, KitMessage::Previous).id(Ids::Prev).outline().with_size(Size::Small).disabled(move |cx| cx[page] == 0).on_click(move |cx| cx[page] = cx[page].saturating_sub(1)))
                        .child(Button::icon_only(IconName::ChevronRight, KitMessage::Next).id(Ids::Next).outline().with_size(Size::Small).on_click(move |cx| cx[page] += 1))
                        .child(Button::new(M::Refresh).id(Ids::Reload).icon(IconName::Refresh).ghost().with_size(Size::Small).on_click(move |cx| people.reload(cx))),
                ),
        )
}

fn person_row<'c>(person: Person, cell: &'c rx::Input<'static, Person>) -> rx::View<'c> {
    use crate::ui::rx::caption;
    use rx::components::Avatar;
    rx::row().items_center()
        .gap_3()
        .py_1()
        .child(Avatar::new().name(Text::data(&person.name)).with_size(Size::Small))
        .item(rx::div().child(rx::div().text_sm().font_medium().child(rx::label(Text::data(&person.name)))).child(caption(rx::text(move |cx| M::Commits(cx[cell].commits)))), |it| it.flex_1())
        .into()
}

/// A request that fails every other attempt; a failure shows with a retry.
fn flaky<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Button, Tag, spinner};
    let attempt = cx.input(1u32);
    let status = cx.resource(move |cx| cx[attempt], |attempt| async move {
        sleep(LATENCY).await;
        if attempt % 2 == 0 { Err(Text::from(M::ServerError)) } else { Ok(Text::from(M::Succeeded(attempt))) }
    });
    let value = status.value;
    // A row per case (waiting, succeeded, failed): rebuilt when the case
    // changes, its item following the value within a case.
    let case = |v: &Option<Result<Text, Text>>| match v { None => 0u8, Some(Ok(_)) => 1, Some(Err(_)) => 2 };
    let body = for_each(move |cx| { let v = cx[value].clone(); vec![(case(&v), v)] }).pairs().row(move |row| {
        match row.cx[row.item].clone() {
            None => rx::row().items_center().gap_2().child(spinner().size(Axes::BOTH, px(14.0))).child(caption(rx::label(M::Requesting))).into(),
            Some(Ok(_)) => rx::row().items_center().gap_2()
                .child(rx::icon(IconName::CircleCheck).size(Axes::BOTH, px(16.0)).text_color(rgb(0x16a34a)))
                .child(rx::div().text_sm().child(rx::text(move |cx| match &cx[value] { Some(Ok(s)) => s.clone(), _ => Text::default() })))
                .into(),
            Some(Err(error)) => rx::div().gap_2()
                .child(rx::row().items_center().gap_2().child(rx::icon(IconName::CircleAlert).size(Axes::BOTH, px(16.0)).text_color(rgb(0xdc2626))).child(rx::div().text_sm().child(rx::label(error))))
                .child(rx::row().child(Button::new(M::Retry).id(Ids::Retry).with_size(Size::Small).outline().on_click(move |cx| cx[attempt] += 1)))
                .into(),
        }
    });
    card()
        .child(card_title(M::Flaky, Tag::new(M::HalfErrors).warning()))
        .child(body)
        .child(rx::row().child(Button::new(M::RequestAgain).id(Ids::Fail).ghost().with_size(Size::Small).on_click(move |cx| cx[attempt] += 1)))
}

/// An optimistic like: the count moves at once, and settles on the
/// server's answer when the request ends.
fn likes<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::Button;
    let server = cx.input(41u32);
    let shown = cx.input(41u32);
    let saving = cx.input(false);
    card()
        .child(card_title(M::Optimistic, caption(rx::text(move |cx| if cx[saving] { M::Saving } else { M::Saved }))))
        .child(
            rx::row().items_center()
                .gap_3()
                .child(Button::new(M::Like).id(Ids::Like).icon(IconName::Heart).primary().loading(move |cx| cx[saving]).on_click(move |cx| {
                    cx[shown] += 1;
                    cx[saving] = true;
                    cx.task(sleep(LATENCY), move |cx, ()| { cx[server] += 1; cx[shown] = cx[server]; cx[saving] = false; });
                }))
                .child(rx::div().text_xl().font_bold().child(rx::text(move |cx| M::Count(cx[shown]))))
        )
        .child(caption(rx::label(M::MovesFirst)))
}
