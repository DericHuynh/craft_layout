//! `wasm-bench`'s list and operations, natively: for profiling what the
//! browser benchmark times (`BM_OP=update BM_N=1000 BM_REPS=10`, run
//! under callgrind; `BM_REPS=0` measures the mount alone).

use craft_ui::events::{Modifiers, MouseButton};
use craft_ui::prelude::*;
use craft_ui::rx::button;
use craft_ui::style::rgb;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Bump;
impl Names<kind::Id> for Bump {}

const LOREM: &str = "Shaped text wraps at break opportunities and every glyph is placed from the font's advances, \
    kerning and marks, so long paragraphs exercise placement and encoding.";

fn list<'b>(cx: &mut Ui<'b>, n: usize, paragraphs: bool, target_value: HostCell<i32>, visible_value: HostCell<i32>) -> View<'b> {
    let (target, visible) = (n / 2, 3.min(n - 1));
    let bump = target_value.clone();
    column()
        .child(row().h_10().px_2().items_center().child(
            button().id(Bump).w_24().h_8().rounded_md().bg(rgb(0x18181b)).text_color(rgb(0xffffff))
                .child(label(Text::data("Bump"))).on(Click, move |_, _| bump.update(|v| *v += 1)),
        ))
        .child(column().children((0..n).map(|i| {
            let own = cx.input(0);
            let (t, v) = (target_value.clone(), visible_value.clone());
            let value = move |cx: &Ctx<'b>| match i { _ if i == target => t.get(cx), _ if i == visible => v.get(cx), _ => cx[own] };
            let row = row().items_center().gap_2().px_3().py_1().border_b_1().border_b_color(rgb(0xe5e5e5))
                .item(column().child(label(Text::data(&format!("Item {i}")))), |it| it.flex_1())
                .child(text(move |cx| Text::data(format!("{}", value(cx)))))
                .child(column().px_2().rounded_md().bg(rgb(0xf4f4f5)).child(label(Text::data("tag"))));
            if paragraphs { column().child(row).child(column().px_3().pb_2().text_sm().child(label(Text::data(LOREM)))) } else { row.h_8() }
        }).collect::<Vec<_>>()))
        .into()
}

#[test]
#[ignore = "a benchmark: run with --release --ignored --nocapture"]
fn bench_mirror() {
    let var = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.to_string());
    let op = var("BM_OP", "update");
    let n: usize = var("BM_N", "1000").parse().unwrap();
    let reps: usize = var("BM_REPS", "10").parse().unwrap();
    let paragraphs = var("BM_PARA", "0") == "1";
    let (target, visible) = (HostCell::new(0), HostCell::new(0));
    let (t, v) = (target.clone(), visible.clone());
    let mut app = WebApp::rx(1024.0, 768.0, move |cx| list(cx, n, paragraphs, t.clone(), v.clone()));
    let mut now = 0.0;
    let mut tick = || { now += 16.0; now };
    let _ = app.frame(tick());
    // Warm up as bench.mjs does.
    if reps > 0 { for _ in 0..3 { target.update(|x| *x += 1); let _ = app.frame(tick()); } }
    let m = Modifiers::default();
    let mut words = 0;
    for i in 0..reps {
        match op.as_str() {
            "update" => target.update(|x| *x += 1),
            "visible" => visible.update(|x| *x += 1),
            "click" => { app.pointer_move(50.0, 20.0, m); app.pointer_down(50.0, 20.0, MouseButton::Left, m); app.pointer_up(50.0, 20.0, MouseButton::Left, m); }
            "resize" => app.resize(if i & 1 == 1 { 1024.0 } else { 1000.0 }, 768.0),
            _ => panic!("{op}"),
        }
        words = app.frame(tick()).map_or(0, <[u32]>::len);
    }
    eprintln!("words {words}");
}
