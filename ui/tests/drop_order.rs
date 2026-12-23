//! What an app's closure reads as a part ends, in a destructor that has no
//! context: the view layer's state is there still.
use craft_ui::prelude::*;
use craft_ui::rx::{Keyed, KeyedVirtualList, Row, Shown, components::{GridList, Table}, drag::DragAndDrop, for_each, show};
use std::{alloc::{GlobalAlloc, Layout, System}, cell::{Cell, RefCell}, rc::Rc};

/// The system's, what it frees overwritten and, once `KEEPING`, not given
/// back: what a read of it finds and whether it was written to are seen.
struct Watched;
const FREED: u8 = 0x55;
const MOST: usize = 1 << 14;
thread_local! {
    static KEEPING: Cell<bool> = const { Cell::new(false) };
    static KEPT: Cell<usize> = const { Cell::new(0) };
    static BLOCKS: [Cell<(*mut u8, usize)>; MOST] = const { [const { Cell::new((std::ptr::null_mut(), 0)) }; MOST] };
}
// SAFETY: the system's own, a block written to while it is still ours.
unsafe impl GlobalAlloc for Watched {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 { unsafe { System.alloc(layout) } }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        // SAFETY: the caller's block, of this size.
        unsafe { at.write_bytes(FREED, layout.size()) };
        if !KEEPING.get() { return unsafe { System.dealloc(at, layout) }; }
        let n = KEPT.replace(KEPT.get() + 1);
        BLOCKS.with(|blocks| blocks[n].set((at, layout.size())));
    }
}
#[global_allocator]
static ALLOCATOR: Watched = Watched;

/// Whether a block kept since `KEEPING` was written to.
fn written() -> bool {
    BLOCKS.with(|blocks| blocks[..KEPT.get()].iter().any(|block| {
        let (at, size) = block.get();
        // SAFETY: freed, and kept by the allocator: nobody else's.
        (0..size).any(|i| unsafe { at.add(i).read_volatile() } != FREED)
    }))
}

/// Runs `f` as it is dropped.
struct Last<F: FnMut()>(F);
impl<F: FnMut()> Drop for Last<F> {
    fn drop(&mut self) { (self.0)() }
}

/// What is to be done as the part ends.
type Look<'b, T> = Rc<RefCell<Option<Box<dyn FnOnce() -> T + 'b>>>>;
fn set<'b, T>(look: &Look<'b, T>, f: impl FnOnce() -> T + 'b) { *look.borrow_mut() = Some(Box::new(f)); }

/// What `look` gives in a closure the view layer keeps, as the part ends:
/// it holds what `make` made after that closure.
fn at_the_end<T: 'static>(make: impl 'static + for<'b> Fn(&mut Ui<'b>, Look<'b, T>) -> View<'b>) -> T {
    let (on, seen) = (HostCell::new(true), Rc::new(Cell::new(None)));
    let (given, out, make) = (on.clone(), seen.clone(), Rc::new(make));
    let mut app = Harness::rx(300.0, 200.0, move |_| {
        let (given, out, make) = (given.clone(), out.clone(), make.clone());
        column().child(show(move |cx| given.get(cx)).then(move |Row { cx, .. }| {
            let look: Look<'_, T> = Rc::default();
            let (kept, out) = (look.clone(), out.clone());
            let last = Last(move || { let look = kept.borrow_mut().take(); out.set(look.map(|look| look())); });
            cx.animated(move |_| { let _ = &last; 0.0 }, 1.0);
            make(cx, look)
        })).into()
    });
    let _ = app.frame();
    KEEPING.set(true);
    on.set(false);
    let _ = app.frame();
    KEEPING.set(false);
    assert!(!written(), "written to after it was freed");
    seen.take().expect("the part has ended")
}

fn words<'b>(cx: &mut Ui<'b>) -> Keyed<'b, u32, String> {
    let words = cx.keyed();
    cx.insert(words, 1, "x".to_string());
    words
}
fn shown<'b>() -> View<'b> { text(|_| Text::data("x")).into() }

#[test]
fn a_selection() {
    assert!(at_the_end(|cx, look| {
        let k = words(cx);
        let s = cx.filter(k, |_, _| true);
        set(&look, move || Shown::source(&s) == k);
        shown()
    }));
}
#[test]
fn a_page() {
    assert!(at_the_end(|cx, look| {
        let k = words(cx);
        let s = cx.filter(k, |_, _| true);
        let page = cx.first(s, 1);
        set(&look, move || Shown::source(&page) == k);
        shown()
    }));
}
#[test]
fn a_group() {
    assert!(at_the_end(|cx, look| {
        let k = words(cx);
        let groups = cx.group_by(k, |_, _| 1u8);
        set(&look, move || Shown::source(&groups.group(1)) == k);
        shown()
    }));
}
#[test]
fn a_list_not_mounted() {
    at_the_end(|cx, look| {
        let list: KeyedVirtualList<u32> = for_each(|_| 0..100u32).key(|k| *k).virtualized(cx, 20.0, |_| shown());
        set(&look, move || drop(list.anchor_end()));
        shown()
    });
}

/// Nothing drags, so there is no handle.
#[test]
fn a_rows_drag_handle() {
    assert!(at_the_end(|_, look| {
        GridList::new().items(vec![1u32, 2]).drag_and_drop(DragAndDrop::new()).row(move |row| {
            let states = row.states();
            set(&look, move || states.drag_handle(Text::data("drag")).is_none());
            shown()
        }).into()
    }));
}
#[test]
fn a_table_rows_drag_handle() {
    assert!(at_the_end(|cx, look| {
        let k = words(cx);
        Table::new(k).column(|c| c.view_with_row(Text::untranslated("Word"), move |_, _, row| {
            let row = row.clone();
            set(&look, move || row.drag_handle(Text::data("drag")).is_none());
            shown()
        })).drag_and_drop(DragAndDrop::new()).into()
    }));
}
