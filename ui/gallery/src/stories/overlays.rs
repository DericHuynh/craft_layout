//! The overlay stories: what opens over the page.

use alloc::format;
use alloc::string::String;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::{Edge, IconName};
use super::{Spec, Group, Parts, Ids, Arg, M, live, choice, bool_arg};


/// What the last action did, under the canvas.
fn said<'b>(text: impl Fn(&rx::Ctx<'b>) -> M + 'b) -> rx::Element<'b> {
    rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground).child(rx::text(text))
}

pub(super) const DIALOG: Spec = Spec {
    group: Group::Overlays, title: M::DialogStory, name: "Dialog", key: "dialog modal window", icon: IconName::Square, about: M::DialogAbout,
    parts: dialog,
};

fn dialog<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let open = cx.input(false);
    let name = cx.input(String::from("Ada"));
    let saved = cx.input(None::<String>);
    let centered = cx.input(false);
    let canvas = rx::column().gap_3().items_start()
        .child(Button::new(M::EditProfile).outline().id(Ids::Subject).on_click(move |cx| cx[open] = true))
        .child(live(move |cx| cx[centered], move |_, centered| {
            let d = Dialog::new(open).title(M::ProfileTitle)
                .content(move |_| TextInput::new(name).label(M::DisplayName).into())
                .footer(move |_| rx::row().gap_2().justify_end()
                    .child(Button::new(M::CancelIt).ghost().on_click(move |cx| cx[open] = false))
                    .child(Button::new(M::SaveIt).primary().on_click(move |cx| { cx[saved] = Some(cx[name].clone()); cx[open] = false; }))
                    .into());
            if centered { d.centered().into() } else { d.into() }
        }))
        .child(said(move |cx| match &cx[saved] { Some(n) => M::SavedName(n.clone()), None => M::NothingChosen }))
        .into();
    let code = cx.derive(move |cx| format!("Dialog::new(open).title(\"Profile\"){}\n    .content(|_| TextInput::new(name).label(\"Display name\").into())\n    .footer(|_| row()\n        .child(Button::new(\"Cancel\").ghost())\n        .child(Button::new(\"Save\").primary()).into())", if cx[centered] { ".centered()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(centered, Arg::Centered)] }
}

pub(super) const ALERT_DIALOG: Spec = Spec {
    group: Group::Overlays, title: M::AlertDialogStory, name: "Alert dialog", key: "alert dialog confirm destructive", icon: IconName::TriangleAlert, about: M::AlertDialogAbout,
    parts: alert_dialog,
};

fn alert_dialog<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let open = cx.input(false);
    let answer = cx.input(None::<bool>);
    let danger = cx.input(true);
    let canvas = rx::column().gap_3().items_start()
        .child(Button::new(M::DeleteProject).danger().id(Ids::Subject).on_click(move |cx| cx[open] = true))
        .child(live(move |cx| cx[danger], move |_, danger| {
            let a = AlertDialog::new(open).title(M::DeleteProjectQ).ok_text(M::DeleteIt).cancel_text(M::CancelIt)
                .on_ok(move |cx| cx[answer] = Some(true))
                .on_cancel(move |cx| cx[answer] = Some(false));
            if danger { a.danger().into() } else { a.into() }
        }))
        .child(said(move |cx| match cx[answer] { Some(true) => M::Deleted, Some(false) => M::NotDeleted, None => M::NothingChosen }))
        .into();
    let code = cx.derive(move |cx| format!("AlertDialog::new(open).title(\"Delete this project?\")\n    .ok_text(\"Delete\"){}\n    .on_ok(|cx| delete(cx))", if cx[danger] { ".danger()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(danger, Arg::Danger)] }
}

pub(super) const POPOVER: Spec = Spec {
    group: Group::Overlays, title: M::PopoverStory, name: "Popover", key: "popover popup panel", icon: IconName::Filter, about: M::PopoverAbout,
    parts: popover,
};

fn popover<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let unread = cx.input(false);
    let canvas = rx::column().gap_3().items_start()
        .child(Popover::new().trigger(Button::new(M::Filters).outline().icon(IconName::Filter).id(Ids::Subject))
            .content(move |_| rx::column().p_3().gap_2().child(Checkbox::new(unread).label(M::OnlyUnread)).into()))
        .child(said(move |cx| if cx[unread] { M::On } else { M::Off }))
        .into();
    let code = cx.derive(|_| String::from("Popover::new()\n    .trigger(Button::new(\"Filters\").outline())\n    .content(|_| Checkbox::new(unread).label(\"Only unread\").into())"));
    Parts { canvas, code, controls: alloc::vec![] }
}

pub(super) const TOOLTIP: Spec = Spec {
    group: Group::Overlays, title: M::TooltipStory, name: "Tooltip", key: "tooltip hint", icon: IconName::Info, about: M::TooltipAbout,
    parts: tooltip,
};

fn tooltip<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let canvas = rx::row().gap_3().p_4().child(Button::new(M::CopyLink).outline().icon(IconName::Copy).tooltip(M::CopiesAddress).id(Ids::Subject)).into();
    let code = cx.derive(|_| String::from("Button::new(\"Copy link\")\n    .tooltip(\"Copies the page's address\")\n// any element: with_tooltip(div().child(..), \"Hint\")"));
    Parts { canvas, code, controls: alloc::vec![] }
}

pub(super) const HOVER_CARD: Spec = Spec {
    group: Group::Overlays, title: M::HoverCardStory, name: "Hover card", key: "hover card preview profile", icon: IconName::User, about: M::HoverCardAbout,
    parts: hover_card,
};

fn hover_card<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let canvas = rx::row().p_4().child(HoverCard::new(rx::div().id(Ids::Subject).text_sm().font_medium().underline().child(rx::label(M::AdaLovelace)),
        |_| rx::column().p_3().gap_1().max_w(px(240.0)).child(rx::div().font_medium().child(rx::label(M::AdaLovelace))).child(rx::div().text_sm().child(rx::label(M::AdaCard))).into())).into();
    let code = cx.derive(|_| String::from("HoverCard::new(div().child(\"Ada Lovelace\"), |_| column()\n    .child(\"Ada Lovelace\")\n    .child(\"Wrote the first program, in 1843.\").into())"));
    Parts { canvas, code, controls: alloc::vec![] }
}

pub(super) const SHEET: Spec = Spec {
    group: Group::Overlays, title: M::SheetStory, name: "Sheet", key: "sheet drawer panel slide", icon: IconName::PanelRight, about: M::SheetAbout,
    parts: sheet,
};

fn sheet<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let open = cx.input(false);
    let edge = cx.input(1u8);
    let canvas = rx::column().gap_3().items_start()
        .child(Button::new(M::ShowCart).outline().id(Ids::Subject).on_click(move |cx| cx[open] = true))
        .child(live(move |cx| cx[edge], move |_, edge| Sheet::new(open).edge([Edge::Left, Edge::Right, Edge::Bottom][edge as usize]).size(px(280.0)).title(M::YourCart)
            .content(|_| rx::div().text_sm().child(rx::label(M::TwoItems)).into()).into()))
        .into();
    let code = cx.derive(move |cx| format!("Sheet::new(open).edge(Edge::{}).size(px(280.0))\n    .title(\"Your cart\")\n    .content(|_| items())", ["Left", "Right", "Bottom"][cx[edge] as usize]));
    Parts { canvas, code, controls: alloc::vec![choice(edge, Arg::SheetEdge, &[M::LeftEdge, M::RightEdge, M::BottomEdge])] }
}

pub(super) const CONTEXT_MENU: Spec = Spec {
    group: Group::Overlays, title: M::ContextMenuStory, name: "Context menu", key: "context menu right click", icon: IconName::EllipsisVertical, about: M::ContextMenuAbout,
    parts: context_menu,
};

fn context_menu<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let chosen = cx.input(None::<M>);
    let mac = super::mac_keys(cx);
    let item = move |label: M, icon: IconName| { let pick = label.clone(); MenuItem::new(label).icon(icon).on_click(move |cx| cx[chosen] = Some(pick.clone())) };
    let canvas = rx::column().gap_3().items_start()
        .child(ContextMenu::new().id(Ids::Subject)
            // A card that takes focus, so its menu opens from the keyboard too.
            .child(rx::div().role(craft_ui::a11y::Role::Button).aria_haspopup(craft_ui::a11y::Popup::Menu).aria_label(M::RightClickHere).focusable().p_6().rounded_lg().border_1().border_dashed().text_sm().child(rx::label(M::RightClickHere)))
            .menu(move |menu| menu.entry(item(M::RenameIt, IconName::Pencil)).entry(item(M::DuplicateIt, IconName::Copy)).separator().entry(item(M::DeleteIt, IconName::Trash).destructive())))
        .child(said(move |cx| match &cx[chosen] { Some(m) => M::Chosen(craft_ui::strings::text(m)), None => M::NothingChosen }))
        .into();
    let code = cx.derive(|_| String::from("ContextMenu::new()\n    .child(card)\n    .menu(|menu| menu\n        .entry(MenuItem::new(\"Rename\"))\n        .entry(MenuItem::new(\"Duplicate\"))\n        .separator()\n        .entry(MenuItem::new(\"Delete\").destructive()))"));
    Parts { canvas, code, controls: alloc::vec![bool_arg(mac, Arg::Mac)] }
}

pub(super) const COMMAND: Spec = Spec {
    group: Group::Overlays, title: M::CommandStory, name: "Command palette", key: "command palette search actions", icon: IconName::Terminal, about: M::CommandAbout,
    parts: command,
};

fn command<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let open = cx.input(false);
    let ran = cx.input(None::<M>);
    let run = move |label: M, icon: IconName| { let what = label.clone(); Command::new(label, move |cx| cx[ran] = Some(what.clone())).icon(icon) };
    let canvas = rx::column().gap_3().items_start()
        .child(Button::new(M::SearchCommands).outline().icon(IconName::Search).id(Ids::Subject).on_click(move |cx| cx[open] = true))
        .child(CommandPalette::new(open).placeholder(M::SearchCommands)
            .commands([run(M::NewFile, IconName::File), run(M::OpenRecent, IconName::FolderOpen), run(M::ToggleTheme, IconName::Moon)]))
        .child(said(move |cx| match &cx[ran] { Some(m) => M::Ran(craft_ui::strings::text(m)), None => M::RanNothing }))
        .into();
    let code = cx.derive(|_| String::from("CommandPalette::new(open).commands([\n    Command::new(\"New file\", |cx| new_file(cx)),\n    Command::new(\"Open recent\", |cx| recent(cx)),\n    Command::new(\"Toggle theme\", |cx| theme(cx)),\n])"));
    Parts { canvas, code, controls: alloc::vec![] }
}

