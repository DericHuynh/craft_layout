//! 10,000 rows in a virtual list: only the rows near the viewport mount,
//! the filter narrows them as you type, and the row density comes from
//! context.

use super::Density;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::prelude::*;
use craft_ui::rx;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Filter,
    Tickets,
    Teams,
    Files,
}

impl Names<kind::Id> for Ids {}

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
    Teams => "Teams",
    TeamsHint => "Sections, a search, arrows that move across sections and around the ends.",
    Product => "Product",
    Engineering => "Engineering",
    Chosen => "Chosen",
    NoneChosen => "No team chosen",
    Files => "Files",
    /// A file's name, which is data.
    File(String) => "{0}",
    FilesHint => "Click or Enter opens a folder; Left and Right close and open it.",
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
    craft_ui::strings::text(&M::Ticket(format!("{n:05}"), TEAMS[n as usize % TEAMS.len()].clone()))
}

/// The page on the new API (`craft_ui::rx`).
pub fn page<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    use crate::ui::rx::{caption, card, heading};
    let query = cx.input(String::new());
    // The rows the filter keeps, recomputed only when the query changes.
    let matches = cx.derive(move |cx| {
        let query = cx[query].to_lowercase();
        (0..ROWS).filter(|&n| query.is_empty() || title(n).to_lowercase().contains(&query)).collect::<Vec<u32>>()
    });
    // Keyed by ticket: a row is its ticket's, so narrowing the filter
    // moves rows with their tickets instead of leaving a stale one at its
    // old place.
    let list = for_each(move |cx| cx[matches].clone()).key(|k| *k).virtualized(cx, 40.0, move |row| list_row(row.cx[row.item]))
    .id(Ids::Tickets)
    .h(px(460.0))
    .rounded_md()
    .border_1()
    .border_color(Sides::ALL, colors().border);
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Subtitle))
        .child(rx::row().gap_6().items_start()
            .item(rx::div().child(teams(cx)), |it| it.flex_1())
            .item(rx::div().child(files(cx)), |it| it.flex_1()))
        .child(
            card()
                .child(
                    rx::row().items_center()
                        .gap_3()
                        .item(rx::div().child(rx::components::TextInput::new(query).id(Ids::Filter).placeholder(M::FilterHint).label(M::Filter)), |it| it.flex_1())
                        .child(caption(rx::text(move |cx| M::Matches(cx[matches].len(), ROWS)))),
                )
                .child(list),
        )
        .into()
}

/// A sectioned, searchable list of teams.
fn teams<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{List, ListSection};
    let chosen = cx.input(Some(Team::Design));
    let list = List::labeled(chosen, |_, team: &Team| team.clone())
        .sections(|_| alloc::vec![
            ListSection::titled(M::Product, [Team::Design, Team::Growth, Team::Research]),
            ListSection::titled(M::Engineering, [Team::Platform, Team::Infra, Team::Support]),
        ])
        .searchable()
        .label(M::Teams)
        .id(Ids::Teams);
    card()
        .child(card_title(M::Teams, caption(rx::label(M::TeamsHint))))
        .child(rx::div().max_w(px(360.0)).child(list))
        .child(caption(rx::text(move |cx| match cx[chosen].clone() { Some(team) => Text::from(team), None => Text::from(M::NoneChosen) })))
        .into()
}

/// A file tree; file names are data, passed through a message.
fn files<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Tree, TreeItem};
    let item = |name: &'static str| TreeItem::new(name, M::File(name.into()));
    let chosen = cx.input(Some("view.rs"));
    let tree = Tree::new(chosen, move |_| alloc::vec![
        item("src").children([item("lib.rs"), item("ui").children([item("view.rs"), item("theme.rs")]), item("main.rs")]),
        item("tests").children([item("kit.rs"), item("tree.rs")]),
        item("Cargo.toml"),
        item("README.md"),
    ]).label(M::Files).id(Ids::Files);
    card()
        .child(card_title(M::Files, caption(rx::label(M::FilesHint))))
        .child(tree)
        .into()
}

fn list_row<'b>(n: u32) -> rx::View<'b> {
    use crate::ui::rx::caption;
    use rx::components::Tag;
    // Every seventh ticket carries a description: rows differ in height.
    let detailed = n % 7 == 0;
    let mut row = rx::div()
        .px_4()
        .gap_1()
        .border_b_1()
        .border_color(Sides::ALL, colors().border)
        .py_3()
        .when(env::Pref(Density::Compact), |s| s.py_1())
        .when(State::Hover, |s| s.bg(colors().list_hover))
        .child(
            rx::row().items_center()
                .gap_3()
                .item(rx::div().text_sm().child(rx::label(Text::data(&title(n)))), |it| it.flex_1())
                .child(match n % 4 {
                    0 => Tag::new(M::Done).success(),
                    1 => Tag::new(M::Open).info(),
                    2 => Tag::new(M::Review).warning(),
                    _ => Tag::new(M::Backlog),
                }),
        );
    if n % 2 == 1 { row = row.bg(colors().list_even); }
    if detailed { row = row.child(caption(rx::label(M::Longer))); }
    row.into()
}
