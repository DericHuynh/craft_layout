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


const ACTIONS: [(OverlaysChoice, IconName, Shortcut); 4] = [(OverlaysChoice::Rename, IconName::Pencil, craft_ui::shortcut!("f2")), (OverlaysChoice::Duplicate, IconName::Copy, craft_ui::shortcut!("mod-d")), (OverlaysChoice::Share, IconName::Send, craft_ui::shortcut!("mod-shift-s")), (OverlaysChoice::Delete, IconName::Trash, craft_ui::shortcut!("backspace"))];

/// The page on the new API (`craft_ui::rx`).
#[view]
pub fn page(cx: &mut rx::Ui) {
    use crate::ui::rx::{caption, card, card_title, heading};
    use rx::components::{Avatar, Button, HoverCard, Kbd, Popover};
    let chosen = cx.input(OverlaysChoice::NothingYet);
    let open = cx.input(false);
    let menu = Popover::new().id(Ids::Menu).open(open)
        .trigger(Button::new(M::Actions).id(Ids::MenuTrigger).dropdown_caret().primary())
        .content(move |_| {
            let mut list = rx::div().w_56().gap_0p5();
            for (label, icon, keys) in ACTIONS {
                list = list.child(
                    rx::button()
                        // Read as its action; the shortcut is shown, not spoken.
                        .aria_label(label)
                        .flex_row().items_center()
                        .gap_2()
                        .px_2()
                        .min_h(px(36.0))
                        .rounded_md()
                        .text_sm()
                        .hover(|s| s.bg(colors().accent))
                        .focus_visible(|s| s.bg(colors().accent))
                        .on(Click, move |cx, _| { cx[chosen] = label; cx[open] = false; })
                        .child(rx::icon(icon).size_4().text_color(colors().muted_foreground))
                        .child(rx::div().child(rx::label(label)).flex_1())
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
            rx::row().gap_4().items_stretch().flex_wrap()
                .child(card().flex_1().flex_basis(px(252.0))
                    .child(card_title(M::PopoverMenu, Kbd::new(Text::data(&craft_ui::shortcut!("esc").symbols()))))
                    .child(rx::row().items_center().min_h(px(40.0)).child(menu))
                    .child(caption(rx::text(move |cx| M::Chose(cx[chosen])))))
                .child(card().flex_1().flex_basis(px(252.0))
                    .child(card_title(M::Tooltips, rx::View::empty()))
                    .child(rx::row().items_center().gap_1().p_1().w_fit().rounded_lg().bg(colors().muted)
                        .child(tip(Ids::Bold, IconName::Bold, M::Bold))
                        .child(tip(Ids::Italic, IconName::Italic, M::Italic))
                        .child(tip(Ids::Underline, IconName::Underline, M::Underline))
                        .child(tip(Ids::Code, IconName::Code, M::InlineCode)))
                    .child(caption(rx::label(M::HoverThenWait))))
                .child(card().flex_1().flex_basis(px(252.0))
                    .child(card_title(M::HoverCard, rx::View::empty()))
                    .child(HoverCard::new(rx::row().items_center().gap_3().w_fit().rounded_lg()
                        .hover(|s| s.bg(colors().list_hover))
                        .child(Avatar::new().name(M::Grace).with_size(Size::Large))
                        .child(rx::column().gap_0p5()
                            .child(rx::label(M::Grace).text_sm().font_medium())
                            .child(caption(rx::label(M::Handle)))), |_| profile()))
                    .child(caption(rx::label(M::HoverTheAvatar)))),
        )
}

#[view]
fn profile() {
    use crate::ui::rx::caption;
    use rx::components::{Avatar, Tag};
    rx::div()
        .gap_2()
        .child(rx::row().items_center().gap_3().child(Avatar::new().name(M::Grace).with_size(Size::Large)).child(rx::div().child(rx::div().font_semibold().child(rx::label(M::Grace))).child(caption(rx::label(M::GraceTitle)))))
        .child(rx::div().text_sm().child(rx::label(M::GraceBio)))
        .child(rx::row().items_center().gap_2().child(Tag::new(M::Cobol).primary()).child(Tag::new(M::A0).info()))
}
