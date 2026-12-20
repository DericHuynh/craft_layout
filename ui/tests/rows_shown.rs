//! Rows without elements (`docs/design/HoleComponentRearchictecture.md`,
//! step 3): a long list of a template's rows mounts only the rows near
//! the window, and measures only those: the rows in the window are laid
//! out as with every row mounted, the rows out of it keep their last
//! heights (or the measured rows' mean) until they show, and the reader's
//! place holds as they are measured. Each test compares the two
//! (`holes::rows_shown_from`).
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
            .child(label(Text::untranslated("Top")).p_4())
            .child(for_each_in(shown).template(move |Template { item, .. }| {
                column().p_2().border_1()
                    .child(row().gap_2()
                        .child(column().size_2().rounded_full().bg(rgb(0x2563eb)).style_with(move |cx, s| if cx[item].unread { s } else { s.hidden() }))
                        .child(text(move |cx| Text::data(cx[item].sender.clone())).text_sm()))
                    .child(text(move |cx| Text::data(cx[item].subject.clone())).text_sm())
                    .child(column().style_with(move |cx, s| s.h(px(cx[item].lines as f32 * 12.0))))
                    .into()
            }))
            .child(label(Text::untranslated("Bottom")).p_4()))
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

/// A frame, after which nothing is owed: no frame measures rows nobody
/// sees.
fn settle(app: &mut Harness, when: &str) {
    let _ = app.frame();
    let w = app.next_wakeup();
    assert!(matches!(w, craft_ui::app::Wakeup::Idle), "{when}: nothing left to do: {w:?}");
}

/// The rows' texts in the window, each with where its element is.
fn rows_seen(app: &Harness) -> Vec<(String, [f32; 4])> {
    seen(app).into_iter().filter(|(t, _)| t.starts_with("Sender") || t.starts_with("Subject")).map(|(t, _)| {
        let b = app.bounds(t.as_str());
        (t, [b.x, b.y, b.width, b.height])
    }).collect()
}

/// The rows in the shown app's window are laid out as in the app with
/// every row mounted, from the first of them: the same rows, one under
/// the other, each where it is there.
fn same(apps: &mut [Harness; 2], when: &str) {
    for app in apps.iter_mut() { settle(app, when); }
    let (all, shown) = (&apps[0], &apps[1]);
    let rows = rows_seen(shown);
    assert!(rows.len() >= 4, "{when}: rows show");
    let at = |t: &str| { let b = all.bounds(t); [b.x, b.y, b.width, b.height] };
    let dy = at(&rows[0].0)[1] - rows[0].1[1];
    for (t, b) in &rows {
        let a = at(t);
        assert_eq!([a[0], a[1] - dy, a[2], a[3]], *b, "{when}: {t} as with every row mounted");
    }
    // The rows just past the window's ends are mounted too: it is full.
    let (first, last) = (&rows[0].0, &rows[rows.len() - 1].0);
    let n = |t: &str| t.split(' ').nth(1).and_then(|n| n.parse::<u32>().ok()).expect("a row's number");
    for k in [n(first).saturating_sub(1), n(last) + 1] {
        let t = format!("Sender {k}");
        if all.exists(t.as_str()) && shown.exists(t.as_str()) { assert_eq!(at(&t)[1] - dy, shown.bounds(t.as_str()).y, "{when}: {t} beside the window"); }
    }
}

/// At the top of the list nothing above is estimated: everything in the
/// window shows as with every row mounted.
fn same_at_top(apps: &mut [Harness; 2], when: &str) {
    for app in apps.iter_mut() { settle(app, when); }
    assert_eq!(seen(&apps[0]), seen(&apps[1]), "{when}: the window's texts and places");
}

/// Scrolling up through rows measured only as they come: each step moves
/// what shows by just as much (the page keeps the reader's place as the
/// rows above are measured).
fn scroll_up_evenly(app: &mut Harness, steps: usize) {
    for step in 0..steps {
        let before = rows_seen(app);
        // At a row wholly shown (the harness reveals its target first).
        app.scroll(before[before.len() / 2].0.as_str(), -150.0);
        settle(app, "scrolling up");
        let after: std::collections::BTreeMap<String, f32> = rows_seen(app).into_iter().map(|(t, b)| (t, b[1])).collect();
        let (t, b) = before.iter().find(|(t, _)| after.contains_key(t)).expect("a row still shows");
        assert!((after[t] - b[1] - 150.0).abs() < 0.5, "step {step}: {t} moved {} for 150", after[t] - b[1]);
    }
}

#[test]
fn a_long_list_mounts_the_window_and_lays_out_the_same() {
    let mut apps = both(2000);
    same_at_top(&mut apps, "at the top");
    let (all, shown) = (apps[0].element_count(), apps[1].element_count());
    println!("elements: every row {all}, rows shown {shown}");
    assert!(shown * 10 < all, "far fewer elements: {shown} of {all}");
    for app in apps.iter_mut() { app.scroll("Top", 30_000.0); }
    same(&mut apps, "in the middle");
    scroll_up_evenly(&mut apps[1], 20);
    same(&mut apps, "scrolled up");
    for app in apps.iter_mut() { let t = seen(app)[1].0.clone(); app.scroll(t.as_str(), 1.0e9); }
    same(&mut apps, "at the end");
    let target = rows_seen(&apps[1])[0].0.clone();
    apps[1].scroll(target.as_str(), 1.0e9);
    settle(&mut apps[1], "at the end, measured");
    assert!(apps[1].exists("Bottom"), "the footer shows at the end");
    assert_eq!(seen(&apps[0]), seen(&apps[1]), "at the end: as with every row mounted");
}

#[test]
fn edits_out_of_the_window_change_nothing_shown() {
    let mut apps = both(1200);
    same_at_top(&mut apps, "before");
    let before = seen(&apps[1]);
    for app in apps.iter_mut() { app.click(Ids::Edit); }
    same_at_top(&mut apps, "after edits below");
    assert_eq!(seen(&apps[1]), before, "nothing shown moved");
    for app in apps.iter_mut() { let t = seen(app)[1].0.clone(); app.scroll(t.as_str(), 1.0e9); }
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


#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Filter { Toggle, Grow }
impl Names<kind::Id> for Filter {}

/// The page with a filter hiding the odd rows, and a button making some
/// odd rows far below taller while they are hidden.
fn filtered(n: u32) -> [Harness; 2] {
    [None, Some(0)].map(|from| {
        rows_shown_from(from);
        let mut app = Harness::rx(500.0, 400.0, move |cx| {
            let msgs = cx.keyed::<u32, Msg>();
            for i in 0..n { cx.insert(msgs, i, msg(i)); }
            let even = cx.input(false);
            // Odd rows have an odd count of lines (`msg`), and keep it when grown.
            let shown = cx.filter(msgs, move |cx, m| !cx[even] || m.lines % 2 == 0);
            column().size_full()
            .child(Button::new(Text::untranslated("Toggle")).id(Filter::Toggle).on_click(move |cx| cx[even] = !cx[even]))
            .child(Button::new(Text::untranslated("Grow")).id(Filter::Grow).on_click(move |cx| {
                for i in (601..640).step_by(2) { let mut m = msg(i); m.lines = 9; cx.insert(msgs, i, m); }
            }))
            .child(column().h(px(320.0)).overflow_y_scroll()
                .child(for_each_in(shown).template(move |Template { item, .. }| {
                    column().p_2().border_1()
                        .child(text(move |cx| Text::data(cx[item].subject.clone())).text_sm())
                        .child(column().style_with(move |cx, s| s.h(px(cx[item].lines as f32 * 12.0))))
                        .into()
                }))
                .child(label(Text::untranslated("Bottom")).p_4()))
                .into()
        });
        let _ = app.frame();
        rows_shown_from(Some(craft_ui::rx::holes::SHOWN_FROM_ROWS));
        app
    })
}

#[test]
fn rows_filtered_out_and_back_keep_their_heights_unless_changed() {
    let mut apps = filtered(1200);
    same_at_top(&mut apps, "before");
    for app in apps.iter_mut() { app.click(Filter::Toggle); }
    same_at_top(&mut apps, "odd rows hidden");
    for app in apps.iter_mut() { app.click(Filter::Toggle); }
    same_at_top(&mut apps, "odd rows back");
    for app in apps.iter_mut() { app.click(Filter::Toggle); }
    // Taller while hidden: measured again when they come back.
    for app in apps.iter_mut() { app.click(Filter::Grow); }
    for app in apps.iter_mut() { app.click(Filter::Toggle); }
    same_at_top(&mut apps, "odd rows back, some taller");
    for app in apps.iter_mut() { let t = seen(app)[1].0.clone(); app.scroll(t.as_str(), 1.0e9); }
    same(&mut apps, "at the end");
}

#[test]
fn a_narrower_window_measures_the_rows_it_shows() {
    let mut apps = both(1200);
    same_at_top(&mut apps, "before");
    for app in apps.iter_mut() { app.scroll("Top", 20_000.0); }
    same(&mut apps, "in the middle");
    // Senders and subjects wrap: every row is taller. The frame measures
    // the rows it shows; the others when they show.
    for app in apps.iter_mut() { app.resize(60.0, 400.0); }
    same(&mut apps, "narrow");
    scroll_up_evenly(&mut apps[1], 10);
    same(&mut apps, "narrow, scrolled up");
    for app in apps.iter_mut() { let t = seen(app)[1].0.clone(); app.scroll(t.as_str(), 1.0e9); }
    same(&mut apps, "narrow, at the end");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Mark { Rows }
impl Names<kind::Id> for Mark {}

#[test]
fn rows_changed_above_the_window_move_nothing_shown() {
    let mut apps = [None, Some(0)].map(|from| {
        rows_shown_from(from);
        let mut app = Harness::rx(500.0, 400.0, move |cx| {
            let msgs = cx.keyed::<u32, Msg>();
            for i in 0..1200 { cx.insert(msgs, i, msg(i)); }
            let shown = cx.filter(msgs, |_, _| true);
            column().size_full()
            .child(Button::new(Text::untranslated("Mark")).id(Mark::Rows).on_click(move |cx| {
                // The first rows, far above the window: a dot shows or
                // hides, the heights stay.
                for i in 0..100 { let mut m = msg(i); m.unread = !m.unread; cx.insert(msgs, i, m); }
            }))
            .child(column().h(px(360.0)).overflow_y_scroll()
                .child(label(Text::untranslated("Top")).p_4())
                .child(for_each_in(shown).template(move |Template { item, .. }| {
                    column().p_2().border_1()
                        .child(row().gap_2()
                            .child(column().size_2().rounded_full().bg(rgb(0x2563eb)).style_with(move |cx, s| if cx[item].unread { s } else { s.hidden() }))
                            .child(text(move |cx| Text::data(cx[item].sender.clone())).text_sm()))
                        .child(column().style_with(move |cx, s| s.h(px(cx[item].lines as f32 * 12.0))))
                        .into()
                })))
                .into()
        });
        let _ = app.frame();
        rows_shown_from(Some(craft_ui::rx::holes::SHOWN_FROM_ROWS));
        app
    });
    for app in apps.iter_mut() { app.scroll("Top", 30_000.0); }
    same(&mut apps, "in the middle");
    let before = seen(&apps[1]);
    for app in apps.iter_mut() { app.click(Mark::Rows); }
    settle(&mut apps[1], "marked");
    assert_eq!(seen(&apps[1]), before, "nothing shown moved");
    same(&mut apps, "marked");
}

#[test]
fn repeated_resizes_recheck_newly_visible_rows_without_accumulating_scroll() {
    let mut apps = both(160);
    for height in [220.0, 850.0, 140.0, 370.0, 860.0, 200.0, 1200.0, 260.0] {
        let [all, shown] = apps.each_mut().map(|app| {
            app.resize(500.0, height);
            let _ = app.frame();
            app.text_inks().into_iter().filter(|(_, b)| b.y < height)
                .map(|(s, _)| s).collect::<Vec<_>>()
        });
        assert!(!all.is_empty());
        assert_eq!(all, shown, "viewport height {height}");
    }
}
