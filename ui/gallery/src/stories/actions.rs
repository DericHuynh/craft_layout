//! The actions stories.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::{IconName, Size};
use super::{Spec, Case, Group, Parts, Ids, Arg, M, live, choice, text_arg, bool_arg, quoted, code_says, C, s, see};
use alloc::vec;

pub(super) const BUTTON: Spec = Spec {
    group: Group::Actions, title: M::Button, name: "Button", key: "button", icon: IconName::Square, about: M::ButtonAbout,
    parts: button, cases: BUTTON_CASES,
};

fn button<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let label = cx.input(String::from("Save changes"));
    let variant = cx.input(0u8);
    let size = cx.input(1u8);
    let icon = cx.input(true);
    let loading = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| (cx[label].clone(), cx[variant], cx[size], cx[icon], cx[loading]);
    let canvas = live(args, |_, (label, variant, size, icon, loading)| {
        let mut b = Button::new(Text::data(label)).with_size([Size::Small, Size::Medium, Size::Large][size as usize]);
        b = match variant { 0 => b.primary(), 2 => b.ghost(), 3 => b.danger(), _ => b };
        if icon { b = b.icon(IconName::Check); }
        if loading { b = b.loading(|_| true); }
        b.into()
    });
    let code = cx.derive(move |cx| {
        let (label, variant, size, icon, loading) = args(cx);
        let mut s = format!("Button::new({})", quoted(&label));
        s += [".primary()", "", ".ghost()", ".danger()"][variant as usize];
        if size != 1 { s += [".with_size(Size::Small)", "", ".with_size(Size::Large)"][size as usize]; }
        if icon { s += "\n    .icon(IconName::Check)"; }
        if loading { s += "\n    .loading(|cx| cx[saving])"; }
        s + "\n    .on_click(move |cx| save(cx))"
    });
    Parts { canvas, code, controls: alloc::vec![
        text_arg(label, Arg::Label),
        choice(variant, Arg::Variant, &[M::Primary, M::Secondary, M::Ghost, M::Danger]),
        choice(size, Arg::Size, &[M::Small, M::Medium, M::Large]),
        bool_arg(icon, Arg::Icon),
        bool_arg(loading, Arg::Loading),
    ] }
}

const BUTTON_CASES: &[Case] = &[
    Case { name: "Shows its label", steps: || vec![see("The button shows its label").check(C::shows("Save changes")).check(C::selected("Primary"))] },
    Case { name: "Variant and size", steps: || [
        vec![
            s("click:Danger", "Choose the danger variant").check(C::selected("Danger")),
            s("click:Large", "Make it large").check(C::selected("Large")),
        ],
        code_says(&[".danger()", "Size::Large"]),
    ].concat() },
    Case { name: "Edit the label", steps: || [
        vec![
            s("click:#Arg::Label", "Put the caret in the label").check(C::focused("#Arg::Label")),
            s("key:End", "Go to its end"),
            s("type: now", "Type more of it").check(C::shows("Save changes now")),
            s("key:Backspace", "Delete a letter").check(C::shows("Save changes no")),
            s("key:Backspace", "And another"),
            s("key:Backspace", "And another"),
            s("key:Backspace", "And the space").check(C::shows("Save changes")),
            s("key:shift-Home", "Select all of it"),
            s("type:Send", "Type over it").check(C::shows("Send")).check(C::hides("Save changes")),
        ],
        code_says(&["Button::new(\"Send\")"]),
    ].concat() },
    Case { name: "Icon and busy", steps: || [
        vec![
            s("click:#Arg::Icon", "Take the icon off").check(C::checked("#Arg::Icon", false)),
            s("click:#Arg::Loading", "Make it busy").check(C::checked("#Arg::Loading", true)),
        ],
        code_says(&[".loading("]),
    ].concat() },
];

pub(super) const TABS: Spec = Spec {
    group: Group::Actions, title: M::Tabs, name: "Tabs", key: "tabs", icon: IconName::Folder, about: M::TabsAbout,
    parts: tabs, cases: TABS_CASES,
};

fn tabs<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let style = cx.input(0u8);
    let tab = cx.input(0u8);
    let canvas = live(move |cx| cx[style], move |_, style| {
        let t = TabBar::new(tab).tab(0u8, M::Overview).tab(1, M::Activity).tab(2, M::SettingsTab);
        match style { 1 => t.pill(), 2 => t.segmented(), _ => t }.into()
    });
    let code = cx.derive(move |cx| format!("TabBar::new(tab){}\n    .tab(0, \"Overview\")\n    .tab(1, \"Activity\")\n    .tab(2, \"Settings\")", ["", ".pill()", ".segmented()"][cx[style] as usize]));
    Parts { canvas, code, controls: alloc::vec![choice(style, Arg::Style, &[M::Underline, M::Pill, M::Segmented])] }
}

const TABS_CASES: &[Case] = &[
    Case { name: "Choose a tab", steps: || vec![
        see("The first tab is chosen").check(C::selected("Overview")),
        s("click:Activity", "Choose a tab").check(C::selected("Activity")),
        s("key:Right", "The arrow key moves to the next").check(C::selected("Settings")),
        s("key:Right", "And from the last, round to the first").check(C::selected("Overview")),
        s("key:End", "End goes to the last").check(C::selected("Settings")),
    ] },
    Case { name: "Style", steps: || [
        vec![
            s("click:Pill", "Show them as pills").check(C::selected("Pill")),
            s("click:Overview", "The tabs still choose").check(C::selected("Overview")),
            s("click:Segmented", "Show them segmented").check(C::selected("Segmented")),
        ],
        code_says(&[".segmented()"]),
    ].concat() },
];

pub(super) const TOGGLE_GROUP: Spec = Spec {
    group: Group::Actions, title: M::ToggleGroup, name: "Toggle group", key: "toggle group button group segmented", icon: IconName::Bold, about: M::ToggleGroupAbout,
    parts: toggle_group, cases: TOGGLE_GROUP_CASES,
};

/// A format the toggle group turns on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Format { Bold, Italic, Underline }

fn toggle_group<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let many = cx.input(Vec::<Format>::new());
    let one = cx.input(Format::Bold);
    let choose = cx.input(0u8);
    let vertical = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| (cx[choose], cx[vertical]);
    let group = live(args, move |_, (choose, vertical)| {
        let mut g = ButtonGroup::new().outline()
            .option(Format::Bold, Button::blank().icon(IconName::Bold).tooltip(M::Bold))
            .option(Format::Italic, Button::blank().icon(IconName::Italic).tooltip(M::Italic))
            .option(Format::Underline, Button::blank().icon(IconName::Underline).tooltip(M::Underline));
        g = if choose == 0 { g.selected_all(many) } else { g.selected(one) };
        if vertical { g.vertical().into() } else { g.into() }
    });
    let chosen = move |cx: &rx::Ctx<'b>| -> String {
        let formats: Vec<Format> = if cx[choose] == 0 { cx[many].clone() } else { alloc::vec![cx[one]] };
        if formats.is_empty() { String::from("Plain") } else { formats.iter().map(|f| format!("{f:?}")).collect::<Vec<_>>().join(", ") }
    };
    let canvas = rx::div().items_center().gap_4()
        .child(group)
        .child(rx::div().id(Ids::Subject).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| Text::data(chosen(cx)))))
        .into();
    let code = cx.derive(move |cx| {
        let (choose, vertical) = args(cx);
        format!("ButtonGroup::new().outline(){}{}\n    .option(Format::Bold, Button::blank().icon(IconName::Bold).tooltip(\"Bold\"))\n    .option(Format::Italic, ..)\n    .option(Format::Underline, ..)",
            if choose == 0 { "\n    .selected_all(formats)" } else { "\n    .selected(format)" }, if vertical { "\n    .vertical()" } else { "" })
    });
    Parts { canvas, code, controls: alloc::vec![
        choice(choose, Arg::Choose, &[M::AnyNumber, M::OneOf]),
        bool_arg(vertical, Arg::Vertical),
    ] }
}

const TOGGLE_GROUP_CASES: &[Case] = &[
    Case { name: "Any number", steps: || vec![
        see("Nothing is on").check(C::text("#Ids::Subject", "Plain")),
        s("click:@Bold", "Turn bold on").check(C::selected("Bold")).check(C::text("#Ids::Subject", "Bold")),
        s("click:@Underline", "And underline").check(C::text("#Ids::Subject", "Bold, Underline")),
        s("click:@Italic", "And italic: kept in the buttons' order").check(C::text("#Ids::Subject", "Bold, Italic, Underline")),
        s("click:@Bold", "Turn bold off again").check(C::text("#Ids::Subject", "Italic, Underline")),
    ] },
    Case { name: "One at a time", steps: || [
        vec![
            s("click:One", "Choose one at a time").check(C::selected("One")).check(C::text("#Ids::Subject", "Bold")),
            s("click:@Italic", "Choose italic").check(C::selected("Italic")).check(C::text("#Ids::Subject", "Italic")),
            s("click:@Underline", "Choose underline: italic goes").check(C::text("#Ids::Subject", "Underline")),
        ],
        code_says(&[".selected(format)"]),
    ].concat() },
    Case { name: "Stacked", steps: || [
        vec![s("click:#Arg::Vertical", "Stack them").check(C::checked("#Arg::Vertical", true))],
        code_says(&[".vertical()"]),
    ].concat() },
];

pub(super) const MENU: Spec = Spec {
    group: Group::Actions, title: M::MenuStory, name: "Menu", key: "menu dropdown actions destructive", icon: IconName::Menu, about: M::MenuAbout,
    parts: menu, cases: MENU_CASES,
};

fn menu<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let destructive = cx.input(true);
    let icons = cx.input(true);
    let chosen = cx.input(None::<M>);
    let canvas = rx::column().gap_3().items_start()
        .child(live(move |cx| (cx[destructive], cx[icons]), move |_, (destructive, icons)| {
            let item = move |label: M, icon: IconName| {
                let pick = label.clone();
                let item = MenuItem::new(label).on_click(move |cx| cx[chosen] = Some(pick.clone()));
                if icons { item.icon(icon) } else { item }
            };
            let delete = item(M::DeleteIt, IconName::Trash);
            let delete = if destructive { delete.destructive() } else { delete };
            DropdownMenu::new().trigger(Button::new(M::FileMenu).outline())
                .menu(move |menu| menu.entry(item(M::RenameIt, IconName::Pencil)).entry(item(M::DuplicateIt, IconName::Copy)).separator().entry(delete))
                .into()
        }))
        .child(rx::div().id(Ids::Subject).text_sm().child(rx::text(move |cx| match &cx[chosen] {
            Some(m) => M::Chosen(craft_ui::strings::text(m)),
            None => M::NothingChosen,
        })))
        .into();
    let code = cx.derive(move |cx| {
        let icon = |name: &str| if cx[icons] { format!(".icon(IconName::{name})") } else { String::new() };
        format!(
            "DropdownMenu::new()\n    .trigger(Button::new(\"File\").outline())\n    .menu(|menu| menu\n        .entry(MenuItem::new(\"Rename\"){})\n        .entry(MenuItem::new(\"Duplicate\"){})\n        .separator()\n        .entry(MenuItem::new(\"Delete\"){}{}))",
            icon("Pencil"), icon("Copy"), icon("Trash"), if cx[destructive] { ".destructive()" } else { "" },
        )
    });
    Parts { canvas, code, controls: alloc::vec![bool_arg(destructive, Arg::Destructive), bool_arg(icons, Arg::Icon)] }
}

const MENU_CASES: &[Case] = &[
    Case { name: "Choose an item", steps: || vec![
        s("click:File", "Open the menu").check(C::shows("Rename")).check(C::focused("@Rename"))
            .check(C::painted("@Delete", ColorToken::Danger)).check(C::unpainted("@Rename", ColorToken::Danger)).check(C::icons("@Rename", 1)),
        s("click:Delete", "Choose Delete").check(C::text("#Ids::Subject", "Chosen: Delete")).check(C::hides("Rename")),
    ] },
    Case { name: "From the keyboard", steps: || vec![
        s("click:File", "Open the menu").check(C::focused("@Rename")),
        s("key:Down", "Down to Duplicate").check(C::focused("@Duplicate")),
        s("key:Enter", "Choose it").check(C::text("#Ids::Subject", "Chosen: Duplicate")),
    ] },
    Case { name: "Not destructive", steps: || [
        vec![
            s("click:#Arg::Destructive", "Draw Delete as the others").check(C::checked("#Arg::Destructive", false)),
            s("click:File", "Open the menu").check(C::unpainted("@Delete", ColorToken::Danger)),
            s("key:Escape", "Close it").check(C::hides("Rename")),
        ],
        code_says(&["MenuItem::new(\"Delete\").icon(IconName::Trash))"]),
    ].concat() },
    Case { name: "Without icons", steps: || [
        vec![
            s("click:#Arg::Icon", "Take the icons off").check(C::checked("#Arg::Icon", false)),
            s("click:File", "Open the menu").check(C::icons("@Rename", 0)).check(C::icons("@Delete", 0)),
            s("key:Escape", "Close it").check(C::hides("Rename")),
        ],
        code_says(&["MenuItem::new(\"Rename\"))"]),
    ].concat() },
];

pub(super) const TOGGLE: Spec = Spec {
    group: Group::Actions, title: M::ToggleStory, name: "Toggle", key: "toggle pressed button", icon: IconName::Bold, about: M::ToggleAbout,
    parts: toggle, cases: TOGGLE_CASES,
};

fn toggle<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let on = cx.input(false);
    let outline = cx.input(false);
    let canvas = rx::column().gap_3().items_start()
        .child(live(move |cx| cx[outline], move |_, outline| {
            let t = Toggle::new(on).icon(IconName::Bold).label(M::Bold);
            if outline { t.outline().into() } else { t.into() }
        }))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| if cx[on] { M::On } else { M::Off })))
        .into();
    let code = cx.derive(move |cx| format!("Toggle::new(bold).icon(IconName::Bold).label(\"Bold\"){}", if cx[outline] { ".outline()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(outline, Arg::Bordered)] }
}

const TOGGLE_CASES: &[Case] = &[
    Case { name: "Press and release", steps: || vec![
        s("click:@Bold", "Press it").check(C::selected("Bold")).check(C::text("#Ids::Value", "on")),
        s("key:Space", "Space presses it again").check(C::text("#Ids::Value", "off")),
    ] },
];
