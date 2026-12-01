//! Overlays: a popover menu that closes on a choice, an outside press or
//! Escape; tooltips; and a hover card.

use crate::ui::{caption, card, card_title, heading, t};
use craft_ui::components::*;
use craft_ui::prelude::*;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Menu,
    MenuTrigger,
    Bold,
    Italic,
    Underline,
    Code,
}

impl craft_ui::name::IdKey for Ids {}

craft_ui::messages! {
/// What the Overlays page says.
pub enum OverlaysMsg in overlays_msg_views {
    Title => "Overlays",
    Subtitle => "Content in the overlay layer, anchored to what opened it, flipping to stay in the window.",
    Rename => "Rename",
    Duplicate => "Duplicate",
    Share => "Share",
    Delete => "Delete",
    NothingYet => "nothing yet",
    PopoverMenu => "Popover menu",
    Actions => "Actions",
    Chose(OverlaysChoice) => "Chose: {0}",
    Tooltips => "Tooltips",
    HoverThenWait => "hover, then wait",
    Bold => "Bold",
    Italic => "Italic",
    Underline => "Underline",
    InlineCode => "Inline code",
    HoverCard => "Hover card",
    HoverTheAvatar => "hover the avatar",
    Grace => "Grace Hopper",
    Handle => "@grace",
    GraceTitle => "Rear admiral, compiler pioneer",
    GraceBio => "Wrote the first compiler and popularized machine-independent languages.",
    Cobol => "COBOL",
    A0 => "A-0",
}
}

craft_ui::messages! {
/// What the popover menu chose.
#[derive(Copy)]
pub enum OverlaysChoice in overlays_choice_views {
    NothingYet => "nothing yet",
    Rename => "Rename",
    Duplicate => "Duplicate",
    Share => "Share",
    Delete => "Delete",
}
}

use OverlaysMsg as M;


const ACTIONS: [(OverlaysChoice, IconName, Shortcut); 4] = [(OverlaysChoice::Rename, IconName::Pencil, craft_ui::shortcut!("f2")), (OverlaysChoice::Duplicate, IconName::Copy, craft_ui::shortcut!("cmd-d")), (OverlaysChoice::Share, IconName::Send, craft_ui::shortcut!("cmd-shift-s")), (OverlaysChoice::Delete, IconName::Trash, craft_ui::shortcut!("backspace"))];

pub fn page<'a>(cx: Cx<'a>) -> View<'a> {
    let chosen = cx.signal(OverlaysChoice::NothingYet);
    column()
        .gap_6()
        .child(heading(msg(M::Title), msg(M::Subtitle)))
        .child(
            row().items_center()
                .gap_4()
                .items_start()
                .item(
                    card()
                        .child(card_title(msg(M::PopoverMenu), Kbd::new(craft_ui::shortcut!("esc"))))
                        .child(row().items_center().child(
                            Popover::new().id(Ids::Menu)
                                .trigger(Button::new().id(Ids::MenuTrigger).label(msg(M::Actions)).dropdown_caret(true).outline())
                                .content(move |_, state| {
                                    column()
                                        .w_56()
                                        .gap_0p5()
                                        .children(ACTIONS.into_iter().map(move |(label, icon, keys)| {
                                            button()
                                                // Read as its action; the shortcut is shown, not spoken.
                                                .aria_label(msg(label))
                                                .flex_row().items_center()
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
                                                .item(column().child(text(msg(label))), |it| it.flex_1())
                                                .child(Kbd::new(keys))
                                        }))
                                        .into_view()
                                }),
                        ))
                        .child(caption(move || t(M::Chose(chosen.get())))), |it| it.flex_1())
                .item(
                    card()
                        .child(card_title(msg(M::Tooltips), caption(msg(M::HoverThenWait))))
                        .child(
                            row().items_center()
                                .gap_2()
                                .child(Button::new().id(Ids::Bold).icon(IconName::Bold).ghost().tooltip(msg(M::Bold)))
                                .child(Button::new().id(Ids::Italic).icon(IconName::Italic).ghost().tooltip(msg(M::Italic)))
                                .child(Button::new().id(Ids::Underline).icon(IconName::Underline).ghost().tooltip(msg(M::Underline)))
                                .child(Button::new().id(Ids::Code).icon(IconName::Code).ghost().tooltip(msg(M::InlineCode))),
                        ), |it| it.flex_1())
                .item(
                    card()
                        .child(card_title(msg(M::HoverCard), caption(msg(M::HoverTheAvatar))))
                        .child(HoverCard::new(row().items_center().gap_2().child(Avatar::new().name(t(M::Grace))).child(column().text_sm().font_medium().child(text(msg(M::Handle)))), |_| profile())), |it| it.flex_1()),
        )
        .into_view()
}

fn profile<'a>() -> View<'a> {
    column()
        .gap_2()
        .child(row().items_center().gap_3().child(Avatar::new().name(t(M::Grace)).large()).child(column().child(column().font_semibold().child(text(msg(M::Grace)))).child(caption(msg(M::GraceTitle)))))
        .child(column().text_sm().child(text(msg(M::GraceBio))))
        .child(row().items_center().gap_2().child(Tag::primary().child(text(msg(M::Cobol)))).child(Tag::info().child(text(msg(M::A0)))))
        .into_view()
}
