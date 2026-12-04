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
    TicketTable,
}

impl Names<kind::Id> for Ids {}

/// What the Virtual list page says.
#[messages]
pub enum ListsMsg {
    #[text("Virtual list")] Title,
    #[text("Ten thousand rows; only those near the viewport exist. Rows measure themselves, and scrolling stays anchored.")] Subtitle,
    #[text("Ticket #{0} — {1}")] Ticket(String, Team),
    #[text("Filter tickets, e.g. infra or 0042")] FilterHint,
    #[text("Filter")] Filter,
    #[text("{0} of {1}")] Matches(usize, u32),
    #[text("Done")] Done,
    #[text("Open")] Open,
    #[text("Review")] Review,
    #[text("Backlog")] Backlog,
    #[text("Has a longer description, so this row is taller than its neighbors and the list measures it.")] Longer,
    #[text("Teams")] Teams,
    #[text("Sections, a search, arrows that move across sections and around the ends.")] TeamsHint,
    #[text("Product")] Product,
    #[text("Engineering")] Engineering,
    #[text("Chosen")] Chosen,
    #[text("No team chosen")] NoneChosen,
    #[text("Files")] Files,
    #[text("Table")] TableTitle,
    #[text("Press a heading to sort; drag its edge to widen it; arrows move the selection.")] TableHint,
    #[text("Ticket")] TicketColumn,
    #[text("Team")] TeamColumn,
    #[text("Status")] StatusColumn,
    #[text("Tickets")] Tickets,
    /// A ticket's number in the table.
    #[text("#{0}")] Number(String),
    /// A file's name, which is data.
    #[text("{0}")] File(String),
    #[text("Click or Enter opens a folder; Left and Right close and open it.")] FilesHint,
}

/// The teams tickets belong to.
#[messages]
pub enum Team {
    #[text("Platform")] Platform,
    #[text("Design")] Design,
    #[text("Growth")] Growth,
    #[text("Infra")] Infra,
    #[text("Research")] Research,
    #[text("Support")] Support,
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
        .child(table())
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

/// A table of tickets: sortable columns, a selection, widths to drag.
fn table<'b>() -> rx::View<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Table, Tag};
    let status = |n: u32| match n % 4 { 0 => M::Done, 1 => M::Open, 2 => M::Review, _ => M::Backlog };
    rx::view(move |cx| {
        // The tickets, a collection keyed by number.
        let tickets = cx.keyed::<u32, u32>();
        for n in 1..=24u32 { cx.insert(tickets, n, n); }
        card()
            .child(card_title(M::TableTitle, caption(rx::label(M::TableHint))))
            .child(rx::div().h(px(320.0)).rounded_md().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
                .child(Table::new(tickets).label(M::Tickets).id(Ids::TicketTable)
                    .column(|c| c.text(M::TicketColumn, |_, n: &u32| M::Number(format!("{n:05}"))).sort_by_key(|n: &u32| *n).width(px(120.0)).width_range(px(80.0), px(240.0)))
                    .column(|c| c.text(M::TeamColumn, |_, n: &u32| TEAMS[*n as usize % TEAMS.len()].clone()).sort_by_key(|n: &u32| *n as usize % TEAMS.len()).width(px(160.0)))
                    .column(|c| c.view(M::StatusColumn, move |_, n| {
                        let n = *n.key();
                        match n % 4 {
                            0 => Tag::new(status(n)).success().into(),
                            1 => Tag::new(status(n)).info().into(),
                            2 => Tag::new(status(n)).warning().into(),
                            _ => Tag::new(status(n)).into(),
                        }
                    }).sort_by_key(|n: &u32| n % 4).width(px(140.0)))))
            
    })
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
