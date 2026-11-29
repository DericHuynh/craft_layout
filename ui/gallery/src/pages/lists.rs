//! 10,000 rows in a virtual list: only the rows near the viewport mount,
//! the filter narrows them as you type, and the row density comes from
//! context.

use super::Density;
use crate::ui::{caption, card, heading};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::prelude::*;

const ROWS: u32 = 10_000;
const TEAMS: [&str; 6] = ["Platform", "Design", "Growth", "Infra", "Research", "Support"];

fn title(n: u32) -> String {
    format!("Ticket #{n:05} — {}", TEAMS[n as usize % TEAMS.len()])
}

pub fn page<'a>(cx: Cx<'a>) -> View<'a> {
    let query = cx.signal(String::new());
    // The rows the filter keeps, recomputed only when the query changes.
    let matches = cx.memo(move || query.with(|query| {
        let query = query.to_lowercase();
        (0..ROWS).filter(|&n| query.is_empty() || title(n).to_lowercase().contains(&query)).collect::<Vec<u32>>()
    }));
    let density = cx.expect_context::<Signal<Density>>();

    v_flex()
        .gap_6()
        .child(heading("Virtual list", "Ten thousand rows; only those near the viewport exist. Rows measure themselves, and scrolling stays anchored."))
        .child(
            card()
                .child(
                    h_flex()
                        .gap_3()
                        .child(div().flex_1().child(TextInput::new("filter", query).placeholder("Filter tickets, e.g. infra or 0042").label("Filter")))
                        .child(caption(move || format!("{} of {ROWS}", matches.with(Vec::len)))),
                )
                .child(
                    virtual_list(move || matches.with(Vec::len), 40.0, move |_, index| {
                        let n = matches.with(|matches| matches.get(index).copied()).unwrap_or(0);
                        row(n, density)
                    })
                    .id("tickets")
                    .h(px(460.0))
                    .rounded_md()
                    .border_1()
                    .border_color(colors().border),
                ),
        )
        .into_view()
}

fn row<'a>(n: u32, density: &'a Signal<Density>) -> View<'a> {
    // Every seventh ticket carries a description: rows differ in height.
    let detailed = n % 7 == 0;
    v_flex()
        .px_4()
        .gap_1()
        .border_b_1()
        .border_color(colors().border)
        .reactive(move |s| match density.get() {
            Density::Comfortable => s.py_3(),
            Density::Compact => s.py_1(),
        })
        .when(n % 2 == 1, |row| row.bg(colors().list_even))
        .hover(|s| s.bg(colors().list_hover))
        .child(
            h_flex()
                .gap_3()
                .child(div().flex_1().text_sm().child(title(n)))
                .child(match n % 4 {
                    0 => Tag::success().child("Done"),
                    1 => Tag::info().child("Open"),
                    2 => Tag::warning().child("Review"),
                    _ => Tag::secondary().child("Backlog"),
                }),
        )
        .when(detailed, |row| row.child(caption("Has a longer description, so this row is taller than its neighbors and the list measures it.")))
        .into_view()
}
