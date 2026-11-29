//! Overlays: a popover menu that closes on a choice, an outside press or
//! Escape; tooltips; and a hover card.

use crate::ui::{caption, card, card_title, heading};
use alloc::format;
use craft_ui::components::*;
use craft_ui::prelude::*;

const ACTIONS: [(&str, IconName, &str); 4] = [("Rename", IconName::Pencil, "f2"), ("Duplicate", IconName::Copy, "cmd-d"), ("Share", IconName::Send, "cmd-shift-s"), ("Delete", IconName::Trash, "backspace")];

pub fn page<'a>(cx: Cx<'a>) -> View<'a> {
    let chosen = cx.signal("nothing yet");
    v_flex()
        .gap_6()
        .child(heading("Overlays", "Content in the overlay layer, anchored to what opened it, flipping to stay in the window."))
        .child(
            h_flex()
                .gap_4()
                .items_start()
                .child(
                    card()
                        .flex_1()
                        .child(card_title("Popover menu", Kbd::new("esc")))
                        .child(h_flex().child(
                            Popover::new("menu")
                                .trigger(Button::new("menu-trigger").label("Actions").dropdown_caret(true).outline())
                                .content(move |_, state| {
                                    v_flex()
                                        .w_56()
                                        .gap_0p5()
                                        .children(ACTIONS.into_iter().map(move |(label, icon, keys)| {
                                            button()
                                                .id(label)
                                                // Read as its action; the shortcut is shown, not spoken.
                                                .aria_label(label)
                                                .h_flex()
                                                .gap_2()
                                                .px_2()
                                                .h_8()
                                                .rounded_md()
                                                .text_sm()
                                                .hover(|s| s.bg(colors().accent))
                                                .on_click(move |_| {
                                                    chosen.set(label);
                                                    state.dismiss();
                                                })
                                                .child(Icon::new(icon).size(px(14.0)))
                                                .child(div().flex_1().child(label))
                                                .child(Kbd::new(keys))
                                        }))
                                        .into_view()
                                }),
                        ))
                        .child(caption(move || format!("Chose: {}", chosen.get()))),
                )
                .child(
                    card()
                        .flex_1()
                        .child(card_title("Tooltips", caption("hover, then wait")))
                        .child(
                            h_flex()
                                .gap_2()
                                .child(Button::new("bold").icon(IconName::Bold).ghost().tooltip("Bold"))
                                .child(Button::new("italic").icon(IconName::Italic).ghost().tooltip("Italic"))
                                .child(Button::new("underline").icon(IconName::Underline).ghost().tooltip("Underline"))
                                .child(Button::new("code").icon(IconName::Code).ghost().tooltip("Inline code")),
                        ),
                )
                .child(
                    card()
                        .flex_1()
                        .child(card_title("Hover card", caption("hover the avatar")))
                        .child(HoverCard::new(h_flex().gap_2().child(Avatar::new().name("Grace Hopper")).child(div().text_sm().font_medium().child("@grace")), |_| profile())),
                ),
        )
        .into_view()
}

fn profile<'a>() -> View<'a> {
    v_flex()
        .gap_2()
        .child(h_flex().gap_3().child(Avatar::new().name("Grace Hopper").large()).child(v_flex().child(div().font_semibold().child("Grace Hopper")).child(caption("Rear admiral, compiler pioneer"))))
        .child(div().text_sm().child("Wrote the first compiler and popularized machine-independent languages."))
        .child(h_flex().gap_2().child(Tag::primary().child("COBOL")).child(Tag::info().child("A-0")))
        .into_view()
}
