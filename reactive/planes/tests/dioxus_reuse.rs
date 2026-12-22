#![cfg(feature = "dioxus")]
//! A cell in the place of a disposed one has readers of its own.
use craft_planes::dioxus::{Store, SyncStore};
use dioxus_core::{ReactiveContext, ScopeId, VNode, VirtualDom};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

fn context() -> (ReactiveContext, Arc<AtomicU32>) {
    let n = Arc::new(AtomicU32::new(0));
    let w = n.clone();
    (ReactiveContext::new_with_callback(move || { w.fetch_add(1, Ordering::Relaxed); }, ScopeId::ROOT, std::panic::Location::caller()), n)
}

#[test]
fn a_store_wakes_the_reader_of_a_cell_in_a_reused_place() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        let store = Store::new();
        let (old, a) = store.write(|cx| cx.scope(|cx| cx.input(1u64)));
        let (ra, _) = context();
        assert_eq!(ra.run_in(|| store.get(a)), 1);
        // The row goes, another comes: its cell takes the place.
        store.write(|cx| cx.dispose(old));
        let (_, b) = store.write(|cx| cx.scope(|cx| cx.input(2u64)));
        let (rb, woken) = context();
        assert_eq!(rb.run_in(|| store.get(b)), 2);
        store.write(|cx| cx[b] = 3);
        assert_eq!(woken.load(Ordering::Relaxed), 1);
    });
}

#[test]
fn a_sync_store_wakes_the_reader_of_a_cell_in_a_reused_place() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        let store = SyncStore::new();
        let (old, a) = store.write(|cx| cx.scope(|cx| cx.input(1u64)));
        let (ra, _) = context();
        assert_eq!(ra.run_in(|| store.get(a)), 1);
        store.write(|cx| cx.dispose(old));
        let (_, b) = store.write(|cx| cx.scope(|cx| cx.input(2u64)));
        let (rb, woken) = context();
        assert_eq!(rb.run_in(|| store.get(b)), 2);
        store.write(|cx| cx[b] = 3);
        assert_eq!(woken.load(Ordering::Relaxed), 1);
    });
}

#[test]
fn watchers_of_disposed_cells_go() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        let store = Store::new();
        for i in 0..2000u64 {
            let (scope, a) = store.write(|cx| cx.scope(|cx| cx.input(i)));
            let hold = store.write(|cx| cx.scope(|cx| cx.input(i)));
            let (rc, woken) = context();
            assert_eq!(rc.run_in(|| store.get(a)), i);
            // Another place each time, so no watcher is reused.
            store.write(|cx| cx[a] += 1);
            assert_eq!(woken.load(Ordering::Relaxed), 1, "row {i}");
            store.write(|cx| { cx.dispose(scope); cx.dispose(hold.0); });
        }
        assert!(store.write(|cx| cx.__census().effects) < 100);
    });
}

#[test]
fn a_cell_written_and_disposed_at_once() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        let store = Store::new();
        let (scope, (a, d)) = store.write(|cx| cx.scope(|cx| { let a = cx.input(1u64); (a, cx.derive(move |cx| cx[a] + 1)) }));
        let (rc, _) = context();
        assert_eq!(rc.run_in(|| store.get(a) + store.get(d)), 3);
        store.write(|cx| { cx[a] = 2; cx.dispose(scope); });
        store.write(|_| ());
    });
}

#[test]
fn a_cell_first_read_inside_another_cells_read_wakes_its_reader() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        let store = Store::new();
        let (rows, cells) = store.write(|cx| { let cells = [cx.input(1u64), cx.input(2)]; (cx.input(cells.to_vec()), cells) });
        let (rc, woken) = context();
        // A list component: its rows' cells read as it goes over the list.
        let total = || store.read(rows, |rows| rows.iter().map(|&c| store.get(c)).sum::<u64>());
        assert_eq!(rc.run_in(total), 3);
        store.write(|cx| cx[cells[1]] = 5);
        assert_eq!(woken.load(Ordering::Relaxed), 1);
        assert_eq!(rc.run_in(total), 6);
        store.write(|cx| cx[cells[0]] = 5);
        store.write(|cx| cx[cells[1]] = 6);
        assert_eq!(woken.load(Ordering::Relaxed), 3);
        assert_eq!(rc.run_in(total), 11);
    });
}

/// Runs `f`, which may hang, on a thread of its own, in a `VirtualDom`.
fn ends(f: impl Fn() + Send + 'static) {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let t = std::thread::spawn(move || { let _done = tx; VirtualDom::new(|| VNode::empty()).in_scope(ScopeId::ROOT, f) });
    if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(std::time::Duration::from_secs(if cfg!(miri) { 1200 } else { 30 })) { panic!("it waits for itself") }
    if let Err(p) = t.join() { std::panic::resume_unwind(p) }
}

#[test]
fn a_sync_stores_cell_first_read_inside_another_cells_read_wakes_its_reader() {
    ends(|| {
        let store = SyncStore::new();
        let (rows, cells) = store.write(|cx| { let cells = [cx.input(1u64), cx.input(2)]; (cx.input(cells.to_vec()), cells) });
        let (rc, woken) = context();
        let total = || store.read(rows, |rows| rows.iter().map(|&c| store.get(c)).sum::<u64>());
        assert_eq!(rc.run_in(total), 3);
        // Another reads one of them, not inside a read, before any write.
        let (other, other_woken) = context();
        assert_eq!(other.run_in(|| store.get(cells[1])), 2);
        store.write(|cx| cx[cells[1]] = 5);
        assert_eq!((woken.load(Ordering::Relaxed), other_woken.load(Ordering::Relaxed)), (1, 1));
        assert_eq!(rc.run_in(total), 6);
        // Written on another thread.
        std::thread::scope(|s| { s.spawn(|| store.write(|cx| cx[cells[0]] = 5)); });
        store.write(|cx| cx[cells[1]] = 6);
        assert_eq!(woken.load(Ordering::Relaxed), 3);
        assert_eq!(rc.run_in(total), 11);
    });
}

#[test]
fn a_sync_store_used_inside_its_write_says_so() {
    ends(|| {
        let store = SyncStore::new();
        let (a, b) = store.write(|cx| (cx.input(1u64), cx.input(2u64)));
        let said = |f: &dyn Fn()| *std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_err().downcast::<&str>().unwrap();
        let (rc, woken) = context();
        rc.run_in(|| {
            assert!(said(&|| { store.write(|_| store.get(a)); }).contains("inside its own"));
            assert!(said(&|| store.write(|_| store.write(|_| ()))).contains("inside its own"));
            assert!(said(&|| store.read(a, |_| store.write(|cx| cx[b] = 3))).contains("inside its own"));
        });
        // It goes on: `a`, read above, wakes its reader.
        store.write(|cx| cx[a] = 4);
        assert_eq!(woken.load(Ordering::Relaxed), 1);
        assert_eq!((store.get(a), store.get(b)), (4, 2));
    });
}

/// A component reading, over and over, cells another thread writes: the one
/// has its context and wants the cell's list of readers, the other the list
/// and wants the context.
#[test]
fn a_reader_and_a_writer_of_a_sync_store_at_once() {
    ends(|| {
        let store = SyncStore::new();
        let cells = store.write(|cx| (0..200u64).map(|i| cx.input(i)).collect::<Vec<_>>());
        let list = store.write(|cx| cx.input(cells.clone()));
        let (rc, _) = context();
        std::thread::scope(|s| {
            for t in 0..2 {
                let (store, cells) = (&store, &cells);
                s.spawn(move || for i in 0..if cfg!(miri) { 200 } else { 20_000usize } { store.write(|cx| cx[cells[(i * 7 + t) % 200]] += 1); });
            }
            for i in 0..if cfg!(miri) { 40 } else { 2000usize } {
                rc.reset_and_run_in(|| {
                    store.get(cells[i % 200]);
                    store.read(list, |l| l[..1 + i % 9].iter().map(|&c| store.get(c)).sum::<u64>());
                });
            }
        });
        let (rc, woken) = context();
        rc.run_in(|| for &c in &cells { store.get(c); });
        for &c in &cells { store.write(|cx| cx[c] += 1); }
        assert_eq!(woken.load(Ordering::Relaxed), 200);
    });
}

/// A cell first read inside another cell's read, then changed by an edit
/// another thread sent: the write that takes it in wakes the reader.
#[test]
fn a_sent_edit_wakes_the_reader_of_a_cell_read_inside_a_read() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        macro_rules! check { ($store:expr) => {
            let store = $store;
            let (a, b, writer) = store.write(|cx| (cx.input(1u64), cx.input(2u64), cx.writer()));
            let (rc, woken) = context();
            assert_eq!(rc.run_in(|| store.read(a, |a| *a + store.get(b))), 3);
            writer.write(b, 5);
            store.write(|_| ());
            assert_eq!(store.get(b), 5);
            assert_eq!(woken.load(Ordering::Relaxed), 1);
        } }
        check!(Store::new());
        check!(SyncStore::new());
    });
}

/// As above, the edit taken in as another cell is first read, not by a
/// write; and one that ends the cell.
#[test]
fn a_sent_edit_a_first_read_takes_in_wakes_the_reader_of_a_cell_read_inside_a_read() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        macro_rules! check { ($store:expr) => {
            let store = $store;
            let (a, b, c, writer) = store.write(|cx| (cx.input(1u64), cx.input(2u64), [cx.input(3u64), cx.input(4u64)], cx.writer()));
            let (rc, woken) = context();
            assert_eq!(rc.run_in(|| store.read(a, |a| *a + store.get(b))), 3);
            writer.write(b, 5);
            let (other, _) = context();
            assert_eq!(other.run_in(|| store.get(c[0])), 3);
            assert_eq!((store.get(b), woken.load(Ordering::Relaxed)), (5, 1));
            let (scope, d) = store.write(|cx| cx.scope(|cx| cx.input(6u64)));
            assert_eq!(rc.run_in(|| store.read(a, |_| store.get(d))), 6);
            writer.send(move |cx| cx.dispose(scope));
            assert_eq!(other.run_in(|| store.get(c[1])), 4);
            store.write(|cx| cx[b] = 7);
            assert_eq!(woken.load(Ordering::Relaxed), 2);
        } }
        check!(Store::new());
        check!(SyncStore::new());
    });
}
