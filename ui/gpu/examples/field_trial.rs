//! The geometry field trial's four frictions, written the way the trial
//! wrote them, rendered at 2× and measured. Each prints what the design
//! wanted and whether it got it; the pictures land in the directory given
//! (default `field-trial`).
//!
//! ```sh
//! cargo run --release --example field_trial -- /tmp/field-trial
//! ```
//!
//! `craft_ui`'s `tests/field_trial.rs` asserts the same checks.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::prelude::Bounds;
use craft_ui::prelude::*;
use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, save_png};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum D { Card, Row(u8), Label(u8), Photos, Photo(u8), Chip(u8), Text(u8), Avatar(u8), Initials(u8) }
impl Names<kind::Id> for D {}

/// 1. An iOS-style grouped list: a 14 px rounded card with
/// `avoid_corners_by_item()`, rows 44 px tall with 16 px side padding.
fn grouped_list<'b>(_: &mut Ui<'b>) -> View<'b> {
    let line = |i: u8, name: &'static str, value: &'static str| row().id(D::Row(i)).h(px(44.0)).px(px(16.0)).items_center().justify_between()
        .bg(rgb(0xffffff))
        .child(label(craft_ui::rx::Text::data(name)).id(D::Label(i)).text_sm()).child(label(craft_ui::rx::Text::data(value)).text_sm().text_color(rgb(0x64748b)));
    column().p(px(16.0)).bg(rgb(0xf1f5f9))
        .child(column().id(D::Card).w(px(320.0)).rounded(px(14.0)).avoid_corners_by_item().gap(Axes::BOTH, px(1.0)).bg(rgb(0xe2e8f0))
            .child(line(0, "Wi-Fi", "Home"))
            .child(line(1, "Bluetooth", "On"))
            .child(line(2, "Cellular", ""))
            .child(line(3, "Personal Hotspot", "Off")))
        .into()
}

/// 2. Four full-width photos in a 24 px rounded card with
/// `avoid_corners_by_item()`.
fn photo_stack<'b>(_: &mut Ui<'b>) -> View<'b> {
    let photo = |i: u8, c: u32| column().id(D::Photo(i)).w_full().h(px(40.0)).bg(rgb(c));
    column().p(px(16.0)).bg(rgb(0xf1f5f9))
        .child(column().id(D::Photos).w(px(120.0)).rounded(px(24.0)).avoid_corners_by_item().gap(Axes::BOTH, px(4.0)).bg(rgb(0x1e293b))
            .child(photo(0, 0xf97316)).child(photo(1, 0x22c55e)).child(photo(2, 0x3b82f6)).child(photo(3, 0xa855f7)))
        .into()
}

/// 3. Filter chips: `rounded_full().avoid_corners()`, 4 px at the sides and
/// 6 px above and below, height left to the label.
fn chips<'b>(_: &mut Ui<'b>) -> View<'b> {
    let chip = |i: u8, name: &'static str| row().id(D::Chip(i)).items_center().rounded_full().avoid_corners().px(px(4.0)).py(px(6.0))
        .bg(rgb(0xe0e7ff)).text_color(rgb(0x3730a3)).child(label(craft_ui::rx::Text::data(name)).id(D::Text(i)).text_sm());
    column().p(px(16.0)).bg(rgb(0xffffff))
        .child(row().gap(Axes::BOTH, px(8.0)).child(chip(0, "Design")).child(chip(1, "Engineering")).child(chip(2, "Q3")).child(chip(3, "Quarterly planning review")))
        .into()
}

/// 4. Avatars sized by their initials, `rounded_full().avoid_corners()`
/// with no size, beside a fixed 48 px one.
fn avatars<'b>(_: &mut Ui<'b>) -> View<'b> {
    let avatar = |i: u8, name: &'static str| column().id(D::Avatar(i)).rounded_full().avoid_corners().items_center().justify_center()
        .bg(rgb(0x8b5cf6)).text_color(rgb(0xffffff)).child(label(craft_ui::rx::Text::data(name)).id(D::Initials(i)).font_bold());
    row().p(px(16.0)).gap(Axes::BOTH, px(16.0)).items_center().bg(rgb(0xffffff))
        .child(column().w(px(48.0)).h(px(48.0)).rounded_full().avoid_corners().items_center().justify_center().bg(rgb(0x0ea5e9))
            .child(label(craft_ui::rx::Text::fixed("JD")).text_color(rgb(0xffffff)).font_bold()))
        .child(avatar(0, "JD"))
        .child(avatar(1, "+128"))
        .child(avatar(2, "W"))
        .into()
}

/// Whether `(x, y)` is inside the box `b` rounded by `r`.
fn inside(b: Bounds, r: f32, x: f32, y: f32) -> bool {
    let (cx, cy) = (x.clamp(b.x + r, b.right() - r), y.clamp(b.y + r, b.bottom() - r));
    (x - cx).hypot(y - cy) <= r + 0.01
}

fn corners(b: Bounds) -> [(f32, f32); 4] {
    [(b.x, b.y), (b.right(), b.y), (b.x, b.bottom()), (b.right(), b.bottom())]
}

struct Report { failed: usize }

impl Report {
    fn check(&mut self, ok: bool, what: String) {
        println!("  {} {what}", if ok { "PASS" } else { "FAIL" });
        if !ok { self.failed += 1; }
    }
}

fn shoot(out: &std::path::Path, gpu: &mut Option<Gpu>, name: &str, w: f32, h: f32, scene: for<'b> fn(&mut Ui<'b>) -> View<'b>) -> WebApp {
    let mut app = WebApp::rx(w, h, scene);
    app.frame(0.0);
    if let Some(gpu) = gpu {
        let (pw, ph) = ((w * 2.0) as u32, (h * 2.0) as u32);
        let pixels = gpu.capture(&mut app, pw, ph, 2.0);
        let path = out.join(format!("{name}.png"));
        save_png(&path, pw, ph, &pixels).expect("write the picture");
        println!("  picture: {}", path.display());
    }
    app
}

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "field-trial".into()));
    std::fs::create_dir_all(&out).expect("make the output directory");
    let mut gpu = Gpu::headless();
    if gpu.is_none() { println!("(no GPU adapter: measuring only, no pictures)"); }
    let mut report = Report { failed: 0 };

    println!("1. Padded rows in a rounded card (avoid_corners_by_item)");
    let mut app = shoot(&out, &mut gpu, "1-grouped-list", 360.0, 230.0, grouped_list);
    let h = app.harness();
    let card = h.bounds(D::Card);
    for i in 0..4u8 {
        let row = h.bounds(D::Row(i));
        report.check((row.x - card.x).abs() < 0.01 && (row.width - card.width).abs() < 0.01,
            format!("row {i} runs edge to edge: x {:.2}, width {:.2} of {:.2}", row.x - card.x, row.width, card.width));
    }
    let labels: Vec<f32> = (0..4u8).map(|i| h.bounds(D::Label(i)).x - card.x).collect();
    report.check(labels.iter().all(|x| (x - 16.0).abs() < 0.01), format!("every label starts at the row's 16 px padding: {labels:.2?}"));
    let (top, bottom) = (h.bounds(D::Row(0)).y - card.y, card.bottom() - h.bounds(D::Row(3)).bottom());
    report.check(top.abs() < 0.01 && bottom.abs() < 0.01, format!("no gutter above or below: {top:.2} px, {bottom:.2} px"));
    let clear = [0u8, 3].iter().all(|&i| corners(h.bounds(D::Label(i))).iter().all(|&(x, y)| inside(card, 14.0, x, y)));
    report.check(clear, "the first and last labels are inside the card's curve; the card clips the rows' backgrounds".into());

    println!("2. Full-width photos in a rounded card (avoid_corners_by_item)");
    let mut app = shoot(&out, &mut gpu, "2-photo-stack", 160.0, 220.0, photo_stack);
    let h = app.harness();
    let card = h.bounds(D::Photos);
    let widths: Vec<f32> = (0..4u8).map(|i| h.bounds(D::Photo(i)).width).collect();
    report.check(widths.iter().all(|w| (w - card.width).abs() < 0.01), format!("every photo is the card's {:.1} px: {widths:.1?}", card.width));
    report.check((h.bounds(D::Photo(0)).y - card.y).abs() < 0.01, "the first photo starts at the card's top; its corners are clipped".into());

    println!("3. Content-sized pills (rounded_full().avoid_corners(), no height)");
    let mut app = shoot(&out, &mut gpu, "3-chips", 520.0, 80.0, chips);
    let h = app.harness();
    let ends: Vec<f32> = (0..4u8).map(|i| h.bounds(D::Text(i)).x - h.bounds(D::Chip(i)).x).collect();
    report.check(ends.iter().all(|e| (e - ends[0]).abs() < 0.51), format!("end padding is the same for every label length: {ends:.2?} px"));
    let clear = (0..4u8).all(|i| {
        let chip = h.bounds(D::Chip(i));
        corners(h.bounds(D::Text(i))).iter().all(|&(x, y)| inside(chip, chip.height.min(chip.width) / 2.0, x, y))
    });
    report.check(clear, "every label is inside its pill's ends".into());

    println!("4. Avatars sized by their initials (rounded_full().avoid_corners(), no size)");
    let mut app = shoot(&out, &mut gpu, "4-avatars", 320.0, 100.0, avatars);
    let h = app.harness();
    for (i, label) in [(0u8, "JD"), (1, "+128"), (2, "W")] {
        let (a, t) = (h.bounds(D::Avatar(i)), h.bounds(D::Initials(i)));
        let shape = if t.width <= t.height { (a.width - a.height).abs() < 0.01 } else { a.width > a.height };
        let want = if t.width <= t.height { "a circle" } else { "a pill, wider than tall" };
        report.check(shape, format!("\"{label}\" is {want}: {:.2} x {:.2}", a.width, a.height));
        let r = a.width.min(a.height) / 2.0;
        report.check(corners(t).iter().all(|&(x, y)| inside(a, r, x, y)), format!("\"{label}\" is inside its shape"));
    }

    if report.failed == 0 {
        println!("\nAll checks pass.");
    } else {
        println!("\n{} checks failed.", report.failed);
        std::process::exit(1);
    }
}
