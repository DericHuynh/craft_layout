//! Observable async behavior at a mounted component.
use craft_ui::{
    prelude::*,
    rx::{ResourcePolicy, Stream, components::Button},
    tasks::sleep,
};
use std::{
    cell::RefCell,
    pin::Pin,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Poll},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Id {
    Status,
    Busy,
    Next,
    Refresh,
    Stop,
}
impl Names<kind::Id> for Id {}

fn profiles(policy: ResourcePolicy) -> Harness {
    Harness::rx(480., 360., move |cx| {
        let id = cx.input(1u32);
        let user = cx.resource_with_policy(
            move |cx| cx[id],
            policy,
            |i, _| async move {
                sleep(10.).await;
                match i {
                    1 => "Ada",
                    2 => "Grace",
                    _ => "Lin",
                }
            },
        );
        let name = cx.loading(
            move |cx| user.latest(cx).copied().unwrap_or("empty"),
            |_| "loading",
        );
        column()
            .child(text(move |cx| Text::data(format!("{} / {}", cx[id], cx[name]))).id(Id::Status))
            .child(
                text(move |cx| {
                    Text::data(format!(
                        "{} {} {}",
                        user.is_loading(cx),
                        user.is_pending(cx),
                        user.is_fetching(cx)
                    ))
                })
                .id(Id::Busy),
            )
            .child(
                Button::new(Text::untranslated("next"))
                    .id(Id::Next)
                    .on_click(move |cx| cx[id] += 1),
            )
            .child(
                Button::new(Text::untranslated("refresh"))
                    .id(Id::Refresh)
                    .on_click(move |cx| user.reload(cx)),
            )
            .into()
    })
}

#[test]
fn loading_replacement_and_refresh_are_distinct() {
    let mut a = profiles(ResourcePolicy::Together);
    assert_eq!(a.text(Id::Status), "1 / loading");
    assert_eq!(a.text(Id::Busy), "true false true");
    a.advance(10.);
    assert_eq!(a.text(Id::Status), "1 / Ada");
    a.click(Id::Next);
    assert_eq!(a.text(Id::Status), "1 / Ada");
    assert_eq!(a.text(Id::Busy), "false true true");
    a.advance(5.).click(Id::Next).advance(5.);
    assert_eq!(a.text(Id::Status), "1 / Ada");
    a.advance(5.);
    assert_eq!(a.text(Id::Status), "3 / Lin");
    assert_eq!(a.text(Id::Busy), "false false false");
    a.click(Id::Refresh);
    assert_eq!(a.text(Id::Status), "3 / Lin");
    assert_eq!(a.text(Id::Busy), "false false true");
    a.advance(10.);
    assert_eq!(a.text(Id::Busy), "false false false");
}

#[test]
fn deferred_and_clear_are_explicit() {
    for (policy, expected) in [
        (ResourcePolicy::Deferred, "2 / Ada"),
        (ResourcePolicy::Clear, "2 / loading"),
    ] {
        let mut a = profiles(policy);
        a.advance(10.).click(Id::Next);
        assert_eq!(a.text(Id::Status), expected);
        a.advance(10.);
        assert_eq!(a.text(Id::Status), "2 / Grace");
    }
}

#[test]
fn derive_tracks_a_future_and_cancels_between_polls() {
    let mut a = Harness::rx(400., 240., |cx| {
        let n = cx.input(1u32);
        let doubled = cx.derive(move |cx| {
            let start = cx[n];
            async move {
                sleep(10.).await;
                start * 2
            }
        });
        column()
            .child(text(move |cx| Text::data(format!("{:?}", cx.latest(doubled)))).id(Id::Status))
            .child(
                Button::new(Text::untranslated("next"))
                    .id(Id::Next)
                    .on_click(move |cx| cx[n] += 1),
            )
            .into()
    });
    assert_eq!(a.text(Id::Status), "None");
    a.advance(5.).click(Id::Next).advance(5.);
    assert_eq!(a.text(Id::Status), "None");
    a.advance(5.);
    assert_eq!(a.text(Id::Status), "Some(4)");
}

#[test]
fn atomic_updates_do_not_render_intermediate_state() {
    let mut a = Harness::rx(400., 260., |cx| {
        let n = cx.input(0u32);
        let action = cx.alloc(RefCell::new(None));
        column()
            .child(text(move |cx| Text::data(cx[n].to_string())).id(Id::Status))
            .child(
                Button::new(Text::untranslated("go"))
                    .id(Id::Next)
                    .on_click(move |cx| {
                        *action.borrow_mut() = Some(cx.atomic(
                            move |mut tx| async move {
                                tx.set(n, 1);
                                sleep(10.).await;
                                tx.update(n, |x| *x += 1);
                                Ok::<_, ()>(())
                            },
                            |_, r| r.unwrap(),
                        ));
                    }),
            )
            .child(
                Button::new(Text::untranslated("stop"))
                    .id(Id::Stop)
                    .on_click(move |cx| {
                        if let Some(handle) = action.borrow_mut().take() {
                            cx.cancel_action(handle)
                        }
                    }),
            )
            .into()
    });
    a.click(Id::Next).advance(5.);
    assert_eq!(a.text(Id::Status), "0");
    a.click(Id::Stop).advance(10.);
    assert_eq!(a.text(Id::Status), "0");
    a.click(Id::Next).advance(10.);
    assert_eq!(a.text(Id::Status), "2");
}

struct Feed(u32);
impl Stream for Feed {
    type Item = Result<u32, &'static str>;
    fn poll_next(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let value = self.0;
        self.0 += 1;
        match value {
            2 => Poll::Pending,
            4 => Poll::Ready(Some(Err("offline"))),
            5 => Poll::Ready(None),
            n => Poll::Ready(Some(Ok(n))),
        }
    }
}
#[test]
fn stream_replaces_cancels_and_finishes_without_abort() {
    let cancels = Arc::new(AtomicUsize::new(0));
    let h = cancels.clone();
    let mut a = Harness::rx(440., 270., move |cx| {
        let id = cx.input(1u32);
        let items = cx.stream(
            move |cx| cx[id],
            move |key, cancel| {
                let c = h.clone();
                cancel.on_cancel(move || {
                    c.fetch_add(1, Ordering::Relaxed);
                });
                Feed(key)
            },
        );
        column()
            .child(
                text(move |cx| {
                    Text::data(format!("{:?} {}", items.latest(cx), items.is_closed(cx)))
                })
                .id(Id::Status),
            )
            .child(
                Button::new(Text::untranslated("go"))
                    .id(Id::Next)
                    .on_click(move |cx| cx[id] = 3),
            )
            .into()
    });
    assert_eq!(a.text(Id::Status), "Some(Ok(1)) false");
    a.click(Id::Next);
    assert_eq!(a.text(Id::Status), "Some(Err(\"offline\")) true");
    drop(a);
    assert_eq!(cancels.load(Ordering::Relaxed), 1);
}

#[test]
fn pending_stream_drops_on_window_close() {
    let tokens = Rc::new(RefCell::new(Vec::new()));
    let out = tokens.clone();
    let a = Harness::rx(320., 180., move |cx| {
        cx.stream(
            |_| (),
            move |_, token| {
                out.borrow_mut().push(token);
                Feed(2)
            },
        );
        column().into()
    });
    assert!(!tokens.borrow()[0].is_cancelled());
    drop(a);
    assert!(tokens.borrow()[0].is_cancelled());
}

#[test]
fn a_refresh_cannot_release_an_unfinished_identity_change() {
    let mut a = profiles(ResourcePolicy::Together);
    a.advance(10.)
        .click(Id::Next)
        .advance(5.)
        .click(Id::Refresh);
    assert_eq!(a.text(Id::Status), "1 / Ada");
    assert_eq!(a.text(Id::Busy), "false true true");
    a.advance(5.);
    assert_eq!(a.text(Id::Status), "1 / Ada");
    a.advance(5.);
    assert_eq!(a.text(Id::Status), "2 / Grace");
}

#[test]
fn resource_cancellation_reaches_workers_and_never_aborts_a_completed_load() {
    let tokens = Rc::new(RefCell::new(Vec::new()));
    let out = tokens.clone();
    let mut a = Harness::rx(400., 240., move |cx| {
        let key = cx.input(1u32);
        let result = cx.resource_cancellable(
            move |cx| cx[key],
            move |k, cancel| {
                out.borrow_mut().push(cancel);
                async move {
                    sleep(10.).await;
                    k
                }
            },
        );
        column()
            .child(text(move |cx| Text::data(format!("{:?}", result.latest(cx)))).id(Id::Status))
            .child(
                Button::new(Text::untranslated("next"))
                    .id(Id::Next)
                    .on_click(move |cx| cx[key] += 1),
            )
            .into()
    });
    a.click(Id::Next);
    assert!(tokens.borrow()[0].is_cancelled());
    a.advance(10.);
    assert_eq!(a.text(Id::Status), "Some(2)");
    a.click(Id::Next);
    drop(a);
    assert!(!tokens.borrow()[1].is_cancelled());
    assert!(tokens.borrow()[2].is_cancelled());
}

#[test]
fn scope_owned_task_and_portable_loading_boundary() {
    let calls = Arc::new(AtomicUsize::new(0));
    let hits = calls.clone();
    let mut a = Harness::rx(420., 240., move |cx| {
        let slow = cx.derive(|_| async {
            sleep(10.).await;
            42
        });
        let answer = cx.when_ready(move |cx| cx.latest(slow).copied(), |_| 0);
        let handle = cx.spawn_cancellable(
            move |stop| {
                stop.on_cancel(move || {
                    hits.fetch_add(1, Ordering::Relaxed);
                });
                sleep(30.)
            },
            |_, _| panic!("cancelled task delivered"),
        );
        column()
            .child(text(move |cx| Text::data(cx[answer].to_string())).id(Id::Status))
            .child(
                Button::new(Text::untranslated("stop"))
                    .id(Id::Stop)
                    .on_click(move |cx| cx.cancel(handle)),
            )
            .into()
    });
    assert_eq!(a.text(Id::Status), "0");
    a.click(Id::Stop).advance(50.);
    assert_eq!(a.text(Id::Status), "42");
    assert_eq!(calls.load(Ordering::Relaxed), 1);
}

#[test]
fn transaction_adapters_publish_in_the_owning_component() {
    let mut a = Harness::rx(400., 260., |cx| {
        let n = cx.input(0u32);
        let error = cx.input("");
        column()
            .child(text(move |cx| Text::data(format!("{}{}", cx[n], cx[error]))).id(Id::Status))
            .child(
                Button::new(Text::untranslated("go"))
                    .id(Id::Next)
                    .on_click(move |cx| {
                        cx.transaction(|tx| tx.update(n, |x| *x += 1));
                        cx.transaction(staged(async move |mut tx| {
                            tx.set(n, 2);
                            sleep(10.).await;
                            tx.update(n, |x| *x += 1);
                        }));
                    }),
            )
            .child(
                Button::new(Text::untranslated("fail"))
                    .id(Id::Stop)
                    .on_click(move |cx| {
                        let scoped = |cx: &mut Ctx<'_>| cx.this().is_some();
                        let owner = scoped(cx);
                        cx.transaction(try_staged(
                            async move |mut tx| {
                                tx.set(n, 4);
                                sleep(10.).await;
                                Err::<(), _>(" failed")
                            },
                            move |cx, result| {
                                assert_eq!(scoped(cx), owner);
                                cx[error] = result.unwrap_err();
                            },
                        ));
                    }),
            )
            .into()
    });
    a.click(Id::Next).advance(5.);
    assert_eq!(a.text(Id::Status), "1");
    a.advance(5.);
    assert_eq!(a.text(Id::Status), "3");
    a.click(Id::Stop).advance(5.);
    assert_eq!(a.text(Id::Status), "3");
    a.advance(5.);
    assert_eq!(a.text(Id::Status), "3 failed");
}
