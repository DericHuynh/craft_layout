//! Deterministic task, subscription and atomic mutation contracts.
use craft_planes::{CancelGuard, Stream, root, staged, try_staged};
use std::{
    cell::{Cell, RefCell},
    future::poll_fn,
    pin::Pin,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Poll, Waker},
};

#[derive(Clone, Default)]
struct Gate(Rc<RefCell<Option<Waker>>>);
impl Gate {
    fn open(&self) {
        self.0.borrow_mut().take().unwrap().wake();
    }
    async fn wait(&self) {
        let mut first = true;
        poll_fn(|cx| {
            if std::mem::take(&mut first) {
                self.0.replace(Some(cx.waker().clone()));
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await
    }
}

#[test]
fn ordinary_writes_across_two_awaits_publish_once() {
    root(|cx| {
        let x = cx.input(0);
        let y = cx.input(0);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let out = seen.clone();
        cx.effect(
            move |cx| (cx[x], cx[y]),
            move |_, v| out.borrow_mut().push(v),
        );
        cx.flush();
        let a = Gate::default();
        let b = Gate::default();
        let (first, second) = (a.clone(), b.clone());
        cx.atomic(
            move |mut tx| async move {
                tx.set(x, 1);
                first.wait().await;
                tx.set(y, 5);
                second.wait().await;
                tx.update(x, |x| *x += 1);
                Ok::<_, ()>(())
            },
            move |cx, r| {
                r.unwrap();
                cx[y] += 1;
            },
        );
        assert_eq!((cx[x], cx[y]), (0, 0));
        a.open();
        cx.poll_ready();
        assert_eq!((cx[x], cx[y]), (0, 0));
        b.open();
        cx.poll_ready();
        assert_eq!(&*seen.borrow(), &[(0, 0), (2, 6)]);
    })
}

#[test]
fn failed_and_cancelled_transactions_discard_staged_and_optimistic_writes() {
    for cancel in [false, true] {
        root(|cx| {
            let saved = cx.input(0);
            let shown = cx.optimistic(move |cx| cx[saved]);
            let gate = Gate::default();
            let waiter = gate.clone();
            let called = cx.input(false);
            let action = cx.atomic_with(
                move |cx, mut tx| {
                    cx.set_optimistic(shown, 7);
                    async move {
                        tx.set(saved, 9);
                        waiter.wait().await;
                        Err::<(), _>("offline")
                    }
                },
                move |cx, r| {
                    assert_eq!(r, Err("offline"));
                    cx[called] = true;
                },
            );
            assert_eq!((cx[shown], cx[saved]), (7, 0));
            if cancel {
                cx.cancel_action(action);
            }
            gate.open();
            cx.poll_ready();
            assert_eq!((cx[shown], cx[saved], cx[called]), (0, 0, !cancel));
        })
    }
}

#[test]
fn concurrent_mutations_apply_to_current_state_in_completion_order() {
    root(|cx| {
        let items = cx.input(Vec::new());
        let gates = [Gate::default(), Gate::default()];
        for (i, g) in gates.iter().cloned().enumerate() {
            cx.atomic(
                move |mut tx| async move {
                    tx.update(items, move |v| v.push(i));
                    g.wait().await;
                    Ok::<_, ()>(())
                },
                |_, _| {},
            );
        }
        for i in [1, 0] {
            gates[i].open();
            cx.poll_ready();
        }
        assert_eq!(cx[items], [1, 0]);
    })
}

struct Sequence(usize, usize, Rc<Cell<bool>>);
impl Stream for Sequence {
    type Item = usize;
    fn poll_next(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<usize>> {
        let n = self.0;
        self.0 += 1;
        Poll::Ready((n < self.1).then_some(n))
    }
}
impl Drop for Sequence {
    fn drop(&mut self) {
        self.2.set(true);
    }
}

#[test]
fn streams_are_ordered_fair_and_close_once() {
    root(|cx| {
        let dropped = Rc::new(Cell::new(false));
        let received = cx.input(Vec::new());
        let ends = cx.input(0);
        cx.subscribe(
            Sequence(0, 8, dropped.clone()),
            move |cx, v| cx[received].push(v),
            move |cx| cx[ends] += 1,
        );
        let g = Gate::default();
        let waiter = g.clone();
        let other = cx.input(false);
        cx.task(async move { waiter.wait().await }, move |cx, _| {
            cx[other] = true
        });
        g.open();
        assert_eq!(cx.poll_ready_budget(2), 2);
        assert!(cx[other] && cx.has_ready_tasks());
        assert_eq!(cx[received], [0, 1]);
        cx.poll_ready();
        assert_eq!(cx[received], (0..8).collect::<Vec<_>>());
        assert_eq!(cx[ends], 1);
        assert!(dropped.get());
        assert!(!cx.has_ready_tasks());
    })
}

#[test]
fn disposing_a_hot_stream_cancels_it_and_leaves_stale_wakes_inert() {
    root(|cx| {
        let dropped = Rc::new(Cell::new(false));
        let count = cx.input(0);
        let (child, ()) = cx.scope(|cx| {
            cx.subscribe(
                Sequence(0, usize::MAX, dropped.clone()),
                move |cx, _| cx[count] += 1,
                |_| panic!("closed after cancellation"),
            );
        });
        assert_eq!(cx.poll_ready_budget(7), 7);
        cx.dispose(child);
        assert!(dropped.get());
        assert_eq!(cx.poll_ready(), 0);
        assert_eq!(cx[count], 8);
    })
}

#[test]
fn duplicate_wakes_and_old_generations_are_ignored() {
    root(|cx| {
        let gate = Gate::default();
        let g = gate.clone();
        let t = cx.task(async move { g.wait().await }, |_, _| {});
        let waker = gate.0.borrow().clone().unwrap();
        for _ in 0..1000 {
            waker.wake_by_ref();
        }
        assert_eq!(cx.poll_ready(), 1);
        cx.cancel(t);
        cx.task(std::future::pending::<()>(), |_, _| panic!());
        waker.wake();
        assert_eq!(cx.poll_ready(), 0);
    })
}

#[test]
fn abort_hooks_run_once_even_if_registered_after_cancellation() {
    let hits = Arc::new(AtomicUsize::new(0));
    let guard = CancelGuard::new();
    let token = guard.token();
    let h = hits.clone();
    let nested = token.clone();
    token.on_cancel(move || {
        nested.on_cancel(move || {
            h.fetch_add(1, Ordering::Relaxed);
        })
    });
    drop(guard);
    assert!(token.is_cancelled());
    assert_eq!(hits.load(Ordering::Relaxed), 1);
    let guard = CancelGuard::new();
    guard
        .token()
        .on_cancel(|| panic!("successful completion is not cancellation"));
    guard.finish();
}

#[test]
fn explicit_readiness_keeps_the_first_answer_dependency() {
    root(|cx| {
        let gate = Gate::default();
        let g = gate.clone();
        let query = cx.input(2u32);
        let answer = cx.derive(move |cx| {
            let g = g.clone();
            let n = cx[query];
            async move {
                g.wait().await;
                n * 2
            }
        });
        let label = cx.when_ready(move |cx| Some(*cx.latest(answer)? + 1), |_| 0);
        assert_eq!(cx[label], 0);
        assert!(cx.is_loading(answer));
        gate.open();
        cx.poll_ready();
        assert_eq!(cx[label], 5);
        assert!(!cx.is_loading(answer));
    })
}

#[test]
fn atomic_action_keeps_optimistic_state_until_joined_reload() {
    root(|cx| {
        let gate = Gate::default();
        let worker = gate.clone();
        let request = Gate::default();
        let response = request.clone();
        let server = cx.input(0);
        let shown = cx.optimistic(move |cx| cx[server]);
        let joined = Rc::new(RefCell::new(None));
        let pending = joined.clone();
        cx.atomic_with(
            move |cx, mut writes| {
                cx.set_optimistic(shown, 9);
                async move {
                    writes.set(server, 3);
                    worker.wait().await;
                    Ok::<(), ()>(())
                }
            },
            move |cx, _| {
                *pending.borrow_mut() = cx.join_action();
                cx.task(
                    async move {
                        response.wait().await;
                    },
                    move |cx, _| {
                        cx[server] = 10;
                        let j = pending.borrow_mut().take().unwrap();
                        cx.leave_action(j);
                    },
                );
            },
        );
        assert_eq!((cx[shown], cx[server]), (9, 0));
        gate.open();
        cx.poll_ready();
        assert_eq!((cx[shown], cx[server]), (9, 3));
        request.open();
        cx.poll_ready();
        assert_eq!((cx[shown], cx[server]), (10, 10));
    })
}

#[test]
fn stale_wake_after_another_edit_cannot_start_work() {
    root(|cx| {
        let id = cx.input(1u32);
        let started = Rc::new(Cell::new(0));
        let n = started.clone();
        let gate = Gate::default();
        let worker = gate.clone();
        let item = cx.derive(move |cx| {
            let input = cx[id];
            n.set(n.get() + 1);
            let g = worker.clone();
            async move {
                g.wait().await;
                input
            }
        });
        assert!(cx.is_loading(item));
        let old = gate.0.borrow().clone().unwrap();
        cx[id] = 2;
        assert_eq!(cx.latest(item), None);
        assert_eq!(started.get(), 2);
        cx[id] = 3;
        old.wake();
        assert_eq!(cx.poll_ready(), 0);
        assert_eq!(started.get(), 2);
        assert_eq!(cx.latest(item), None);
        assert_eq!(started.get(), 3);
        gate.open();
        cx.poll_ready();
        assert_eq!(cx.latest(item), Some(&3));
    });
}

#[test]
fn scope_disposal_aborts_an_atomic_worker_before_commit() {
    root(|cx| {
        let state = cx.input(0u32);
        let token = Rc::new(RefCell::new(None));
        let t = token.clone();
        let gate = Gate::default();
        let g = gate.clone();
        let (child, ()) = cx.scope(|cx| {
            cx.atomic(
                move |mut tx| async move {
                    t.replace(Some(tx.cancellation()));
                    tx.set(state, 1);
                    g.wait().await;
                    Ok::<_, ()>(())
                },
                |_, _| panic!("completion after disposal"),
            );
        });
        cx.dispose(child);
        assert!(token.borrow().as_ref().unwrap().is_cancelled());
        gate.open();
        cx.poll_ready();
        assert_eq!(cx[state], 0);
    });
}

#[test]
fn transaction_keeps_sync_reads_and_batches_each_async_commit() {
    root(|cx| {
        let n = cx.input(0);
        let saved = cx.input(false);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let out = seen.clone();
        cx.effect(
            move |cx| (cx[n], cx[saved]),
            move |_, v| out.borrow_mut().push(v),
        );
        cx.flush();

        let gate = Gate::default();
        let resume = gate.clone();
        let borrowed = String::from("local");
        let result = cx.transaction(|tx| {
            tx.set(n, 1);
            tx.update(n, |v| *v += 1);
            assert_eq!(tx[n], 2);
            tx.transaction(staged(async move |mut tx| {
                tx.update(n, |v| *v += 10);
                resume.wait().await;
                tx.set(saved, true);
            }));
            assert_eq!(&*seen.borrow(), &[(0, false)]);
            borrowed.as_str()
        });
        assert_eq!(result, "local");
        cx.transaction(|tx| tx.set(n, 5));
        assert_eq!(&*seen.borrow(), &[(0, false), (2, false), (5, false)]);
        gate.open();
        cx.poll_ready();
        assert_eq!(
            &*seen.borrow(),
            &[(0, false), (2, false), (5, false), (15, true)]
        );
    });
}

#[test]
fn fallible_transaction_commits_with_completion_or_reports_error_alone() {
    root(|cx| {
        let value = cx.input(0);
        let status = cx.input("");
        let seen = Rc::new(RefCell::new(Vec::new()));
        let out = seen.clone();
        cx.effect(
            move |cx| (cx[value], cx[status]),
            move |_, v| out.borrow_mut().push(v),
        );
        cx.flush();
        for (next, response) in [(1, Ok("ok")), (2, Err("failed"))] {
            let gate = Gate::default();
            let resume = gate.clone();
            cx.transaction(try_staged(
                async move |mut tx| {
                    tx.set(value, next);
                    resume.wait().await;
                    let label = response?;
                    tx.update(value, |v| *v += 10);
                    Ok::<_, &str>(label)
                },
                move |cx, result| cx[status] = result.unwrap_or_else(|e| e),
            ));
            assert_ne!(cx[value], next);
            gate.open();
            cx.poll_ready();
        }
        assert_eq!(&*seen.borrow(), &[(0, ""), (11, "ok"), (11, "failed")]);
    });
}

#[test]
fn cancelling_a_staged_transaction_stops_the_worker_and_ignores_late_wakes() {
    root(|cx| {
        let n = cx.input(0);
        let token = Rc::new(RefCell::new(None));
        let worker = token.clone();
        let gate = Gate::default();
        let resume = gate.clone();
        let action = cx.transaction(try_staged(
            async move |mut tx| {
                worker.replace(Some(tx.cancellation()));
                tx.set(n, 1);
                resume.wait().await;
                Ok::<_, ()>(())
            },
            |_, _| panic!("completion after cancellation"),
        ));
        cx.cancel_action(action);
        assert!(token.borrow().as_ref().unwrap().is_cancelled());
        gate.open();
        cx.poll_ready();
        assert_eq!(cx[n], 0);
    });
}

#[test]
fn branded_transactions_can_borrow_their_environment() {
    let external = String::from("scoped");
    let label = external.as_str();
    craft_planes::fresh(|cx| {
        let n = cx.input(0);
        let gate = Gate::default();
        let resume = gate.clone();
        cx.transaction(staged(async move |mut tx| {
            resume.wait().await;
            tx.write(move |cx| cx[n] = label.len());
        }));
        gate.open();
        cx.poll_ready();
        assert_eq!(cx[n], 6);
    });
}

#[test]
fn plain_transaction_returns_a_future_without_scheduling_it() {
    root(|cx| {
        let n = cx.input(0);
        let future = cx.transaction(|tx| {
            tx.set(n, 1);
            let snapshot = tx[n];
            async move { snapshot + 1 }
        });
        cx.poll_ready();
        assert_eq!(cx[n], 1);
        assert_eq!(futures_util::FutureExt::now_or_never(future), Some(2));
    });
}

#[test]
fn immediately_ready_staged_work_joins_the_outer_transaction() {
    root(|cx| {
        let n = cx.input(0);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let out = seen.clone();
        cx.effect(move |cx| cx[n], move |_, v| out.borrow_mut().push(v));
        cx.flush();
        cx.transaction(|tx| {
            tx.set(n, 1);
            tx.transaction(staged(async move |mut tx| {
                tx.update(n, |x| *x += 1);
            }));
            assert_eq!(tx[n], 2);
            tx.set(n, 3);
        });
        assert_eq!(&*seen.borrow(), &[0, 3]);
    });
}

#[test]
fn cancellation_first_requested_after_action_end_observes_the_outcome() {
    root(|cx| {
        let mut escaped = None;
        let action = cx.atomic(
            |tx| {
                escaped = Some(tx);
                std::future::pending::<Result<(), ()>>()
            },
            |_, _| panic!("cancelled"),
        );
        cx.cancel_action(action);
        let token = escaped.take().unwrap().cancellation();
        assert!(token.is_cancelled());

        cx.atomic(
            |tx| {
                escaped = Some(tx);
                std::future::ready(Ok::<_, ()>(()))
            },
            |_, _| {},
        );
        let token = escaped.take().unwrap().cancellation();
        assert!(!token.is_cancelled());
        let marker = Arc::new(());
        let capture = marker.clone();
        token.on_cancel(move || {
            drop(capture);
            panic!("completed action cancelled");
        });
        // A completed action must discard late hooks immediately.
        assert_eq!(Arc::strong_count(&marker), 1);
    });
}

#[test]
fn pinned_producer_stays_in_place_through_schedule_growth_and_drop() {
    struct Pinned {
        first: Cell<*const Self>,
        _pin: std::marker::PhantomPinned,
    }

    impl std::future::Future for Pinned {
        type Output = ();
        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
            let address = std::ptr::from_ref(self.as_ref().get_ref());
            if self.first.get().is_null() {
                self.first.set(address);
                cx.waker().wake_by_ref();
                return Poll::Pending;
            }
            assert_eq!(self.first.get(), address);
            Poll::Ready(())
        }
    }

    impl Drop for Pinned {
        fn drop(&mut self) {
            assert_eq!(self.first.get(), std::ptr::from_ref(self));
        }
    }

    root(|cx| {
        let mut cancelled = None;
        for i in 0..64 {
            let task = cx.task(
                Pinned {
                    first: Cell::new(std::ptr::null()),
                    _pin: std::marker::PhantomPinned,
                },
                |_, ()| {},
            );
            if i == 0 {
                cancelled = Some(task);
            }
        }
        cx.cancel(cancelled.unwrap());
        assert_eq!(cx.poll_ready(), 63);
    });
}

#[test]
fn queued_writes_keep_order_and_drop_every_capture_once_on_unwind_or_rollback() {
    #[repr(align(64))]
    struct Large {
        _marker: Rc<()>,
    }

    for fail_at in [None, Some(0u8), Some(1), Some(7), Some(12)] {
        let writes = Rc::new(Cell::new(0));
        let observed = writes.clone();
        let marker = Rc::new(());
        let captured = marker.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            root(|cx| {
                cx.atomic(
                    async move |mut tx| {
                        for i in 0..12 {
                            let writes = writes.clone();
                            let capture = captured.clone();
                            if i == 1 {
                                let large = Large { _marker: capture };
                                tx.write(move |_| {
                                    drop(large);
                                    assert_ne!(fail_at, Some(i));
                                    assert_eq!(writes.replace(i + 1), i);
                                });
                            } else {
                                tx.write(move |_| {
                                    drop(capture);
                                    assert_ne!(fail_at, Some(i));
                                    assert_eq!(writes.replace(i + 1), i);
                                });
                            }
                        }
                        if fail_at == Some(12) { Err(()) } else { Ok(()) }
                    },
                    |_, _| {},
                );
            });
        }));
        assert_eq!(result.is_err(), fail_at.is_some_and(|i| i < 12));
        assert_eq!(observed.get(), fail_at.map_or(12, |i| i % 12));
        assert_eq!(Rc::strong_count(&marker), 1);
    }
}

#[test]
fn child_task_cannot_write_through_a_reused_cell_after_disposal() {
    root(|cx| {
        let gate = Gate::default();
        let producer = gate.clone();
        let captured = Rc::new(());
        let in_future = captured.clone();
        let (child, ()) = cx.scope(|cx| {
            let old = cx.input(0u64);
            cx.task(
                async move {
                    producer.wait().await;
                    drop(in_future);
                },
                move |cx, ()| cx[old] = 99,
            );
        });
        cx.dispose(child);
        assert_eq!(Rc::strong_count(&captured), 1);
        let replacement = cx.input(42u64);
        gate.open();
        assert_eq!(cx.poll_ready(), 0);
        assert_eq!(cx[replacement], 42);
    });
}

#[test]
fn root_allocations_outlive_pending_fresh_job_destructors() {
    struct Record(&'static str, Rc<RefCell<Vec<&'static str>>>);
    impl Drop for Record {
        fn drop(&mut self) {
            self.1.borrow_mut().push(self.0);
        }
    }

    let order = Rc::new(RefCell::new(Vec::new()));
    craft_planes::fresh(|cx| {
        let owner = cx.alloc_owned(Record("allocation", order.clone()));
        let task = Record("task", order.clone());
        cx.task(
            async move {
                std::future::pending::<()>().await;
                std::hint::black_box(owner);
                drop(task);
            },
            |_, ()| panic!("pending"),
        );
        let action = Record("action", order.clone());
        cx.action(
            |_| std::future::pending::<()>(),
            move |_, ()| {
                std::hint::black_box(owner);
                drop(action);
            },
        );
        let _ = cx.alloc_owned(Record("later allocation", order.clone()));
    });
    let order = order.borrow();
    assert_eq!(order.len(), 4);
    assert_eq!(&order[2..], &["later allocation", "allocation"]);
}

#[test]
fn retained_mutation_releases_failed_writes_and_rejects_late_writes() {
    for cancel in [false, true] {
        root(|cx| {
            let marker = Rc::new(());
            let held = marker.clone();
            let mut escaped = None;
            let action = cx.atomic(
                |mut tx| {
                    tx.write(move |_| drop(held));
                    escaped = Some(tx);
                    async move {
                        if cancel {
                            std::future::pending::<()>().await;
                        }
                        Err::<(), ()>(())
                    }
                },
                move |_, _| assert!(!cancel),
            );
            if cancel {
                cx.cancel_action(action);
            }
            let mut tx = escaped.unwrap();
            assert_eq!(Rc::strong_count(&marker), 1);
            let late = marker.clone();
            tx.write(move |_| drop(late));
            assert_eq!(Rc::strong_count(&marker), 1);
            assert_eq!(tx.cancellation().is_cancelled(), cancel);
        });
    }
}

#[test]
fn delayed_child_completion_owns_nested_jobs_and_handlers() {
    for action in [false, true] {
        craft_planes::fresh(|cx| {
            let first = Gate::default();
            let second = Gate::default();
            let marker = Rc::new(());
            let (child, ()) = cx.scope(|cx| {
                let start = first.clone();
                let next = second.clone();
                let held = marker.clone();
                let owner = cx.alloc(7u32);
                let done = move |cx: &mut craft_planes::Cx<_, _>, ()| {
                    assert!(cx.this().is_some());
                    let handler_capture = held.clone();
                    cx.handler(move |_, _: &()| {
                        std::hint::black_box((&handler_capture, owner));
                    });
                    cx.task(
                        async move {
                            next.wait().await;
                            std::hint::black_box((held, owner));
                        },
                        |_, ()| panic!("nested job escaped"),
                    );
                };
                let future = async move { start.wait().await };
                if action {
                    cx.action(|_| future, done);
                } else {
                    cx.task(future, done);
                }
            });
            first.open();
            assert_eq!(cx.poll_ready(), 1);
            assert!(cx.this().is_none());
            assert_eq!(Rc::strong_count(&marker), 3);
            cx.dispose(child);
            assert_eq!(Rc::strong_count(&marker), 1);
            second.open();
            assert_eq!(cx.poll_ready(), 0);
        });
    }
}

#[test]
fn root_job_polled_in_a_child_keeps_its_nested_work_at_the_root() {
    craft_planes::fresh(|cx| {
        let first = Gate::default();
        let second = Gate::default();
        let start = first.clone();
        let next = second.clone();
        let completed = cx.input(false);
        cx.task(async move { start.wait().await }, move |cx, ()| {
            assert!(cx.this().is_none());
            cx.task(async move { next.wait().await }, move |cx, ()| {
                cx[completed] = true
            });
        });
        first.open();
        let (child, ()) = cx.scope(|cx| {
            assert_eq!(cx.poll_ready(), 1);
            assert!(cx.this().is_some());
        });
        cx.dispose(child);
        second.open();
        assert_eq!(cx.poll_ready(), 1);
        assert!(cx[completed]);
    });
}

#[test]
fn self_disposing_stream_drops_before_its_owner_on_return_and_panic() {
    struct Observed {
        stream_dropped: Rc<Cell<bool>>,
        observed: Rc<Cell<Option<bool>>>,
    }
    impl Drop for Observed {
        fn drop(&mut self) {
            self.observed.set(Some(self.stream_dropped.get()));
        }
    }

    for panic in [false, true] {
        craft_planes::fresh(|cx| {
            let observed = Rc::new(Cell::new(None));
            let stream_dropped = Rc::new(Cell::new(false));
            let (_child, ()) = cx.scope(|cx| {
                let owner = cx.this().unwrap();
                let lifetime = cx.alloc_owned(Observed {
                    stream_dropped: stream_dropped.clone(),
                    observed: observed.clone(),
                });
                cx.subscribe(
                    Sequence(0, 3, stream_dropped.clone()),
                    move |cx, n| {
                        if n == 1 {
                            cx.dispose(owner);
                            assert_eq!(lifetime.observed.get(), None);
                            if panic {
                                panic!("interrupted subscription");
                            }
                        }
                    },
                    |_| panic!("cancelled subscription completed"),
                );
            });
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.poll_ready()));
            assert_eq!(result.is_err(), panic);
            assert!(cx.this().is_none());
            assert_eq!(observed.get(), Some(true));
            assert_eq!(cx.poll_ready(), 0);
        });
    }
}

#[test]
fn disposing_action_owner_in_start_rolls_back_before_scheduling() {
    root(|cx| {
        let shown = cx.optimistic(|_| 0);
        cx.scope(|cx| {
            let owner = cx.this().unwrap();
            cx.action(
                |cx| {
                    cx.set_optimistic(shown, 5);
                    cx.dispose(owner);
                    async { panic!("cancelled action polled") }
                },
                |_, ()| panic!("cancelled action completed"),
            );
        });
        assert_eq!(cx[shown], 0);
        assert!(cx.join_action().is_none());
    });
}

#[test]
fn panicking_action_restores_optimistic_state_and_enclosing_frame() {
    root(|cx| {
        let shown = cx.optimistic(|_| 0);
        let gate = Gate::default();
        let start = gate.clone();
        cx.action(
            |cx| {
                cx.set_optimistic(shown, 5);
                async move { start.wait().await }
            },
            |_, ()| panic!("completion failed"),
        );
        assert_eq!(cx[shown], 5);
        gate.open();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.poll_ready()));
        assert!(result.is_err());
        assert_eq!(cx[shown], 0);
        assert!(cx.join_action().is_none());
        cx.action(
            |cx| {
                cx.set_optimistic(shown, 7);
                std::future::ready(())
            },
            move |cx, ()| assert_eq!(cx[shown], 7),
        );
        assert_eq!(cx[shown], 0);
    });
}

#[test]
fn a_panicking_job_does_not_discard_later_wakes() {
    root(|cx| {
        let first = Gate::default();
        let second = Gate::default();
        let a = first.clone();
        let b = second.clone();
        let delivered = cx.input(false);
        cx.task(async move { a.wait().await }, |_, ()| panic!("failed job"));
        cx.task(async move { b.wait().await }, move |cx, ()| cx[delivered] = true);
        first.open();
        second.open();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.poll_ready()));
        assert!(result.is_err());
        assert!(!cx[delivered]);
        cx.poll_ready();
        assert!(cx[delivered]);
    });
}
