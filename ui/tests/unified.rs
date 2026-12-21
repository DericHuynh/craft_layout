//! Mounted exercise of the opt-in owned transaction handle.
use craft_ui::{prelude::*, rx::components::Button, tasks::sleep};
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Id {
    Status,
    Start,
    Stop,
}
impl Names<kind::Id> for Id {}

#[test]
fn pending_work_leaves_the_graph_available_and_cancels_cleanly() {
    let mut a = Harness::rx(400., 260., |cx| {
        let n = cx.input(0u32);
        let double = cx.derive(move |cx| cx[n] * 2);
        let action = cx.alloc(Cell::new(None));
        column()
            .child(text(move |cx| Text::data(cx[double].to_string())).id(Id::Status))
            .child(
                Button::new(Text::untranslated("Start"))
                    .id(Id::Start)
                    .on_click(move |cx| {
                        let read = cx.unified().transaction(|tx| {
                            tx.update(n, |i| *i += 1);
                            tx.get(double)
                        });
                        assert_eq!(read, cx[double]);
                        let handle = cx.unified().transaction(async move |tx| {
                            tx.update(n, |i| *i += 10);
                            sleep(10.).await;
                            tx.update(n, |i| *i += 1);
                        });
                        action.set(Some(handle));
                    }),
            )
            .child(
                Button::new(Text::untranslated("Stop"))
                    .id(Id::Stop)
                    .on_click(move |cx| {
                        if let Some(handle) = action.take() {
                            cx.cancel_action(handle);
                        }
                    }),
            )
            .into()
    });
    a.click(Id::Start).advance(5.);
    assert_eq!(a.text(Id::Status), "2");
    a.click(Id::Stop).advance(10.);
    assert_eq!(a.text(Id::Status), "2");
    a.click(Id::Start).advance(5.);
    assert_eq!(a.text(Id::Status), "4");
    a.advance(5.);
    assert_eq!(a.text(Id::Status), "26");
}

#[test]
fn snapshot_edits_are_private_and_never_replace_a_newer_selection() {
    let mut a = Harness::rx(400., 260., |cx| {
        let title = cx.input("old".to_owned());
        let n = cx.input(1u32);
        column()
            .child(text(move |cx| Text::data(format!("{} {}", cx[title], cx[n]))).id(Id::Status))
            .child(
                Button::new(Text::untranslated("Start"))
                    .id(Id::Start)
                    .on_click(move |cx| {
                        let _receipt =
                            cx.unified()
                                .snapshot(n)
                                .and(title)
                                .transaction(async move |tx| {
                                    tx.update(n, |n| *n += 1);
                                    tx.set(title, "ready".into());
                                    sleep(10.).await;
                                    assert_eq!(&*tx.borrow(title), "ready");
                                    tx.set(n, tx.get(n) * 2);
                                });
                    }),
            )
            .child(
                Button::new(Text::untranslated("Edit"))
                    .id(Id::Stop)
                    .on_click(move |cx| cx[title] = "other".into()),
            )
            .into()
    });
    a.click(Id::Start).advance(5.);
    assert_eq!(a.text(Id::Status), "old 1");
    a.click(Id::Stop).advance(10.);
    assert_eq!(a.text(Id::Status), "other 1");
    a.click(Id::Start).advance(10.);
    assert_eq!(a.text(Id::Status), "ready 4");
}
