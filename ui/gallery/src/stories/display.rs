//! The display stories.

use alloc::format;
use alloc::string::String;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::{AlertVariant, IconName, Size};
use crate::round;
use super::{Spec, Case, Group, Parts, Ids, Arg, M, live, choice, text_arg, bool_arg, quoted, code_says, C, s, see};
use alloc::vec;

pub(super) const TAG: Spec = Spec {
    group: Group::Display, title: M::Tag, name: "Tag", key: "tag", icon: IconName::Info, about: M::TagAbout,
    parts: tag, cases: TAG_CASES,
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
        text_arg(label, Arg::Label),
        choice(variant, Arg::Variant, &[M::Primary, M::Info, M::Success, M::Warning, M::Danger]),
    ] }
}

const TAG_CASES: &[Case] = &[
    Case { name: "Variant", steps: || [
        vec![
            see("The tag shows its label").check(C::shows("Beta")),
            s("click:Success", "Make it a success").check(C::selected("Success")),
            s("click:Danger", "Then a danger").check(C::selected("Danger")),
        ],
        code_says(&[".danger()"]),
    ].concat() },
    Case { name: "Edit the label", steps: || [
        vec![
            s("click:#Arg::Label", "Put the caret in the label"),
            s("key:End", "Go to its end"),
            s("key:Backspace", "Delete a letter").check(C::shows("Bet")),
            s("type:a 2", "Type more").check(C::shows("Beta 2")),
        ],
        code_says(&["Tag::new(\"Beta 2\")"]),
    ].concat() },
];

pub(super) const PROGRESS: Spec = Spec {
    group: Group::Display, title: M::Progress, name: "Progress", key: "progress", icon: IconName::Loader, about: M::ProgressAbout,
    parts: progress, cases: PROGRESS_CASES,
};

fn progress<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let value = cx.input(64.0f32);
    let canvas = rx::div().w_full().max_w(px(360.0)).gap_2()
        .child(rx::row().justify_between().text_sm().child(rx::label(M::Progress)).child(rx::div().font_semibold().child(rx::text(move |cx| M::Percent(round(cx[value]) as u32)))))
        .child(Progress::new(move |cx| Some(cx[value])))
        .into();
    let code = cx.derive(move |cx| format!("Progress::new(move |cx| cx[done]) // {:.0}", cx[value]));
    Parts { canvas, code, controls: alloc::vec![(Arg::Value, Slider::new(value).range(0.0, 100.0).id(Arg::Value).into())] }
}

const PROGRESS_CASES: &[Case] = &[
    Case { name: "Value", steps: || [
        vec![
            see("Done as far as 64%").check(C::shows("64%")),
            s("click:#Arg::Value", "Take the value's slider"),
            s("key:End", "Finish it").check(C::shows("100%")),
            s("key:Home", "Start over").check(C::shows("0%")),
        ],
        code_says(&["cx[done]) // 0"]),
    ].concat() },
];

pub(super) const ALERT: Spec = Spec {
    group: Group::Display, title: M::Alert, name: "Alert", key: "alert", icon: IconName::TriangleAlert, about: M::AlertAbout,
    parts: alert, cases: ALERT_CASES,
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
        choice(variant, Arg::Variant, &[M::Info, M::Success, M::Warning, M::Error]),
        text_arg(title, Arg::Title),
    ] }
}

const ALERT_CASES: &[Case] = &[
    Case { name: "Variant", steps: || vec![
        see("The alert shows its title").check(C::shows("Heads up")),
        s("click:Error", "Make it an error").check(C::selected("Error")),
        s("click:Success", "Then a success").check(C::selected("Success")),
    ] },
    Case { name: "Edit the title", steps: || vec![
        s("click:#Arg::Title", "Put the caret in the title"),
        s("key:End", "Go to its end"),
        s("type:!", "Type more").check(C::shows("Heads up!")),
        s("key:Backspace", "Delete it again").check(C::shows("Heads up")),
    ] },
];

pub(super) const AVATAR: Spec = Spec {
    group: Group::Display, title: M::Avatar, name: "Avatar", key: "avatar", icon: IconName::User, about: M::AvatarAbout,
    parts: avatar, cases: AVATAR_CASES,
};

fn avatar<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let name = cx.input(String::from("Ada Lovelace"));
    let size = cx.input(2u8);
    let args = move |cx: &rx::Ctx<'b>| (cx[name].clone(), cx[size]);
    let canvas = live(args, |_, (name, size)| rx::div().id(Ids::Subject).child(Avatar::new().name(Text::data(name)).with_size([Size::Small, Size::Medium, Size::Large][size as usize])).into());
    let code = cx.derive(move |cx| { let (name, size) = args(cx); format!("Avatar::new().name({}).with_size(Size::{})", quoted(&name), ["Small", "Medium", "Large"][size as usize]) });
    Parts { canvas, code, controls: alloc::vec![text_arg(name, Arg::Name), choice(size, Arg::Size, &[M::Small, M::Medium, M::Large])] }
}

const AVATAR_CASES: &[Case] = &[
    Case { name: "Initials", steps: || vec![
        see("Initials from the name").check(C::text("#Ids::Subject", "AL")),
        s("click:#Arg::Name", "Put the caret in the name"),
        s("key:End", "Go to its end"),
        s("key:shift-Home", "Select all of it"),
        s("type:Grace Hopper", "Type a new name").check(C::text("#Ids::Subject", "GH")),
        s("key:Backspace", "Delete a letter: the initials stay").check(C::text("#Ids::Subject", "GH")),
    ] },
    Case { name: "Size", steps: || vec![
        s("click:Large", "Make it large").check(C::selected("Large")),
        s("click:Small", "Then small").check(C::selected("Small")),
    ] },
];

pub(super) const KBD: Spec = Spec {
    group: Group::Display, title: M::Kbd, name: "Keyboard key", key: "keyboard key kbd", icon: IconName::Keyboard, about: M::KbdAbout,
    parts: kbd, cases: KBD_CASES,
};

fn kbd<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let keys = cx.input(String::from("mod-shift-p"));
    let canvas = live(move |cx| cx[keys].clone(), |_, keys| {
        let symbols = craft_ui::keymap::Shortcut::parse(&keys).map(|s| s.symbols()).unwrap_or(keys.clone());
        rx::div().id(Ids::Subject).child(Kbd::new(Text::data(symbols))).into()
    });
    let code = cx.derive(move |cx| format!("Kbd::new(shortcut!({}).symbols())", quoted(&cx[keys])));
    Parts { canvas, code, controls: alloc::vec![text_arg(keys, Arg::Keys)] }
}

const KBD_CASES: &[Case] = &[
    Case { name: "Edit the keys", steps: || vec![
        see("The keys of the shortcut").check(C::contains("#Ids::Subject", "P")),
        s("click:#Arg::Keys", "Put the caret in the keys"),
        s("key:End", "Go to their end"),
        s("key:Backspace", "Take off the last key"),
        s("type:k", "Type another").check(C::contains("#Ids::Subject", "K")),
    ] },
];

pub(super) const TYPOGRAPHY: Spec = Spec {
    group: Group::Display, title: M::Typography, name: "Typography", key: "typography heading text paragraph quote", icon: IconName::Bold, about: M::TypographyAbout,
    parts: typography, cases: TYPOGRAPHY_CASES,
};

/// The kinds, by the order of the kind control: each one's constructor.
const KINDS: [&str; 8] = ["h1", "h2", "h3", "h4", "paragraph", "lead", "small", "blockquote"];

fn typography<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::components::{TextKind, TextTone};
    let text = cx.input(String::from("The quick brown fox jumps over the lazy dog"));
    let kind = cx.input(1u8);
    let tone = cx.input(0u8);
    let truncate = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| (cx[text].clone(), cx[kind], cx[tone], cx[truncate]);
    let canvas = rx::div().w_full().max_w(px(480.0)).id(Ids::Subject).child(live(args, |_, (text, kind, tone, truncate)| {
        let kinds = [TextKind::H1, TextKind::H2, TextKind::H3, TextKind::H4, TextKind::Paragraph, TextKind::Lead, TextKind::Small, TextKind::Blockquote];
        let mut t = Typography::new(kinds[kind as usize], Text::data(text));
        if tone > 0 { t = t.tone([TextTone::Default, TextTone::Muted, TextTone::Danger, TextTone::Accent][tone as usize]); }
        if truncate { t = t.truncate(); }
        t.into()
    })).into();
    let code = cx.derive(move |cx| {
        let (text, kind, tone, truncate) = args(cx);
        format!("Typography::{}({}){}{}", KINDS[kind as usize], quoted(&text), ["", ".muted()", ".danger()", ".accent()"][tone as usize], if truncate { ".truncate()" } else { "" })
    });
    Parts { canvas, code, controls: alloc::vec![
        choice(kind, Arg::Kind, &[M::H1, M::H2, M::H3, M::H4, M::Paragraph, M::Lead, M::Small, M::Quote]),
        choice(tone, Arg::Tone, &[M::Plain, M::Muted, M::Danger, M::Accent]),
        text_arg(text, Arg::Text),
        bool_arg(truncate, Arg::Truncate),
    ] }
}

const TYPOGRAPHY_CASES: &[Case] = &[
    Case { name: "Kind and tone", steps: || [
        vec![
            see("A section's heading").check(C::shows("The quick brown fox jumps over the lazy dog")),
            s("click:H1", "Make it the page's title").check(C::selected("H1")),
            s("click:Danger", "In the danger tone").check(C::selected("Danger")),
            s("click:Quote", "Set it as a quote").check(C::selected("Quote")),
        ],
        code_says(&["Typography::blockquote(", ".danger()"]),
    ].concat() },
    Case { name: "Edit the text", steps: || vec![
        s("click:#Arg::Text", "Put the caret in the text"),
        s("key:End", "Go to its end"),
        s("type:!", "Type more").check(C::shows("The quick brown fox jumps over the lazy dog!")),
        s("key:Backspace", "Delete it again").check(C::shows("The quick brown fox jumps over the lazy dog")),
    ] },
];
