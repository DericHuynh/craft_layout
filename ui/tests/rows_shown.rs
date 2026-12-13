//! Rows without elements (`docs/design/HoleComponentRearchictecture.md`,
//! step 3): a long list of a template's rows mounts only the rows near
//! the window, and the page is laid out as with every row mounted. Each
//! test compares the two (`holes::rows_shown_from`).
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use craft_ui::rx::holes::rows_shown_from;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Edit }
impl Names<kind::Id> for Ids {}

#[derive(Clone, PartialEq)]
struct Msg { sender: String, subject: String, lines: u32, unread: bool }

fn msg(i: u32) -> Msg { Msg { sender: format!("Sender {i}"), subject: format!("Subject {i}"), lines: i % 4, unread: i % 3 == 0 } }

/// A page scrolling an inbox of `n` rows of uneven heights between a
/// header and a footer, under a button editing rows far below the top.
fn page(n: u32) -> Harness {
    Harness::rx(500.0, 400.0, move |cx| {
        let msgs = cx.keyed::<u32, Msg>();
        for i in 0..n { cx.insert(msgs, i, msg(i)); }
        let shown = cx.filter(msgs, |_, _| true);
        column().size_full()
        .child(Button::new(Text::untranslated("Edit")).id(Ids::Edit).on_click(move |cx| {
            // Rows far below the window: taller, gone, new.
            for i in 600..640 { let mut m = msg(i); m.lines = 9; cx.insert(msgs, i, m); }
            for i in 700..720 { cx.remove(msgs, &i); }
            for i in 5000..5030 { cx.insert(msgs, i, msg(i)); }
        }))
        .child(column().h(px(360.0)).overflow_y_scroll()
            .child(label(Text::data("Top")).p_4())
            .child(for_each_in(shown).template(move |Template { item, .. }| {
                column().p_2().border_1()
                    .child(row().gap_2()
                        .child(column().size_2().rounded_full().bg(rgb(0x2563eb)).style_with(move |cx, s| if cx[item].unread { s } else { s.hidden() }))
                        .child(text(move |cx| Text::data(cx[item].sender.clone())).text_sm()))
                    .child(text(move |cx| Text::data(cx[item].subject.clone())).text_sm())
                    .child(column().style_with(move |cx, s| s.h(px(cx[item].lines as f32 * 12.0))))
                    .into()
            }))
            .child(label(Text::data("Bottom")).p_4()))
            .into()
    })
}

/// Texts meeting the window, with where they are.
fn seen(app: &Harness) -> Vec<(String, [f32; 4])> {
    let mut v: Vec<(String, [f32; 4])> = app.text_inks().into_iter().filter(|(_, b)| b.y + b.height > 0.0 && b.y < 400.0).map(|(t, b)| (t, [b.x, b.y, b.width, b.height])).collect();
    v.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]).then(a.1[0].total_cmp(&b.1[0])).then(a.0.cmp(&b.0)));
    v
}

/// Both ways: every row mounted, and only those shown.
fn both(n: u32) -> [Harness; 2] {
    [None, Some(0)].map(|from| {
        rows_shown_from(from);
        let mut app = page(n);
        let _ = app.frame();
        rows_shown_from(Some(craft_ui::rx::holes::SHOWN_FROM_ROWS));
        app
    })
}

fn same(apps: &mut [Harness; 2], when: &str) {
    for app in apps.iter_mut() { for _ in 0..3 { let _ = app.frame(); } }
    let (all, shown) = (&apps[0], &apps[1]);
    assert_eq!(seen(all), seen(shown), "{when}: the window's texts and places");
    assert!(!seen(shown).is_empty(), "{when}: something shows");
    // Where the footer is: the list is as tall.
    if all.exists("Bottom") { assert_eq!(all.bounds("Bottom"), shown.bounds("Bottom"), "{when}: the footer"); }
}

#[test]
fn a_long_list_mounts_the_window_and_lays_out_the_same() {
    let mut apps = both(2000);
    same(&mut apps, "at the top");
    let (all, shown) = (apps[0].element_count(), apps[1].element_count());
    println!("elements: every row {all}, rows shown {shown}");
    assert!(shown * 10 < all, "far fewer elements: {shown} of {all}");
    for app in apps.iter_mut() { app.scroll("Top", 30_000.0); }
    same(&mut apps, "in the middle");
    let target = seen(&apps[0])[1].0.clone();
    for app in apps.iter_mut() { app.scroll(target.as_str(), 1.0e9); }
    same(&mut apps, "at the end");
    assert!(apps[1].exists("Bottom"), "the footer shows at the end");
}

#[test]
fn edits_out_of_the_window_keep_the_heights_exact() {
    let mut apps = both(1200);
    same(&mut apps, "before");
    for app in apps.iter_mut() { app.click(Ids::Edit); }
    same(&mut apps, "after edits below");
    let target = seen(&apps[0])[1].0.clone();
    for app in apps.iter_mut() { app.scroll(target.as_str(), 1.0e9); }
    same(&mut apps, "at the end");
}

#[test]
fn a_short_list_mounts_every_row() {
    let mut app = page(50);
    let _ = app.frame();
    assert!(app.exists("Sender 49"), "under the threshold: all mounted");
}

#[test]
fn a_list_in_a_grid_mounts_every_row() {
    rows_shown_from(Some(0));
    let mut app = Harness::rx(500.0, 400.0, move |cx| {
        let msgs = cx.keyed::<u32, Msg>();
        for i in 0..300 { cx.insert(msgs, i, msg(i)); }
        let shown = cx.filter(msgs, |_, _| true);
        grid().grid_cols(3).child(for_each_in(shown).template(move |Template { item, .. }| {
            text(move |cx| Text::data(cx[item].sender.clone())).into()
        })).into()
    });
    rows_shown_from(Some(craft_ui::rx::holes::SHOWN_FROM_ROWS));
    let _ = app.frame();
    assert!(app.exists("Sender 299"), "a grid places rows by each other: all mounted");
}

#[test]
fn a_resize_mounts_the_rows_the_window_now_meets() {
    let mut apps = both(1500);
    for app in apps.iter_mut() { app.resize(500.0, 1600.0); }
    for app in apps.iter_mut() { let _ = app.frame(); }
    let all: Vec<_> = apps[0].text_inks().into_iter().filter(|(_, b)| b.y < 1600.0).collect();
    let shown: Vec<_> = apps[1].text_inks().into_iter().filter(|(_, b)| b.y < 1600.0).collect();
    assert_eq!(all.len(), shown.len(), "a taller window shows more rows");
}

