//! The demo's UI: a counter, a card of components with shaped text, and
//! what incremental frames reason about: a scroll list, changes under an
//! opaque cover, and solid fills that resize and move.
//! `tests/repaint.rs` drives the same UI natively, with every frame checked
//! against a full repaint.

use alloc::format;
use craft_ui::components::*;
use craft_ui::prelude::*;

fn counter<'a>(cx: Cx<'a>) -> View<'a> {
    let count = cx.signal(0i32);
    v_flex()
        .gap_4()
        .p_6()
        .w_72()
        .rounded_xl()
        .border_1()
        .bg(colors().background)
        .shadow_md()
        .child(div().text_lg().font_semibold().child("Counter"))
        .child(
            h_flex()
                .gap_3()
                .child(Button::new("dec").icon(IconName::Minus).outline().on_click(move |_| count.update(|c| *c -= 1)))
                .child(div().w_12().text_center().text_2xl().font_bold().child(text(move || format!("{}", count.get())).id("count")))
                .child(Button::new("inc").icon(IconName::Plus).outline().on_click(move |_| count.update(|c| *c += 1))),
        )
        .child(div().text_sm().text_color(colors().muted_foreground).child(move || format!("Doubled, {} is {}.", count.get(), count.get() * 2)))
        .into_view()
}

fn components<'a>() -> View<'a> {
    v_flex()
        .gap_4()
        .p_6()
        .flex_1()
        .rounded_xl()
        .border_1()
        .bg(colors().background)
        .shadow_md()
        .child(div().text_lg().font_semibold().child("Components"))
        .child(
            h_flex()
                .gap_2()
                .child(Button::new("primary").label("Primary").primary())
                .child(Button::new("secondary").label("Secondary"))
                .child(Button::new("outline").label("Outline").outline())
                .child(Button::new("ghost").label("Ghost").ghost())
                .child(Button::new("danger").label("Delete").icon(IconName::Close).danger()),
        )
        .child(
            h_flex()
                .gap_2()
                .child(Tag::primary().child("New"))
                .child(Tag::success().child("Passing"))
                .child(Tag::warning().child("Draft"))
                .child(Tag::danger().child("Failed"))
                .child(Tag::info().outline().child("v0.1"))
                .child(Kbd::new("cmd-shift-p"))
                .child(Kbd::new("ctrl-enter")),
        )
        .child(Separator::horizontal())
        .child(
            h_flex()
                .gap_3()
                .child(Avatar::new().name("Ada Lovelace"))
                .child(Avatar::new().name("Grace Hopper"))
                .child(Avatar::new().name("Alan Turing"))
                .child(
                    v_flex()
                        .child(div().text_sm().font_medium().child("Three collaborators"))
                        .child(div().text_xs().text_color(colors().muted_foreground).child("Shaped with kerning: AVA, Typography, “quotes” — 1,234.56")),
                ),
        )
        .child(
            div()
                .text_sm()
                .text_color(colors().muted_foreground)
                .child(
                    "This paragraph wraps at UAX #14 break opportunities. Every glyph is filled from Inter's outlines, \
                     so the canvas draws exactly the shapes the layout measured, at any zoom.",
                ),
        )
        .into_view()
}

const SWATCHES: [u32; 4] = [0xef4444, 0x22c55e, 0x3b82f6, 0xeab308];

fn repaint<'a>(cx: Cx<'a>) -> View<'a> {
    let tick = cx.signal(0i32);
    let covered = cx.signal(true);
    v_flex()
        .gap_3()
        .p_6()
        .w_96()
        .rounded_xl()
        .border_1()
        .bg(colors().background)
        .shadow_md()
        .child(
            h_flex()
                .gap_2()
                .child(div().text_lg().font_semibold().flex_1().child("Repaint"))
                .child(Button::new("tick").label("Tick").outline().on_click(move |_| tick.update(|t| *t += 1)))
                .child(Button::new("cover").label("Cover").outline().on_click(move |_| covered.update(|c| *c = !*c))),
        )
        .child(
            // Changes under an opaque cover repaint only where they show.
            div()
                .relative()
                .h_12()
                .child(text(move || format!("Ticks under the cover: {}", tick.get())).text_sm())
                .child(div().mt_1().h_4().w_24().reactive(move |s| s.bg(rgb(SWATCHES[tick.get().rem_euclid(4) as usize]))))
                .child(show(
                    move || covered.get(),
                    |_| div().absolute().top(px(0.0)).left(px(64.0)).w_48().h_12().rounded_lg().border_2().border_color(rgb(0x0f172a)).bg(rgb(0x334155)).into_view(),
                )),
        )
        .child(
            // Solid fills resized and moved repaint only the strips that
            // change.
            div().h_5().rounded_md().border_2().border_color(rgb(0x14532d)).bg(rgb(0x22c55e)).reactive(move |s| s.w(px(60.0 + (tick.get() * 37).rem_euclid(220) as f32))),
        )
        .child(div().h_3().w_16().rounded_sm().bg(rgb(0x9333ea)).reactive(move |s| s.ml(px((tick.get() * 23).rem_euclid(240) as f32))))
        // Square corners and whole-pixel edges: only the strips that change
        // repaint.
        .child(div().h_4().border_2().border_color(rgb(0x1e3a8a)).bg(rgb(0x60a5fa)).reactive(move |s| s.w(px(40.0 + (tick.get() * 29).rem_euclid(260) as f32))))
        .into_view()
}

fn list<'a>() -> View<'a> {
    v_flex()
        .p_6()
        .gap_2()
        .w_80()
        .rounded_xl()
        .border_1()
        .bg(colors().background)
        .shadow_md()
        .child(div().text_lg().font_semibold().child("Scroll"))
        .child(
            v_flex().id("list").h_32().overflow_y_scroll().border_1().rounded_md().bg(colors().background).children((0..40).map(|i| {
                h_flex()
                    .h_8()
                    .px_3()
                    .gap_2()
                    .items_center()
                    .border_b_1()
                    .hover(|s| s.bg(colors().muted))
                    .child(div().flex_1().text_sm().whitespace_nowrap().child(format!("Row {i}: content moves")))
                    .child(Tag::info().child(format!("{}", i * 7 % 50)))
            })),
        )
        .into_view()
}

pub fn showcase<'a>(cx: Cx<'a>) -> View<'a> {
    v_flex()
        .p_8()
        .gap_6()
        .bg(colors().muted)
        .size_full()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_3xl().font_bold().child("craft_ui on a canvas"))
                .child(
                    div()
                        .text_color(colors().muted_foreground)
                        .child("No DOM: layout by craft_layout's graph, text shaped with HarfBuzz rules, one <canvas>."),
                ),
        )
        .child(h_flex().gap_6().items_start().child(counter(cx)).child(components()))
        .child(h_flex().gap_6().items_start().child(repaint(cx)).child(list()))
        .into_view()
}
