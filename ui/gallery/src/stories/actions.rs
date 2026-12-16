//! The actions stories.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::{IconName, Size};
use super::{Spec, Group, Parts, M, live, choice, text_arg, bool_arg, quoted, C, s, see, ScriptStep};

pub(super) const BUTTON: Spec = Spec {
    group: Group::Actions, title: M::Button, key: "button", icon: IconName::Square, about: M::ButtonAbout,
    parts: button, script: button_script,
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
        (M::ArgLabel, text_arg(label, M::ArgLabel)),
        (M::ArgVariant, choice(variant, &[M::Primary, M::Secondary, M::Ghost, M::Danger])),
        (M::ArgSize, choice(size, &[M::Small, M::Medium, M::Large])),
        (M::ArgIcon, bool_arg(icon, M::ArgIcon)),
        (M::ArgLoading, bool_arg(loading, M::ArgLoading)),
    ] }
}

fn button_script() -> Vec<ScriptStep> {
    alloc::vec![
        see("The button shows its label").check(C::shows("Save changes")),
        s("click:Danger", "Choose the danger variant").check(C::selected("Danger")),
        s("click:Large", "Make it large").check(C::selected("Large")),
        s("click:#Ids::Arg(0)", "Edit the label"),
        s("key:End", "Go to the label's end"),
        s("type: now", "Type more of it").check(C::shows("Save changes now")),
        s("click:Code", "Open the code").check(C::contains("#Ids::CodeBlock", ".danger()")).check(C::contains("#Ids::CodeBlock", "Size::Large")).check(C::contains("#Ids::CodeBlock", "Save changes now")),
        s("click:Controls", "Back to the controls").check(C::selected("Controls")),
    ]
}

pub(super) const TABS: Spec = Spec {
    group: Group::Actions, title: M::Tabs, key: "tabs", icon: IconName::Folder, about: M::TabsAbout,
    parts: tabs, script: tabs_script,
};

fn tabs<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let style = cx.input(0u8);
    let tab = cx.input(0u8);
    let canvas = live(move |cx| cx[style], move |_, style| {
        let t = TabBar::new(tab).tab(0u8, M::Overview).tab(1, M::Activity).tab(2, M::SettingsTab);
        match style { 1 => t.pill(), 2 => t.segmented(), _ => t }.into()
    });
    let code = cx.derive(move |cx| format!("TabBar::new(tab){}\n    .tab(0, \"Overview\")\n    .tab(1, \"Activity\")\n    .tab(2, \"Settings\")", ["", ".pill()", ".segmented()"][cx[style] as usize]));
    Parts { canvas, code, controls: alloc::vec![(M::ArgStyle, choice(style, &[M::Underline, M::Pill, M::Segmented]))] }
}

fn tabs_script() -> Vec<ScriptStep> {
    alloc::vec![
        see("The first tab is chosen").check(C::selected("Overview")),
        s("click:Activity", "Choose a tab").check(C::selected("Activity")),
        s("key:Right", "The arrow key moves to the next").check(C::selected("Settings")),
        s("click:Pill", "Show them as pills").check(C::selected("Pill")),
        s("click:Overview", "Choose the first again").check(C::selected("Overview")),
    ]
}
