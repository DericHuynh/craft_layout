//! The overlay stories: what opens over the page.

use alloc::format;
use alloc::string::String;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::{Edge, IconName};
use super::{Spec, Case, Group, Parts, Ids, Arg, M, live, choice, bool_arg, code_says, C, Side, s, see};
use alloc::vec;

/// What the last action did, under the canvas.
fn said<'b>(text: impl Fn(&rx::Ctx<'b>) -> M + 'b) -> rx::Element<'b> {
    rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground).child(rx::text(text))
}

pub(super) const DIALOG: Spec = Spec {
    group: Group::Overlays, title: M::DialogStory, name: "Dialog", key: "dialog modal window", icon: IconName::Square, about: M::DialogAbout,
    parts: dialog, cases: DIALOG_CASES,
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

const DIALOG_CASES: &[Case] = &[
    Case { name: "Edit and save", steps: || vec![
        s("click:Edit profile", "Open the dialog").check(C::shows("Profile")).check(C::focused("@Display name")),
        s("key:End", "Go to the end of the name"),
        s("type: Lovelace", "Type more of it"),
        s("click:Save", "Save").check(C::hides("Profile")).check(C::text("#Ids::Value", "Saved: Ada Lovelace")),
    ] },
    Case { name: "Escape and Cancel close it", steps: || vec![
        s("click:Edit profile", "Open the dialog").check(C::shows("Profile")),
        s("key:Escape", "Escape closes it").check(C::hides("Profile")),
        s("click:Edit profile", "Open it again").check(C::shows("Profile")),
        s("click:Cancel", "Cancel closes it too").check(C::hides("Profile")).check(C::text("#Ids::Value", "Chosen: nothing")),
    ] },
    Case { name: "Near the top, or centered", steps: || [
        vec![
            s("click:Edit profile", "Open the dialog").check(C::near("@Profile", Side::Top)),
            s("key:Escape", "Close it").check(C::hides("Profile")),
            s("click:#Arg::Centered", "Center it").check(C::checked("#Arg::Centered", true)),
            s("click:Edit profile", "Open it again").check(C::near("@Profile", Side::Middle)),
            s("key:Escape", "Close it").check(C::hides("Profile")),
        ],
        code_says(&[".centered()"]),
    ].concat() },
];

pub(super) const ALERT_DIALOG: Spec = Spec {
    group: Group::Overlays, title: M::AlertDialogStory, name: "Alert dialog", key: "alert dialog confirm destructive", icon: IconName::TriangleAlert, about: M::AlertDialogAbout,
    parts: alert_dialog, cases: ALERT_DIALOG_CASES,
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

const ALERT_DIALOG_CASES: &[Case] = &[
    Case { name: "Cancel", steps: || vec![
        s("click:Delete project", "Ask to delete").check(C::shows("Delete this project?")),
        s("click:Cancel", "Cancel").check(C::hides("Delete this project?")).check(C::text("#Ids::Value", "Not deleted")),
    ] },
    Case { name: "Confirm", steps: || vec![
        s("click:Delete project", "Ask to delete").check(C::shows("Delete this project?")),
        s("click:Delete", "Confirm").check(C::hides("Delete this project?")).check(C::text("#Ids::Value", "Deleted")),
    ] },
    Case { name: "Danger, or not", steps: || [
        vec![
            s("click:Delete project", "Ask to delete").check(C::painted("@Delete", ColorToken::Danger)),
            s("key:Escape", "Close it").check(C::hides("Delete this project?")),
            s("click:#Arg::Danger", "Not a dangerous action").check(C::checked("#Arg::Danger", false)),
            s("click:Delete project", "Ask again").check(C::unpainted("@Delete", ColorToken::Danger)),
            s("key:Escape", "Close it").check(C::hides("Delete this project?")),
        ],
        code_says(&[".ok_text(\"Delete\")\n"]),
    ].concat() },
];

pub(super) const POPOVER: Spec = Spec {
    group: Group::Overlays, title: M::PopoverStory, name: "Popover", key: "popover popup panel", icon: IconName::Filter, about: M::PopoverAbout,
    parts: popover, cases: POPOVER_CASES,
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

const POPOVER_CASES: &[Case] = &[
    Case { name: "Open, use and close", steps: || vec![
        s("click:Filters", "Open it").check(C::shows("Only unread")),
        s("click:Only unread", "Use what it holds").check(C::checked("Only unread", true)).check(C::shows("Only unread")),
        s("key:Escape", "Escape closes it").check(C::hides("Only unread")).check(C::text("#Ids::Value", "on")),
    ] },
];

pub(super) const TOOLTIP: Spec = Spec {
    group: Group::Overlays, title: M::TooltipStory, name: "Tooltip", key: "tooltip hint", icon: IconName::Info, about: M::TooltipAbout,
    parts: tooltip, cases: TOOLTIP_CASES,
};

fn tooltip<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let canvas = rx::row().gap_3().p_4().child(Button::new(M::CopyLink).outline().icon(IconName::Copy).tooltip(M::CopiesAddress).id(Ids::Subject)).into();
    let code = cx.derive(|_| String::from("Button::new(\"Copy link\")\n    .tooltip(\"Copies the page's address\")\n// any element: with_tooltip(div().child(..), \"Hint\")"));
    Parts { canvas, code, controls: alloc::vec![] }
}

const TOOLTIP_CASES: &[Case] = &[
    Case { name: "Shown after a rest", steps: || vec![
        s("hover:Copy link", "Rest the pointer on the button"),
        see("After a moment, its hint shows").check(C::shows("Copies the page's address")),
        s("hover:#Ids::Panel", "Move away").check(C::hides("Copies the page's address")),
    ] },
];

pub(super) const HOVER_CARD: Spec = Spec {
    group: Group::Overlays, title: M::HoverCardStory, name: "Hover card", key: "hover card preview profile", icon: IconName::User, about: M::HoverCardAbout,
    parts: hover_card, cases: HOVER_CARD_CASES,
};

fn hover_card<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let canvas = rx::row().p_4().child(HoverCard::new(rx::div().id(Ids::Subject).text_sm().font_medium().underline().child(rx::label(M::AdaLovelace)),
        |_| rx::column().p_3().gap_1().max_w(px(240.0)).child(rx::div().font_medium().child(rx::label(M::AdaLovelace))).child(rx::div().text_sm().child(rx::label(M::AdaCard))).into())).into();
    let code = cx.derive(|_| String::from("HoverCard::new(div().child(\"Ada Lovelace\"), |_| column()\n    .child(\"Ada Lovelace\")\n    .child(\"Wrote the first program, in 1843.\").into())"));
    Parts { canvas, code, controls: alloc::vec![] }
}

const HOVER_CARD_CASES: &[Case] = &[
    Case { name: "Shown after a rest", steps: || vec![
        s("hover:#Ids::Subject", "Rest the pointer on the name"),
        see("After a moment, the card shows").check(C::shows("Wrote the first program, in 1843.")),
        s("hover:#Ids::Panel", "Move away").check(C::hides("Wrote the first program, in 1843.")),
    ] },
];

pub(super) const SHEET: Spec = Spec {
    group: Group::Overlays, title: M::SheetStory, name: "Sheet", key: "sheet drawer panel slide", icon: IconName::PanelRight, about: M::SheetAbout,
    parts: sheet, cases: SHEET_CASES,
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

const SHEET_CASES: &[Case] = &[
    Case { name: "Open and close", steps: || vec![
        s("click:Show cart", "Open the sheet").check(C::shows("Your cart")).check(C::shows("Two items, ready to order.")).check(C::near("@Your cart", Side::Right)),
        s("key:Escape", "Escape closes it").check(C::hides("Two items, ready to order.")),
    ] },
    Case { name: "From another edge", steps: || [
        vec![
            s("click:Bottom", "Slide it up from the bottom").check(C::selected("Bottom")),
            s("click:Show cart", "Open the sheet").check(C::shows("Your cart")).check(C::near("@Your cart", Side::Bottom)),
            s("key:Escape", "Close it").check(C::hides("Your cart")),
        ],
        code_says(&["Edge::Bottom"]),
    ].concat() },
    Case { name: "From the left", steps: || [
        vec![
            s("click:Left", "Slide it in from the left").check(C::selected("Left")),
            s("click:Show cart", "Open the sheet").check(C::near("@Your cart", Side::Left)),
            s("key:Escape", "Close it").check(C::hides("Your cart")),
        ],
        code_says(&["Edge::Left"]),
    ].concat() },
];

pub(super) const CONTEXT_MENU: Spec = Spec {
    group: Group::Overlays, title: M::ContextMenuStory, name: "Context menu", key: "context menu right click", icon: IconName::EllipsisVertical, about: M::ContextMenuAbout,
    parts: context_menu, cases: CONTEXT_MENU_CASES,
};

fn context_menu<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let chosen = cx.input(None::<M>);
    let item = move |label: M, icon: IconName| { let pick = label.clone(); MenuItem::new(label).icon(icon).on_click(move |cx| cx[chosen] = Some(pick.clone())) };
    let canvas = rx::column().gap_3().items_start()
        .child(ContextMenu::new().id(Ids::Subject)
            .child(rx::div().p_6().rounded_lg().border_1().border_dashed().text_sm().child(rx::label(M::RightClickHere)))
            .menu(move |menu| menu.entry(item(M::RenameIt, IconName::Pencil)).entry(item(M::DuplicateIt, IconName::Copy)).separator().entry(item(M::DeleteIt, IconName::Trash).destructive())))
        .child(said(move |cx| match &cx[chosen] { Some(m) => M::Chosen(craft_ui::strings::text(m)), None => M::NothingChosen }))
        .into();
    let code = cx.derive(|_| String::from("ContextMenu::new()\n    .child(card)\n    .menu(|menu| menu\n        .entry(MenuItem::new(\"Rename\"))\n        .entry(MenuItem::new(\"Duplicate\"))\n        .separator()\n        .entry(MenuItem::new(\"Delete\").destructive()))"));
    Parts { canvas, code, controls: alloc::vec![] }
}

const CONTEXT_MENU_CASES: &[Case] = &[
    Case { name: "Right-click and choose", steps: || vec![
        s("right-click:Right-click this card", "Right-click the card").check(C::shows("Duplicate")),
        s("click:Duplicate", "Choose an item").check(C::hides("Rename")).check(C::text("#Ids::Value", "Chosen: Duplicate")),
    ] },
    Case { name: "Escape closes it", steps: || vec![
        s("right-click:Right-click this card", "Right-click the card").check(C::shows("Rename")),
        s("key:Escape", "Escape closes it").check(C::hides("Rename")).check(C::text("#Ids::Value", "Chosen: nothing")),
    ] },
];

pub(super) const COMMAND: Spec = Spec {
    group: Group::Overlays, title: M::CommandStory, name: "Command palette", key: "command palette search actions", icon: IconName::Terminal, about: M::CommandAbout,
    parts: command, cases: COMMAND_CASES,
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

const COMMAND_CASES: &[Case] = &[
    Case { name: "Search and run", steps: || vec![
        s("click:Search commands", "Open the palette").check(C::shows("Open recent")),
        s("type:theme", "Type part of a command").check(C::shows("Toggle theme")).check(C::hides("New file")),
        s("key:Enter", "Run the first match").check(C::text("#Ids::Value", "Ran: Toggle theme")).check(C::hides("Toggle theme")),
    ] },
    Case { name: "Escape closes it", steps: || vec![
        s("click:Search commands", "Open the palette").check(C::shows("New file")),
        s("key:Escape", "Escape closes it").check(C::hides("New file")).check(C::text("#Ids::Value", "Ran: nothing")),
    ] },
];
