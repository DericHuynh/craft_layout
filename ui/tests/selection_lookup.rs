//! A details panel can use the same selection as the list.
use craft_ui::{prelude::*, rx::components::Button};
use std::{cell::Cell, rc::Rc};

#[derive(PartialEq)]
struct Job {
    open: bool,
    title: &'static str,
}

#[test]
fn lookup_observes_membership_independently_of_rank_and_hidden_data() {
    craft_ui::app::__counts_rule_runs();
    let checks = Rc::new(Cell::new(0));
    let reads = Rc::new(Cell::new(0));
    let membership = checks.clone();
    let details = reads.clone();
    let mut app = Harness::rx(320., 240., move |cx| {
        let jobs = cx.keyed::<u32, Job>();
        cx.insert(
            jobs,
            2,
            Job {
                open: true,
                title: "unrelated",
            },
        );
        let reverse = cx.input(false);
        let open = cx.filter(jobs, |_, job| job.open);
        let shown = cx.sort_by(open, move |cx, job| {
            let rank = job.title.len() as i32;
            if cx[reverse] { -rank } else { rank }
        });
        let member = cx.derive(move |cx| {
            membership.set(membership.get() + 1);
            shown.contains_key(cx, &1)
        });
        let title = cx.derive(move |cx| {
            details.set(details.get() + 1);
            shown.get(cx, &1).map(|j| j.title).unwrap_or("none")
        });
        let step = cx.input(0);
        column()
            .child(text(move |cx| {
                Text::data(format!("{} / {}", cx[member], cx[title]))
            }))
            .child(Button::new(Text::untranslated("Next")).on_click(move |cx| {
                cx[step] += 1;
                match cx[step] {
                    1 => cx[&jobs.entry(2)].open = false,
                    2 => {
                        cx.insert(
                            jobs,
                            1,
                            Job {
                                open: true,
                                title: "alpha",
                            },
                        );
                    }
                    3 => cx[&jobs.entry(2)].open = true,
                    4 => cx[reverse] = true,
                    5 => cx[&jobs.entry(1)].title = "beta",
                    6 => cx[&jobs.entry(1)].open = false,
                    7 => cx[&jobs.entry(1)].title = "hidden",
                    8 => cx[&jobs.entry(1)].open = true,
                    9 => {
                        cx.remove(jobs, &1);
                    }
                    10 => {
                        cx.insert(
                            jobs,
                            1,
                            Job {
                                open: true,
                                title: "again",
                            },
                        );
                    }
                    _ => unreachable!(),
                }
            }))
            .into()
    });
    let before = (checks.get(), reads.get());
    assert!(app.exists("false / none"));
    for (step, (text, expected)) in [
        ("false / none", (0, 0)),
        ("true / alpha", (1, 1)),
        ("true / alpha", (1, 1)),
        ("true / alpha", (1, 1)),
        ("true / beta", (1, 2)),
        ("false / none", (2, 3)),
        ("false / none", (2, 3)),
        ("true / hidden", (3, 4)),
        ("false / none", (4, 5)),
        ("true / again", (5, 6)),
    ]
    .into_iter()
    .enumerate()
    {
        app.click("Next");
        assert!(
            app.exists(text),
            "step {} expected {text}, got {:?}",
            step + 1,
            app.texts()
        );
        assert_eq!(
            (checks.get() - before.0, reads.get() - before.1),
            expected,
            "step {}",
            step + 1
        );
    }
}

#[test]
fn repeated_reads_share_the_query_and_match_the_visible_keys() {
    craft_ui::app::__counts_rule_runs();
    let _app = Harness::rx(320., 240., |cx| {
        let jobs = cx.keyed::<u32, u32>();
        for id in 0..64 {
            cx.insert(jobs, id, id);
        }
        let visits = cx.alloc(Cell::new(0));
        let shown = cx.select(jobs, move |_, n| {
            visits.set(visits.get() + 1);
            (n % 3 == 0).then_some(64 - n)
        });
        let keys = shown.keys(cx);
        let before = visits.get();
        assert_eq!(before, 64);
        for id in 0..128 {
            assert_eq!(shown.contains_key(cx, &id), keys.contains(&id));
            assert_eq!(shown.get(cx, &id), keys.contains(&id).then_some(&id));
        }
        assert_eq!(visits.get(), before, "lookup reran a predicate");
        column().into()
    });
}
