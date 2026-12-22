//! Windowed lists over selections (`for_each_in(..).virtualized(..)`):
//! the keys that changed go into the list's tree of rows and heights, the
//! window mounts what meets the viewport, and the rows' order, values and
//! indices follow the selection as the whole list does.

use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use craft_ui::rx::{Row, View};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Step, List, Full, Top, Remove, Move, Find }
impl Names<kind::Id> for Ids {}

fn xorshift(s: &mut u64) -> u64 { *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17; *s }

/// Rows as `"<key>:<value>"` (with the index for own-built rows) in
/// document order, per list.
fn lists(app: &Harness) -> (Vec<String>, Vec<String>) {
    let texts = app.texts();
    let pick = |tag: &str| texts.iter().filter(|t| t.starts_with(tag)).map(|t| t[tag.len()..].to_string()).collect::<Vec<_>>();
    (pick("V "), pick("F "))
}

/// The windowed list against the whole list, through random inserts,
/// removals, edits that move entries and changes to what the filter and
/// the sort read; every row fits the viewport, so every row mounts.
fn follows(seed: u64, template: bool, grouped: bool) {
    let mut app = Harness::rx(400.0, 4000.0, move |cx| {
        let items = cx.keyed::<u32, i32>();
        for k in 0..12u32 { cx.insert(items, k, (k as i32 * 7) % 10); }
        let rng = cx.input(seed);
        let cut = cx.input(3i32);
        let desc = cx.input(false);
        let kept = cx.filter(items, move |cx, v| *v >= cx[cut]);
        let sorted = cx.sort_by(kept, move |cx, v| if cx[desc] { -*v } else { *v });
        let groups = cx.group_by(sorted, |_, v| *v % 2 == 0);
        let list: View<'_> = match (template, grouped) {
            (true, _) => for_each_in(sorted).virtualized(20.0).template(cx, |Template { item, .. }| {
                text(move |cx| Text::data(format!("V {}:{}", item.key(), cx[item]))).h(px(20.0)).into()
            }).h(px(1000.0)).into(),
            (false, true) => for_each_in(groups.group(true)).virtualized(20.0).row(cx, |EntryRow { item, index, .. }| {
                text(move |cx| Text::data(format!("V {} {}:{}", cx[index], item.key(), cx[item]))).h(px(20.0)).into()
            }).h(px(1000.0)).into(),
            (false, false) => for_each_in(sorted).virtualized(20.0).row(cx, |EntryRow { item, index, .. }| {
                text(move |cx| Text::data(format!("V {} {}:{}", cx[index], item.key(), cx[item]))).h(px(20.0)).into()
            }).h(px(1000.0)).into(),
        };
        column()
            .child(Button::new(Text::untranslated("Step")).id(Ids::Step).on_click(move |cx| {
                let mut s = cx[rng];
                let r = xorshift(&mut s);
                cx[rng] = s;
                let key = (r >> 8) as u32 % 20;
                let value = ((r >> 20) % 10) as i32;
                match r % 7 {
                    0 | 1 => { cx.insert(items, key, value); }
                    2 => { cx.remove(items, &key); }
                    3 | 4 => if let Some(v) = cx.get_mut(items, &key) { *v = value },
                    5 => cx[cut] = value % 6,
                    _ => cx[desc] = !cx[desc],
                }
            }))
            .child(column().id(Ids::List).child(list))
            .child(column().id(Ids::Full).child(for_each(move |cx| -> Vec<u32> {
                let keys = sorted.keys(cx);
                if grouped { keys.into_iter().filter(|k| cx.get(items, k).is_some_and(|v| v % 2 == 0)).collect() } else { keys }
            }).key(|k: &u32| *k).row(move |Row { cx: _, item, index, .. }| {
                text(move |cx| {
                    let value = cx.get(items, &cx[item]).copied().unwrap_or(-1);
                    Text::data(if template { format!("F {}:{}", cx[item], value) } else { format!("F {} {}:{}", cx[index], cx[item], value) })
                }).into()
            })))
            .into()
    });
    for step in 0..150 {
        let (v, f) = lists(&app);
        assert_eq!(v, f, "seed {seed}, step {step}: the windowed list's rows differ from the whole list's");
        app.click(Ids::Step);
    }
}

#[test]
fn a_windowed_selection_follows_its_changes() {
    for seed in [1, 7, 42, 99] { follows(seed, false, false); }
}

#[test]
fn a_windowed_group_follows_its_changes() {
    for seed in [3, 11] { follows(seed, false, true); }
}

#[test]
fn windowed_template_rows_follow_their_changes() {
    for seed in [1, 7, 42] { follows(seed, true, false); }
}

#[test]
fn a_recycled_drag_source_never_continues_the_previous_gesture() {
    use craft_ui::events::DragData;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    let built = Rc::new(Cell::new(0));
    let offers = Rc::new(RefCell::new(Vec::new()));
    let dropped = Rc::new(RefCell::new(Vec::new()));
    let (builds, sent, received) = (built.clone(), offers.clone(), dropped.clone());
    let mut app = Harness::rx(440., 360., move |cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..500u32 { cx.insert(items, k, k); }
        let ranked = cx.sort_by(items, |_, v| *v);
        let list = for_each_in(ranked).virtualized(24.).template(cx, move |Template { item, .. }| {
            builds.set(builds.get() + 1);
            let sent = sent.clone();
            text(move |_| Text::data(format!("Item {}", item.key()))).h(px(24.))
                .drag_data(move |_| {
                    sent.borrow_mut().push(item.key());
                    DragData::Text(format!("Payload {}", item.key()))
                })
                .into()
        }).id(Ids::List).h(px(240.));
        column().child(list).child(column().h(px(80.)).id(Ids::Full)
            .on(Dropped, move |_, event| if let DragData::Text(data) = &event.data {
                received.borrow_mut().push(data.clone());
            })).into()
    });
    let from = app.bounds("Item 2").center();
    let to = app.bounds(Ids::Full).center();
    app.pointer_down(from).pointer_move((from.0, from.1 + 32.), true);
    assert_eq!(app.texts().iter().filter(|s| *s == "Item 2").count(), 2);
    app.scroll(Ids::List, 24. * 100.);
    assert!(!app.exists("Item 2"), "the old preview left with the source");
    assert!(app.exists("Item 102"));
    app.pointer_move(to, true).pointer_up(to);
    assert!(dropped.borrow().is_empty());
    assert_eq!(offers.borrow().as_slice(), [2]);
    app.drag("Item 102", to);
    assert_eq!(offers.borrow().as_slice(), [2, 102]);
    assert_eq!(dropped.borrow().as_slice(), ["Payload 102"]);
    assert_eq!(built.get(), 1, "scrolling reuses the same template");
}

/// 100,000 entries sorted by rank: a window mounts; scrolling, an entry
/// inserted or removed above the reader, an entry moved, and a jump to a
/// key each touch the rows they change, and the row the reader sees stays.
#[test]
fn a_hundred_thousand_entries_in_a_window() {
    let mut app = Harness::rx(400.0, 600.0, move |cx| {
        let items = cx.keyed::<u32, i64>();
        for k in 0..100_000u32 { cx.insert(items, k, k as i64 * 10); }
        let ranked = cx.sort_by(items, |_, v| *v);
        let next = cx.input(1_000_000u32);
        let list = for_each_in(ranked).virtualized(24.0).template(cx, |Template { item, .. }| {
            text(move |_| Text::data(format!("item {}", item.key()))).h(px(24.0)).into()
        }).id(Ids::List).h(px(480.0));
        let handle = list.handle();
        column()
            .child(Button::new(Text::untranslated("Top")).id(Ids::Top).on_click(move |cx| {
                // A new entry ranked first: above everything shown.
                let k = cx[next];
                cx[next] += 1;
                cx.insert(items, k, -(k as i64));
            }))
            .child(Button::new(Text::untranslated("Remove")).id(Ids::Remove).on_click(move |cx| { cx.remove(items, &10); }))
            .child(Button::new(Text::untranslated("Move")).id(Ids::Move).on_click(move |cx| { if let Some(v) = cx.get_mut(items, &99_999) { *v = -10_000_000; } }))
            .child(Button::new(Text::untranslated("Find")).id(Ids::Find).on_click(move |cx| { handle.scroll_to(cx, &77_777, craft_ui::rx::Align::Start); }))
            .child(text(move |cx| Text::data({ let v = handle.visible(cx); format!("shown {}..{} of {}", v.start, v.end, handle.len(cx)) })).id(Ids::Full))
            .child(list)
            .into()
    });
    let mounted = |app: &Harness| app.texts().iter().filter(|t| t.starts_with("item ")).count();
    assert!(mounted(&app) < 50, "a window mounts: {}", mounted(&app));
    assert_eq!(app.text(Ids::Full), "shown 0..20 of 100000");
    app.scroll(Ids::List, 24.0 * 50_000.0);
    assert!(app.exists("item 50000") && !app.exists("item 0"), "the window follows the scroll");
    let y = app.bounds("item 50005").y;
    app.click(Ids::Top);
    assert!((app.bounds("item 50005").y - y).abs() < 0.5, "an entry ranked above the reader leaves the row in place");
    assert!(app.text(Ids::Full).ends_with("of 100001"));
    app.click(Ids::Remove);
    assert!((app.bounds("item 50005").y - y).abs() < 0.5, "an entry removed above leaves it in place");
    app.click(Ids::Move);
    assert!((app.bounds("item 50005").y - y).abs() < 0.5, "an entry moved from below to above leaves it in place");
    app.click(Ids::Find);
    assert!(app.exists("item 77777"), "the jump mounted the key");
    assert!((app.bounds("item 77777").y - app.bounds(Ids::List).y).abs() < 0.5, "at the top of the list");
    assert!(mounted(&app) < 50, "still a window: {}", mounted(&app));
}

/// Rows of their own height: the layout measures the mounted rows, and the
/// list's content is the measured rows' heights plus the estimate for the
/// rest.
#[test]
fn measured_heights_replace_the_estimate() {
    let app = Harness::rx(400.0, 600.0, move |cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..1000u32 { cx.insert(items, k, k); }
        let all = cx.filter(items, |_, _| true);
        let list = for_each_in(all).virtualized(10.0).row(cx, |EntryRow { item, .. }| {
            text(move |cx| Text::data(format!("item {}", cx[item]))).h(px(30.0)).into()
        }).id(Ids::List).h(px(300.0));
        let tops = list.tops();
        column().child(text(move |cx| Text::data(format!("{}", craft_ui::rx::top(cx, tops, 5)))).id(Ids::Full)).child(list).into()
    });
    assert_eq!(app.text(Ids::Full), "150", "row 5's top from the measured rows above it");
    assert_eq!(app.bounds("item 5").y - app.bounds(Ids::List).y, 150.0);
}

/// Rows filtered out and back keep their measured heights (not the
/// estimate): the list's length in pixels is the same before and after.
#[test]
fn rows_filtered_out_and_back_keep_their_heights() {
    let mut app = Harness::rx(400.0, 600.0, move |cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..400u32 { cx.insert(items, k, k); }
        let odd = cx.input(false);
        let shown = cx.filter(items, move |cx, v| !cx[odd] || v % 2 == 1);
        let list = for_each_in(shown).virtualized(10.0).row(cx, |EntryRow { cx, item, .. }| {
            // Even rows 30 tall, odd rows 50: the estimate is neither.
            let h = if cx[item] % 2 == 0 { 30.0 } else { 50.0 };
            text(move |cx| Text::data(format!("item {}", cx[item]))).h(px(h)).into()
        }).id(Ids::List).h(px(300.0));
        let tops = list.tops();
        column()
            .child(Button::new(Text::untranslated("Odd")).id(Ids::Top).on_click(move |cx| cx[odd] = !cx[odd]))
            .child(text(move |cx| Text::data(format!("{}", craft_ui::rx::top(cx, tops, 399)))).id(Ids::Full))
            .child(list).into()
    });
    // Every row measured once: scrolled through to the end and back.
    for _ in 0..90 { app.scroll(Ids::List, 200.0); }
    for _ in 0..90 { app.scroll(Ids::List, -200.0); }
    assert_eq!(app.text(Ids::Full), "15950", "row 399's top: 200 * 30 + 199 * 50");
    app.click(Ids::Top);
    app.click(Ids::Top);
    assert_eq!(app.text(Ids::Full), "15950", "the even rows came back at their measured heights");
}

/// What a windowed selection's changes cost at 10,000 and 100,000 entries
/// (`cargo test --release --test virtual_rows -- --ignored --nocapture`):
/// mounting reads every key once; scrolling, inserting, moving and
/// removing touch the rows they change.
#[test]
#[ignore = "a cost table by list length: run with --release --ignored --nocapture"]
fn costs_by_length() {
    for n in [10_000u32, 100_000] {
        let t0 = std::time::Instant::now();
        let mut app = Harness::rx(400.0, 600.0, move |cx| {
            let items = cx.keyed::<u32, i64>();
            for k in 0..n { cx.insert(items, k, k as i64 * 10); }
            let ranked = cx.sort_by(items, |_, v| *v);
            let next = cx.input(10_000_000u32);
            let list = for_each_in(ranked).virtualized(24.0).template(cx, |Template { item, .. }| {
                text(move |_| Text::data(format!("item {}", item.key()))).h(px(24.0)).into()
            }).id(Ids::List).h(px(480.0));
            column()
                .child(Button::new(Text::untranslated("Top")).id(Ids::Top).on_click(move |cx| { let k = cx[next]; cx[next] += 1; cx.insert(items, k, -(k as i64)); }))
                .child(Button::new(Text::untranslated("Move")).id(Ids::Move).on_click(move |cx| { let k = cx[next] % 1000; if let Some(v) = cx.get_mut(items, &k) { *v = -*v - 1; } cx[next] += 1; }))
                .child(Button::new(Text::untranslated("Remove")).id(Ids::Remove).on_click(move |cx| { let k = 500 + cx[next] % 1000; cx.remove(items, &k); cx[next] += 1; }))
                .child(list)
                .into()
        });
        let mount = t0.elapsed().as_secs_f64() * 1000.0;
        app.scroll(Ids::List, 24.0 * (n / 2) as f32);
        let time = |app: &mut Harness, f: &dyn Fn(&mut Harness)| { let t = std::time::Instant::now(); for _ in 0..50 { f(app); } t.elapsed().as_secs_f64() * 1000.0 / 50.0 };
        let scroll = time(&mut app, &|app| { app.scroll(Ids::List, 240.0); });
        let top = time(&mut app, &|app| { app.click(Ids::Top); });
        let moved = time(&mut app, &|app| { app.click(Ids::Move); });
        let removed = time(&mut app, &|app| { app.click(Ids::Remove); });
        println!("n {n}: mount {mount:.1} ms; per change: scroll {scroll:.3}, insert above {top:.3}, move {moved:.3}, remove {removed:.3} ms; {} elements", app.element_count());
    }
}
