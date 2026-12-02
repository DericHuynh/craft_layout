//! A tour of the API after the 2026-12 rearchitecture (`ARCHITECTURE.md`):
//!
//! 1. Several windows on one thread, each with its own tree, state, focus
//!    and clock (`window::Window`; a `Harness` owns one).
//! 2. App-wide host values (`HostCell`) reach every window, including one
//!    that was not current when the value changed.
//! 3. Interaction styles (`hover`, `active`, `focus`, `group_hover`, `when_pref`)
//!    are conditions on the graph's state; disabled controls give no
//!    pointer feedback.
//! 4. A custom renderer: implement `paint::Backend` and hand it to
//!    `Scene::replay`, which applies shifts and tracks clips and opacity.
//!
//! Run: `cargo run --release --example new_api`
use craft_ui::paint::{Backend, Open, PaintOp};
use craft_ui::rx::{button, keyed};
use craft_ui::rx::components::{Button, Checkbox};
use craft_ui::rx::prelude::*;
use craft_ui::text::GlyphPlanes;
use craft_ui::theme::colors;

/// The ids this file names: an enum, never strings.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Title, Count, Add, Clear, Locked, Banner, Row(u32) }
impl IdKey for Ids {}

/// A group: children style themselves on the row's hover.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Card { Row }
impl GroupKey for Card {}

/// A preference the app defines; `set_pref` turns it on app-wide.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Prefs { Compact }
impl PrefKey for Prefs {}

/// One window's app: a counter list. `banner` is a host value shared by
/// every window.
fn panel<'b>(cx: &mut Ui<'b>, title: &'static str, banner: HostCell<String>) -> View<'b> {
    let rows = cx.input(0u32);
    let locked = cx.input(false);
    column()
        .w(px(340.0))
        .gap_3()
        .p_4()
        .rounded_xl()
        .border_1()
        .border_color(colors().border)
        .bg(colors().background)
        .child(label(title).id(Ids::Title).text_lg().font_semibold())
        .child(text(move |cx| banner.get(cx)).id(Ids::Banner).text_sm().text_color(colors().muted_foreground))
        .child(text(move |cx| format!("rows: {}", cx[rows])).id(Ids::Count))
        .child(
            row().gap_2()
                // The kit's buttons bring their own hover/pressed/focus looks;
                // while `locked`, Add is disabled: no hover or pressed look,
                // and clicks do nothing.
                .child(Button::new("Add").primary().id(Ids::Add).disabled(move |cx| cx[locked]).on_click(move |cx| cx[rows] += 1))
                .child(Button::new("Clear").outline().id(Ids::Clear).on_click(move |cx| cx[rows] = 0))
                .child(Checkbox::new(locked).label("Locked").id(Ids::Locked)),
        )
        // A plain element with its own state styles.
        .child(
            button()
                .px_3()
                .py_1()
                .rounded_md()
                .bg(colors().secondary)
                .hover(|s| s.bg(colors().secondary_hover))
                .active(|s| s.bg(colors().secondary_active))
                .focus(|s| s.border_2().border_color(colors().ring))
                .child(label("Plain button")),
        )
        // One row per item, each its own scope, kept while its key is.
        .child(column().gap_1().child(keyed(move |cx| (0..cx[rows]).map(|i| (i, i)).collect(), |r| item_row(r.cx.ctx()[r.item]).into())))
        .into()
}

/// A list row: it highlights on hover, a preference makes it compact, and
/// hovering anywhere on it reveals its handle (a group condition).
fn item_row<'b>(i: u32) -> Element<'b> {
    row()
        .id(Ids::Row(i))
        .group(Card::Row)
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .rounded_md()
        .hover(|s| s.bg(colors().accent))
        .when_pref(Prefs::Compact, |s| s.py_0p5())
        .item(label(&format!("Item {}", i + 1)), |it| it.flex_1())
        .child(label("⋮").text_color(colors().muted_foreground).opacity(0.0).group_hover(Card::Row, |s| s.opacity(1.0)))
}

/// A custom renderer: it lists what it would draw. A real one would put
/// pixels or commands somewhere; `Scene::replay` already applied shifts and
/// worked out each operation's clip and group opacity.
#[derive(Default)]
struct Outline {
    lines: Vec<String>,
    depth: usize,
}

impl Backend for Outline {
    fn draw(&mut self, op: &PaintOp, glyphs: &GlyphPlanes, open: &Open) {
        let pad = "  ".repeat(self.depth);
        let line = match op {
            PaintOp::Quad { bounds, .. } => format!("box   {:>5.1},{:>5.1}  {:>5.1}×{:<5.1}", bounds.x, bounds.y, bounds.width, bounds.height),
            PaintOp::Glyphs { start, end, size, .. } => {
                let x = glyphs.x.get(*start as usize).copied().unwrap_or(0.0);
                format!("text  {} glyphs at x={x:.1}, {size}px", end - start)
            }
            PaintOp::Icon { bounds, .. } => format!("icon  {:.1},{:.1}", bounds.x, bounds.y),
            _ => return,
        };
        let faded = if open.alpha < 1.0 { format!("  (alpha {:.2})", open.alpha) } else { String::new() };
        self.lines.push(format!("{pad}{line}{faded}"));
    }
    fn push(&mut self, op: &PaintOp, open: &Open) {
        if let PaintOp::PushClip { .. } = op {
            self.lines.push(format!("{}clip  {:.0}×{:.0}", "  ".repeat(self.depth), open.clip.width, open.clip.height));
        }
        self.depth += 1;
    }
    fn pop(&mut self, _: &Open) {
        self.depth -= 1;
    }
}

fn main() {
    // An app-wide value: set from outside any window (a network callback,
    // a timer), read by both.
    let banner = HostCell::new(String::from("Connecting…"));

    // 1. Two windows on one thread. Each Harness owns a `Window` and makes
    //    it current whenever it is used; nothing leaks between them.
    let mut left = Harness::rx(420.0, 420.0, { let banner = banner.clone(); move |cx| column().p_4().child(panel(cx, "Left window", banner)).into() });
    let mut right = Harness::rx(420.0, 420.0, { let banner = banner.clone(); move |cx| column().p_4().child(panel(cx, "Right window", banner)).into() });

    left.click(Ids::Add).click(Ids::Add);
    right.click(Ids::Add);
    left.click(Ids::Add);
    println!("left: {}, right: {}", left.text(Ids::Count), right.text(Ids::Count));
    assert_eq!((left.text(Ids::Count), right.text(Ids::Count)), (String::from("rows: 3"), String::from("rows: 1")));

    // 2. The host value changes while `right` is current; `left` catches up
    //    on its next use.
    banner.set(String::from("Online"));
    println!("banners: {:?} / {:?}", left.text(Ids::Banner), right.text(Ids::Banner));
    assert_eq!(left.text(Ids::Banner), "Online");

    // 3. Interaction state. Lock the right window's Add button: a disabled
    //    button shows no hover, and clicking it does nothing.
    right.click(Ids::Locked);
    right.click(Ids::Add).click(Ids::Add);
    assert_eq!(right.text(Ids::Count), "rows: 1", "a disabled button ignores clicks");
    // A preference is app-wide: both windows' rows go compact.
    set_pref(Prefs::Compact, true);
    let tall = |h: &mut Harness| h.bounds(Ids::Row(0)).height;
    println!("compact row heights: {:?} / {:?}", tall(&mut left), tall(&mut right));
    left.hover(Ids::Row(1));

    // The inspector says where each style layer came from, conditions
    // included (`when Hover`, `when pref …`).
    println!("--- inspector for Row(1), its condition layers ---");
    for line in left.inspect(Ids::Row(1)).lines().filter(|l| l.contains("when")) { println!("{line}"); }

    // 4. A custom backend over the window's current scene.
    let mut outline = Outline::default();
    let scene = left.paint();
    scene.replay(&mut outline, Bounds::new(0.0, 0.0, 420.0, 420.0), 1.0);
    println!("--- {} operations; the first 12 ---", outline.lines.len());
    for line in outline.lines.iter().take(12) { println!("{line}"); }

    // A built-in target: SVG (the software renderer, `soft`, is another).
    left.save_svg("target/frames/new_api-left.svg");
    right.save_svg("target/frames/new_api-right.svg");
    println!("wrote target/frames/new_api-{{left,right}}.svg");

    // Closing a window ends its app and leaves the other working.
    drop(right);
    left.click(Ids::Clear);
    assert_eq!(left.text(Ids::Count), "rows: 0");
    println!("after closing the right window, left: {}", left.text(Ids::Count));
}
