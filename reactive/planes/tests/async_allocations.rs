//! Budget the steady-state paths exercised by examples/transactions.
//! Three pointer-sized words fit a dynamic handle and a u64 on 64-bit hosts.
#![cfg(target_pointer_width = "64")]

use craft_planes::{root, staged};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    future::poll_fn,
    task::Poll,
};

struct Counting;
thread_local! { static CALLS: Cell<Option<usize>> = const { Cell::new(None) }; }

#[global_allocator]
static ALLOC: Counting = Counting;

// SAFETY: requests are passed unchanged to System. The native thread-local
// Cell has a const initializer and needs no allocation or destructor.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.with(|c| {
            if let Some(n) = c.get() {
                c.set(Some(n + 1));
            }
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

async fn yield_once(mut suspend: bool) {
    poll_fn(|cx| {
        if std::mem::take(&mut suspend) {
            cx.waker().wake_by_ref();
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await
}

#[test]
fn two_scalar_writes_need_only_the_job_and_journal_after_warmup() {
    root(|cx| {
        let x = cx.input(0u64);
        let y = cx.input(0u64);
        for unified in [false, true] {
            for suspend in [false, true] {
                for i in 1..=3 {
                    CALLS.with(|c| c.set(Some(0)));
                    if unified {
                        cx.unified().transaction(async move |tx| {
                            tx.set(x, i);
                            yield_once(suspend).await;
                            tx.set(y, i + 1);
                        });
                    } else {
                        cx.transaction(staged(async move |mut tx| {
                            tx.set(x, i);
                            yield_once(suspend).await;
                            tx.set(y, i + 1);
                        }));
                    }
                    if suspend {
                        cx.poll_ready();
                    }
                    let calls = CALLS.with(|c| c.take().unwrap());
                    assert_eq!((cx[x], cx[y]), (i, i + 1));
                    if i > 1 {
                        assert!(
                            calls <= 2,
                            "unified={unified}, suspend={suspend}, calls={calls}"
                        );
                    }
                }
            }
        }
    });
}
