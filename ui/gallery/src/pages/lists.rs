//! 10,000 rows in a virtual list: only the rows near the viewport mount,
//! the filter narrows them as you type, and the row density comes from
//! context.

use super::Density;
use crate::ui::{caption, card, heading, t};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::prelude::*;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Filter,
    Tickets,
}

impl craft_ui::name::IdKey for Ids {}

craft_ui::messages! {
/// What the Virtual list page says.
pub enum ListsMsg in lists_msg_views {
    Title => "Virtual list",
    Subtitle => "Ten thousand rows; only those near the viewport exist. Rows measure themselves, and scrolling stays anchored.",
    Ticket(String, Team) => "Ticket #{0} — {1}",
    FilterHint => "Filter tickets, e.g. infra or 0042",
    Filter => "Filter",
    Matches(usize, u32) => "{0} of {1}",
    Done => "Done",
    Open => "Open",
    Review => "Review",
    Backlog => "Backlog",
    Longer => "Has a longer description, so this row is taller than its neighbors and the list measures it.",
}
}

craft_ui::messages! {
/// The teams tickets belong to.
pub enum Team in team_views {
    Platform => "Platform",
    Design => "Design",
    Growth => "Growth",
    Infra => "Infra",
    Research => "Research",
    Support => "Support",
}
}

use ListsMsg as M;


const ROWS: u32 = 10_000;
const TEAMS: [Team; 6] = [Team::Platform, Team::Design, Team::Growth, Team::Infra, Team::Research, Team::Support];

fn title(n: u32) -> String {
    t(M::Ticket(format!("{n:05}"), TEAMS[n as usize % TEAMS.len()].clone()))
}

pub fn page<'a>(cx: Cx<'a>) -> View<'a> {
    let query = cx.signal(String::new());
    // The rows the filter keeps, recomputed only when the query changes.
    let matches = cx.memo(move || query.with(|query| {
        let query = query.to_lowercase();
        (0..ROWS).filter(|&n| query.is_empty() || title(n).to_lowercase().contains(&query)).collect::<Vec<u32>>()
    }));

    column()
        .gap_6()
        .child(heading(msg(M::Title), msg(M::Subtitle)))
        .child(
            card()
                .child(
                    row().items_center()
                        .gap_3()
                        .item(column().child(TextInput::new(query).id(Ids::Filter).placeholder(t(M::FilterHint)).label(t(M::Filter))), |it| it.flex_1())
                        .child(caption(move || t(M::Matches(matches.with(Vec::len), ROWS)))),
                )
                .child(
                    virtual_list(move || matches.with(Vec::len), 40.0, move |_, index| {
                        let n = matches.with(|matches| matches.get(index).copied()).unwrap_or(0);
                        list_row(n)
                    })
                    .id(Ids::Tickets)
                    .h(px(460.0))
                    .rounded_md()
                    .border_1()
                    .border_color(colors().border),
                ),
        )
        .into_view()
}

fn list_row<'a>(n: u32) -> View<'a> {
    // Every seventh ticket carries a description: rows differ in height.
    let detailed = n % 7 == 0;
    column()
        .px_4()
        .gap_1()
        .border_b_1()
        .border_color(colors().border)
        .py_3()
        .when_pref(Density::Compact, |s| s.py_1())
        .when(n % 2 == 1, |row| row.bg(colors().list_even))
        .hover(|s| s.bg(colors().list_hover))
        .child(
            row().items_center()
                .gap_3()
                .item(column().text_sm().child(title(n)), |it| it.flex_1())
                .child(match n % 4 {
                    0 => Tag::success().child(text(msg(M::Done))),
                    1 => Tag::info().child(text(msg(M::Open))),
                    2 => Tag::warning().child(text(msg(M::Review))),
                    _ => Tag::secondary().child(text(msg(M::Backlog))),
                }),
        )
        .when(detailed, |row| row.child(caption(msg(M::Longer))))
        .into_view()
}
