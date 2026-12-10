//! `for_each_in` over a selection reads the keys that changed (a delta
//! region): checked against `for_each` over the same keys (the whole list
//! compared), through random inserts, removals, edits that move an entry,
//! and changes to what a filter or a sort reads; the rows' indices too.
//! Template rows (`template`) and those built per row of a template are
//! checked the same way.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test.

use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use craft_ui::rx::{Row, View};

/// How the delta list builds its rows.
#[derive(Clone, Copy, PartialEq)]
enum Rows { Own, Template, Fallback }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Step, Delta, Full }
impl Names<kind::Id> for Ids {}

/// Rows as `"<tag> <index> <key>:<value>"` in document order, per list.
fn lists(app: &Harness) -> (Vec<String>, Vec<String>) {
    let texts = app.texts();
    let pick = |tag: &str| texts.iter().filter(|t| t.starts_with(tag)).map(|t| t[tag.len()..].to_string()).collect::<Vec<_>>();
    (pick("D "), pick("F "))
}

fn xorshift(s: &mut u64) -> u64 { *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17; *s }

fn run(seed: u64, steps: usize, grouped: bool) { run_with(seed, steps, grouped, Rows::Own) }

fn run_with(seed: u64, steps: usize, grouped: bool, rows: Rows) { run_sized(seed, steps, grouped, rows, (12, 20)) }

/// `size`: the keys at the start, and how many keys the steps draw from.
fn run_sized(seed: u64, steps: usize, grouped: bool, rows: Rows, size: (u32, u32)) {
    let mut app = Harness::rx(400.0, 4000.0, move |cx| {
        let items = cx.keyed::<u32, i32>();
        for k in 0..size.0 { cx.insert(items, k, (k as i32 * 7) % 10); }
        let rng = cx.input(seed);
        let cut = cx.input(3i32);
        let desc = cx.input(false);
        let kept = cx.filter(items, move |cx, v| *v >= cx[cut]);
        let sorted = cx.sort_by(kept, move |cx, v| if cx[desc] { -*v } else { *v });
        let groups = cx.group_by(sorted, |_, v| *v % 2 == 0);
        // A template's rows have no index: they show key and value.
        let delta: View<'_> = if rows == Rows::Template {
            for_each_in(sorted).template(|Template { item, .. }| text(move |cx| Text::data(format!("D {}:{}", item.key(), cx[item])))
                .style_with(move |cx, s| if cx[item] % 2 == 0 { s.font_bold() } else { s }).into())
        } else if rows == Rows::Fallback {
            // A component: built per row.
            for_each_in(sorted).template(|Template { item, .. }| column().child(text(move |cx| Text::data(format!("D {}:{}", item.key(), cx[item]))))
                .child(Button::new(Text::fixed("x")).on_click(move |cx| { let _ = item.key(); let _ = cx; })).into())
        } else if grouped {
            for_each_in(groups.group(true)).row(|EntryRow { cx: _, item, index, .. }| text(move |cx| Text::data(format!("D {} {}:{}", cx[index], item.key(), cx[item]))).into())
        } else {
            for_each_in(sorted).row(|EntryRow { cx: _, item, index, .. }| text(move |cx| Text::data(format!("D {} {}:{}", cx[index], item.key(), cx[item]))).into())
        };
        column()
            .child(Button::new(Text::fixed("Step")).id(Ids::Step).on_click(move |cx| {
                let mut s = cx[rng];
                let r = xorshift(&mut s);
                cx[rng] = s;
                let key = (r >> 8) as u32 % size.1;
                let value = ((r >> 20) % 10) as i32;
                match r % 7 {
                    0 | 1 => { cx.insert(items, key, value); }
                    2 => { cx.remove(items, &key); }
                    3 | 4 => if let Some(v) = cx.get_mut(items, &key) { *v = value },
                    5 => cx[cut] = value % 6,
                    _ => cx[desc] = !cx[desc],
                }
            }))
            .child(column().id(Ids::Delta).child(delta))
            .child(column().id(Ids::Full).child(for_each(move |cx| -> Vec<u32> {
                let keys = sorted.keys(cx);
                if grouped { keys.into_iter().filter(|k| cx.get(items, k).is_some_and(|v| v % 2 == 0)).collect() } else { keys }
            }).key(|k: &u32| *k).row(move |Row { cx: _, item, index, .. }| {
                text(move |cx| {
                    let value = cx.get(items, &cx[item]).copied().unwrap_or(-1);
                    Text::data(if rows == Rows::Own { format!("F {} {}:{}", cx[index], cx[item], value) } else { format!("F {}:{}", cx[item], value) })
                }).into()
            })))
            .into()
    });
    for step in 0..steps {
        let (d, f) = lists(&app);
        assert_eq!(d, f, "seed {seed}, step {step}: the delta region's rows differ from the whole list's");
        app.click(Ids::Step);
    }
}

#[test]
fn a_delta_region_follows_a_sorted_filter() {
    for seed in [1, 7, 42, 99, 1234] { run(seed, 150, false); }
}

#[test]
fn a_delta_region_follows_a_group() {
    for seed in [3, 11, 77] { run(seed, 150, true); }
}

#[test]
fn template_rows_follow_a_sorted_filter() {
    for seed in [1, 7, 42] { run_with(seed, 150, false, Rows::Template); }
}

#[test]
fn a_template_with_a_component_is_built_per_row() {
    for seed in [5, 13] { run_with(seed, 100, false, Rows::Fallback); }
}

/// A list long enough to keep its rows' places in several runs: each
/// row's index, read as the rows above it come and go, is its place.
#[test]
fn a_long_delta_region_keeps_its_indices() {
    for seed in [2, 31] { run_sized(seed, 60, false, Rows::Own, (400, 500)); }
    run_sized(5, 40, true, Rows::Own, (400, 500));
}
