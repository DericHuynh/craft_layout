//! The prototype is additive. The ordinary transaction and staged suites
//! continue to exercise the original entry points.
use craft_planes::{fresh, root};
use std::{
    cell::{Cell, RefCell},
    future::poll_fn,
    rc::Rc,
    task::{Poll, Waker},
};

#[derive(Default, Clone)]
struct Gate(Rc<RefCell<Option<Waker>>>);
impl Gate {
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
    fn open(&self) {
        self.0.borrow_mut().take().unwrap().wake();
    }
}

#[test]
fn reads_see_writes_and_effects_only_see_the_final_value() {
    root(|cx| {
        let n = cx.input(1);
        let double = cx.derive(move |cx| cx[n] * 2);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let out = seen.clone();
        cx.effect(move |cx| cx[double], move |_, v| out.borrow_mut().push(v));
        cx.flush();
        let local = 5;
        let result = cx.unified().transaction(|tx| {
            tx.set(n, 2);
            assert_eq!(tx.get(n), 2);
            assert_eq!(tx.get(double), 4);
            tx.update(n, |n| *n += local);
            assert_eq!(tx.get(double), 14);
            tx.write(|cx| cx.transaction(|cx| cx[n] += 1));
            assert_eq!(&*seen.borrow(), &[2]);
            tx.read(|cx| (cx[n], cx[double]))
        });
        assert_eq!(result, (8, 16));
        assert_eq!(&*seen.borrow(), &[2, 16]);
    });
}

#[test]
fn borrowed_reads_non_clone_inputs_and_collections() {
    struct File(String);
    root(|cx| {
        let file = cx.input(File(String::new()));
        let sizes = cx.keyed::<u32, usize>();
        let text = String::from("main.rs");
        let result = cx.unified().transaction(|tx| {
            tx.update(file, |file| file.0.push_str(&text));
            let len = tx.read(|cx| cx[file].0.len());
            tx.write(|cx| cx.insert(sizes, 1, len));
            assert_eq!(tx.read(|cx| cx.get(sizes, &1).copied()), Some(text.len()));
            text.as_str()
        });
        assert_eq!(result, "main.rs");
    });
}

#[test]
fn sync_error_is_a_return_value_and_set_keeps_equality_cutoff() {
    root(|cx| {
        let n = cx.input(0);
        let reads = Rc::new(Cell::new(0));
        let called = reads.clone();
        let counted = cx.derive(move |cx| {
            called.set(called.get() + 1);
            cx[n]
        });
        assert_eq!(cx[counted], 0);
        let r = cx.unified().transaction(|tx| {
            tx.set(n, 0);
            assert_eq!(tx.get(counted), 0);
            assert_eq!(reads.get(), 1);
            tx.set(n, 1);
            Err::<(), _>("sync")
        });
        assert_eq!(r, Err("sync"));
        assert_eq!(cx[counted], 1);
    });
}

#[test]
fn async_updates_rebase_and_commit_only_once() {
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
        let receipt = cx.unified().transaction(async move |tx| {
            tx.update(x, |n| *n += 2);
            first.wait().await;
            tx.set(y, 7);
            second.wait().await;
            Ok::<_, ()>(42)
        });
        assert!(receipt.is_pending());
        assert_eq!(receipt.take(), None);
        a.open();
        cx.poll_ready();
        assert_eq!((cx[x], cx[y]), (0, 0));
        cx.unified().transaction(|tx| tx.set(x, 3));
        b.open();
        cx.poll_ready();
        assert_eq!(&*seen.borrow(), &[(0, 0), (3, 0), (5, 7)]);
        assert!(!receipt.is_pending());
        assert_eq!(receipt.take(), Some(Ok(42)));
        assert_eq!(receipt.take(), None);
    });
}

#[test]
fn errors_and_cancellation_discard_queued_writes() {
    root(|cx| {
        let n = cx.input(0);
        for cancel in [false, true] {
            let gate = Gate::default();
            let resume = gate.clone();
            let token = Rc::new(RefCell::new(None));
            let worker = token.clone();
            let receipt = cx.unified().transaction(async move |tx| {
                worker.replace(Some(tx.cancellation()));
                tx.set(n, 1);
                resume.wait().await;
                Err::<(), _>("offline")?;
                Ok::<_, &str>(())
            });
            if cancel {
                cx.cancel_action(receipt.action);
            }
            gate.open();
            cx.poll_ready();
            assert_eq!(cx[n], 0);
            assert_eq!(token.borrow().as_ref().unwrap().is_cancelled(), cancel);
            assert!(!receipt.is_pending());
            assert_eq!(
                receipt.take(),
                if cancel { None } else { Some(Err("offline")) }
            );
        }
    });
}

#[test]
fn scoped_actions_cancel_on_disposal_and_ignore_late_wakes() {
    root(|cx| {
        let n = cx.input(0);
        let gate = Gate::default();
        let resume = gate.clone();
        let (child, ()) = cx.scope(|cx| {
            cx.unified().transaction(async move |tx| {
                tx.set(n, 2);
                resume.wait().await;
            });
        });
        cx.dispose(child);
        gate.open();
        cx.poll_ready();
        assert_eq!(cx[n], 0);
    });
}

#[test]
fn branded_sync_and_async_transactions_can_borrow_the_environment() {
    let name = String::from("editor");
    let label = name.as_str();
    fresh(|cx| {
        let size = cx.input(0usize);
        cx.unified().transaction(|tx| {
            tx.set(size, label.len());
            assert_eq!(tx.get(size), 6);
        });
        let gate = Gate::default();
        let resume = gate.clone();
        cx.unified().transaction(async move |tx| {
            resume.wait().await;
            tx.update(size, move |n| *n += label.len());
        });
        gate.open();
        cx.poll_ready();
        assert_eq!(cx[size], 12);
    });
}

#[test]
fn ordinary_outputs_need_no_equality_or_clone_and_borrow_never_clones() {
    struct Document(String);
    impl Clone for Document {
        fn clone(&self) -> Self {
            panic!("accidental clone")
        }
    }
    struct Answer(usize);
    root(|cx| {
        let doc = cx.input(Document("abc".into()));
        let label = cx.derive(move |cx| cx[doc].0.to_uppercase());
        let answer = cx.unified().transaction(|tx| {
            assert_eq!(tx.borrow(doc).0, "abc");
            tx.update(doc, |v| v.0.push('d'));
            assert_eq!(&*tx.borrow(label), "ABCD");
            Answer(tx.borrow(doc).0.len())
        });
        assert_eq!(answer.0, 4);
    });
}

#[test]
fn explicit_routes_support_pinned_values_and_movable_futures() {
    use std::{future::ready, marker::PhantomPinned};
    root(|cx| {
        let n = cx.input(0);
        let pinned = cx.unified().sync(|tx| {
            tx.set(n, 1);
            (tx.get(n), PhantomPinned)
        });
        assert_eq!(pinned.0, 1);
        let unpolled = cx.unified().sync(|tx| ready(tx.get(n)));
        assert_eq!(unpolled.into_inner(), 1);
        let r = cx.unified().schedule(|tx| {
            tx.set(n, 2);
            ready(Ok::<_, ()>(42))
        });
        assert_eq!(r.take(), Some(Ok(42)));
        assert_eq!(cx[n], 2);
    });
}

#[test]
fn typed_callback_joins_the_effect_batch_and_does_not_require_a_receipt() {
    root(|cx| {
        let n = cx.input(0);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let out = seen.clone();
        cx.effect(move |cx| cx[n], move |_, v| out.borrow_mut().push(v));
        cx.flush();
        for answer in [Ok(2), Err(3)] {
            cx.unified().try_transaction(
                async move |tx| {
                    tx.set(n, 10);
                    answer
                },
                move |cx, r| cx[n] += r.unwrap_or_else(|e| e),
            );
        }
        assert_eq!(&*seen.borrow(), &[0, 12, 15]);
    });
}

#[test]
fn async_snapshot_reads_private_changes_on_both_sides_of_an_await() {
    root(|cx| {
        let count = cx.input(1);
        let title = cx.input(String::from("old"));
        let seen = Rc::new(RefCell::new(Vec::new()));
        let out = seen.clone();
        cx.effect(
            move |cx| (cx[count], cx[title].clone()),
            move |_, v| out.borrow_mut().push(v),
        );
        cx.flush();
        let gate = Gate::default();
        let resume = gate.clone();
        let receipt = cx
            .unified()
            .snapshot(count)
            .and(title)
            .transaction(async move |tx| {
                assert_eq!(tx.get(count), 1);
                tx.update(count, |n| *n += 1);
                tx.set(title, "new".to_owned());
                assert_eq!(tx.get(count), 2);
                resume.wait().await;
                assert_eq!(&*tx.borrow(title), "new");
                let label = tx.borrow(title);
                tx.update(count, |n| *n += label.len());
                Ok::<_, ()>(tx.get(count))
            });
        assert_eq!(cx[count], 1);
        assert_eq!(cx[title], "old");
        gate.open();
        cx.poll_ready();
        assert_eq!(receipt.take(), Some(Ok(5)));
        assert_eq!(&*seen.borrow(), &[(1, "old".into()), (5, "new".into())]);
    });
}

#[test]
fn conflict_on_a_read_only_dependency_prevents_even_the_first_write() {
    use craft_planes::unified::SnapshotError;
    fresh(|cx| {
        let dest = cx.input(0);
        let source = cx.input(2);
        let gate = Gate::default();
        let resume = gate.clone();
        let receipt = cx
            .unified()
            .snapshot(dest)
            .and(source)
            .transaction(async move |tx| {
                tx.set(dest, tx.get(source) * 10);
                resume.wait().await;
                assert_eq!(tx.get(source), 2);
                assert_eq!(tx.get(dest), 20);
            });
        cx.transaction(|cx| cx.set(source, 3));
        gate.open();
        cx.poll_ready();
        assert_eq!(receipt.take(), Some(Err(SnapshotError::Conflict)));
        assert_eq!((cx[dest], cx[source]), (0, 3));
    });
}

#[test]
fn cancelled_and_rejected_drafts_are_discarded() {
    use craft_planes::unified::SnapshotError;
    root(|cx| {
        let n = cx.input(1);
        for cancel in [false, true] {
            let gate = Gate::default();
            let resume = gate.clone();
            let token = Rc::new(RefCell::new(None));
            let worker = token.clone();
            let receipt = cx.unified().snapshot(n).transaction(async move |tx| {
                worker.replace(Some(tx.cancellation()));
                tx.set(n, 2);
                resume.wait().await;
                Err::<(), _>("offline")
            });
            if cancel {
                cx.cancel_action(receipt.action);
            }
            gate.open();
            cx.poll_ready();
            assert_eq!(cx[n], 1);
            assert_eq!(token.borrow().as_ref().unwrap().is_cancelled(), cancel);
            assert_eq!(
                receipt.take(),
                if cancel {
                    None
                } else {
                    Some(Err(SnapshotError::Aborted("offline")))
                }
            );
        }
    });
}

#[test]
fn snapshot_selection_and_reads_do_not_clone_twice() {
    #[derive(PartialEq)]
    struct Doc(Rc<Cell<usize>>);
    impl Clone for Doc {
        fn clone(&self) -> Self {
            self.0.set(self.0.get() + 1);
            Doc(self.0.clone())
        }
    }
    root(|cx| {
        let count = Rc::new(Cell::new(0));
        let doc = cx.input(Doc(count.clone()));
        let receipt = cx
            .unified()
            .snapshot(doc)
            .and(doc)
            .transaction(async move |tx| {
                assert_eq!(tx.borrow(doc).0.get(), 1);
                assert_eq!(tx.borrow(doc).0.get(), 1);
            });
        assert_eq!(receipt.take(), Some(Ok(())));
        assert_eq!(count.get(), 1);
    });
}
