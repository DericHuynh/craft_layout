//! Async data, after Solid 2.0: a paginated fetch held by `loading` until
//! its first page lands, refetches shown with `is_pending`, a flaky request
//! caught by `errored` with a retry, and an optimistic "like".

use crate::ui::{caption, card, card_title, heading};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::prelude::*;

/// Simulated network latency, in milliseconds.
const LATENCY: f64 = 700.0;

const NAMES: [&str; 12] = ["Ada Lovelace", "Alan Turing", "Grace Hopper", "Edsger Dijkstra", "Barbara Liskov", "Donald Knuth", "Margaret Hamilton", "Ken Thompson", "Frances Allen", "John McCarthy", "Radia Perlman", "Leslie Lamport"];

#[derive(Clone, Debug, Default, PartialEq)]
struct Person {
    name: &'static str,
    commits: u32,
}

/// A page of people, as a server would send it.
async fn fetch_people(page: usize) -> Vec<Person> {
    sleep(LATENCY).await;
    (0..4).map(|i| page * 4 + i).map(|n| Person { name: NAMES[n % NAMES.len()], commits: (n as u32 * 37 + 11) % 400 }).collect()
}

pub fn page<'a>(cx: Cx<'a>) -> View<'a> {
    v_flex()
        .gap_6()
        .child(heading("Async data", "Values that arrive later: the first load waits behind a boundary, refetches keep the old data on screen, and failures fall back."))
        .child(h_flex().gap_4().items_start().child(people(cx)).child(v_flex().gap_4().w(px(340.0)).child(flaky(cx)).child(likes(cx))))
        .into_view()
}

fn people<'a>(cx: Cx<'a>) -> Div<'a> {
    let page = cx.signal(0usize);
    let people = cx.async_memo(move || fetch_people(page.get()));
    let pending = move || is_pending(|| people.with(|_| ()));
    card()
        .flex_1()
        .child(card_title("Contributors", dynamic(move || pending().then(|| Spinner::new().size(px(14.0))))))
        .child(
            loading(move |_| {
                v_flex()
                    .gap_1()
                    .reactive(move |s| s.opacity(if pending() { 0.5 } else { 1.0 }))
                    .child(for_each(move || people.get(), |person| person.name, |_, person, _| person_row(person)))
                    .into_view()
            })
            .fallback(|_| v_flex().gap_3().children((0..4).map(|_| h_flex().gap_3().child(Skeleton::new().size_8().rounded_full()).child(Skeleton::new().h_4().flex_1()))).into_view()),
        )
        .child(
            h_flex()
                .justify_between()
                .child(caption(move || format!("Page {}", page.get() + 1)))
                .child(
                    h_flex()
                        .gap_2()
                        .child(Button::new("prev").icon(IconName::ChevronLeft).outline().small().disabled(move || page.get() == 0).on_click(move |_| page.set_with(|page| page.saturating_sub(1))))
                        .child(Button::new("next").icon(IconName::ChevronRight).outline().small().on_click(move |_| page.set_with(|page| page + 1)))
                        .child(Button::new("reload").label("Refresh").icon(IconName::Refresh).ghost().small().on_click(move |_| cx.spawn(refresh(|| people.with(|_| ()))))),
                ),
        )
}

fn person_row<'a>(person: &'a ReadSignal<Person>) -> View<'a> {
    let name = person.with_untracked(|person| person.name);
    h_flex()
        .gap_3()
        .py_1()
        .child(Avatar::new().name(name).small())
        .child(v_flex().flex_1().child(div().text_sm().font_medium().child(name)).child(caption(move || format!("{} commits", person.with(|person| person.commits)))))
        .into_view()
}

/// A request that fails every other attempt, behind an `errored` boundary.
fn flaky<'a>(cx: Cx<'a>) -> Div<'a> {
    let attempt = cx.signal(1u32);
    let status = cx.try_async_memo(move || {
        let attempt = attempt.get();
        async move {
            sleep(LATENCY).await;
            if attempt % 2 == 0 { Err("the server answered 503") } else { Ok(format!("Attempt {attempt} succeeded")) }
        }
    });
    card()
        .child(card_title("Flaky endpoint", Tag::warning().child("50% errors")))
        .child(
            errored(move |_| {
                loading(move |_| {
                    v_flex()
                        .gap_1()
                        .child(h_flex().gap_2().child(Icon::new(IconName::CircleCheck).size(px(16.0)).text_color(rgb(0x16a34a))).child(text(move || status.get()).text_sm()))
                        .into_view()
                })
                .fallback(|_| h_flex().gap_2().child(Spinner::new().size(px(14.0))).child(caption("Requesting…")).into_view())
                .into_view()
            })
            .fallback(move |_, error, reset| {
                v_flex()
                    .gap_2()
                    .child(h_flex().gap_2().child(Icon::new(IconName::CircleAlert).size(px(16.0)).text_color(rgb(0xdc2626))).child(text(String::from(error)).text_sm()))
                    .child(Button::new("retry").label("Retry").small().outline().on_click(move |_| {
                        attempt.set_with(|attempt| attempt + 1);
                        reset();
                    }))
                    .into_view()
            }),
        )
        .child(Button::new("fail").label("Request again").ghost().small().on_click(move |_| attempt.set_with(|attempt| attempt + 1)))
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
        .child(card_title("Optimistic update", caption(move || if like.pending() { "Saving…" } else { "Saved" })))
        .child(
            h_flex()
                .gap_3()
                .child(Button::new("like").label("Like").icon(IconName::Heart).primary().loading(move || like.pending()).on_click(move |_| like.run(())))
                .child(div().text_xl().font_bold().child(text(move || format!("{}", shown.get())))),
        )
        .child(caption("The number moves before the server answers; the button waits for it."))
}
