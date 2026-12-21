//! Run with cargo run --release --example transactions.
//! Single-threaded. Allocation counting is enabled only in a separate pass.
use craft_planes::{root, staged, try_staged};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    future::poll_fn,
    hint::black_box,
    rc::Rc,
    task::Poll,
    time::Instant,
};

struct Count;
thread_local! { static ALLOCS: Cell<Option<(usize,usize)>> = const { Cell::new(None) }; }
fn record(bytes: usize) {
    ALLOCS.with(|count| {
        if let Some((calls, size)) = count.get() {
            count.set(Some((calls + 1, size + bytes)));
        }
    });
}
#[global_allocator]
static ALLOC: Count = Count;
// SAFETY: all allocation requests are forwarded unchanged to System.
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        record(l.size());
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        record(l.size());
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        record(n);
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}

async fn suspend() {
    let mut once = true;
    poll_fn(|cx| {
        if std::mem::take(&mut once) {
            cx.waker().wake_by_ref();
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await;
}

fn bench(variant: &str, label: &str, n: usize, mut run: impl FnMut(u64) -> u64) {
    let mut batch = |n: usize| {
        let mut sum = 0u64;
        for i in 1..=n {
            sum = sum.wrapping_add(black_box(run(black_box(i as u64))));
        }
        black_box(sum)
    };
    batch(2048);
    ALLOCS.with(|c| c.set(Some((0, 0))));
    batch(1024);
    let (calls, bytes) = ALLOCS.with(|c| c.take().unwrap());
    let mut times = [0.; 21];
    let mut sum = 0;
    for time in &mut times {
        let start = Instant::now();
        sum = batch(n);
        *time = start.elapsed().as_nanos() as f64 / n as f64;
    }
    times.sort_by(f64::total_cmp);
    println!(
        "{variant},{label},{:.2},{:.2},{:.3},{:.3},{sum}",
        times[10],
        times[19],
        calls as f64 / 1024.,
        bytes as f64 / 1024.
    );
}

fn workloads<const UNIFIED: bool>() {
    let variant = if UNIFIED { "unified" } else { "existing" };
    root(|cx| {
        let x = cx.input(0u64);
        let y = cx.input(0u64);
        bench(variant, "set", 100000, |i| {
            if UNIFIED {
                cx.unified().transaction(|tx| tx.set(x, i));
            } else {
                cx.transaction(|tx| tx.set(x, i));
            }
            cx[x]
        });
        bench(variant, "read_after_update", 100000, |i| {
            if UNIFIED {
                cx.unified().transaction(|tx| {
                    tx.set(x, i);
                    tx.update(x, |x| *x += 1);
                    tx.get(x)
                })
            } else {
                cx.transaction(|tx| {
                    tx.set(x, i);
                    tx.update(x, |x| *x += 1);
                    tx[x]
                })
            }
        });
        let total = cx.derive(move |cx| cx[x] + cx[y]);
        let published = Rc::new(Cell::new(0));
        let out = published.clone();
        cx.effect(move |cx| cx[total], move |_, sum| out.set(sum));
        cx.flush();
        bench(variant, "derived_effect", 30000, |i| {
            let read = if UNIFIED {
                cx.unified().transaction(|tx| {
                    tx.set(x, i);
                    tx.set(y, i + 1);
                    tx.get(total)
                })
            } else {
                cx.transaction(|tx| {
                    tx.set(x, i);
                    tx.set(y, i + 1);
                    tx[total]
                })
            };
            assert_eq!(read, published.get());
            read
        });
        bench(variant, "ready", 10000, |i| {
            if UNIFIED {
                cx.unified().transaction(async move |tx| {
                    tx.set(x, i);
                    tx.set(y, i + 1);
                });
            } else {
                cx.transaction(staged(async move |mut tx| {
                    tx.set(x, i);
                    tx.set(y, i + 1);
                }));
            }
            published.get()
        });
        bench(variant, "suspend", 10000, |i| {
            if UNIFIED {
                cx.unified().transaction(async move |tx| {
                    tx.set(x, i);
                    suspend().await;
                    tx.set(y, i + 1);
                });
            } else {
                cx.transaction(staged(async move |mut tx| {
                    tx.set(x, i);
                    suspend().await;
                    tx.set(y, i + 1);
                }));
            }
            cx.poll_ready();
            published.get()
        });
        bench(variant, "rollback_callback", 10000, |i| {
            if UNIFIED {
                cx.unified().try_transaction(
                    async move |tx| {
                        tx.set(x, i);
                        suspend().await;
                        Err::<(), _>("failed")
                    },
                    |_, r| assert_eq!(r, Err("failed")),
                );
            } else {
                cx.transaction(try_staged(
                    async move |mut tx| {
                        tx.set(x, i);
                        suspend().await;
                        Err::<(), _>("failed")
                    },
                    |_, r| assert_eq!(r, Err("failed")),
                ));
            }
            cx.poll_ready();
            published.get()
        });
        bench(variant, "rollback_retained", 10000, |i| {
            let result = if UNIFIED {
                let receipt = cx.unified().transaction(async move |tx| {
                    tx.set(x, i);
                    suspend().await;
                    Err::<(), _>("failed")
                });
                cx.poll_ready();
                receipt.take()
            } else {
                let receipt = Rc::new(Cell::new(None));
                let out = receipt.clone();
                cx.transaction(try_staged(
                    async move |mut tx| {
                        tx.set(x, i);
                        suspend().await;
                        Err::<(), _>("failed")
                    },
                    move |_, r| out.set(Some(r)),
                ));
                cx.poll_ready();
                receipt.take()
            };
            assert_eq!(result, Some(Err("failed")));
            published.get()
        });
        if UNIFIED {
            bench(variant, "snapshot", 10000, |i| {
                let receipt = cx
                    .unified()
                    .snapshot(x)
                    .and(y)
                    .transaction(async move |tx| {
                        tx.set(x, i);
                        suspend().await;
                        tx.set(y, tx.get(x) + 1);
                    });
                cx.poll_ready();
                assert_eq!(receipt.take(), Some(Ok(())));
                published.get()
            });
        }
        let doc = cx.input("x".repeat(16 * 1024));
        bench(variant, "read_16k", 100000, |i| {
            let pos = i as usize % 16384;
            if UNIFIED {
                cx.unified()
                    .transaction(|tx| tx.borrow(doc).as_bytes()[pos] as u64)
            } else {
                cx.transaction(|tx| tx[doc].as_bytes()[pos] as u64)
            }
        });
        if !UNIFIED {
            bench(variant, "clone_16k", 10000, |i| {
                cx.transaction(|tx| {
                    black_box(tx[doc].clone()).as_bytes()[i as usize % 16384] as u64
                })
            });
        }
    });
}

fn main() {
    println!("variant,case,median_ns,p95_batch_ns,allocations,bytes,checksum");
    if std::env::args().any(|a| a == "--reverse") {
        workloads::<true>();
        workloads::<false>();
    } else {
        workloads::<false>();
        workloads::<true>();
    }
}
