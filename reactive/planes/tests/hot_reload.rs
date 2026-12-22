//! Manual reloads are process-wide, so exercise the whole lifecycle in one test.
#![cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]

use craft_planes::{hot, root};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Default)]
struct Probe {
    // Stand in for changed callback bodies without loading a native library.
    // Writing this ordinary Cell cannot invalidate any graph node.
    revision: Cell<u32>,
    reads: Cell<u32>,
    changes: RefCell<Vec<u32>>,
    effects: RefCell<Vec<u32>>,
    deliveries: RefCell<Vec<u32>>,
}

#[test]
fn reload_recomputes_once_at_flush_and_preserves_live_state() {
    root(|cx| {
        let probe = Rc::new(Probe::default());
        probe.revision.set(1);
        let original = cx.input(3u32);
        let edited = cx.input(30u32);
        let family = cx.bindings(|_, target: &mut Rc<Probe>, value: &u32| {
            target.deliveries.borrow_mut().push(*value);
        });
        let (scope, (selected, increment)) = cx.scope(|cx| {
            let p = probe.clone();
            let selected = cx.derive(move |cx| {
                p.reads.set(p.reads.get() + 1);
                if p.revision.get() == 1 {
                    cx[original]
                } else {
                    cx[edited]
                }
            });
            let p = probe.clone();
            cx.on_change(selected, move |cx| {
                p.changes.borrow_mut().push(cx[selected])
            });

            // Independent of the derive. Each must refresh even without a
            // change reaching it through the ordinary subscription graph.
            let (rule, sink) = (probe.clone(), probe.clone());
            cx.effect(
                move |cx| cx[edited] + rule.revision.get(),
                move |_, value| sink.effects.borrow_mut().push(value),
            );
            let p = probe.clone();
            cx.bind(family, probe.clone(), move |cx| {
                cx[edited] * p.revision.get()
            });
            let p = probe.clone();
            let increment = cx.handler(move |cx, by: &u32| cx[edited] += by * p.revision.get());
            (selected, increment)
        });
        cx.flush();
        assert!(cx.call(increment, &2));
        cx.flush();
        assert_eq!(cx[edited], 32);
        assert_eq!(probe.reads.get(), 1);
        assert!(probe.changes.borrow().is_empty());

        probe.revision.set(2);
        hot::request_reload();
        hot::request_reload();
        assert_eq!(cx[selected], 3, "a request alone runs no code");
        cx.flush();
        assert_eq!(probe.reads.get(), 2, "one recomputation for both requests");
        assert_eq!(cx[edited], 32, "input preserved, handler never replayed");
        assert_eq!(cx[selected], 32);
        assert_eq!(*probe.changes.borrow(), [32]);
        assert_eq!(*probe.effects.borrow(), [31, 33, 34]);
        assert_eq!(*probe.deliveries.borrow(), [30, 32, 64]);

        hot::request_reload();
        cx.flush();
        cx[original] = 9;
        cx.flush();
        assert_eq!(probe.reads.get(), 3, "old subscription removed");
        assert_eq!(*probe.changes.borrow(), [32], "equal results stay quiet");
        assert!(cx.call(increment, &1));
        cx.flush();
        assert_eq!(cx[edited], 34);
        assert_eq!(*probe.changes.borrow(), [32, 34], "new subscription live");
        assert_eq!(*probe.effects.borrow(), [31, 33, 34, 36]);
        assert_eq!(*probe.deliveries.borrow(), [30, 32, 64, 68]);

        cx.dispose(scope);
        assert!(!cx.call(increment, &1));
        probe.revision.set(3);
        hot::request_reload();
        cx.flush();
        assert_eq!(probe.reads.get(), 4);
        assert_eq!(probe.effects.borrow().len(), 4);
        assert_eq!(probe.deliveries.borrow().len(), 4);
        assert_eq!(Rc::strong_count(&probe), 1, "scope released all callbacks");
    });
}
