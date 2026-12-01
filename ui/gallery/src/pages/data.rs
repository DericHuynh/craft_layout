//! Async data, after Solid 2.0: a paginated fetch held by `loading` until
//! its first page lands, refetches shown with `is_pending`, a flaky request
//! caught by `errored` with a retry, and an optimistic "like".

use crate::ui::{caption, card, card_title, heading, t};
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::prelude::*;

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

impl craft_ui::name::IdKey for Ids {}

craft_ui::messages! {
/// What the Async data page says, and the people its server sends.
pub enum DataMsg in data_msg_views {
    Title => "Async data",
    Subtitle => "Values that arrive later: the first load waits behind a boundary, refetches keep the old data on screen, and failures fall back.",
    Contributors => "Contributors",
    Page(usize) => "Page {0}",
    Refresh => "Refresh",
    Commits(u32) => "{0} commits",
    ServerError => "the server answered 503",
    Succeeded(u32) => "Attempt {0} succeeded",
    Flaky => "Flaky endpoint",
    HalfErrors => "50% errors",
    Requesting => "Requesting…",
    Retry => "Retry",
    RequestAgain => "Request again",
    Optimistic => "Optimistic update",
    Saving => "Saving…",
    Saved => "Saved",
    Like => "Like",
    Count(u32) => "{0}",
    MovesFirst => "The number moves before the server answers; the button waits for it.",
    Ada => "Ada Lovelace",
    Alan => "Alan Turing",
    Grace => "Grace Hopper",
    Edsger => "Edsger Dijkstra",
    Barbara => "Barbara Liskov",
    Donald => "Donald Knuth",
    Margaret => "Margaret Hamilton",
    Ken => "Ken Thompson",
    Frances => "Frances Allen",
    John => "John McCarthy",
    Radia => "Radia Perlman",
    Leslie => "Leslie Lamport",
}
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
    (0..4).map(|i| page * 4 + i).map(|n| Person { name: t(NAMES[n % NAMES.len()].clone()), commits: (n as u32 * 37 + 11) % 400 }).collect()
}

pub fn page<'a>(cx: Cx<'a>) -> View<'a> {
    column()
        .gap_6()
        .child(heading(msg(M::Title), msg(M::Subtitle)))
        .child(row().gap_4().items_start().item(people(cx), |it| it.flex_1()).child(column().gap_4().w(px(340.0)).child(flaky(cx)).child(likes(cx))))
        .into_view()
}

fn people<'a>(cx: Cx<'a>) -> Div<'a> {
    let page = cx.signal(0usize);
    let people = cx.async_memo(move || fetch_people(page.get()));
    let pending = move || is_pending(|| people.with(|_| ()));
    card()
        .child(card_title(msg(M::Contributors), dynamic(move || pending().then(|| Spinner::new().size(px(14.0))))))
        .child(
            loading(move |_| {
                column()
                    .gap_1()
                    .reactive(move |s| s.opacity(if pending() { 0.5 } else { 1.0 }))
                    .child(for_each(move || people.get(), |person| person.name.clone(), |_, person, _| person_row(person)))
                    .into_view()
            })
            .fallback(|_| column().gap_3().children((0..4).map(|_| row().items_center().gap_3().child(Skeleton::new().size_8().rounded_full()).item(Skeleton::new().h_4(), |it| it.flex_1()))).into_view()),
        )
        .child(
            row().items_center()
                .justify_between()
                .child(caption(move || t(M::Page(page.get() + 1))))
                .child(
                    row().items_center()
                        .gap_2()
                        .child(Button::new().id(Ids::Prev).icon(IconName::ChevronLeft).outline().small().disabled(move || page.get() == 0).on_click(move |_| page.set_with(|page| page.saturating_sub(1))))
                        .child(Button::new().id(Ids::Next).icon(IconName::ChevronRight).outline().small().on_click(move |_| page.set_with(|page| page + 1)))
                        .child(Button::new().id(Ids::Reload).label(msg(M::Refresh)).icon(IconName::Refresh).ghost().small().on_click(move |_| cx.spawn(refresh(|| people.with(|_| ()))))),
                ),
        )
}

fn person_row<'a>(person: &'a ReadSignal<Person>) -> View<'a> {
    let name = person.with_untracked(|person| person.name.clone());
    row().items_center()
        .gap_3()
        .py_1()
        .child(Avatar::new().name(name.clone()).small())
        .item(column().child(column().text_sm().font_medium().child(name)).child(caption(move || t(M::Commits(person.with(|person| person.commits))))), |it| it.flex_1())
        .into_view()
}

/// A request that fails every other attempt, behind an `errored` boundary.
fn flaky<'a>(cx: Cx<'a>) -> Div<'a> {
    let attempt = cx.signal(1u32);
    let status = cx.try_async_memo(move || {
        let attempt = attempt.get();
        async move {
            sleep(LATENCY).await;
            if attempt % 2 == 0 { Err(t(M::ServerError)) } else { Ok(t(M::Succeeded(attempt))) }
        }
    });
    card()
        .child(card_title(msg(M::Flaky), Tag::warning().child(text(msg(M::HalfErrors)))))
        .child(
            errored(move |_| {
                loading(move |_| {
                    column()
                        .gap_1()
                        .child(row().items_center().gap_2().child(Icon::new(IconName::CircleCheck).size(px(16.0)).text_color(rgb(0x16a34a))).child(text(move || status.get()).text_sm()))
                        .into_view()
                })
                .fallback(|_| row().items_center().gap_2().child(Spinner::new().size(px(14.0))).child(caption(msg(M::Requesting))).into_view())
                .into_view()
            })
            .fallback(move |_, error, reset| {
                column()
                    .gap_2()
                    .child(row().items_center().gap_2().child(Icon::new(IconName::CircleAlert).size(px(16.0)).text_color(rgb(0xdc2626))).child(text(String::from(error)).text_sm()))
                    .child(Button::new().id(Ids::Retry).label(msg(M::Retry)).small().outline().on_click(move |_| {
                        attempt.set_with(|attempt| attempt + 1);
                        reset();
                    }))
                    .into_view()
            }),
        )
        .child(Button::new().id(Ids::Fail).label(msg(M::RequestAgain)).ghost().small().on_click(move |_| attempt.set_with(|attempt| attempt + 1)))
}

/// An optimistic like: the count moves at once, and settles on the
/// server's answer when the action's transition ends.
fn likes<'a>(cx: Cx<'a>) -> Div<'a> {
    let server = cx.signal(41u32);
    let shown = cx.optimistic(move || server.get());
    let like = cx.action(move |()| async move {
        shown.update(|likes| *likes += 1);
        sleep(LATENCY).await;
        server.set_with(|likes| likes + 1);
    });
    card()
        .child(card_title(msg(M::Optimistic), caption(move || t(if like.pending() { M::Saving } else { M::Saved }))))
        .child(
            row().items_center()
                .gap_3()
                .child(Button::new().id(Ids::Like).label(msg(M::Like)).icon(IconName::Heart).primary().loading(move || like.pending()).on_click(move |_| like.run(())))
                .child(column().text_xl().font_bold().child(text(move || t(M::Count(shown.get()))))),
        )
        .child(caption(msg(M::MovesFirst)))
}
