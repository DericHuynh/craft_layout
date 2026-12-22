//! Real native rule replacements. Neither test hosts a UI or patches Rust closures.
#![cfg(all(feature = "hot-reload", debug_assertions, target_os = "linux"))]

use craft_planes::hot::{Rule, Watcher};
use craft_planes::{Cx, Shared};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex, mpsc};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(30);
const RATE_SOURCE: &str = "pub fn rate(x: u64, y: u64) -> u64 { x + y }";

fn rate(x: u64, y: u64) -> u64 {
    x + y
}

fn watch(path: &Path, source: &str, rules: &[&'static Rule]) -> Watcher {
    std::fs::write(path, source).unwrap();
    // SAFETY: a private temporary directory, trusted scalar-only functions and
    // their matching declarations. The only edits below replace integer arithmetic.
    unsafe { Watcher::start(path, source, rules) }.unwrap()
}

fn edit(watcher: &Watcher, path: &Path, source: &str) {
    let staged = path.with_extension("next");
    std::fs::write(&staged, source).unwrap();
    std::fs::rename(staged, path).unwrap();
    watcher.recv_timeout(TIMEOUT).unwrap().unwrap();
}

#[derive(Default)]
struct Request {
    wake: RefCell<Option<Waker>>,
    released: Cell<bool>,
    dropped: Cell<bool>,
}

impl Request {
    fn release(&self) {
        self.released.set(true);
        self.wake.borrow_mut().take().unwrap().wake();
    }
}

struct Wait(Rc<Request>);

impl Future for Wait {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0.released.get() {
            Poll::Ready(())
        } else {
            self.0.wake.replace(Some(cx.waker().clone()));
            Poll::Pending
        }
    }
}

impl Drop for Wait {
    fn drop(&mut self) {
        self.0.dropped.set(true);
    }
}

#[test]
fn replaced_rule_cancels_pending_work_and_fences_its_late_wake() {
    static RATE: Rule = Rule::new("async.rate", 1, "rate", ["x", "y"], rate);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rule.rs");
    let watcher = watch(&path, RATE_SOURCE, &[&RATE]);
    let mut cx: Cx = Cx::new();
    let rule = cx.rule(&RATE);
    let requests = Rc::new(RefCell::new(Vec::new()));
    let queue = Rc::clone(&requests);
    let reply = cx.derive(move |cx| {
        let calculate = cx[rule].clone();
        let wait = Wait(Rc::default());
        queue.borrow_mut().push(Rc::clone(&wait.0));
        async move {
            wait.await;
            calculate.call(6, 7)
        }
    });
    let deliveries = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&deliveries);
    cx.effect(
        move |cx| cx[reply],
        move |_, value| log.borrow_mut().push(value),
    );
    cx.flush();
    let first = Rc::clone(&requests.borrow()[0]);

    edit(&watcher, &path, &RATE_SOURCE.replace("x + y", "x * y"));
    cx.flush();
    assert!(first.dropped.get(), "old future retained after adoption");
    assert_eq!(requests.borrow().len(), 2);
    let second = Rc::clone(&requests.borrow()[1]);
    first.release();
    cx.poll_ready();
    assert!(deliveries.borrow().is_empty());
    assert_eq!(cx.latest(reply), None);
    assert!(!second.dropped.get());

    second.release();
    cx.poll_ready();
    assert_eq!(cx[reply], 42);
    assert_eq!(*deliveries.borrow(), [42]);
    assert_eq!(requests.borrow().len(), 2);
}

#[test]
fn parallel_pulls_observe_one_module_revision_and_sleepers_skip_intermediate_edits() {
    fn tax(x: u64, y: u64) -> u64 {
        rate(x, y) + 1
    }
    static RATE: Rule = Rule::new("parallel.rate", 1, "rate", ["x", "y"], rate);
    static TAX: Rule = Rule::new("parallel.tax", 1, "tax", ["x", "y"], tax);
    let source = "fn base(x: u64, y: u64) -> u64 { x + y }
        pub fn rate(x: u64, y: u64) -> u64 { base(x, y) }
        pub fn tax(x: u64, y: u64) -> u64 { base(x, y) + 1 }";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rules.rs");
    let watcher = watch(&path, source, &[&RATE, &TAX]);

    let mut sleepy: Cx = Cx::new();
    let slow_rate = sleepy.rule(&RATE);
    let slow_tax = sleepy.rule(&TAX);
    let snapshot = sleepy.derive(move |cx| (cx[slow_rate].call(2, 3), cx[slow_tax].call(2, 3)));
    assert_eq!(sleepy[snapshot], (5, 6));

    let mut cx: Cx<Shared> = Cx::new();
    let price = cx.rule(&RATE);
    let fee = cx.rule(&TAX);
    let (started, wait_for_start) = mpsc::channel();
    let (resume, resumed) = mpsc::channel();
    let gate = Arc::new(Mutex::new(Some((started, resumed))));
    let rows: Vec<_> = (0..256)
        .map(|i| {
            let gate = Arc::clone(&gate);
            cx.derive(move |cx| {
                let amount = cx[price].call(i, 3);
                if i == 0
                    && let Some((begin, finish)) = gate.lock().unwrap().take()
                {
                    begin.send(()).unwrap();
                    finish.recv_timeout(TIMEOUT).unwrap();
                }
                (amount, cx[fee].call(i, 3))
            })
        })
        .collect();

    // Finish publishing a new module between two reads in one worker.
    let watcher = std::thread::scope(|scope| {
        let path = &path;
        let writer = scope.spawn(move || {
            wait_for_start.recv_timeout(TIMEOUT).unwrap();
            edit(&watcher, path, &source.replace("x + y", "x + y + 10"));
            resume.send(()).unwrap();
            watcher
        });
        cx.__settle_with(3, 0);
        writer.join().unwrap()
    });
    for (i, &row) in rows.iter().enumerate() {
        assert_eq!(cx[row], (i as u64 + 3, i as u64 + 4));
    }

    cx.__flush_with(3, 0);
    for (i, &row) in rows.iter().enumerate() {
        assert_eq!(cx[row], (i as u64 + 13, i as u64 + 14));
    }
    let retained = cx[price].clone();
    edit(&watcher, &path, &source.replace("x + y", "x + y + 20"));
    cx.__settle_with(3, 0);
    assert_eq!(cx[rows[2]], (25, 26));
    assert_eq!(sleepy[snapshot], (5, 6));
    sleepy.flush();
    assert_eq!(sleepy[snapshot], (25, 26));
    assert_eq!(
        retained.call(2, 3),
        15,
        "a retained handle pins its library"
    );
}

#[test]
fn late_mount_transaction_and_watcher_drop_use_consistent_revisions() {
    static FEE: Rule = Rule::new("lifetime.fee", 1, "rate", ["x", "y"], rate);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rates.rs");
    let watcher = watch(&path, RATE_SOURCE, &[&FEE]);
    // SAFETY: identical trusted fixture. Only one session may own the rule.
    assert!(unsafe { Watcher::start(&path, RATE_SOURCE, &[&FEE]) }.is_err());
    edit(&watcher, &path, &RATE_SOURCE.replace("x + y", "x * y"));
    let mut cx: Cx = Cx::new();
    let fee = cx.rule(&FEE);
    assert_eq!(cx[fee].call(9, 2), 18, "mount after publication");
    let saved = cx[fee].clone();
    cx.transaction(|cx| {
        edit(&watcher, &path, &RATE_SOURCE.replace("x + y", "x - y"));
        cx.flush();
        assert_eq!(cx[fee].call(9, 2), 18, "no mixed generations");
    });
    assert_eq!(cx[fee].call(9, 2), 7);
    drop(watcher);
    assert_eq!(cx[fee].call(9, 2), 7, "still inside the previous revision");
    cx.flush();
    assert_eq!(cx[fee].call(9, 2), 11);
    assert_eq!(saved.call(9, 2), 18, "old library still pinned");
}

#[test]
fn invalid_edits_keep_last_good_module_and_unrelated_rules_stay_cached() {
    static A: Rule = Rule::new("isolate.a", 1, "rate", ["x", "y"], rate);
    static B: Rule = Rule::new("isolate.b", 1, "rate", ["x", "y"], rate);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.rs");
    let other = dir.path().join("b.rs");
    let watcher = watch(&path, RATE_SOURCE, &[&A]);
    let other_watcher = watch(&other, RATE_SOURCE, &[&B]);
    let mut cx: Cx = Cx::new();
    let (owner, old) = cx.scope(|cx| cx.rule(&A));
    assert_eq!(cx[old].call(8, 3), 11);
    cx.dispose(owner);
    cx.flush();
    let a = cx.rule(&A);
    let b = cx.rule(&B);
    let reads = Rc::new(Cell::new(0));
    let counter = reads.clone();
    let unrelated = cx.derive(move |cx| {
        counter.set(counter.get() + 1);
        cx[b].call(8, 3)
    });
    assert_eq!((cx[a].call(8, 3), cx[unrelated]), (11, 11));
    edit(&watcher, &path, &RATE_SOURCE.replace("x + y", "x * y"));
    cx.flush();
    let revision = cx[a].generation();
    assert_ne!(revision, 0);
    for bad in [
        RATE_SOURCE.replace("x: u64, y: u64", "y: u64, x: u64"),
        RATE_SOURCE.replace("x + y", "broken(x, y)"),
    ] {
        std::fs::write(&path, bad).unwrap();
        assert!(watcher.recv_timeout(TIMEOUT).unwrap().is_err());
        cx.flush();
        assert_eq!(cx[a].generation(), revision);
        assert_eq!(cx[a].call(8, 3), 24);
    }
    assert_eq!((cx[unrelated], reads.get()), (11, 1));
    edit(
        &other_watcher,
        &other,
        &RATE_SOURCE.replace("x + y", "x - y"),
    );
    cx.flush();
    assert_eq!((cx[unrelated], reads.get()), (5, 2));
    assert_eq!(cx[a].call(8, 3), 24);
}
