//! The display stories.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::{AlertVariant, IconName, Size};
use crate::round;
use super::{Spec, Group, Parts, Ids, M, live, choice, text_arg, quoted, C, s, see, ScriptStep};

pub(super) const TAG: Spec = Spec {
    group: Group::Display, title: M::Tag, key: "tag", icon: IconName::Info, about: M::TagAbout,
    parts: tag, script: tag_script,
};

fn tag<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let label = cx.input(String::from("Beta"));
    let variant = cx.input(1u8);
    let args = move |cx: &rx::Ctx<'b>| (cx[label].clone(), cx[variant]);
    let canvas = live(args, |_, (label, variant)| {
        let t = Tag::new(Text::data(label));
        match variant { 0 => t.primary(), 1 => t.info(), 2 => t.success(), 3 => t.warning(), _ => t.danger() }.into()
    });
    let code = cx.derive(move |cx| { let (label, variant) = args(cx); format!("Tag::new({}){}", quoted(&label), [".primary()", ".info()", ".success()", ".warning()", ".danger()"][variant as usize]) });
    Parts { canvas, code, controls: alloc::vec![
        (M::ArgLabel, text_arg(label, M::ArgLabel)),
        (M::ArgVariant, choice(variant, &[M::Primary, M::Info, M::Success, M::Warning, M::Danger])),
    ] }
}

fn tag_script() -> Vec<ScriptStep> {
    alloc::vec![
        see("The tag shows its label").check(C::shows("Beta")),
        s("click:Success", "Make it a success").check(C::selected("Success")),
        s("click:Code", "Open the code").check(C::contains("#Ids::CodeBlock", ".success()")),
        s("click:Controls", "Back to the controls"),
    ]
}

pub(super) const PROGRESS: Spec = Spec {
    group: Group::Display, title: M::Progress, key: "progress", icon: IconName::Loader, about: M::ProgressAbout,
    parts: progress, script: progress_script,
};

fn progress<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let value = cx.input(64.0f32);
    let canvas = rx::div().w_full().max_w(px(360.0)).gap_2()
        .child(rx::row().justify_between().text_sm().child(rx::label(M::Progress)).child(rx::div().font_semibold().child(rx::text(move |cx| M::Percent(round(cx[value]) as u32)))))
        .child(Progress::new(move |cx| Some(cx[value])))
        .into();
    let code = cx.derive(move |cx| format!("Progress::new(move |cx| cx[done]) // {:.0}", cx[value]));
    Parts { canvas, code, controls: alloc::vec![(M::ArgValue, Slider::new(value).range(0.0, 100.0).id(Ids::Arg(0)).into())] }
}

fn progress_script() -> Vec<ScriptStep> {
    alloc::vec![
        see("Done as far as 64%").check(C::shows("64%")),
        s("click:#Ids::Arg(0)", "Take the value's slider"),
        s("key:End", "Finish it").check(C::shows("100%")),
        s("key:Home", "Start over").check(C::shows("0%")),
    ]
}

pub(super) const ALERT: Spec = Spec {
    group: Group::Display, title: M::Alert, key: "alert", icon: IconName::TriangleAlert, about: M::AlertAbout,
    parts: alert, script: alert_script,
};

fn alert<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let variant = cx.input(0u8);
    let title = cx.input(String::from("Heads up"));
    let args = move |cx: &rx::Ctx<'b>| (cx[variant], cx[title].clone());
    let canvas = rx::div().w_full().max_w(px(480.0)).child(live(args, |_, (variant, title)| {
        let v = [AlertVariant::Info, AlertVariant::Success, AlertVariant::Warning, AlertVariant::Error][variant as usize];
        Alert::new(v, M::AlertAbout).title(Text::data(title)).into()
    })).into();
    let code = cx.derive(move |cx| { let (variant, title) = args(cx); format!("Alert::new(AlertVariant::{}, message)\n    .title({})", ["Info", "Success", "Warning", "Error"][variant as usize], quoted(&title)) });
    Parts { canvas, code, controls: alloc::vec![
        (M::ArgVariant, choice(variant, &[M::Info, M::Success, M::Warning, M::Error])),
        (M::ArgTitle, text_arg(title, M::ArgTitle)),
    ] }
}

fn alert_script() -> Vec<ScriptStep> {
    alloc::vec![
        see("The alert shows its title").check(C::shows("Heads up")),
        s("click:Error", "Make it an error").check(C::selected("Error")),
        s("click:#Ids::Arg(0)", "Edit the title"),
        s("key:End", "Go to its end"),
        s("type:!", "Type more").check(C::shows("Heads up!")),
    ]
}

pub(super) const AVATAR: Spec = Spec {
    group: Group::Display, title: M::Avatar, key: "avatar", icon: IconName::User, about: M::AvatarAbout,
    parts: avatar, script: avatar_script,
};

fn avatar<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let name = cx.input(String::from("Ada Lovelace"));
    let size = cx.input(2u8);
    let args = move |cx: &rx::Ctx<'b>| (cx[name].clone(), cx[size]);
    let canvas = live(args, |_, (name, size)| rx::div().id(Ids::Subject).child(Avatar::new().name(Text::data(name)).with_size([Size::Small, Size::Medium, Size::Large][size as usize])).into());
    let code = cx.derive(move |cx| { let (name, size) = args(cx); format!("Avatar::new().name({}).with_size(Size::{})", quoted(&name), ["Small", "Medium", "Large"][size as usize]) });
    Parts { canvas, code, controls: alloc::vec![(M::ArgName, text_arg(name, M::ArgName)), (M::ArgSize, choice(size, &[M::Small, M::Medium, M::Large]))] }
}

fn avatar_script() -> Vec<ScriptStep> {
    alloc::vec![
        see("Initials from the name").check(C::text("#Ids::Subject", "AL")),
        s("click:#Ids::Arg(0)", "Edit the name"),
        s("key:End", "Go to its end"),
        s("key:shift-Home", "Select all of it"),
        s("type:Grace Hopper", "Type a new name").check(C::text("#Ids::Subject", "GH")),
    ]
}

pub(super) const KBD: Spec = Spec {
    group: Group::Display, title: M::Kbd, key: "keyboard key kbd", icon: IconName::Keyboard, about: M::KbdAbout,
    parts: kbd, script: kbd_script,
};

fn kbd<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let keys = cx.input(String::from("mod-shift-p"));
    let canvas = live(move |cx| cx[keys].clone(), |_, keys| {
        let symbols = craft_ui::keymap::Shortcut::parse(&keys).map(|s| s.symbols()).unwrap_or(keys.clone());
        rx::div().id(Ids::Subject).child(Kbd::new(Text::data(symbols))).into()
    });
    let code = cx.derive(move |cx| format!("Kbd::new(shortcut!({}).symbols())", quoted(&cx[keys])));
    Parts { canvas, code, controls: alloc::vec![(M::ArgKeys, text_arg(keys, M::ArgKeys))] }
}

fn kbd_script() -> Vec<ScriptStep> {
    alloc::vec![
        see("The keys of the shortcut").check(C::contains("#Ids::Subject", "P")),
        s("click:#Ids::Arg(0)", "Edit the keys"),
        s("key:End", "Go to their end"),
        s("key:Backspace", "Take off the last key"),
        s("type:k", "Type another").check(C::contains("#Ids::Subject", "K")),
    ]
}
