//! The demo's UI: a counter, a card of components with shaped text, and
//! what incremental frames reason about: a scroll list, changes under an
//! opaque cover, and solid fills that resize and move.
//! `tests/repaint.rs` drives the same UI natively, with every frame checked
//! against a full repaint.

use alloc::format;
use craft_ui::components::IconName;
use craft_ui::prelude::{Names, kind};
use craft_ui::rx::components::{Avatar, Button, Kbd, Separator, Tag};
use craft_ui::prelude::*;
use craft_ui::theme::colors;

#[messages(namespace = "Showcase")]
enum Msg {
    #[text("Decrease")] Decrease,
    #[text("Increase")] Increase,
    #[text("Doubled, {0} is {1}.")] Doubled(i32, i32),
    #[text("Ticks under the cover: {0}")] Ticks(i32),
    #[text("Row {0}: content moves")] MovingRow(i32),
    #[text("Counter")] Counter,
    #[text("Components")] Components,
    #[text("Primary")] Primary,
    #[text("Secondary")] Secondary,
    #[text("Outline")] Outline,
    #[text("Ghost")] Ghost,
    #[text("Delete")] Delete,
    #[text("New")] New,
    #[text("Passing")] Passing,
    #[text("Draft")] Draft,
    #[text("Failed")] Failed,
    #[text("Three collaborators")] Collaborators,
    #[text("Shaped with kerning: AVA, Typography, “quotes” — 1,234.56")] Shaping,
    #[text("This paragraph wraps at UAX #14 break opportunities. Every glyph is filled from Inter's outlines, \
                     so the canvas draws exactly the shapes the layout measured, at any zoom.")] Paragraph,
    #[text("Repaint")] Repaint,
    #[text("Tick")] Tick,
    #[text("Cover")] Cover,
    #[text("Scroll")] Scroll,
    #[text("craft_ui on a canvas")] Title,
    #[text("No DOM: layout by craft_flat, text shaped with HarfBuzz rules, one <canvas>.")] Subtitle,
}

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


#[view]
fn counter(cx: &mut Ui) {
    let count = cx.input(0i32);
    column()
        .gap_4()
        .p_6()
        .w_72()
        .rounded_xl()
        .border_1()
        .bg(colors().background)
        .shadow_md()
        .child(column().text_lg().font_semibold().child(Msg::Counter))
        .child(
            row().items_center()
                .gap_3()
                .child(Button::icon_only(IconName::Minus, Msg::Decrease).id(Ids::Dec).outline().on_click(move |cx| cx[count] -= 1))
                .child(column().w_12().text_center().text_2xl().font_bold().child(text(move |cx| Text::data(format!("{}", cx[count]))).id(Ids::Count)))
                .child(Button::icon_only(IconName::Plus, Msg::Increase).id(Ids::Inc).outline().on_click(move |cx| cx[count] += 1)),
        )
        .child(column().text_sm().text_color(colors().muted_foreground).child(text(move |cx| Msg::Doubled(cx[count], cx[count] * 2))))
}

fn components<'b>() -> Element<'b> {
    column()
        .gap_4()
        .p_6()
        .rounded_xl()
        .border_1()
        .bg(colors().background)
        .shadow_md()
        .child(column().text_lg().font_semibold().child(Msg::Components))
        .child(
            row().items_center()
                .gap_2()
                .child(Button::new(Msg::Primary).id(Ids::Primary).primary())
                .child(Button::new(Msg::Secondary).id(Ids::Secondary))
                .child(Button::new(Msg::Outline).id(Ids::Outline).outline())
                .child(Button::new(Msg::Ghost).id(Ids::Ghost).ghost())
                .child(Button::new(Msg::Delete).id(Ids::Danger).icon(IconName::Close).danger()),
        )
        .child(
            row().items_center()
                .gap_2()
                .child(Tag::new(Msg::New).primary())
                .child(Tag::new(Msg::Passing).success())
                .child(Tag::new(Msg::Draft).warning())
                .child(Tag::new(Msg::Failed).danger())
                .child(Tag::new(Text::data("v0.1")).info().outline())
                .child(Kbd::new(Text::data(&craft_ui::shortcut!("cmd-shift-p").symbols())))
                .child(Kbd::new(Text::data(&craft_ui::shortcut!("ctrl-enter").symbols()))),
        )
        .child(Separator::horizontal())
        .child(
            row().items_center()
                .gap_3()
                .child(Avatar::new().name(Text::data("Ada Lovelace")))
                .child(Avatar::new().name(Text::data("Grace Hopper")))
                .child(Avatar::new().name(Text::data("Alan Turing")))
                .child(
                    column()
                        .child(column().text_sm().font_medium().child(Msg::Collaborators))
                        .child(column().text_xs().text_color(colors().muted_foreground).child(Msg::Shaping)),
                ),
        )
        .child(
            column()
                .text_sm()
                .text_color(colors().muted_foreground)
                .child(Msg::Paragraph),
        )
}

const SWATCHES: [u32; 4] = [0xef4444, 0x22c55e, 0x3b82f6, 0xeab308];

#[view]
fn repaint(cx: &mut Ui) {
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
                .child(column().text_lg().font_semibold().child(Msg::Repaint).flex_1())
                .child(Button::new(Msg::Tick).id(Ids::Tick).outline().on_click(move |cx| cx[tick] += 1))
                .child(Button::new(Msg::Cover).id(Ids::Cover).outline().on_click(move |cx| cx[covered] = !cx[covered])),
        )
        .child(
            // Changes under an opaque cover repaint only where they show.
            column()
                .h_12()
                .child(text(move |cx| Msg::Ticks(cx[tick])).text_sm())
                .child(column().h_4().w_24().style_with(move |cx, s| s.bg(rgb(SWATCHES[cx[tick].rem_euclid(4) as usize]))).mt_1())
                .child(show(move |cx| cx[covered]).then(|_| column().w_48().h_12().rounded_lg().border_2().border_color(Sides::ALL, rgb(0x0f172a)).bg(rgb(0x334155)).place(At::overlay(|at| at.top(px(0.0)).left(px(64.0)))).into())))
        .child(
            // Solid fills resized and moved repaint only the strips that
            // change.
            column().h_5().rounded_md().border_2().border_color(Sides::ALL, rgb(0x14532d)).bg(rgb(0x22c55e)).style_with(move |cx, s| s.w(px(60.0 + (cx[tick] * 37).rem_euclid(220) as f32))),
        )
        // Moved by a wrapper's padding.
        .child(column().style_with(move |cx, s| s.pl(px((cx[tick] * 23).rem_euclid(240) as f32))).child(column().h_3().w_16().rounded_sm().bg(rgb(0x9333ea))))
        // Square corners and whole-pixel edges: only the strips that change
        // repaint.
        .child(column().h_4().border_2().border_color(Sides::ALL, rgb(0x1e3a8a)).bg(rgb(0x60a5fa)).style_with(move |cx, s| s.w(px(40.0 + (cx[tick] * 29).rem_euclid(260) as f32))))
}

#[view]
fn list() {
    column()
        .p_6()
        .gap_2()
        .w_80()
        .rounded_xl()
        .border_1()
        .bg(colors().background)
        .shadow_md()
        .child(column().text_lg().font_semibold().child(Msg::Scroll))
        .child(
            column().id(Ids::List).h_32().overflow_y_scroll().border_1().rounded_md().bg(colors().background).children((0..40).map(|i| {
                row().items_center()
                    .h_8()
                    .px_3()
                    .gap_2()
                    .items_center()
                    .border_b_1()
                    .when(State::Hover, |s| s.bg(colors().muted))
                    .child(column().text_sm().text_no_wrap().child(label(Msg::MovingRow(i))).flex_1())
                    .child(Tag::new(Text::data(format!("{}", i * 7 % 50))).info())
            })),
        )
}

/// The demo (`export_app!` runs it; `tests/repaint.rs` drives it natively).
#[view]
pub fn app(cx: &mut Ui) {
    column()
        .p_8()
        .gap_6()
        .bg(colors().muted)
        .size_full()
        .child(
            column()
                .gap_1()
                .child(column().text_3xl().font_bold().child(Msg::Title))
                .child(
                    column()
                        .text_color(colors().muted_foreground)
                        .child(Msg::Subtitle),
                ),
        )
        .child(row().gap_6().items_start().child(counter(cx)).child(components().flex_1()))
        .child(row().items_center().gap_6().items_start().child(repaint(cx)).child(list()))
}

