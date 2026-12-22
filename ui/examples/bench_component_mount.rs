//! Warm window construction and first frame, including the model and bindings.
//! CRAFT_THREADS=1 cargo run --release --example bench_component_mount -- 51
//! Add `--drag` after the sample count to compare ordinary template rows with
//! identical draggable rows. The last pair windows 10,000 items to 20 rows.
//! Request counts include reallocations at their new size. Count separately
//! from timing, and drop the window outside both measurements.
use craft_ui::{
    prelude::*,
    rx::{
        self,
        components::{
            Button, Checkbox, ColumnLayout, ColumnPin, GridEdit, Slider, Table, TextInput,
        },
    },
    web::WebApp,
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    time::Instant,
};

struct Counting;
#[global_allocator]
static ALLOCATOR: Counting = Counting;
static TRACK: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

fn record(p: *mut u8, bytes: usize) -> *mut u8 {
    if !p.is_null() && TRACK.load(Relaxed) {
        CALLS.fetch_add(1, Relaxed);
        BYTES.fetch_add(bytes, Relaxed);
    }
    p
}

// SAFETY: all memory operations go through System with the original
// pointers and layouts. The counters do not allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        record(unsafe { System.alloc(l) }, l.size())
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        record(unsafe { System.alloc_zeroed(l) }, l.size())
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        record(unsafe { System.realloc(p, l, n) }, n)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}

fn title(s: &'static str) -> Text {
    Text::untranslated(s)
}

#[derive(Clone, PartialEq)]
struct Item {
    code: usize,
    owner: String,
    units: usize,
}

fn grid<'b, const N: usize>(cx: &mut Ui<'b>) -> View<'b> {
    let items = cx.keyed::<usize, Item>();
    for i in 0..N {
        cx.insert(
            items,
            i,
            Item {
                code: i,
                owner: format!("Owner {i}"),
                units: i % 30,
            },
        );
    }
    let selected = cx.input(vec![2usize]);
    let sort = cx.input(None);
    let mut layout = ColumnLayout::new(["code", "owner", "units"]);
    layout.pin("code", ColumnPin::Start);
    let edit = GridEdit::new(title("Save"), title("Cancel"));
    Table::new(items)
        .label(title("Inventory"))
        .checked(selected)
        .sort(sort)
        .column_layout(layout)
        .column(|c| {
            c.text(title("Code"), |_, item| Text::data(item.code.to_string()))
                .key("code")
                .row_header()
                .sort_by_key(|item| item.code)
                .width(px(140.))
        })
        .column(|c| {
            c.editable(
                title("Owner"),
                edit,
                |item| item.owner.clone(),
                |item, v| item.owner = v,
            )
            .key("owner")
            .width(px(270.))
        })
        .column(|c| {
            c.text(title("Units"), |_, item| Text::data(item.units.to_string()))
                .key("units")
                .sort_by_key(|item| item.units)
                .width(px(140.))
        })
        .h(px(450.))
        .into()
}

fn settings<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let mut form = rx::column();
    for i in 0..10 {
        let enabled = cx.input(true);
        let name = cx.input(format!("Group {i}"));
        let weight = cx.input(0.5f32);
        form = form.child(
            rx::row()
                .child(Checkbox::new(enabled).label(title("Enabled")))
                .child(TextInput::new(name).label(title("Group name")))
                .child(Slider::new(weight).label(title("Weight")))
                .child(Button::new(title("Reset")).on_click(move |cx| cx[weight] = 0.5)),
        );
    }
    form.into()
}

// A dashboard mixes context-free display components with controls that
// read the inherited size or disabled state when mounted.
fn dashboard<'b>(_: &mut Ui<'b>) -> View<'b> {
    use rx::components::{Card, Kbd, Label, Link, Separator, Tag};
    let mut dashboard = rx::column().gap_2();
    for _ in 0..3 {
        let mut cards = rx::row().gap_2();
        for name in ["Billing", "Accounts", "Reports"] {
            cards = cards.child(
                Card::new()
                    .w(px(310.))
                    .title(title(name))
                    .child(Label::new(title("Last deployment")))
                    .child(Tag::new(title("Healthy")))
                    .child(Separator::horizontal())
                    .footer(
                        rx::row()
                            .child(Link::new(title("Details")))
                            .child(Kbd::new(title("D"))),
                    ),
            );
        }
        dashboard = dashboard.child(cards);
    }
    dashboard.into()
}

fn rows<'b, const N: u32, const DRAG: bool, const WINDOW: bool>(cx: &mut Ui<'b>) -> View<'b> {
    let items = cx.keyed::<u32, String>();
    for i in 0..N {
        cx.insert(items, i, format!("Document {i}.rs"));
    }
    let shown = cx.filter(items, |_, _| true);
    fn row<'c, 'b, const DRAG: bool>(
        rx::Template { item, .. }: rx::Template<'c, 'b, u32, String>,
    ) -> View<'c> {
        let title = rx::text(move |cx| Text::data(cx[item].clone())).h(px(32.));
        if DRAG {
            title
                .drag_data(move |cx| craft_ui::events::DragData::Text(cx[item].clone()))
                .into()
        } else {
            title.into()
        }
    }
    if WINDOW {
        rx::for_each_in(shown)
            .virtualized(32.)
            .template(cx, row::<DRAG>)
            .h(px(640.))
            .into()
    } else {
        rx::column()
            .h(px(640.))
            .overflow_y_scroll()
            .child(rx::for_each_in(shown).template(row::<DRAG>))
            .into()
    }
}

type Build = for<'b> fn(&mut Ui<'b>) -> View<'b>;

fn sample(build: Build, count: bool) -> (u128, u128, usize, usize) {
    CALLS.store(0, Relaxed);
    BYTES.store(0, Relaxed);
    TRACK.store(count, Relaxed);
    let start = Instant::now();
    let mut app = WebApp::measured(1024., 720., build);
    let mount = start.elapsed();
    let frame = app.frame(0.).expect("first paint");
    let total = start.elapsed();
    TRACK.store(false, Relaxed);
    assert!(!frame.is_empty());
    (
        mount.as_nanos(),
        total.as_nanos(),
        CALLS.load(Relaxed),
        BYTES.load(Relaxed),
    )
}

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .map(|s| s.parse().unwrap())
        .unwrap_or(51);
    assert!(n > 0);
    let cases: &[(&str, Build)] = if std::env::args().any(|arg| arg == "--drag") {
        &[
            ("plain32", rows::<32, false, false>),
            ("drag32", rows::<32, true, false>),
            ("plain512", rows::<512, false, false>),
            ("drag512", rows::<512, true, false>),
            ("window10000", rows::<10000, false, true>),
            ("drag_window10000", rows::<10000, true, true>),
        ]
    } else {
        &[
            ("grid12", grid::<12>),
            ("grid512", grid::<512>),
            ("settings", settings),
            ("dashboard", dashboard),
        ]
    };
    println!("case,mount_ns,through_frame_ns,calls,requested_bytes");
    for &(name, build) in cases {
        for _ in 0..5 {
            sample(build, false);
        }
        for _ in 0..n {
            let (mount, total, _, _) = sample(build, false);
            let (_, _, calls, bytes) = sample(build, true);
            println!("{name},{mount},{total},{calls},{bytes}");
        }
    }
}
