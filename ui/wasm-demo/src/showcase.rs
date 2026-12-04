//! The demo's UI: a counter, a card of components with shaped text, and
//! what incremental frames reason about: a scroll list, changes under an
//! opaque cover, and solid fills that resize and move.
//! `tests/repaint.rs` drives the same UI natively, with every frame checked
//! against a full repaint.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use alloc::format;
use craft_ui::components::IconName;
use craft_ui::prelude::{Names, kind};
use craft_ui::rx::components::{Avatar, Button, Kbd, Separator, Tag};
use craft_ui::prelude::*;
use craft_ui::theme::colors;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Dec,
    Inc,
    Primary,
    Secondary,
    Outline,
    Ghost,
    Danger,
    Tick,
    Cover,
    Count,
    List,
}

impl Names<kind::Id> for Ids {}


fn counter<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let count = cx.input(0i32);
    column()
        .gap_4()
        .p_6()
        .w_72()
        .rounded_xl()
        .border_1()
        .bg(colors().background)
        .shadow_md()
        .child(column().text_lg().font_semibold().child(craft_ui::rx::Text::fixed("Counter")))
        .child(
            row().items_center()
                .gap_3()
                .child(Button::new(craft_ui::rx::Text::fixed("")).id(Ids::Dec).icon(IconName::Minus).outline().on_click(move |cx| cx[count] -= 1))
                .child(column().w_12().text_center().text_2xl().font_bold().child(text(move |cx| format!("{}", cx[count])).id(Ids::Count)))
                .child(Button::new(craft_ui::rx::Text::fixed("")).id(Ids::Inc).icon(IconName::Plus).outline().on_click(move |cx| cx[count] += 1)),
        )
        .child(column().text_sm().text_color(colors().muted_foreground).child(text(move |cx| format!("Doubled, {} is {}.", cx[count], cx[count] * 2))))
        .into()
}

fn components<'b>() -> Element<'b> {
    column()
        .gap_4()
        .p_6()
        .rounded_xl()
        .border_1()
        .bg(colors().background)
        .shadow_md()
        .child(column().text_lg().font_semibold().child(craft_ui::rx::Text::fixed("Components")))
        .child(
            row().items_center()
                .gap_2()
                .child(Button::new(craft_ui::rx::Text::fixed("Primary")).id(Ids::Primary).primary())
                .child(Button::new(craft_ui::rx::Text::fixed("Secondary")).id(Ids::Secondary))
                .child(Button::new(craft_ui::rx::Text::fixed("Outline")).id(Ids::Outline).outline())
                .child(Button::new(craft_ui::rx::Text::fixed("Ghost")).id(Ids::Ghost).ghost())
                .child(Button::new(craft_ui::rx::Text::fixed("Delete")).id(Ids::Danger).icon(IconName::Close).danger()),
        )
        .child(
            row().items_center()
                .gap_2()
                .child(Tag::new(craft_ui::rx::Text::fixed("New")).primary())
                .child(Tag::new(craft_ui::rx::Text::fixed("Passing")).success())
                .child(Tag::new(craft_ui::rx::Text::fixed("Draft")).warning())
                .child(Tag::new(craft_ui::rx::Text::fixed("Failed")).danger())
                .child(Tag::new(craft_ui::rx::Text::fixed("v0.1")).info().outline())
                .child(Kbd::new(craft_ui::rx::Text::data(&craft_ui::shortcut!("cmd-shift-p").symbols())))
                .child(Kbd::new(craft_ui::rx::Text::data(&craft_ui::shortcut!("ctrl-enter").symbols()))),
        )
        .child(Separator::horizontal())
        .child(
            row().items_center()
                .gap_3()
                .child(Avatar::new().name(craft_ui::rx::Text::fixed("Ada Lovelace")))
                .child(Avatar::new().name(craft_ui::rx::Text::fixed("Grace Hopper")))
                .child(Avatar::new().name(craft_ui::rx::Text::fixed("Alan Turing")))
                .child(
                    column()
                        .child(column().text_sm().font_medium().child(craft_ui::rx::Text::fixed("Three collaborators")))
                        .child(column().text_xs().text_color(colors().muted_foreground).child(craft_ui::rx::Text::fixed("Shaped with kerning: AVA, Typography, “quotes” — 1,234.56"))),
                ),
        )
        .child(
            column()
                .text_sm()
                .text_color(colors().muted_foreground)
                .child(
                    craft_ui::rx::Text::fixed("This paragraph wraps at UAX #14 break opportunities. Every glyph is filled from Inter's outlines, \
                     so the canvas draws exactly the shapes the layout measured, at any zoom."),
                ),
        )
}

const SWATCHES: [u32; 4] = [0xef4444, 0x22c55e, 0x3b82f6, 0xeab308];

fn repaint<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let tick = cx.input(0i32);
    let covered = cx.input(true);
    column()
        .gap_3()
        .p_6()
        .w_96()
        .rounded_xl()
        .border_1()
        .bg(colors().background)
        .shadow_md()
        .child(
            row().items_center()
                .gap_2()
                .item(column().text_lg().font_semibold().child(craft_ui::rx::Text::fixed("Repaint")), |it| it.flex_1())
                .child(Button::new(craft_ui::rx::Text::fixed("Tick")).id(Ids::Tick).outline().on_click(move |cx| cx[tick] += 1))
                .child(Button::new(craft_ui::rx::Text::fixed("Cover")).id(Ids::Cover).outline().on_click(move |cx| cx[covered] = !cx[covered])),
        )
        .child(
            // Changes under an opaque cover repaint only where they show.
            column()
                .h_12()
                .child(text(move |cx| format!("Ticks under the cover: {}", cx[tick])).text_sm())
                .item(column().h_4().w_24().style_with(move |cx, s| s.bg(rgb(SWATCHES[cx[tick].rem_euclid(4) as usize]))), |it| it.mt_1())
                .child(show(
                    move |cx| cx[covered],
                    |_| out_of_flow(column().w_48().h_12().rounded_lg().border_2().border_color(rgb(0x0f172a)).bg(rgb(0x334155)), |at| at.top(px(0.0)).left(px(64.0))).into(),
                )))
        .child(
            // Solid fills resized and moved repaint only the strips that
            // change.
            column().h_5().rounded_md().border_2().border_color(rgb(0x14532d)).bg(rgb(0x22c55e)).style_with(move |cx, s| s.w(px(60.0 + (cx[tick] * 37).rem_euclid(220) as f32))),
        )
        // Moved by a wrapper's padding.
        .child(column().style_with(move |cx, s| s.pl(px((cx[tick] * 23).rem_euclid(240) as f32))).child(column().h_3().w_16().rounded_sm().bg(rgb(0x9333ea))))
        // Square corners and whole-pixel edges: only the strips that change
        // repaint.
        .child(column().h_4().border_2().border_color(rgb(0x1e3a8a)).bg(rgb(0x60a5fa)).style_with(move |cx, s| s.w(px(40.0 + (cx[tick] * 29).rem_euclid(260) as f32))))
        .into()
}

fn list<'b>() -> View<'b> {
    column()
        .p_6()
        .gap_2()
        .w_80()
        .rounded_xl()
        .border_1()
        .bg(colors().background)
        .shadow_md()
        .child(column().text_lg().font_semibold().child(craft_ui::rx::Text::fixed("Scroll")))
        .child(
            column().id(Ids::List).h_32().overflow_y_scroll().border_1().rounded_md().bg(colors().background).children((0..40).map(|i| {
                row().items_center()
                    .h_8()
                    .px_3()
                    .gap_2()
                    .items_center()
                    .border_b_1()
                    .hover(|s| s.bg(colors().muted))
                    .item(column().text_sm().text_no_wrap().child(label(craft_ui::rx::Text::data(&format!("Row {i}: content moves")))), |it| it.flex_1())
                    .child(Tag::new(craft_ui::rx::Text::data(&format!("{}", i * 7 % 50))).info())
            })),
        )
        .into()
}

/// The demo (`export_app!` runs it; `tests/repaint.rs` drives it natively).
pub fn app<'b>(cx: &mut Ui<'b>) -> View<'b> {
    column()
        .p_8()
        .gap_6()
        .bg(colors().muted)
        .size_full()
        .child(
            column()
                .gap_1()
                .child(column().text_3xl().font_bold().child(craft_ui::rx::Text::fixed("craft_ui on a canvas")))
                .child(
                    column()
                        .text_color(colors().muted_foreground)
                        .child(craft_ui::rx::Text::fixed("No DOM: layout by craft_layout's graph, text shaped with HarfBuzz rules, one <canvas>.")),
                ),
        )
        .child(row().gap_6().items_start().child(counter(cx)).item(components(), |it| it.flex_1()))
        .child(row().items_center().gap_6().items_start().child(repaint(cx)).child(list()))
        .into()
}

