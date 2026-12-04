//! Overlays: a popover menu that closes on a choice, an outside press or
//! Escape; tooltips; and a hover card.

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

/// What the Overlays page says.
#[messages]
pub enum OverlaysMsg {
    #[text("Overlays")] Title,
    #[text("Content in the overlay layer, anchored to what opened it, flipping to stay in the window.")] Subtitle,
    #[text("Rename")] Rename,
    #[text("Duplicate")] Duplicate,
    #[text("Share")] Share,
    #[text("Delete")] Delete,
    #[text("nothing yet")] NothingYet,
    #[text("Popover menu")] PopoverMenu,
    #[text("Actions")] Actions,
    #[text("Chose: {0}")] Chose(OverlaysChoice),
    #[text("Tooltips")] Tooltips,
    #[text("hover, then wait")] HoverThenWait,
    #[text("Bold")] Bold,
    #[text("Italic")] Italic,
    #[text("Underline")] Underline,
    #[text("Inline code")] InlineCode,
    #[text("Hover card")] HoverCard,
    #[text("hover the avatar")] HoverTheAvatar,
    #[text("Grace Hopper")] Grace,
    #[text("@grace")] Handle,
    #[text("Rear admiral, compiler pioneer")] GraceTitle,
    #[text("Wrote the first compiler and popularized machine-independent languages.")] GraceBio,
    #[text("COBOL")] Cobol,
    #[text("A-0")] A0,
}

/// What the popover menu chose.
#[messages]
#[derive(Copy)]
pub enum OverlaysChoice {
    #[text("nothing yet")] NothingYet,
    #[text("Rename")] Rename,
    #[text("Duplicate")] Duplicate,
    #[text("Share")] Share,
    #[text("Delete")] Delete,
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
        .trigger(Button::new(M::Actions).id(Ids::MenuTrigger).dropdown_caret().outline())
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
                        .when(State::Hover, |s| s.bg(colors().accent))
                        .on(Click, move |cx, _| { cx[chosen] = label; cx[open] = false; })
                        .child(rx::icon(icon).size(Axes::BOTH, px(14.0)))
                        .item(rx::div().child(rx::label(label)), |it| it.flex_1())
                        .child(Kbd::new(Text::data(&keys.symbols()))),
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
                        .child(card_title(M::PopoverMenu, Kbd::new(Text::data(&craft_ui::shortcut!("esc").symbols()))))
                        .child(rx::row().items_center().child(menu))
                        .child(caption(rx::text(move |cx| M::Chose(cx[chosen])))), |it| it.flex_1())
                .item(
                    card().min_w(px(220.0))
                        .child(card_title(M::Tooltips, caption(rx::label(M::HoverThenWait))))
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
                        .child(card_title(M::HoverCard, caption(rx::label(M::HoverTheAvatar))))
                        .child(HoverCard::new(rx::row().items_center().gap_2().child(Avatar::new().name(M::Grace)).child(rx::div().text_sm().font_medium().child(rx::label(M::Handle))), |_| profile())), |it| it.flex_1()),
        )
        .into()
}

fn profile<'c>() -> rx::View<'c> {
    use crate::ui::rx::caption;
    use rx::components::{Avatar, Tag};
    rx::div()
        .gap_2()
        .child(rx::row().items_center().gap_3().child(Avatar::new().name(M::Grace).with_size(Size::Large)).child(rx::div().child(rx::div().font_semibold().child(rx::label(M::Grace))).child(caption(rx::label(M::GraceTitle)))))
        .child(rx::div().text_sm().child(rx::label(M::GraceBio)))
        .child(rx::row().items_center().gap_2().child(Tag::new(M::Cobol).primary()).child(Tag::new(M::A0).info()))
        .into()
}
