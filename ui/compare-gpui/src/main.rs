//! craft_ui against GPUI (gpui-pre 0.3.12, the snapshot GPUI-Kit 0.9 builds
//! on), headless, on the same UIs. Every frame runs each framework's whole
//! frame on the CPU: input dispatch and state update, then render, layout and
//! paint into its display list (GPUI's `Scene`, craft_ui's scene). Neither
//! side rasterizes. Both shape real text in the same font, Inter: GPUI with
//! its Linux text system (cosmic-text), craft_ui with harfrust. Each mount
//! starts with the font loaded and the shaping caches cold.
//!
//! craft_ui runs two ways. "full paint" builds the whole scene every frame,
//! as GPUI does. "frames" is what craft_ui's canvas frames do: replay only
//! the operations that meet the damage, from per-element caches. Its
//! scenes are smaller (nothing at all when the change is off screen), and
//! a resize, which repaints everything, also rebuilds those caches.
//!
//! Run: `cargo run --release` (`-- --quick` for fewer samples).

use std::hint::black_box;
use std::time::{Duration, Instant};

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Dec,
    Count,
    Inc,
    Bump,
    Target,
}

impl craft_ui::name::Names<craft_ui::name::kind::Id> for Ids {}


const WIDTH: f32 = 1024.0;
const HEIGHT: f32 = 768.0;
// Fixed geometry, identical in both frameworks.
const COUNTER_INC: (f32, f32) = (150.0, 86.0);
const BUMP: (f32, f32) = (50.0, 20.0);

mod craft {
    use craft_ui::prelude::*;
    use craft_ui::rx::button;
    use super::Ids;
    use craft_ui::style::rgb;

    thread_local! {
        /// The value a click updates: host state, for updates without input.
        pub static TARGET: std::cell::RefCell<Option<HostCell<i32>>> = const { std::cell::RefCell::new(None) };
    }

    /// Update the click target's state directly, as data arriving would.
    pub fn bump() {
        TARGET.with(|target| target.borrow().as_ref().expect("a mounted UI").update(|v| *v += 1));
    }

    /// The host-owned value, for the UI to read.
    fn host_value() -> HostCell<i32> {
        let value = HostCell::new(0i32);
        TARGET.with(|target| *target.borrow_mut() = Some(value.clone()));
        value
    }

    #[view]
    pub fn counter(_cx: &mut Ui) {
        let count = host_value();
        column()
            .gap_4()
            .p_6()
            .rounded_xl()
            .border_1()
            .border_color(Sides::ALL, rgb(0xe5e5e5))
            .bg(rgb(0xffffff))
            .shadow_md()
            .child(div().h_7().text_lg().font_semibold().child(label(Text::untranslated("Counter"))))
            .child(
                row().items_center()
                    .gap_3()
                    .child(
                        button()
                            .id(Ids::Dec)
                            .size_9()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .bg(rgb(0xf4f4f5))
                            .when(State::Hover, |s| s.bg(rgb(0xe4e4e7)))
                            .child(label(Text::untranslated("-")))
                            .on(Click, move |_, _| TARGET.with(|target| target.borrow().as_ref().expect("mounted").update(|c| *c -= 1))),
                    )
                    .child(div().w_12().text_2xl().font_bold().child(text(move |cx| Text::data(count.get(cx).to_string())).id(Ids::Count)))
                    .child(
                        button()
                            .id(Ids::Inc)
                            .size_9()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .bg(rgb(0xf4f4f5))
                            .when(State::Hover, |s| s.bg(rgb(0xe4e4e7)))
                            .child(label(Text::untranslated("+")))
                            .on(Click, move |_, _| bump()),
                    ),
            )
    }

    /// A toolbar whose button bumps the middle row's value, over `n` rows.
    /// Each row's value is its own cell, so a bump updates one text.
    #[view]
    pub fn list(cx: &mut Ui, n: usize) {
        let target = host_value();
        let mut rows = Vec::with_capacity(n);
        for i in 0..n {
            rows.push(if i == n / 2 {
                let target = target.clone();
                list_row(i, move |cx| target.get(cx), true)
            } else {
                let own = cx.input(0);
                list_row(i, move |cx| cx[own], false)
            });
        }
        column()
            .child(
                row().h_10().px_2().items_center().child(
                    button()
                        .id(Ids::Bump)
                        .w_24()
                        .h_8()
                        .rounded_md()
                        .bg(rgb(0x18181b))
                        .text_color(rgb(0xffffff))
                        .child(label(Text::untranslated("Bump")))
                        .on(Click, move |_, _| bump()),
                ),
            )
            .child(column().children(rows))
    }

    fn list_row<'b>(i: usize, value: impl Fn(&Ctx<'b>) -> i32 + 'b, target: bool) -> Element<'b> {
        let mut value_text = text(move |cx| Text::data(value(cx).to_string()));
        if target {
            value_text = value_text.id(Ids::Target);
        }
        row().items_center()
            .h_8()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(Sides::ALL, rgb(0xe5e5e5))
            .child(div().child(label(Text::data(&format!("Item {i}")))).flex_1())
            .child(value_text)
            .child(div().px_2().rounded_md().bg(rgb(0xf4f4f5)).child(label(Text::untranslated("tag"))))
    }
}

mod gpu {
    use gpui::{
        AnyView, AnyWindowHandle, App, AppContext, Context, Entity, FontWeight, HeadlessAppContext, IntoElement,
        Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, PlatformInput,
        PlatformTextSystem, Render, StatefulInteractiveElement, StyleRefinement, Styled, Window, div, point,
        prelude::*, px, rgb, size,
    };
    use std::borrow::Cow;
    use std::sync::Arc;

    static INTER: &[u8] = include_bytes!("../../assets/fonts/Inter.ttf");

    thread_local! {
        /// GPUI's Linux text system with only Inter, loaded once.
        static TEXT: Arc<dyn PlatformTextSystem> = {
            let text = gpui_wgpu::CosmicTextSystem::new_without_system_fonts("Inter Variable");
            text.add_fonts(vec![Cow::Borrowed(INTER)]).expect("Inter loads");
            Arc::new(text)
        };
    }

    pub struct Counter {
        pub count: i32,
    }

    impl Render for Counter {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().font_family("Inter Variable").text_sm().bg(rgb(0xffffff)).child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_6()
                    .rounded_xl()
                    .border_1()
                    .border_color(rgb(0xe5e5e5))
                    .bg(rgb(0xffffff))
                    .shadow_md()
                    .child(div().h_7().text_lg().font_weight(FontWeight::SEMIBOLD).child("Counter"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .id("dec")
                                    .size_9()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_md()
                                    .bg(rgb(0xf4f4f5))
                                    .hover(|s| s.bg(rgb(0xe4e4e7)))
                                    .child("-")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.count -= 1;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div().w_12().text_2xl().font_weight(FontWeight::BOLD).child(self.count.to_string()),
                            )
                            .child(
                                div()
                                    .id("inc")
                                    .size_9()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_md()
                                    .bg(rgb(0xf4f4f5))
                                    .hover(|s| s.bg(rgb(0xe4e4e7)))
                                    .child("+")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.count += 1;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
        }
    }

    fn toolbar(bump: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> impl IntoElement {
        div().h_10().px_2().flex().items_center().child(
            div()
                .id("bump")
                .w_24()
                .h_8()
                .rounded_md()
                .bg(rgb(0x18181b))
                .text_color(rgb(0xffffff))
                .child("Bump")
                .on_click(bump),
        )
    }

    fn row(i: usize, value: i32) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .h_8()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(rgb(0xe5e5e5))
            .child(div().flex_1().child(format!("Item {i}")))
            .child(value.to_string())
            .child(div().px_2().rounded_md().bg(rgb(0xf4f4f5)).child("tag"))
    }

    /// One view: a bump re-renders and lays out every row, GPUI's default.
    pub struct List {
        pub values: Vec<i32>,
    }

    impl Render for List {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .font_family("Inter Variable")
                .text_sm()
                .flex()
                .flex_col()
                .bg(rgb(0xffffff))
                .child(toolbar(cx.listener(|this, _, _, cx| {
                    let middle = this.values.len() / 2;
                    this.values[middle] += 1;
                    cx.notify();
                })))
                .child(div().flex().flex_col().children(self.values.iter().enumerate().map(|(i, v)| row(i, *v))))
        }
    }

    pub struct Row {
        index: usize,
        pub value: i32,
    }

    impl Render for Row {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            row(self.index, self.value)
        }
    }

    /// Each row its own cached view: a bump re-renders only the bumped row
    /// and reuses the others' layout and paint, GPUI's best case.
    pub struct CachedList {
        pub rows: Vec<Entity<Row>>,
    }

    impl Render for CachedList {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let target = self.rows[self.rows.len() / 2].clone();
            let mut row_style = StyleRefinement::default();
            row_style = row_style.w_full().h_8();
            div()
                .size_full()
                .font_family("Inter Variable")
                .text_sm()
                .flex()
                .flex_col()
                .bg(rgb(0xffffff))
                .child(toolbar(move |_, _, cx| {
                    target.update(cx, |row, cx| {
                        row.value += 1;
                        cx.notify();
                    })
                }))
                .child(div().flex().flex_col().children(self.rows.iter().map(|row| row.clone().cached(row_style.clone()))))
        }
    }

    pub struct App2 {
        pub cx: HeadlessAppContext,
        pub window: Option<AnyWindowHandle>,
    }

    impl App2 {
        pub fn new() -> Self {
            Self { cx: HeadlessAppContext::new(TEXT.with(Arc::clone)), window: None }
        }

        /// Open the window; GPUI draws the first frame before returning.
        pub fn open<V: Render + 'static>(&mut self, build: impl FnOnce(&mut App) -> Entity<V>) {
            let handle = self.cx.open_window(size(px(super::WIDTH), px(super::HEIGHT)), |_, cx| build(cx)).unwrap();
            self.window = Some(handle.into());
        }

        /// Finish the frame. In GPUI's test mode the app draws every dirty
        /// window once when an update's effects flush, as the platform's
        /// frame callback does in production (minus `present`, which only
        /// hands the scene to a renderer). So the update that dispatched the
        /// input or resize has already drawn its one frame; this runs any
        /// tasks it spawned.
        pub fn frame(&mut self) {
            self.cx.run_until_parked();
        }

        /// Draw unconditionally, as for a forced frame.
        pub fn draw(&mut self) {
            self.cx
                .update_window(self.window.unwrap(), |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
        }

        pub fn click(&mut self, (x, y): (f32, f32)) {
            let position = point(px(x), px(y));
            let modifiers = Modifiers::default();
            self.cx
                .update_window(self.window.unwrap(), |_, window, cx| {
                    window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers }), cx);
                    window.dispatch_event(
                        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 1, first_mouse: false }),
                        cx,
                    );
                    window.dispatch_event(
                        PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count: 1 }),
                        cx,
                    );
                })
                .unwrap();
        }

        pub fn resize(&mut self, width: f32) {
            self.cx
                .update_window(self.window.unwrap(), |_, window, cx| {
                    window.resize(size(px(width), px(super::HEIGHT)));
                    window.bounds_changed(cx);
                })
                .unwrap();
        }

        /// Update the click target's state directly, as data arriving would.
        /// The update's effects flush draws the frame.
        pub fn bump(&mut self) {
            self.root(|root, cx| {
                if let Ok(counter) = root.clone().downcast::<Counter>() {
                    counter.update(cx, |counter, cx| {
                        counter.count += 1;
                        cx.notify();
                    });
                } else if let Ok(list) = root.clone().downcast::<List>() {
                    list.update(cx, |list, cx| {
                        let middle = list.values.len() / 2;
                        list.values[middle] += 1;
                        cx.notify();
                    });
                } else {
                    let list = root.downcast::<CachedList>().unwrap();
                    let row = list.read(cx).rows[list.read(cx).rows.len() / 2].clone();
                    row.update(cx, |row, cx| {
                        row.value += 1;
                        cx.notify();
                    });
                }
            });
        }

        pub fn root<R>(&mut self, read: impl FnOnce(AnyView, &mut App) -> R) -> R {
            self.cx.update_window(self.window.unwrap(), |root, _, cx| read(root, cx)).unwrap()
        }
    }

    pub fn counter(cx: &mut App) -> Entity<Counter> {
        cx.new(|_| Counter { count: 0 })
    }

    pub fn list(n: usize) -> impl FnOnce(&mut App) -> Entity<List> {
        move |cx| cx.new(|_| List { values: vec![0; n] })
    }

    pub fn cached_list(n: usize) -> impl FnOnce(&mut App) -> Entity<CachedList> {
        move |cx| {
            let rows = (0..n).map(|index| cx.new(|_| Row { index, value: 0 })).collect();
            cx.new(|_| CachedList { rows })
        }
    }
}

#[derive(Default)]
struct Samples {
    mount: Vec<Duration>,
    click: Vec<Duration>,
    update: Vec<Duration>,
    resize: Vec<Duration>,
}

fn time(f: impl FnOnce()) -> Duration {
    let start = Instant::now();
    f();
    start.elapsed()
}

fn median(mut v: Vec<Duration>) -> f64 {
    v.sort_unstable();
    v[v.len() / 2].as_secs_f64() * 1e6
}

#[derive(Clone, Copy, PartialEq)]
enum Ui {
    Counter,
    List(usize),
}

#[derive(Clone, Copy, PartialEq)]
enum Engine {
    /// A fresh full paint each frame, as GPUI draws.
    Craft,
    /// craft_ui's frames: repaint only what changed (`Harness::frame`).
    CraftFrames,
    Gpui,
    GpuiCached,
}

/// Measure one framework on one UI. Each mount sample uses a fresh app; the
/// update and resize samples reuse one.
fn measure(ui: Ui, engine: Engine, mounts: usize, updates: usize, resizes: usize, samples: &mut Samples) {
    let target = if ui == Ui::Counter { COUNTER_INC } else { BUMP };
    match engine {
        Engine::Craft | Engine::CraftFrames => {
            use craft_ui::app::Harness;
            let paint = |h: &mut Harness| {
                if engine == Engine::Craft {
                    h.paint().len()
                } else {
                    h.frame().ops()
                }
            };
            let open = || match ui {
                Ui::Counter => Harness::rx(WIDTH, HEIGHT, craft::counter),
                Ui::List(n) => Harness::rx(WIDTH, HEIGHT, move |cx| craft::list(cx, n)),
            };
            for _ in 0..mounts {
                craft_ui::text::clear_caches();
                let mut app = None;
                samples.mount.push(time(|| {
                    let mut h = open();
                    black_box(paint(&mut h));
                    app = Some(h);
                }));
                drop(app);
            }
            let mut h = open();
            black_box(paint(&mut h));
            for _ in 0..5 {
                h.click(target);
                black_box(paint(&mut h));
            }
            for _ in 0..updates {
                samples.click.push(time(|| {
                    h.click(target);
                    black_box(paint(&mut h));
                }));
            }
            for _ in 0..updates {
                samples.update.push(time(|| {
                    craft::bump();
                    black_box(paint(&mut h));
                }));
            }
            let id = if ui == Ui::Counter { Ids::Count } else { Ids::Target };
            assert_eq!(h.text(id), (5 + 2 * updates).to_string(), "craft clicks and updates landed");
            for i in 0..resizes {
                let width = if i % 2 == 0 { WIDTH - 24.0 } else { WIDTH };
                samples.resize.push(time(|| {
                    h.resize(width, HEIGHT);
                    black_box(paint(&mut h));
                }));
            }
        }
        Engine::Gpui | Engine::GpuiCached => {
            let open = |app: &mut gpu::App2| match (ui, engine) {
                (Ui::Counter, _) => app.open(gpu::counter),
                (Ui::List(n), Engine::Gpui) => app.open(gpu::list(n)),
                (Ui::List(n), _) => app.open(gpu::cached_list(n)),
            };
            for _ in 0..mounts {
                let mut app = gpu::App2::new();
                samples.mount.push(time(|| open(&mut app)));
                drop(app);
            }
            let mut app = gpu::App2::new();
            open(&mut app);
            for _ in 0..5 {
                app.click(target);
                app.frame();
            }
            for _ in 0..updates {
                samples.click.push(time(|| {
                    app.click(target);
                    app.frame();
                }));
            }
            for _ in 0..updates {
                samples.update.push(time(|| {
                    app.bump();
                    app.frame();
                }));
            }
            let value = app.root(|root, cx| match (ui, engine) {
                (Ui::Counter, _) => root.downcast::<gpu::Counter>().unwrap().read(cx).count,
                (Ui::List(n), Engine::Gpui) => root.downcast::<gpu::List>().unwrap().read(cx).values[n / 2],
                (Ui::List(n), _) => {
                    let list = root.downcast::<gpu::CachedList>().unwrap();
                    let row = list.read(cx).rows[n / 2].clone();
                    row.read(cx).value
                }
            });
            assert_eq!(value as usize, 5 + 2 * updates, "GPUI clicks and updates landed");
            for i in 0..resizes {
                let width = if i % 2 == 0 { WIDTH - 24.0 } else { WIDTH };
                samples.resize.push(time(|| {
                    app.resize(width);
                    app.frame();
                }));
            }
        }
    }
}

/// Where a GPUI click frame's time goes, for checking the harness.
fn breakdown(n: usize, cached: bool) {
    let mut app = gpu::App2::new();
    if cached {
        app.open(gpu::cached_list(n));
    } else {
        app.open(gpu::list(n));
    }
    let (mut dispatch, mut parked, mut draw) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..20 {
        dispatch.push(time(|| app.click(BUMP)));
        parked.push(time(|| app.cx.run_until_parked()));
        draw.push(time(|| app.draw()));
    }
    let idle = time(|| app.draw());
    println!(
        "gpui list {n} cached={cached}: dispatch {:.1} us, run_until_parked {:.1} us, draw {:.1} us, idle draw {:.1} us",
        median(dispatch),
        median(parked),
        median(draw),
        idle.as_secs_f64() * 1e6
    );
}

/// Where a craft_ui click frame's time goes.
fn craft_breakdown(n: usize) {
    use craft_ui::prelude::*;
    let mut h = Harness::rx(WIDTH, HEIGHT, move |cx| craft::list(cx, n));
    let (mut click, mut layout, mut paint) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..20 {
        click.push(time(|| {
            h.click(BUMP);
        }));
        layout.push(time(settle));
        paint.push(time(|| {
            black_box(h.paint().len());
        }));
    }
    println!(
        "craft list {n}: click {:.1} us, settle {:.1} us, paint list {:.1} us, {} elements",
        median(click),
        median(layout),
        median(paint),
        h.element_count()
    );
}

mod auth;

fn main() {
    if std::env::args().any(|arg| arg == "--auth") {
        auth::run(std::env::args().any(|arg| arg == "--quick"));
        return;
    }
    if std::env::args().any(|arg| arg == "--craft-profile") {
        craft_breakdown(2_000);
        return;
    }
    if std::env::args().any(|arg| arg == "--breakdown") {
        for n in [100, 1_000, 2_000] {
            craft_breakdown(n);
            breakdown(n, false);
            breakdown(n, true);
        }
        return;
    }
    let quick = std::env::args().any(|arg| arg == "--quick");
    let scale = |n: usize| if quick { (n / 5).max(3) } else { n };
    let rounds = if quick { 1 } else { 3 };
    // (ui, mounts, updates, resizes) per round.
    let plan = [
        (Ui::Counter, scale(40), scale(300), scale(100)),
        (Ui::List(1_000), scale(10), scale(150), scale(60)),
        (Ui::List(10_000), scale(4), scale(30), scale(16)),
    ];
    println!("ui\tframework\tmount_p50_us\tclick_frame_p50_us\tupdate_frame_p50_us\tresize_frame_p50_us");
    for (ui, mounts, updates, resizes) in plan {
        let engines: &[Engine] = if ui == Ui::Counter {
            &[Engine::Craft, Engine::CraftFrames, Engine::Gpui]
        } else {
            &[Engine::Craft, Engine::CraftFrames, Engine::Gpui, Engine::GpuiCached]
        };
        let mut results: Vec<Samples> = engines.iter().map(|_| Samples::default()).collect();
        // Alternate the frameworks across rounds so drift affects both.
        for round in 0..rounds {
            for offset in 0..engines.len() {
                let index = (offset + round) % engines.len();
                measure(ui, engines[index], mounts, updates, resizes, &mut results[index]);
            }
        }
        let name = match ui {
            Ui::Counter => "counter".to_string(),
            Ui::List(n) => format!("list {n}"),
        };
        for (engine, samples) in engines.iter().zip(results) {
            let framework = match engine {
                Engine::Craft => "craft_ui full paint",
                Engine::CraftFrames => "craft_ui frames",
                Engine::Gpui => "gpui",
                Engine::GpuiCached => "gpui cached rows",
            };
            println!(
                "{name}\t{framework}\t{:.1}\t{:.1}\t{:.1}\t{:.1}",
                median(samples.mount),
                median(samples.click),
                median(samples.update),
                median(samples.resize)
            );
        }
    }
}
