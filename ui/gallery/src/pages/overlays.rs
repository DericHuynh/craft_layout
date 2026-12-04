//! Overlays: a popover menu that closes on a choice, an outside press or
//! Escape; tooltips; and a hover card.

use crate::ui::t;
use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::rx;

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

impl Names<kind::Id> for Ids {}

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

/// The page on the new API (`craft_ui::rx`).
pub fn page<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    use crate::ui::rx::{caption, card, card_title, heading};
    use rx::components::{Avatar, Button, HoverCard, Kbd, Popover};
    let chosen = cx.input(OverlaysChoice::NothingYet);
    let open = cx.input(false);
    let menu = Popover::new().id(Ids::Menu).open(open)
        .trigger(Button::message(M::Actions).id(Ids::MenuTrigger).dropdown_caret().outline())
        .content(move |_| {
            let mut list = rx::div().w_56().gap_0p5();
            for (label, icon, keys) in ACTIONS {
                list = list.child(
                    rx::button()
                        // Read as its action; the shortcut is shown, not spoken.
                        .aria_label(label)
                        .role(craft_ui::a11y::Role::Button)
                        .focusable()
                        .flex_row().items_center()
                        .gap_2()
                        .px_2()
                        .h_8()
                        .rounded_md()
                        .text_sm()
                        .hover(|s| s.bg(colors().accent))
                        .on_click(move |cx| { cx[chosen] = label; cx[open] = false; })
                        .child(rx::icon(icon).size(px(14.0)))
                        .item(rx::div().child(rx::msg(label)), |it| it.flex_1())
                        .child(Kbd::new(craft_ui::rx::Text::data(&keys.symbols()))),
                );
            }
            list.into()
        });
    let tip = |id: Ids, icon: IconName, name: M| Button::icon_only(icon, name).id(id).ghost();
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Subtitle))
        .child(
            // The three cards share a row, and stack on a narrow screen.
            rx::row().items_center()
                .gap_4()
                .items_start()
                .flex_wrap()
                .item(
                    card().min_w(px(220.0))
                        .child(card_title(M::PopoverMenu, Kbd::new(craft_ui::rx::Text::data(&craft_ui::shortcut!("esc").symbols()))))
                        .child(rx::row().items_center().child(menu))
                        .child(caption(rx::text(move |cx| t(M::Chose(cx[chosen]))))), |it| it.flex_1())
                .item(
                    card().min_w(px(220.0))
                        .child(card_title(M::Tooltips, caption(rx::msg(M::HoverThenWait))))
                        .child(
                            rx::row().items_center()
                                .gap_2()
                                .child(tip(Ids::Bold, IconName::Bold, M::Bold))
                                .child(tip(Ids::Italic, IconName::Italic, M::Italic))
                                .child(tip(Ids::Underline, IconName::Underline, M::Underline))
                                .child(tip(Ids::Code, IconName::Code, M::InlineCode)),
                        ), |it| it.flex_1())
                .item(
                    card().min_w(px(220.0))
                        .child(card_title(M::HoverCard, caption(rx::msg(M::HoverTheAvatar))))
                        .child(HoverCard::new(rx::row().items_center().gap_2().child(Avatar::new().name(M::Grace)).child(rx::div().text_sm().font_medium().child(rx::msg(M::Handle))), |_| profile())), |it| it.flex_1()),
        )
        .into()
}

fn profile<'c>() -> rx::View<'c> {
    use crate::ui::rx::caption;
    use rx::components::{Avatar, Tag};
    rx::div()
        .gap_2()
        .child(rx::row().items_center().gap_3().child(Avatar::new().name(M::Grace).with_size(Size::Large)).child(rx::div().child(rx::div().font_semibold().child(rx::msg(M::Grace))).child(caption(rx::msg(M::GraceTitle)))))
        .child(rx::div().text_sm().child(rx::msg(M::GraceBio)))
        .child(rx::row().items_center().gap_2().child(Tag::message(M::Cobol).primary()).child(Tag::message(M::A0).info()))
        .into()
}
