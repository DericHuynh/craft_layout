//! The display stories.

use crate::icons::GalleryIcon;
use craft_ui::rx::IntoView;
use alloc::format;
use alloc::string::String;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::{AlertVariant, IconName, Size};
use crate::round;
use super::{Spec, Group, Parts, ArgControl, Ids, Arg, M, choice, text_arg, bool_arg, quoted};


pub(super) const TAG: Spec = Spec {
    group: Group::Display, title: M::Tag, name: "Tag", key: "tag", icon: GalleryIcon::Tag, about: M::TagAbout,
    parts: tag,
};

fn tag<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (label, label_text) = cx.translated_draft(M::Beta);
    let variant = cx.input(1u8);
    let args = move |cx: &rx::Ctx<'b>| (cx[label_text].words(), cx[variant]);
    let canvas = dynamic(args, move |cx, (_, variant)| {
        let t = Tag::new(cx.untracked(label_text).clone());
        match variant { 0 => t.primary(), 1 => t.info(), 2 => t.success(), 3 => t.warning(), _ => t.danger() }.into()
    });
    let code = cx.derive(move |cx| { let (label, variant) = args(cx); format!("Tag::new({}){}", quoted(&label), [".primary()", ".info()", ".success()", ".warning()", ".danger()"][variant as usize]) });
    Parts { canvas, code, controls: alloc::vec![
        text_arg(label, Arg::Label),
        choice(variant, Arg::Variant, &[M::Primary, M::Info, M::Success, M::Warning, M::Danger]),
    ] }
}

pub(super) const TAG_GROUP: Spec = Spec {
    group: Group::Display, title: M::TagGroupStory, name: "Tag group", key: "tag group chips remove", icon: GalleryIcon::TagGroup, about: M::TagGroupAbout,
    parts: tag_group,
};

/// The tag group's samples: animals, fruits (the first two disabled),
/// links among plain tags, none.
fn tag_sample(at: u8) -> alloc::vec::Vec<&'static str> {
    match at {
        0 => alloc::vec!["Cat", "Dog", "Kangaroo"],
        1 => alloc::vec!["Grape", "Plum", "Watermelon"],
        2 => alloc::vec!["Docs", "Blog", "Notes"],
        _ => alloc::vec![],
    }
}

fn tag_group<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::rx::collection::Mode;
    let sample = cx.input(0u8);
    let items = cx.input(tag_sample(0));
    let selected = cx.input(alloc::vec::Vec::<&'static str>::new());
    let removed = cx.input(alloc::vec::Vec::<&'static str>::new());
    let acted = cx.input((0usize, ""));
    let (mode, replace, removable, disabled) = (cx.input(0u8), cx.input(false), cx.input(true), cx.input(false));
    let (actions, on_release, rtl, error) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false));
    let tooltips = cx.input(false);
    cx.effect(move |cx| cx[sample], move |cx, at| {
        let v = tag_sample(at);
        if cx[items] != v { cx[items] = v; cx[selected] = alloc::vec![]; cx[removed] = alloc::vec![]; }
    });
    let animals = move |cx: &rx::Ctx<'b>| cx[sample] == 0;
    let any = move |cx: &rx::Ctx<'b>| cx[sample] != 3;
    let selects = move |cx: &rx::Ctx<'b>| any(cx) && cx[mode] > 0;
    let args = move |cx: &rx::Ctx<'b>| (cx[mode], cx[replace], cx[removable], cx[disabled], cx[actions], cx[on_release], cx[rtl], cx[error], cx[tooltips]);
    let canvas = rx::div().w_full().max_w(px(420.0)).gap_3()
        .child(Button::new(M::ResetTags).outline().on_click(move |cx| {
            cx[items] = tag_sample(cx[sample]);
            cx[selected] = alloc::vec![];
            cx[removed] = alloc::vec![];
            cx[acted] = (0, "");
        }))
        .child(dynamic(args, move |_, (mode, replace, removable, disabled, actions, on_release, rtl, error, tooltips)| {
            let mut g = TagGroup::new(move |cx| cx[items].clone()).label(M::TagsLabel).description(M::TagsHint).id(Ids::Subject)
                .details(|k| match *k { "Kangaroo" => Some(Text::from(M::KangarooDetail)), "Notes" => Some(Text::from(M::NotesDetail)), _ => None })
                .tag_labels(|k| (*k == "Notes").then(|| Text::from(M::NotesLabel)))
                .descriptions(|k| (*k == "Cat").then(|| Text::from(M::CatHint)))
                .links(|k| match *k { "Docs" => Some(String::from("https://example.com/docs")), "Blog" => Some(String::from("https://example.com/blog")), _ => None })
                .disabled_tags(move |_, k| (disabled && *k == "Dog") || *k == "Grape" || *k == "Plum");
            if mode > 0 { g = g.selection([Mode::Single, Mode::Multiple][mode as usize - 1], selected); }
            if replace { g = g.replace_selection(); }
            if on_release { g = g.select_on_release(); }
            if tooltips {
                g = g.tooltips(|key| match *key {
                    "Cat" => Some(M::CatTooltip.into()),
                    "Dog" => Some(M::DogTooltip.into()),
                    _ => None,
                });
            }
            if error { g = g.error(M::TagsError); }
            if removable { g = g.on_remove(move |cx, keys| { cx[items].retain(|k| !keys.contains(k)); cx[removed].extend(keys); }); }
            if actions { g = g.on_action(move |cx, k| { let n = cx[acted].0 + 1; cx[acted] = (n, *k); }); }
            super::directed(rtl, g.into())
        }))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| M::TagsSelected(cx[selected].join(", ")))))
        .child(rx::div().id(Ids::Count).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::TagsRemoved(cx[removed].join(", ")))))
        .child(rx::div().id(Ids::Control).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::TagActions(cx[acted].0, String::from(cx[acted].1)))))
        .into();
    let code = cx.derive(move |cx| {
        let mut s = format!("let tags = cx.input(vec!{:?});\nTagGroup::new(move |cx| cx[tags].clone())\n    .label(\"Tags\")\n    .description(\"Press a tag to choose it.\")", tag_sample(cx[sample]));
        s += match cx[sample] {
            0 => "\n    .descriptions(|k| (*k == \"Cat\").then(|| \"Sleeps all day\".into()))\n    .details(|k| (*k == \"Kangaroo\").then(|| \"Rare\".into()))",
            1 => "\n    .disabled_tags(|_, k| *k == \"Grape\" || *k == \"Plum\")",
            2 => "\n    .links(|k| address(k))\n    .tag_labels(|k| (*k == \"Notes\").then(|| \"Upload status\".into()))\n    .details(|k| (*k == \"Notes\").then(|| \"Over 25 MB\".into()))",
            _ => "",
        };
        s += ["", "\n    .selection(Mode::Single, selected)", "\n    .selection(Mode::Multiple, selected)"][cx[mode] as usize];
        if selects(cx) && cx[replace] { s += "\n    .replace_selection()"; }
        if selects(cx) && cx[on_release] { s += "\n    .select_on_release()"; }
        if animals(cx) && cx[disabled] { s += "\n    .disabled_tags(|_, k| *k == \"Dog\")"; }
        if animals(cx) && cx[tooltips] { s += "\n    .tooltips(|k| match *k {\n        \"Cat\" => Some(\"Feed in the morning\".into()),\n        \"Dog\" => Some(\"Vet appointment on Friday\".into()),\n        _ => None,\n    })"; }
        if cx[error] { s += "\n    .error(\"Keep two at most.\")"; }
        if cx[removable] { s += "\n    .on_remove(|cx, keys| cx[tags].retain(|k| !keys.contains(k)))"; }
        if cx[actions] { s += "\n    .on_action(|cx, k| cx[acted] = *k)"; }
        super::directed_code(cx[rtl], s)
    });
    Parts { canvas, code, controls: alloc::vec![
        choice(sample, Arg::Sample, &[M::SampleAnimals, M::SampleFruits, M::SampleLinks, M::SampleNothing]),
        choice(mode, Arg::SelectionMode, &[M::ModeNone, M::ModeSingle, M::ModeMultiple]).when(any),
        bool_arg(replace, Arg::Replace).when(selects), bool_arg(on_release, Arg::OnRelease).when(selects), bool_arg(removable, Arg::Removable).when(any),
        bool_arg(disabled, Arg::Disabled).when(animals), bool_arg(actions, Arg::Actions).when(any), bool_arg(error, Arg::Error), bool_arg(rtl, Arg::Rtl), bool_arg(tooltips, Arg::TagTooltips).when(animals),
    ] }
}

pub(super) const PROGRESS: Spec = Spec {
    group: Group::Display, title: M::Progress, name: "Progress", key: "progress", icon: GalleryIcon::Progress, about: M::ProgressAbout,
    parts: progress,
};

/// The progress variants, by the order of the variant control.
const PROGRESS_VARIANTS: [(ProgressVariant, &str); 4] = [(ProgressVariant::Default, "Default"), (ProgressVariant::Success, "Success"), (ProgressVariant::Warning, "Warning"), (ProgressVariant::Danger, "Danger")];

fn progress<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let value = cx.input(64.0f32);
    let variant = cx.input(0u8);
    let range = cx.input(0u8);
    let custom = cx.input(false);
    let meter = cx.input(false);
    let canvas = rx::div().w_full().max_w(px(360.0)).gap_2()
        .child(rx::row().justify_between().text_sm().child(rx::text(move |cx| if cx[meter] { M::Meter } else { M::Progress })).child(rx::div().font_semibold().child(rx::text(move |cx| M::Percent(if cx[range] >= 2 { 0 } else { round(cx[value]) as u32 })))))
        .child(dynamic(move |cx| (cx[variant], cx[range], cx[custom], cx[meter]), move |cx, (variant, range, custom, meter)| {
            let (min, max) = [(0.0, 100.0), (20.0, 60.0), (0.0, 0.0), (20.0, 20.0)][range as usize];
            let current = cx.derive(move |cx| min + (max - min) * cx[value] / 100.0);
            let tone = PROGRESS_VARIANTS[variant as usize].0;
            if meter {
                let m = Meter::new(move |cx| cx[current]).range(min, max).label(M::Meter).variant(tone).id(Ids::Subject);
                if custom { m.value_text(move |cx| M::OutOf(round(cx[current]) as u32, max as u32)).into() } else { m.into() }
            } else {
                let p = Progress::new(move |cx| cx[current]).range(min, max).label(M::Progress).variant(tone).id(Ids::Subject);
                if custom { p.value_text(move |cx| M::OutOf(round(cx[current]) as u32, max as u32)).into() } else { p.into() }
            }
        }))
        .into();
    let code = cx.derive(move |cx| {
        let (min, max) = [(0.0, 100.0), (20.0, 60.0), (0.0, 0.0), (20.0, 20.0)][cx[range] as usize];
        let variant = match cx[variant] { 0 => String::new(), v => format!("\n    .variant(ProgressVariant::{})", PROGRESS_VARIANTS[v as usize].1) };
        let range = match cx[range] { 1 => ".range(20.0, 60.0)", 2 => ".range(0.0, 0.0)", 3 => ".range(20.0, 20.0)", _ => "" };
        let custom = if cx[custom] { format!("\n    .value_text(move |cx| Msg::OutOf(cx[done] as u32, {max:.0}))") } else { String::new() };
        let kind = if cx[meter] { "Meter" } else { "Progress" };
        format!("let done = cx.input({:?});\n{kind}::new(move |cx| cx[done]).label(\"{kind}\"){range}{variant}{custom}", min + (max - min) * cx[value] / 100.0)
    });
    Parts { canvas, code, controls: alloc::vec![
        // An empty range has one value.
        ArgControl::new(Arg::Value, Slider::new(value).range(0.0, 100.0).label(Arg::Value.label()).id(Arg::Value)).when(move |cx| cx[range] < 2),
        choice(variant, Arg::Variant, &[M::DefaultTone, M::Success, M::Warning, M::Danger]),
        choice(range, Arg::Range, &[M::RangeDefault, M::RangeCustom, M::RangeZero, M::RangeEqual]),
        bool_arg(custom, Arg::Description),
        bool_arg(meter, Arg::Meter),
    ] }
}

pub(super) const SPINNER: Spec = Spec {
    group: Group::Display, title: M::Spinner, name: "Spinner", key: "spinner loading busy", icon: GalleryIcon::Spinner, about: M::SpinnerAbout,
    parts: spinner,
};

/// The spinner variants, by the order of the variant control.
const SPINNER_VARIANTS: [(SpinnerVariant, &str); 5] = [(SpinnerVariant::Arc, "Arc"), (SpinnerVariant::Dots, "Dots"), (SpinnerVariant::Braille, "Braille"), (SpinnerVariant::BrailleCounter, "BrailleCounter"), (SpinnerVariant::Ellipsis, "Ellipsis")];

fn spinner<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let variant = cx.input(0u8);
    let paused = cx.input(false);
    let canvas = dynamic(move |cx| cx[variant], move |_, variant| {
        rx::div().id(Ids::Subject).child(Spinner::new().variant(SPINNER_VARIANTS[variant as usize].0).paused(move |cx| cx[paused])).into()
    });
    let code = cx.derive(move |cx| format!("Spinner::new().variant(SpinnerVariant::{}){}", SPINNER_VARIANTS[cx[variant] as usize].1, if cx[paused] { "\n    .paused(|_| true)" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![
        choice(variant, Arg::Variant, &[M::Arc, M::Dots, M::Braille, M::BrailleCounter, M::EllipsisFrames]),
        bool_arg(paused, Arg::Paused),
    ] }
}

pub(super) const ALERT: Spec = Spec {
    group: Group::Display, title: M::Alert, name: "Alert", key: "alert", icon: GalleryIcon::Alert, about: M::AlertAbout,
    parts: alert,
};

fn alert<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    const VARIANTS: [(AlertVariant, &str); 5] = [(AlertVariant::Info, "Info"), (AlertVariant::Success, "Success"), (AlertVariant::Warning, "Warning"), (AlertVariant::Error, "Error"), (AlertVariant::Neutral, "Neutral")];
    let variant = cx.input(0u8);
    let (title, title_text) = cx.translated_draft(M::HeadsUp);
    let icon = cx.input(true);
    let dismissible = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| (cx[variant], cx[title_text].words(), cx[icon], cx[dismissible]);
    let canvas = rx::div().w_full().max_w(px(480.0)).child(dynamic(args, move |cx, (variant, _, icon, dismissible)| {
        let mut alert = Alert::new(VARIANTS[variant as usize].0, M::AlertAbout).title(cx.untracked(title_text).clone());
        if !icon { alert = alert.no_icon(); }
        if dismissible { alert = alert.dismissible(); }
        alert.into()
    })).into();
    let code = cx.derive(move |cx| {
        let (variant, title, icon, dismissible) = args(cx);
        format!("Alert::new(AlertVariant::{}, message)\n    .title({}){}{}", VARIANTS[variant as usize].1, quoted(&title), if icon { "" } else { "\n    .no_icon()" }, if dismissible { "\n    .dismissible()" } else { "" })
    });
    Parts { canvas, code, controls: alloc::vec![
        choice(variant, Arg::Variant, &[M::Info, M::Success, M::Warning, M::Error, M::Neutral]),
        text_arg(title, Arg::Title),
        bool_arg(icon, Arg::Icon),
        bool_arg(dismissible, Arg::Dismissible),
    ] }
}

pub(super) const AVATAR: Spec = Spec {
    group: Group::Display, title: M::Avatar, name: "Avatar", key: "avatar", icon: GalleryIcon::Avatar, about: M::AvatarAbout,
    parts: avatar,
};

fn avatar<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let name = cx.input(String::from("Ada Lovelace"));
    let size = cx.input(2u8);
    let args = move |cx: &rx::Ctx<'b>| (cx[name].clone(), cx[size]);
    let canvas = dynamic_element(args, |_, (name, size)| rx::div().id(Ids::Subject).child(Avatar::new().name(Text::data(name)).with_size([Size::Small, Size::Medium, Size::Large][size as usize])));
    let code = cx.derive(move |cx| { let (name, size) = args(cx); format!("Avatar::new().name({}).with_size(Size::{})", quoted(&name), ["Small", "Medium", "Large"][size as usize]) });
    Parts { canvas, code, controls: alloc::vec![text_arg(name, Arg::Name), choice(size, Arg::Size, &[M::Small, M::Medium, M::Large])] }
}

pub(super) const KBD: Spec = Spec {
    group: Group::Display, title: M::Kbd, name: "Keyboard key", key: "keyboard key kbd", icon: GalleryIcon::Kbd, about: M::KbdAbout,
    parts: kbd,
};

fn kbd<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let keys = cx.input(String::from("mod-shift-p"));
    let combo = cx.input(false);
    let canvas = dynamic(move |cx| (cx[keys].clone(), cx[combo]), |_, (keys, combo)| {
        let shortcut = craft_ui::keymap::Shortcut::parse(&keys).ok();
        let kbd = match (shortcut, combo) {
            (Some(s), true) => Kbd::combo(s.caps().into_iter().map(Text::data)),
            (s, _) => Kbd::new(Text::data(s.map(|s| s.symbols()).unwrap_or(keys))),
        };
        rx::div().id(Ids::Subject).child(kbd).into()
    });
    let code = cx.derive(move |cx| {
        let written = quoted(&cx[keys]);
        match (craft_ui::keymap::Shortcut::parse(&cx[keys]), cx[combo]) {
            (Ok(_), true) => format!("Kbd::combo(shortcut!({written}).caps().into_iter().map(Text::data))"),
            (Ok(_), false) => format!("Kbd::new(Text::data(shortcut!({written}).symbols()))"),
            _ => format!("Kbd::new(Text::data({written}))"),
        }
    });
    Parts { canvas, code, controls: alloc::vec![text_arg(keys, Arg::Keys), bool_arg(combo, Arg::Combo)] }
}

pub(super) const TYPOGRAPHY: Spec = Spec {
    group: Group::Display, title: M::Typography, name: "Typography", key: "typography heading text paragraph quote", icon: GalleryIcon::Typography, about: M::TypographyAbout,
    parts: typography,
};

/// The kinds, by the order of the kind control: each one's constructor.
const KINDS: [&str; 9] = ["h1", "h2", "h3", "h4", "paragraph", "lead", "small", "blockquote", "code"];

fn typography<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::components::{TextKind, TextTone};
    let (text, display_text) = cx.translated_draft(M::Pangram);
    let kind = cx.input(1u8);
    let tone = cx.input(0u8);
    let truncate = cx.input(false);
    let bold = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| (cx[display_text].words(), cx[kind], cx[tone], cx[truncate], cx[bold]);
    let canvas = rx::div().w_full().max_w(px(480.0)).id(Ids::Subject).child(dynamic(args, move |cx, (_, kind, tone, truncate, bold)| {
        let kinds = [TextKind::H1, TextKind::H2, TextKind::H3, TextKind::H4, TextKind::Paragraph, TextKind::Lead, TextKind::Small, TextKind::Blockquote, TextKind::Code];
        let mut t = Typography::new(kinds[kind as usize], cx.untracked(display_text).clone());
        if tone > 0 { t = t.tone([TextTone::Default, TextTone::Muted, TextTone::Danger, TextTone::Accent][tone as usize]); }
        if truncate { t = t.truncate(); }
        if bold { t = t.bold(); }
        t.into()
    })).into();
    let code = cx.derive(move |cx| {
        let (text, kind, tone, truncate, bold) = args(cx);
        format!("Typography::{}({}){}{}{}", KINDS[kind as usize], quoted(&text), ["", ".muted()", ".danger()", ".accent()"][tone as usize], if truncate { ".truncate()" } else { "" }, if bold { ".bold()" } else { "" })
    });
    Parts { canvas, code, controls: alloc::vec![
        choice(kind, Arg::Kind, &[M::H1, M::H2, M::H3, M::H4, M::Paragraph, M::Lead, M::Small, M::Quote, M::CodeKind]),
        choice(tone, Arg::Tone, &[M::Plain, M::Muted, M::Danger, M::Accent]),
        text_arg(text, Arg::Text),
        bool_arg(truncate, Arg::Truncate),
        bool_arg(bold, Arg::Bold),
    ] }
}

pub(super) const TOAST: Spec = Spec {
    group: Group::Display, title: M::ToastStory, name: "Toast", key: "toast notification snackbar", icon: GalleryIcon::Toast, about: M::ToastAbout,
    parts: toast,
};

pub(super) const LIVE_ANNOUNCER: Spec = Spec {
    group: Group::Display, title: M::LiveAnnouncerStory, name: "LiveAnnouncer", key: "live announcer polite assertive", icon: GalleryIcon::LiveAnnouncer,
    about: M::LiveAnnouncerAbout, parts: live_announcer,
};

#[messages]
pub enum Announcement {
    #[text("Announce both messages")] Send,
    #[text("Clear polite announcements")] ClearPolite,
    #[text("Clear assertive announcements")] ClearAssertive,
    #[text("Polite announcements")] Polite,
    #[text("Assertive announcements")] Assertive,
    #[text("Draft saved")] Saved,
    #[text("Connection lost")] Lost,
}

fn live_announcer<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let announcements = LiveAnnouncer::new(cx);
    let canvas = rx::column().gap_2().items_start()
        .child(Button::new(Announcement::Send).on_click(move |cx| {
            announcements.announce(cx, LivePriority::Assertive, Announcement::Lost);
            announcements.announce(cx, LivePriority::Polite, Announcement::Saved);
        }))
        .child(Button::new(Announcement::ClearPolite).outline().on_click(move |cx| announcements.clear(cx, LivePriority::Polite)))
        .child(Button::new(Announcement::ClearAssertive).outline().on_click(move |cx| announcements.clear(cx, LivePriority::Assertive)))
        .child(announcements.visible_region(LivePriority::Polite, Announcement::Polite))
        .child(announcements.visible_region(LivePriority::Assertive, Announcement::Assertive))
        .into();
    let code = cx.derive(|_| String::from(concat!(
        "let announcements = LiveAnnouncer::new(cx);\n",
        "rx::column()\n",
        "    .child(Button::new(\"Announce both messages\").on_click(move |cx| {\n",
        "        announcements.announce(cx, LivePriority::Assertive, \"Connection lost\");\n",
        "        announcements.announce(cx, LivePriority::Polite, \"Draft saved\");\n",
        "    }))\n",
        "    .child(Button::new(\"Clear polite announcements\").outline().on_click(move |cx|\n",
        "        announcements.clear(cx, LivePriority::Polite)))\n",
        "    .child(Button::new(\"Clear assertive announcements\").outline().on_click(move |cx|\n",
        "        announcements.clear(cx, LivePriority::Assertive)))\n",
        "    .child(announcements.visible_region(LivePriority::Polite, \"Polite announcements\"))\n",
        "    .child(announcements.visible_region(LivePriority::Assertive, \"Assertive announcements\"))",
    )));
    Parts { canvas, code, controls: alloc::vec![] }
}

/// What the toast's button asks for: the canvas undoes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Trash { Undo }
impl Action for Trash {}

/// The corners, by the order of the position control.
const CORNERS: [(ToastPosition, &str); 4] = [(ToastPosition::BottomRight, "BottomRight"), (ToastPosition::BottomLeft, "BottomLeft"), (ToastPosition::TopRight, "TopRight"), (ToastPosition::TopLeft, "TopLeft")];

fn toast<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::components::Notification;
    let corner = cx.input(0u8);
    let action = cx.input(true);
    let icon = cx.input(true);
    let undone = cx.input(0u32);
    let multiple = cx.input(true);
    let newest_first = cx.input(false);
    let (custom, titled) = (cx.input(false), cx.input(false));
    let canvas = rx::column().gap_3().items_start()
        // The toast's Undo runs from its toaster, here, up.
        .on(Trash::Undo, move |cx, _| cx[undone] += 1)
        // A toaster per corner: the button and its toasts, built again
        // as the corner changes.
        .child(dynamic(move |cx| (cx[corner], cx[multiple], cx[custom], cx[newest_first]), move |cx, (corner, multiple, custom, newest_first)| {
            let limit = if multiple { 5 } else { 1 };
            let label = if custom { M::Activity } else { M::Notifications };
            let toasts = if newest_first { Toasts::with_newest_first(cx, limit, label) } else { Toasts::with_limit(cx, limit, label) };
            let mut controls = rx::column().gap_3().items_start()
                .child(Button::new(M::ShowToast).on_click(move |cx| {
                    let mut n = Notification::success(M::MovedToTrash);
                    if cx[titled] { n = n.title(M::Notifications); }
                    if cx[action] { n = n.action(M::UndoIt, Trash::Undo); }
                    if !cx[icon] { n = n.no_icon(); }
                    toasts.push(cx, n);
                }));
            if newest_first {
                let archived = cx.input(None::<u64>);
                controls = controls
                    .child(Button::new(M::ToastShowArchived).outline().on_click(move |cx| {
                        cx[archived] = Some(toasts.push(cx, Notification::info(M::ToastArchived)));
                    }))
                    .child(Button::new(M::ToastDismissArchived).outline().on_click(move |cx| {
                        if let Some(key) = cx[archived] { toasts.dismiss(cx, key); }
                    }))
                    .child(Button::new(M::ToastShowPersistent).outline().on_click(move |cx| {
                        toasts.push(cx, Notification::info(M::ToastPersistent).autohide(None));
                    }));
            }
            controls.child(toaster_at(toasts, CORNERS[corner as usize].0)).into()
        }))
        .child(rx::div().id(Ids::Subject).text_sm().child(rx::text(move |cx| M::Undone(cx[undone]))))
        .into();
    let code = cx.derive(move |cx| format!(
        "let toasts = Toasts::{}(cx, {}, {:?});\ntoasts.push(cx, Notification::success(\"Moved to trash\"){}{}{});{}\ntoaster_at(toasts, ToastPosition::{})",
        if cx[newest_first] { "with_newest_first" } else { "with_limit" },
        if cx[multiple] { 5 } else { 1 },
        if cx[custom] { "Activity" } else { "Notifications" },
        if cx[titled] { "\n    .title(\"Notifications\")" } else { "" },
        if cx[action] { "\n    .action(\"Undo\", Trash::Undo)" } else { "" },
        if cx[icon] { "" } else { "\n    .no_icon()" },
        if cx[newest_first] { "\nlet archived = toasts.push(cx, Notification::info(\"Archived\"));\ntoasts.dismiss(cx, archived);\ntoasts.push(cx, Notification::info(\"Persistent notice\").autohide(None));" } else { "" },
        CORNERS[cx[corner] as usize].1,
    ));
    Parts { canvas, code, controls: alloc::vec![
        choice(corner, Arg::Position, &[M::BottomRight, M::BottomLeft, M::TopRight, M::TopLeft]),
        bool_arg(action, Arg::Action),
        bool_arg(icon, Arg::Icon),
        bool_arg(multiple, Arg::Multiple), bool_arg(custom, Arg::Label), bool_arg(titled, Arg::Title),
        bool_arg(newest_first, Arg::NewestFirst),
    ] }
}

/// The first toast shown since the corner was last picked.

pub(super) const TABLE: Spec = Spec {
    group: Group::Display, title: M::TableStory, name: "Table", key: "table data grid rows columns checkbox", icon: GalleryIcon::Table, about: M::TableAbout,
    parts: table,
};

#[derive(Clone, PartialEq, Debug)]
struct Plan { id: u32, name: &'static str, price: u32, best_for: TableSample }

const PLANS: [Plan; 4] = [
    Plan { id: 1, name: "Hobby", price: 0, best_for: TableSample::HobbyUse },
    Plan { id: 2, name: "Pro", price: 20, best_for: TableSample::ProUse },
    Plan { id: 3, name: "Team", price: 50, best_for: TableSample::TeamUse },
    Plan { id: 4, name: "Enterprise", price: 200, best_for: TableSample::EnterpriseUse },
];

fn table<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::rx::collection::FocusMode;
    let checkboxes = cx.input(true);
    let empty = cx.input(false);
    // The "Best for" column wraps its words onto more lines, else cuts
    // them short with an ellipsis.
    let wrap = cx.input(false);
    let (cells, rtl, disabled) = (cx.input(false), cx.input(false), cx.input(false));
    let checked = cx.input(alloc::vec::Vec::<u32>::new());
    let focused = cx.input(None::<u32>);
    let sort = cx.input(None::<(usize, SortOrder)>);
    let plans = cx.keyed::<u32, Plan>();
    for p in PLANS { cx.insert(plans, p.id, p); }
    // Searched by name: typing narrows the query, so each keystroke tests
    // only the plans still shown (`filter_narrowing`).
    let search = cx.input(String::new());
    let shown = cx.filter_narrowing(plans, move |cx| (cx[empty], cx[search].to_lowercase()),
        |(was_empty, was), (empty, now)| *empty || (!*was_empty && now.contains(was.as_str())),
        |(empty, q), p: &Plan| !*empty && p.name.to_lowercase().contains(q.as_str()));
    // Dragged to reorder: the plans in the order `ranks` keeps.
    let drag = cx.input(false);
    let ranks = cx.input(alloc::vec![1u32, 2, 3, 4]);
    let ordered = cx.sort_by(shown, move |cx, p: &Plan| cx[ranks].iter().position(|id| *id == p.id));
    // A column of controls: a note field and a button in each cell.
    let controls = cx.input(0u8);
    let keep = cx.input(false);
    let on_release = cx.input(false);
    let sample = cx.input(0u8);
    // What the samples with tabs of their own show.
    let (links, handle, placement, tree) = (cx.input(0u8), cx.input(0u8), cx.input(0u8), cx.input(0u8));
    let args = move |cx: &rx::Ctx<'b>| (cx[checkboxes], cx[wrap], cx[cells], cx[rtl], cx[disabled], cx[drag], cx[controls], cx[keep], cx[on_release], cx[sample]);
    let canvas = rx::column().gap_3().w_full().max_w(px(560.0))
        .child(dynamic(args, move |cx, (checkboxes, wrap, cells, rtl, disabled, drag, controls, keep, on_release, sample)| {
            match sample {
                0 => {}
                7 => return table_spans_sample(cx),
                8 => return table_replace_sample(cx),
                9 => return table_resize_sample(cx),
                10 => return table_dialog_sample(cx),
                11 => return table_tags_sample(cx),
                12 => return table_links_sample(links.within()),
                13 => return table_drag_handle_sample(cx, handle.within()),
                14 => return table_transfer_sample(cx, placement.within()),
                15 => return table_touch_selection_sample(cx),
                16 => return table_tree_sample(cx, rtl, tree.within()),
                17 => return table_invoice_sample(cx, false),
                18 => return table_invoice_sample(cx, true),
                _ => return table_keyboard_sample(cx, sample, cells, empty.within()),
            }
            let mut table = if drag { Table::new(ordered) } else { Table::new(shown) };
            table = table.label(M::Plans).empty(M::NoPlans).sort(sort).selected(focused)
                .column(|c| c.text(M::PlanCol, |_, p: &Plan| Text::data(p.name)).width(px(96.0)).sort_by_key(|p: &Plan| p.name))
                .column(move |c| { let c = c.text(M::BestForCol, |_, p: &Plan| p.best_for.clone()).width(px(96.0)).flex(1.0); if wrap { c.wrap() } else { c } })
                .column(|c| c.text(M::PriceCol, |_, p: &Plan| Text::data(format!("${}", p.price))).width(px(64.0)).align(Align::End).sort_by_key(|p: &Plan| p.price))
                .rtl(rtl);
            if controls > 0 {
                table = table.column(move |c| {
                    let c = c.view_with_row(M::NotesCol, move |cx, _, row| {
                        let id = *row.key();
                        let name = String::from(PLANS.iter().find(|p| p.id == id).map_or("", |p| p.name));
                        let notes = cx.input(String::new());
                        let open = cx.input(false);
                        rx::row().gap_1().items_center()
                            .child(if controls <= 2 { Button::new(M::EditFor(name.clone())).ghost().on_click(move |cx| cx[open] = true).into_view() } else { TextInput::new(notes).label(M::NotesFor(name.clone())).w(px(96.0)).into_view() })
                            .child(Button::new(M::DetailsFor(name.clone())).ghost().on_click(move |cx| cx[open] = true))
                            .child(rx::show(move |cx| cx[open]).then_element(move |_| rx::div().text_xs().child(rx::label(M::DetailsShown))))
                            .into()
                    }).width(px(260.0));
                    match controls { 2 => c.focus_children(false), 4 => c.focus_children(true), 5 => c.focus_children(true).arrows_from_controls(), _ => c }
                });
                if controls >= 3 { table = table.tab_keys(); }
            }
            if checkboxes { table = table.checked(checked); }
            if cells { table = table.focus_mode(FocusMode::Cell); }
            if disabled { table = table.disabled(|_, k| *k == 4); }
            if keep { table = table.escape(craft_ui::rx::collection::Escape::Keep); }
            if on_release { table = table.select_on_press_up(); }
            if drag {
                // A column's order is no one's to change by a drag, which
                // would only move the rows in the order it hides.
                table = table.drag_and_drop(rx::drag::DragAndDrop::new().disabled_when(move |cx| cx[sort].is_some())
                    .on_reorder(move |cx, e| { let next = e.apply(&cx[ranks]); cx[ranks] = next; }));
            }
            rx::div().h(px(if wrap { 320.0 } else { 220.0 })).w_full().child(table).into()
        }))
        .child(rx::div().id(Ids::Subject).text_sm().style_with(move |cx, s| if cx[sample] == 0 { s } else { s.hidden() }).child(rx::text(move |cx| M::CheckedCount(cx[checked].len()))))
        .child(rx::div().id(Ids::Value).text_sm().style_with(move |cx, s| if cx[sample] == 0 { s } else { s.hidden() }).child(rx::text(move |cx| match cx[focused].and_then(|k| PLANS.iter().find(|p| p.id == k)) {
            Some(p) => M::OnRow(String::from(p.name)),
            None => M::OnNoRow,
        })))

        .into();
    let code = cx.derive(move |cx| {
        match cx[sample] {
            0 => {}
            7 => return String::from("Table::new(fruit).label(\"Fruit inventory\")\n    .column(|c| fruit_column(c).row_header().span_columns(fruit_span))\n    .column(|c| bin_column(c).span_columns(bin_span))\n    .column(aisle_column)\n    .column(cost_column)"),
            8 => return String::from("Table::new(fruit).label(\"Fruit inventory\")\n    .row_label(|_, fruit| Msg::Row(fruit.name))\n    .column(|c| c.text(\"Fruit\", |_, fruit| fruit.name).sort_by_key(|fruit| fruit.name))\n    .column(|c| c.text(\"Inventory\", |_, fruit| fruit.inventory))\n    .selection(chosen)\n    .behavior(Behavior::Replace)\n    .select_on_press_up().mac_keys(false)"),
            9 => return String::from("Table::new(stock).label(\"Fruit inventory\")\n    .column(|c| c.text(\"Minimum stock\", |_, _| \"8\")\n        .width(px(64.0)).width_range(px(48.0), px(92.0)))\n    .column(|c| c.text(\"Maximum stock\", |_, _| \"16\")\n        .width(px(64.0)).width_range(px(48.0), px(100.0)))"),
            10 => return String::from("Table::new(files).label(\"Files\").selection(chosen)\n    .column(|c| c.text(\"Name\", |_, file| *file).row_header())\n    .column(|c| c.view(\"Actions\", |cx, _| open_permission_dialogs(cx)))"),
            11 => return String::from("Table::new(files).label(\"Files\").selection(chosen).tab_keys()\n    .row_label(|_, file| *file)\n    .column(|c| c.text(\"Name\", |_, file| *file))\n    .column(|c| c.view(\"Tags\", |_, _|\n        TagGroup::new(|_| vec![\"Adventure\", \"Puzzle\"]).label(\"Games tags\").into()))"),
            12 => {
                let (chosen, rows) = match cx[links] {
                    0 => ("", "\n    .actions_only()"),
                    1 => ("let chosen = cx.input(None::<u32>);\n", "\n    .checked_one(chosen)"),
                    2 => ("let chosen = cx.input(Vec::<u32>::new());\n", "\n    .checked(chosen)"),
                    3 => ("let chosen = cx.input(None::<u32>);\n", "\n    .selection(chosen).behavior(Behavior::Replace)"),
                    _ => ("let chosen = cx.input(Vec::<u32>::new());\n", "\n    .selection(chosen).behavior(Behavior::Replace)"),
                };
                return format!("{chosen}Table::new(files).label(\"Files\").mac_keys(false)\n    .row_href(|key| file_url(key))\n    .column(|c| c.text(\"Name\", |_, file| *file).row_header()){rows}");
            }
            13 => {
                let (drag, rows) = match cx[handle] {
                    0 => ("", "\n    .selection(chosen)"),
                    1 => ("\n        .pointer_from_handle()", "\n    .selection(chosen)"),
                    2 => ("\n        .pointer_from_handle()", "\n    .selection(chosen)\n    .disabled(|_, key| *key == PROJECTS)"),
                    _ => ("\n        .draggable(|_, _| false)", "\n    .checked(chosen)"),
                };
                return format!("let ordered = cx.sort_by(files, |cx, file| place(&cx[order], file));\nTable::new(ordered).label(\"Draggable files\")\n    .column(|c| c.view_with_row(\"Drag\", |_, _, row| row.drag_handle(\"Drag file\").into()))\n    .column(|c| c.text(\"Name\", |_, file| *file).row_header()){rows}\n    .drag_and_drop(DragAndDrop::new()\n        .on_reorder(|cx, e| cx[order] = e.apply(&cx[order]))\n        .on_drag_start(|cx, _| cx[starts] += 1){drag})");
            }
            14 => {
                let onto = match cx[placement] { 0 => ".on_insert(insert_files).on_root_drop(append_files)", 1 => ".on_item_drop(receive_on_file)", _ => ".on_root_drop(receive_files)" };
                let from = if cx[placement] == 0 { ".on_reorder(|cx, e| cx[order] = e.apply(&cx[order]))" } else { ".draggable(|_, _| true)" };
                return format!("Table::new(source).label(\"Draggable files\").actions_only()\n    .column(|c| c.view_with_row(\"Drag\", |_, _, row| row.drag_handle(\"Drag file\").into()))\n    .column(|c| c.text(\"Name\", |_, file| *file).row_header())\n    .drag_and_drop(DragAndDrop::new()\n        .on_drag_end(remove_moved)\n        {from})\nTable::new(destination).label(\"Receiving files\").selection(picked)\n    .column(|c| c.text(\"Name\", |_, file| *file).row_header())\n    .drag_and_drop(DragAndDrop::new()\n        {onto})");
            }
            15 => return String::from("Table::new(files).label(\"Touch selection files\")\n    .column(|c| c.text(\"Name\", |_, file| *file).row_header())\n    .selection(chosen)\n    .behavior(Behavior::Replace)\n    .on_activate(|cx, _| cx[actions] += 1)\n    .select_on_long_press()"),
            16 => {
                let rtl = if cx[rtl] { ".rtl(true)" } else { "" };
                let columns = "\n    .column(|c| c.text(\"Name\", |_, file| file.name).row_header())\n    .column(|c| c.text(\"Type\", |_, file| file.kind))\n    .column(|c| c.text(\"Date modified\", |_, file| file.date))";
                if cx[tree] > 2 {
                    return format!("let tree = TableTree::new(1, |cx| cx[structure].clone())\n    .default_expanded({});\nTable::new(files).tree(tree).label(\"File tree\"){rtl}\n    .selection(chosen)\n    .column(|c| c.view_with_row(\"Drag\", |_, _, row| row.drag_handle(\"Drag file\").into())){columns}\n    .drag_and_drop(DragAndDrop::new().on_move(move_files))", if cx[tree] == 4 { "[DOCUMENTS, PROJECT]" } else { "[PHOTOS]" });
                }
                let expanded = match cx[tree] { 1 => "\n    .default_expanded([GAMES])", 2 => "\n    .expanded(Binding::split(|cx| cx[applied].clone(), |_, _| {}))", _ => "" };
                return format!("let tree = TableTree::new(0, |_| hierarchy()){expanded}\n    .on_expanded_change(|cx, keys| cx[requested] = keys.clone());\nTable::new(files).tree(tree).label(\"File tree\"){rtl}\n    .selection(chosen){columns}");
            }
            17 => return String::from("Table::new(invoices).label(\"Invoices\")\n    .column(|c| title_column(c).row_header().flex(1.0).span_columns(title_span))\n    .column(|c| status_column(c).wrap())\n    .column(|c| method_column(c).wrap())\n    .column(|c| price_column(c).align(Align::End))\n    .footer(TableRows::new(|_| vec![TOTAL]).label(\"Invoice totals\").font_semibold())"),
            18 => return String::from("Table::new(invoices).label(\"Invoices\").selection(selected)\n    .column(|c| title_column(c).row_header().flex(1.0).span_columns(title_span))\n    .column(|c| method_column(c).wrap())\n    .column(|c| price_column(c).align(Align::End))\n    .body(TableRows::new(|_| vec![OVERDUE, 2, 6]).label(\"Overdue\"))\n    .body(TableRows::new(|_| vec![PENDING, 1, 4]).label(\"Pending\"))\n    .body(TableRows::new(|_| vec![PAID, 0, 3, 5]).label(\"Paid\"))\n    .footer(TableRows::new(|_| vec![TOTAL]).label(\"Invoice totals\").font_semibold())"),
            sample => {
                let mut code = String::from(match sample { 4 => "let chosen = cx.input(Some(1));\n", _ if cx[empty] => "let none = cx.filter(fruit, |_, _| false);\n", _ => "" });
                code += if cx[empty] && sample != 4 { "Table::new(none)" } else { "Table::new(fruit)" };
                code += ".label(\"Fruit inventory\")\n    .row_label(|_, fruit| Msg::Row(fruit.name))";
                code += if sample == 2 { "\n    .column(|c| c.text(\"Fruit\", |_, fruit| Msg::NamedFruit(fruit.name)).sort_by_key(|fruit| fruit.name))" } else { "\n    .column(|c| c.text(\"Fruit\", |_, fruit| fruit.name).sort_by_key(|fruit| fruit.name))" };
                code += "\n    .column(|c| c.text(\"Inventory\", |_, fruit| fruit.inventory))";
                if cx[cells] { code += "\n    .focus_mode(FocusMode::Cell)"; }
                code += match sample {
                    2 => "\n    .search_text(|_, fruit| fruit.name)",
                    3 => "\nButton::new(\"Remove Apricot after a delay\").outline()\n    .on_click(|cx| cx.task(sleep(2600.0), |cx, ()| { cx.remove(fruit, &2); }))",
                    4 => "\n    .selection(chosen).disallow_empty()",
                    5 | 6 => "\n    .checked(checked).loading(|cx| cx[loading])\n    .empty(\"No fruit in stock\").page_size(4)",
                    _ => "",
                };
                return if sample == 4 { let (made, table) = code.split_once('\n').expect("the choice's line"); format!("Dialog::new(open).title(\"Choose a fruit\").content(|cx| {{\n    {made}\n    {}.into()\n}})", table.replace('\n', "\n    ")) } else { code };
            }
        }
        let source = if cx[empty] { "none" } else if cx[search].is_empty() { "plans" } else { "searched" };
        let mut code = format!(
            "Table::new({}).label(\"Plans\").empty(\"No plans yet\").sort(sort).selected(focused)\n    .column(|c| c.text(\"Plan\", |_, p| p.name).sort_by_key(|p| p.name))\n    .column(|c| c.text(\"Best for\", |_, p| p.best_for).flex(1.0){})\n    .column(|c| c.text(\"Price\", |_, p| price(p)).align(Align::End).sort_by_key(|p| p.price))",
            if cx[drag] { "ordered" } else { source },
            if cx[wrap] { ".wrap()" } else { "" },
        );
        if cx[drag] { code = format!("let ordered = cx.sort_by({source}, |cx, p| cx[ranks].iter().position(|id| *id == p.id));\n{code}"); }
        if cx[empty] { code = format!("let none = cx.filter(plans, |_, _| false);\n{code}"); }
        else if !cx[search].is_empty() { code = format!("let searched = cx.filter_narrowing(plans, |cx| cx[search].to_lowercase(),\n    |was, now| now.contains(was.as_str()), |q, p| p.name.to_lowercase().contains(q.as_str()));\n{code}"); }
        if cx[checkboxes] { code += "\n    .checked(checked)"; }
        if cx[cells] { code += "\n    .focus_mode(FocusMode::Cell)"; }
        if cx[rtl] { code += "\n    .rtl(true)"; }
        if cx[disabled] { code += "\n    .disabled(|_, plan| *plan == ENTERPRISE)"; }
        if cx[keep] { code += "\n    .escape(Escape::Keep)"; }
        if cx[on_release] { code += "\n    .select_on_press_up()"; }
        if cx[drag] { code += "\n    .drag_and_drop(DragAndDrop::new()\n        .on_reorder(|cx, e| cx[ranks] = e.apply(&cx[ranks]))\n        .disabled_when(|cx| cx[sort].is_some()))"; }
        if cx[controls] > 0 {
            code += "\n    .column(|c| c.view_with_row(\"Notes\", |cx, _, row| notes_and_details(cx, row))";
            code += ["", "", ".focus_children(false)", "", ".focus_children(true)", ".focus_children(true).arrows_from_controls()"][cx[controls] as usize];
            code += ")";
            if cx[controls] >= 3 { code += "\n    .tab_keys()"; }
        }
        code
    });
    let plans_shown = move |cx: &rx::Ctx<'b>| cx[sample] == 0;
    let rows = move |cx: &rx::Ctx<'b>| plans_shown(cx) && !cx[empty];
    Parts { canvas, code, controls: alloc::vec![
        ArgControl::new(Arg::Sample, TabBar::new(sample).pill().wrap().id(Arg::Sample)
            .tab(0, TableSample::Plans).tab(1, TableSample::Fruit).tab(2, TableSample::SearchNames)
            .tab(3, TableSample::RemoveRow).tab(4, TableSample::RequiredSelection)
            .tab(5, TableSample::Loading).tab(6, TableSample::Delayed).tab(7, TableSample::Merged)
            .tab(8, TableSample::Replace).tab(9, TableSample::Resize).tab(10, TableSample::Dialogs).tab(11, TableSample::Tags)
            .tab(12, TableSample::Links).tab(13, TableSample::DragHandles).tab(14, TableSample::TransferFiles)
            .tab(15, TableSample::TouchSelection).tab(16, TableSample::FileHierarchy).tab(17, TableSample::InvoiceTotals).tab(18, TableSample::GroupedInvoices)),
        text_arg(search, Arg::Search).when(rows), bool_arg(checkboxes, Arg::Checkboxes).when(plans_shown), bool_arg(wrap, Arg::Wrap).when(plans_shown),
        bool_arg(empty, Arg::Empty).when(move |cx| cx[sample] < 7 && cx[sample] != 4),
        bool_arg(cells, Arg::CellFocus).when(move |cx| cx[sample] == 4 || cx[sample] < 7 && !cx[empty]), bool_arg(rtl, Arg::Rtl).when(move |cx| matches!(cx[sample], 0 | 16)),
        bool_arg(disabled, Arg::Disabled).when(rows), bool_arg(drag, Arg::Reorder).when(plans_shown), bool_arg(keep, Arg::EscapeKeeps).when(move |cx| rows(cx) && cx[checkboxes]), bool_arg(on_release, Arg::OnRelease).when(move |cx| rows(cx) && !cx[drag]),
        choice(controls, Arg::CellControls, &[M::ControlsNone, M::ControlsArrows, M::ControlsCell, M::ControlsTab, M::ControlsTabChild, M::ControlsTabArrows]).when(plans_shown),
    ] }
}

#[messages]
pub enum TableSample {
    #[text("{0} row")] Row(String),
    #[text("{0} bin")] FruitBin(String),
    #[text("{0} aisle")] FruitAisle(String),
    #[text("{0} cost")] FruitCost(String),
    #[text("Fruit: {0}")] NamedFruit(String),
    #[text("One box")] OneBox,
    #[text("Two boxes")] TwoBoxes,
    #[text("Three boxes")] ThreeBoxes,
    #[text("Four boxes")] FourBoxes,
    #[text("Side projects and trying things out")] HobbyUse,
    #[text("One person shipping to customers")] ProUse,
    #[text("A team sharing projects and reviews")] TeamUse,
    #[text("Single sign-on, audit logs and support")] EnterpriseUse,
    #[text("Plans")] Plans,
    #[text("Fruit inventory")] Fruit,
    #[text("Search by fruit name")] SearchNames,
    #[text("Remove the focused row")] RemoveRow,
    #[text("Required selection in a dialog")] RequiredSelection,
    #[text("Before the inventory")] Before,
    #[text("Fruit")] FruitColumn,
    #[text("Inventory")] InventoryColumn,
    #[text("Choose a fruit")] ChooseFruit,
    #[text("Open the fruit chooser")] OpenChooser,
    #[text("Remove Apricot after a delay")] ScheduleRemoval,
    #[text("Loading more rows")] Loading,
    #[text("Load a page of fruit after a delay")] Delayed,
    #[text("Finish loading")] FinishLoading,
    #[text("Load another page")] LoadAnotherPage,
    #[text("Load fruit")] LoadFruit,
    #[text("No fruit in stock")] NoFruit,
    #[text("Merged table cells")] Merged,
    #[text("Bin")] Bin,
    #[text("Aisle")] Aisle,
    #[text("Cost")] Cost,
    #[text("Replace selected rows")] Replace,
    #[text("Resize columns")] Resize,
    #[text("Minimum stock")] Minimum,
    #[text("Maximum stock")] Maximum,
    #[text("Cell dialogs")] Dialogs,
    #[text("Cell with tags")] Tags,
    #[text("Files")] Files,
    #[text("Name")] FileName,
    #[text("Actions")] Actions,
    #[text("Open 1")] OpenFirst,
    #[text("Open 2")] OpenSecond,
    #[text("Open 3")] OpenThird,
    #[text("First permission")] FirstPermission,
    #[text("Second permission")] SecondPermission,
    #[text("Third permission")] ThirdPermission,
    #[text("Agree")] Agree,
    #[text("Tags")] TagsColumn,
    #[text("Games tags")] GamesTags,
    #[text("{0} selected")] SelectedCount(usize),
    #[text("Row links")] Links,
    #[text("Links only")] LinksOnly,
    #[text("Toggle one linked row")] ToggleOneLink,
    #[text("Toggle multiple linked rows")] ToggleMultipleLinks,
    #[text("Replace one linked row")] ReplaceOneLink,
    #[text("Replace multiple linked rows")] ReplaceMultipleLinks,
    #[text("Before the linked files")] BeforeLinks,
    #[text("File drag handles")] DragHandles,
    #[text("Draggable files")] DraggableFiles,
    #[text("Drag")] DragColumn,
    #[text("Drag by the whole row")] DragWholeRow,
    #[text("Drag by the handle")] DragByHandle,
    #[text("Disabled project row")] DisabledProjectRow,
    #[text("Disable dragging")] DisableDragging,
    #[text("Before the draggable files")] BeforeDraggableFiles,
    #[text("Drag {0}")] DragFile(String),
    #[text("Drag starts: {0}")] DragStarts(usize),
    #[text("Selection changes: {0}")] SelectionChanges(usize),
    #[text("Order: {0}")] DragOrder(String),
    #[text("Transfer files between tables")] TransferFiles,
    #[text("Receiving files")] ReceivingFiles,
    #[text("Insert between receiving rows")] InsertBetweenReceivingRows,
    #[text("Drop on a receiving row")] DropOnReceivingRow,
    #[text("Drop on the receiving table")] DropOnReceivingTable,
    #[text("Before {0}")] InsertBefore(String),
    #[text("After {0}")] InsertAfter(String),
    #[text("On {0}")] DropOnFile(String),
    #[text("At the end of the table")] InsertAtEnd,
    #[text("Received {0}")] ReceivedFile(String),
    #[text("No insertions yet")] NoInsertions,
    #[text("Touch selection")] TouchSelection,
    #[text("Touch selection files")] TouchSelectionFiles,
    #[text("File actions: {0}")] FileActions(usize),
    #[text("File hierarchy")] FileHierarchy,
    #[text("File tree")] FileTree,
    #[text("Start collapsed")] StartCollapsed,
    #[text("Default expansion")] DefaultExpansion,
    #[text("Controlled expansion")] ControlledExpansion,
    #[text("Apply expansion request")] ApplyExpansion,
    #[text("Before the file tree")] BeforeFileTree,
    #[text("Type")] FileType,
    #[text("Date modified")] FileDate,
    #[text("Expansion changes: {0}")] ExpansionChanges(usize),
    #[text("Selection changes: {0}")] TreeSelectionChanges(usize),
    #[text("Move files between folders")] MoveTreeFiles,
    #[text("Walk nested drop boundaries")] NestedDropBoundaries,
    #[text("Invoices")] Invoices,
    #[text("Invoice totals")] InvoiceTotals,
    #[text("Total")] Total,
    #[text("Pending")] Pending,
    #[text("Paid")] Paid,
    #[text("Overdue")] Overdue,
    #[text("Credit Card")] CreditCard,
    #[text("Debit Card")] DebitCard,
    #[text("PayPal")] PayPal,
    #[text("Bank Transfer")] BankTransfer,
    #[text("Wire Transfer")] WireTransfer,
    #[text("Grouped invoices")] GroupedInvoices,
    #[text("Title")] InvoiceTitle,
    #[text("Status")] InvoiceStatus,
    #[text("Payment Method")] PaymentMethod,
    #[text("Price")] InvoicePrice,
}

#[derive(Clone)]
struct Invoice {
    title: Text,
    status: Text,
    method: Text,
    price: &'static str,
}

fn table_invoice_sample<'b>(cx: &mut rx::Ui<'b>, grouped: bool) -> View<'b> {
    use TableSample as S;
    const TOTAL: u8 = 7;
    let invoices = cx.keyed::<u8, Invoice>();
    for (key, (title, status, method, price)) in [
        ("Website Design", S::Paid, S::CreditCard, "$1,200"),
        ("Logo Creation", S::Pending, S::PayPal, "$350"),
        ("SEO Optimization", S::Overdue, S::BankTransfer, "$800"),
        ("Social Media Setup", S::Paid, S::DebitCard, "$450"),
        ("Content Writing", S::Pending, S::CreditCard, "$600"),
        ("App Development", S::Paid, S::WireTransfer, "$5,000"),
        ("Maintenance Plan", S::Overdue, S::PayPal, "$200"),
    ].into_iter().enumerate() {
        cx.insert(invoices, key as u8, Invoice { title: Text::data(title), status: status.into(), method: method.into(), price });
    }
    cx.insert(invoices, TOTAL, Invoice { title: S::Total.into(), status: Text::default(), method: Text::default(), price: "$8,600" });
    if grouped {
        for (key, title) in [(8, S::Overdue), (9, S::Pending), (10, S::Paid)] {
            cx.insert(invoices, key, Invoice { title: title.into(), status: Text::default(), method: Text::default(), price: "" });
        }
    }
    let selected = cx.input(alloc::vec::Vec::<u8>::new());
    let mut table = Table::new(invoices).id(Ids::Group).label(S::Invoices)
        .row_label(|_, invoice| invoice.title.clone())
        .column(move |c| c.text(S::InvoiceTitle, |_, invoice| invoice.title.clone())
            .width(px(if grouped { 124.0 } else { 112.0 })).flex(1.0).row_header()
            .span_columns(move |key| match *key {
                TOTAL => if grouped { 2 } else { 3 },
                8.. => 3,
                _ => 1,
            }));
    if !grouped {
        table = table.column(|c| c.text(S::InvoiceStatus, |_, invoice| invoice.status.clone()).width(px(68.0)).wrap());
    }
    table = table.column(|c| c.text(S::PaymentMethod, |_, invoice| invoice.method.clone()).width(px(92.0)).wrap())
        .column(|c| c.text(S::InvoicePrice, |_, invoice| Text::data(invoice.price)).width(px(70.0)).align(Align::End))
        .footer(TableRows::new(|_| alloc::vec![TOTAL]).label(S::InvoiceTotals).bg(colors().muted).font_semibold());
    if grouped {
        table = table.selection(selected)
            .body(TableRows::new(|_| alloc::vec![8, 2, 6]).label(S::Overdue))
            .body(TableRows::new(|_| alloc::vec![9, 1, 4]).label(S::Pending))
            .body(TableRows::new(|_| alloc::vec![10, 0, 3, 5]).label(S::Paid));
    }
    rx::column().gap_2()
        .child(Button::new(TableSample::Before).outline().self_start())
        .child(rx::div().h(px(220.0)).child(table))
        .into()
}

#[derive(Clone, PartialEq)]
struct Fruit {
    name: M,
    inventory: TableSample,
}

const FRUIT: [Fruit; 4] = [
    Fruit { name: M::Apple, inventory: TableSample::OneBox }, Fruit { name: M::Apricot, inventory: TableSample::TwoBoxes },
    Fruit { name: M::Avocado, inventory: TableSample::ThreeBoxes }, Fruit { name: M::Banana, inventory: TableSample::FourBoxes },
];

fn stock_fruit<'b>(cx: &mut rx::Ui<'b>, fruit: rx::Keyed<'b, u32, Fruit>) {
    for (idx, item) in FRUIT.into_iter().enumerate() { cx.insert(fruit, idx as u32 + 1, item); }
}

fn table_replace_sample<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    let fruit = cx.keyed::<u32, Fruit>();
    stock_fruit(cx, fruit);
    let chosen = cx.input(alloc::vec::Vec::<u32>::new());
    let table = fruit_table(fruit, false, false).selection(chosen).behavior(rx::collection::Behavior::Replace)
        .select_on_press_up().mac_keys(false);
    rx::column().gap_2().items_start().w_full()
        .child(Button::new(TableSample::Before).outline())
        .child(rx::div().h(px(220.0)).w_full().child(table))
        .child(rx::div().id(Ids::Count).child(rx::text(move |cx| TableSample::SelectedCount(cx[chosen].len())))).into()
}

fn table_resize_sample<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    let stock = cx.keyed::<u32, &'static str>();
    cx.insert(stock, 1, "Apples");
    let table = Table::new(stock).label(TableSample::Fruit).id(Ids::Group)
        .column(|c| c.text(TableSample::Minimum, |_, _: &&str| Text::data("8")).width(px(64.0)).width_range(px(48.0), px(92.0)))
        .column(|c| c.text(TableSample::Maximum, |_, _: &&str| Text::data("16")).width(px(64.0)).width_range(px(48.0), px(100.0)));
    rx::column().gap_2().w_full()
        .child(Button::new(TableSample::Before).outline().self_start())
        .child(rx::div().h(px(140.0)).w_full().child(table))
        .child(rx::div().id(Ids::Control).size_8().self_end()).into()
}

fn table_dialog_sample<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    let files = cx.keyed::<u32, &'static str>();
    cx.insert(files, 1, "Games");
    let chosen = cx.input(alloc::vec::Vec::<u32>::new());
    let table = Table::new(files).label(TableSample::Files).selection(chosen)
        .column(|c| c.text(TableSample::FileName, |_, file| Text::data(*file)).width(px(80.0)).row_header())
        .column(|c| c.view(TableSample::Actions, |cx, _| {
            let triggers = [(TableSample::OpenFirst, TableSample::FirstPermission), (TableSample::OpenSecond, TableSample::SecondPermission), (TableSample::OpenThird, TableSample::ThirdPermission)];
            let mut buttons = rx::row().gap_1();
            for (text, title) in triggers {
                let open = cx.input(false);
                buttons = buttons.child(Button::new(text).ghost().with_size(Size::Small).on_click(move |cx| cx[open] = true))
                    .child(Dialog::new(open).title(title).not_closable().keyboard(true).content(|cx| {
                        let agree = cx.input(false);
                        Checkbox::new(agree).label(TableSample::Agree).into()
                    }));
            }
            buttons.into()
        }).width(px(196.0)));
    rx::div().h(px(160.0)).w_full().child(table).into()
}

fn table_tags_sample<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    let files = cx.keyed::<u32, &'static str>();
    cx.insert(files, 1, "Games");
    let chosen = cx.input(alloc::vec::Vec::<u32>::new());
    let table = Table::new(files).label(TableSample::Files).selection(chosen).tab_keys()
        .row_label(|_, file| Text::data(*file))
        .column(|c| c.text(TableSample::FileName, |_, file| Text::data(*file)).width(px(84.0)))
        .column(|c| c.view(TableSample::TagsColumn, |_, _| {
            TagGroup::new(|_| alloc::vec!["Adventure", "Puzzle"]).label(TableSample::GamesTags).into()
        }).width(px(180.0)));
    rx::column().gap_2().w_full()
        .child(rx::div().h(px(140.0)).w_full().child(table))
        .child(rx::div().id(Ids::Count).child(rx::text(move |cx| TableSample::SelectedCount(cx[chosen].len())))).into()
}

fn table_links_sample<'b>(mode: rx::Input<'b, u8>) -> rx::View<'b> {
    use craft_ui::rx::collection::Behavior;
    use craft_ui::url::Url;
    rx::column().w_full().gap_2().items_start()
        .child(TabBar::new(mode).pill().wrap().tab(0, TableSample::LinksOnly)
            .tab(1, TableSample::ToggleOneLink).tab(2, TableSample::ToggleMultipleLinks)
            .tab(3, TableSample::ReplaceOneLink).tab(4, TableSample::ReplaceMultipleLinks))
        .child(Button::new(TableSample::BeforeLinks).outline())
        .child(dynamic(move |cx| cx[mode], move |cx, mode| {
            let files = cx.keyed::<u32, &'static str>();
            cx.insert(files, 1, "Project files");
            cx.insert(files, 2, "Reference files");
            let links = Table::new(files).label(TableSample::Files).id(Ids::Group).mac_keys(false)
                .row_label(|_, name| TableSample::Row(String::from(*name)))
                .row_href(|key| match key {
                    1 => Some(Url::from_static("https://example.com/project")),
                    2 => Some(Url::from_static("https://example.com/reference")),
                    _ => None,
                })
                .column(|c| c.text(TableSample::FileName, |_, name| Text::data(*name)).width(px(180.0)).row_header());
            let links = match mode {
                1 => links.checked_one(cx.input(None::<u32>)),
                2 => links.checked(cx.input(alloc::vec::Vec::<u32>::new())),
                3 => links.selection(cx.input(None::<u32>)).behavior(Behavior::Replace),
                4 => links.selection(cx.input(alloc::vec::Vec::<u32>::new())).behavior(Behavior::Replace),
                _ => links.actions_only(),
            };
            rx::div().h(px(160.0)).w_full().child(links).into()
        })).into()
}

fn table_drag_handle_sample<'b>(cx: &mut rx::Ui<'b>, handle: rx::Input<'b, u8>) -> rx::View<'b> {
    const FILES: [&str; 3] = ["Games", "Projects", "Reports"];
    let files = cx.keyed::<usize, &'static str>();
    for (key, name) in FILES.into_iter().enumerate() { cx.insert(files, key, name); }
    let order = cx.input(alloc::vec![0, 1, 2]);
    let ordered = cx.sort_by(files, move |cx, name| cx[order].iter().position(|&key| FILES[key] == *name));
    let chosen = cx.input(alloc::vec::Vec::<usize>::new());
    let selection_changes = cx.input(0usize);
    let starts = cx.input(0usize);
    let last_drag = cx.input(None::<usize>);
    rx::column().items_start().gap_2().w_full()
        .child(TabBar::new(handle).pill().wrap().w_full().tab(0, TableSample::DragWholeRow).tab(1, TableSample::DragByHandle)
            .tab(2, TableSample::DisabledProjectRow).tab(3, TableSample::DisableDragging))
        .child(Button::new(TableSample::BeforeDraggableFiles))
        .child(dynamic(move |cx| cx[handle], move |_, by_handle| {
            let mut drag = rx::drag::DragAndDrop::new().on_reorder(move |cx, event| cx[order] = event.apply(&cx[order]))
                .on_drag_start(move |cx, keys| { cx[starts] += 1; cx[last_drag] = keys.first().copied(); });
            if by_handle == 1 || by_handle == 2 { drag = drag.pointer_from_handle(); }
            if by_handle == 3 { drag = drag.draggable(|_, _| false); }
            let selection = Binding::split(move |cx| cx[chosen].clone(), move |cx, next| {
                cx[chosen] = next;
                cx[selection_changes] += 1;
            });
            let mut table = Table::new(ordered).label(TableSample::DraggableFiles)
                .row_label(|_, name| Text::data(*name))
                .column(|c| c.view_with_row(TableSample::DragColumn, |_, _, row| {
                    row.drag_handle(TableSample::DragFile(String::from(FILES[*row.key()]))).into()
                }).width(px(56.0)))
                .column(|c| c.text(TableSample::FileName, |_, name| Text::data(*name)).row_header().flex(1.0))
                .drag_and_drop(drag);
            table = if by_handle == 3 { table.checked(chosen) } else { table.selection(selection) };
            if by_handle == 2 { table = table.disabled(|_, key| *key == 1); }
            rx::div().h(px(180.0)).w_full().child(table).into()
        }))
        .child(rx::div().id(Ids::Count).child(rx::text(move |cx| TableSample::DragStarts(cx[starts]))))
        .child(rx::div().id(Ids::Control).child(rx::text(move |cx| TableSample::SelectionChanges(cx[selection_changes]))))
        .child(rx::div().id(Ids::Group).child(rx::text(move |cx| TableSample::SelectedCount(cx[chosen].len()))))
        .child(rx::div().id(Ids::DropTarget).child(rx::text(move |cx| Text::data(cx[last_drag].map_or("", |key| FILES[key])))))
        .child(rx::div().id(Ids::Inner).child(rx::text(move |cx| {
            TableSample::DragOrder(cx[order].iter().map(|&key| FILES[key]).collect::<alloc::vec::Vec<_>>().join(", "))
        }))).into()
}

fn table_transfer_sample<'b>(cx: &mut rx::Ui<'b>, placement: rx::Input<'b, u8>) -> rx::View<'b> {
    use rx::collection::dnd::{self, DropOperation, DropPosition, DropTarget};
    const FILES: [&str; 4] = ["Games", "Projects", "Reports", "Studio"];
    let source = cx.keyed::<usize, &'static str>();
    let destination = cx.keyed::<usize, &'static str>();
    for (key, name) in FILES.into_iter().enumerate() {
        cx.insert(if key == 0 || key == 3 { source } else { destination }, key, name);
    }
    let source_order = cx.input(alloc::vec![0, 3]);
    let destination_order = cx.input(alloc::vec![1, 2]);
    let source_rows = cx.sort_by(source, move |cx, name| cx[source_order].iter().position(|&key| FILES[key] == *name));
    let destination_rows = cx.sort_by(destination, move |cx, name| cx[destination_order].iter().position(|&key| FILES[key] == *name));
    let picked = cx.input(alloc::vec::Vec::<usize>::new());
    let last_drop = cx.input(None::<DropTarget<usize>>);
    let received = cx.input(None::<usize>);
    let this = cx.this();
    let insert = move |cx: &mut rx::Ui<'b>, keys: alloc::vec::Vec<usize>, target: DropTarget<usize>| {
        let mut order = cx[destination_order].clone();
        for key in &keys {
            if order.contains(key) { continue; }
            cx.insert(destination, *key, FILES[*key]);
            order.push(*key);
        }
        cx[destination_order] = dnd::reorder(&order, &keys, &target);
        cx[last_drop] = Some(target);
    };
    rx::column().w_full().items_start().gap_2()
        .child(TabBar::new(placement).pill().wrap().w_full().tab(0, TableSample::InsertBetweenReceivingRows)
            .tab(1, TableSample::DropOnReceivingRow).tab(2, TableSample::DropOnReceivingTable))
        .child(Button::new(TableSample::BeforeDraggableFiles))
        .child(dynamic(move |cx| cx[placement], move |_, placement| {
            let from = rx::drag::DragAndDrop::new().on_drag_end(move |cx, event| {
                if event.operation == DropOperation::Move && !event.internal {
                    rx::enter(cx, this, |cx| {
                        for key in &event.keys { cx.remove(source, key); }
                        cx[source_order].retain(|key| !event.keys.contains(key));
                    });
                }
            });
            let from = if placement == 0 { from.on_reorder(move |cx, event| cx[source_order] = event.apply(&cx[source_order])) }
                else { from.draggable(|_, _| true) };
            let table = Table::new(source_rows).label(TableSample::DraggableFiles).actions_only()
                .row_label(|_, name| Text::data(*name))
                .column(|c| c.view_with_row(TableSample::DragColumn, |_, _, row| {
                    row.drag_handle(TableSample::DragFile(String::from(FILES[*row.key()]))).into()
                }).width(px(56.0)))
                .column(|c| c.text(TableSample::FileName, |_, name| Text::data(*name)).row_header().flex(1.0))
                .drag_and_drop(from);
            let onto = rx::drag::DragAndDrop::new();
            let onto = match placement {
                0 => onto.on_root_drop(move |cx, event| {
                    rx::enter(cx, this, |cx| insert(cx, event.items.keys.clone(), DropTarget::Root));
                })
                    .on_insert(move |cx, event| {
                        let (keys, target) = (event.items.keys.clone(), event.target.clone());
                        rx::enter(cx, this, move |cx| {
                            cx.task(craft_ui::tasks::sleep(200.0), move |cx, ()| insert(cx, keys, target));
                        });
                    }),
                1 => onto.on_item_drop(move |cx, event| {
                    cx[last_drop] = Some(DropTarget::on(event.key));
                    cx[received] = event.items.keys.first().copied();
                }),
                _ => onto.on_root_drop(move |cx, event| {
                    cx[last_drop] = Some(DropTarget::Root);
                    cx[received] = event.items.keys.first().copied();
                }),
            };
            let receiving = Table::new(destination_rows).label(TableSample::ReceivingFiles).selection(picked)
                .row_label(|_, name| Text::data(*name))
                .column(|c| c.text(TableSample::FileName, |_, name| Text::data(*name)).row_header().flex(1.0))
                .drag_and_drop(onto);
            rx::column().child(rx::div().h(px(140.0)).w_full().child(table))
                .child(rx::div().h(px(200.0)).w_full().child(receiving)).into()
        }))
        .child(rx::div().id(Ids::Group).child(rx::text(move |cx| TableSample::SelectedCount(cx[picked].len()))))
        .child(rx::div().id(Ids::DropTarget).child(rx::text(move |cx| match &cx[last_drop] {
            Some(DropTarget::Item(key, DropPosition::Before)) => TableSample::InsertBefore(String::from(FILES[*key])),
            Some(DropTarget::Item(key, DropPosition::After)) => TableSample::InsertAfter(String::from(FILES[*key])),
            Some(DropTarget::Item(key, DropPosition::On)) => TableSample::DropOnFile(String::from(FILES[*key])),
            Some(DropTarget::Root) => TableSample::InsertAtEnd,
            None => TableSample::NoInsertions,
        })))
        .child(rx::div().id(Ids::Count).child(rx::text(move |cx| {
            cx[received].map_or(Text::default(), |key| TableSample::ReceivedFile(String::from(FILES[key])).into())
        })))
        .child(rx::div().id(Ids::Inner).child(rx::text(move |cx| {
            TableSample::DragOrder(cx[destination_order].iter().map(|&key| FILES[key]).collect::<alloc::vec::Vec<_>>().join(", "))
        }))).into()
}

fn table_touch_selection_sample<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    let files = cx.keyed::<usize, &'static str>();
    for (key, name) in ["Games", "Projects", "Reports"].into_iter().enumerate() { cx.insert(files, key, name); }
    let chosen = cx.input(alloc::vec::Vec::<usize>::new());
    let actions = cx.input(0usize);
    let table = Table::new(files).label(TableSample::TouchSelectionFiles)
        .selection(chosen).behavior(rx::collection::Behavior::Replace).select_on_long_press()
        .on_activate(move |cx, _| cx[actions] += 1)
        .row_label(|_, name| TableSample::Row(String::from(*name)))
        .column(|c| c.text(TableSample::FileName, |_, name| Text::data(*name)).row_header().flex(1.0));
    rx::column().w_full().gap_2()
        .child(rx::div().w_full().h(px(180.0)).child(table))
        .child(rx::div().id(Ids::Count).child(rx::text(move |cx| TableSample::SelectedCount(cx[chosen].len()))))
        .child(rx::div().id(Ids::Control).child(rx::text(move |cx| TableSample::FileActions(cx[actions])))).into()
}

#[messages]
pub enum FileKind {
    #[text("Folder")] Folder,
    #[text("Game")] Game,
    #[text("Application")] Application,
    #[text("PDF Document")] PdfDocument,
    #[text("Text Document")] TextDocument,
    #[text("Directory")] Directory,
    #[text("File")] File,
}

#[derive(Clone, PartialEq)]
struct TreeFile {
    name: &'static str,
    kind: FileKind,
    date: &'static str,
    parent: Option<usize>,
}

const TREE_FILES: [TreeFile; 10] = [
    TreeFile { name: "Games", kind: FileKind::Folder, date: "6/7/2023", parent: None },
    TreeFile { name: "Mario Kart", kind: FileKind::Game, date: "8/27/1992", parent: Some(0) },
    TreeFile { name: "Tetris", kind: FileKind::Game, date: "1/27/1988", parent: Some(0) },
    TreeFile { name: "Pac-Man", kind: FileKind::Game, date: "5/22/1980", parent: Some(0) },
    TreeFile { name: "Applications", kind: FileKind::Folder, date: "4/7/2025", parent: None },
    TreeFile { name: "Photoshop", kind: FileKind::Application, date: "2/19/1990", parent: Some(4) },
    TreeFile { name: "Premiere", kind: FileKind::Application, date: "9/24/2003", parent: Some(4) },
    TreeFile { name: "Lightroom", kind: FileKind::Application, date: "10/18/2017", parent: Some(4) },
    TreeFile { name: "2024 Financial Report", kind: FileKind::PdfDocument, date: "12/30/2024", parent: None },
    TreeFile { name: "Job Posting", kind: FileKind::TextDocument, date: "1/18/2025", parent: None },
];

fn table_tree_sample<'b>(cx: &mut rx::Ui<'b>, rtl: bool, mode: rx::Input<'b, u8>) -> rx::View<'b> {
    use alloc::collections::BTreeSet;
    let files = cx.keyed::<usize, TreeFile>();
    for (key, file) in TREE_FILES.into_iter().enumerate() { cx.insert(files, key, file); }
    rx::column().w_full().items_start().gap_2()
        .child(TabBar::new(mode).pill().wrap().w_full().tab(0, TableSample::StartCollapsed)
            .tab(1, TableSample::DefaultExpansion).tab(2, TableSample::ControlledExpansion)
            .tab(3, TableSample::MoveTreeFiles).tab(4, TableSample::NestedDropBoundaries))
        .child(dynamic(move |cx| cx[mode], move |cx, mode| {
            if mode >= 3 { return table_tree_drag_sample(cx, mode == 4, rtl); }
            let applied = cx.input(BTreeSet::from([0usize]));
            let requested = cx.input(BTreeSet::<usize>::new());
            let expansion_changes = cx.input(0usize);
            let chosen = cx.input(alloc::vec::Vec::<usize>::new());
            let selection_changes = cx.input(0usize);
            let tree = TableTree::new(0, |_| TREE_FILES.iter().enumerate().map(|(key, file)| (key, file.parent)).collect());
            let tree = match mode {
                1 => tree.default_expanded([0]),
                2 => tree.expanded(Binding::split(move |cx| cx[applied].clone(), |_, _| {})),
                _ => tree,
            }.on_expanded_change(move |cx, keys| {
                cx[requested] = keys.clone();
                cx[expansion_changes] += 1;
            });
            let selection = Binding::split(move |cx| cx[chosen].clone(), move |cx, keys| {
                cx[chosen] = keys;
                cx[selection_changes] += 1;
            });
            let table = Table::new(files).tree(tree).label(TableSample::FileTree).rtl(rtl).selection(selection)
                .row_label(|_, file| TableSample::Row(String::from(file.name)))
                .column(|c| c.text(TableSample::FileName, |_, file| Text::data(file.name)).row_header().flex(1.0))
                .column(|c| c.text(TableSample::FileType, |_, file| file.kind.clone()).width(px(82.0)))
                .column(|c| c.text(TableSample::FileDate, |_, file| Text::data(file.date)).width(px(92.0)));
            let names = |keys: &mut dyn Iterator<Item = usize>| keys.map(|key| TREE_FILES[key].name).collect::<alloc::vec::Vec<_>>().join(", ");
            let mut contents = rx::column().w_full().items_start().gap_1();
            if mode == 2 {
                contents = contents.child(Button::new(TableSample::ApplyExpansion).outline().on_click(move |cx| cx[applied] = cx[requested].clone()));
            }
            contents.child(Button::new(TableSample::BeforeFileTree).outline())
                .child(rx::div().w_full().h(px(448.0)).child(table))
                .child(rx::div().id(Ids::Inner).child(rx::text(move |cx| TableSample::ExpansionChanges(cx[expansion_changes]))))
                .child(rx::div().id(Ids::Control).child(rx::text(move |cx| Text::data(names(&mut cx[requested].iter().copied())))))
                .child(rx::div().id(Ids::Count).child(rx::text(move |cx| TableSample::TreeSelectionChanges(cx[selection_changes]))))
                .child(rx::div().id(Ids::DropTarget).child(rx::text(move |cx| Text::data(names(&mut cx[chosen].iter().copied()))))).into()
        })).into()
}

fn table_tree_drag_sample<'b>(cx: &mut rx::Ui<'b>, nested: bool, rtl: bool) -> rx::View<'b> {
    use rx::collection::dnd::{DropPosition, DropTarget};
    const FILES: [TreeFile; 7] = [
        TreeFile { name: "Documents", kind: FileKind::Directory, date: "10/20/2025", parent: None },
        TreeFile { name: "Project", kind: FileKind::Directory, date: "8/2/2025", parent: Some(0) },
        TreeFile { name: "Weekly Report", kind: FileKind::File, date: "7/10/2025", parent: Some(1) },
        TreeFile { name: "Budget", kind: FileKind::File, date: "8/20/2025", parent: Some(1) },
        TreeFile { name: "Photos", kind: FileKind::Directory, date: "2/3/2026", parent: None },
        TreeFile { name: "Image 1", kind: FileKind::File, date: "1/23/2026", parent: Some(4) },
        TreeFile { name: "Image 2", kind: FileKind::File, date: "2/3/2026", parent: Some(4) },
    ];
    let files = cx.keyed::<usize, TreeFile>();
    for (key, file) in FILES.into_iter().enumerate() { cx.insert(files, key, file); }
    let structure = cx.input(FILES.iter().enumerate().map(|(key, file)| (key, file.parent)).collect::<alloc::vec::Vec<_>>());
    let drag = rx::drag::DragAndDrop::new().on_move(move |cx, event| {
        let DropTarget::Item(target, position) = event.target else { return };
        let next = {
            let order = &cx[structure];
            let parents = order.iter().copied().collect::<alloc::collections::BTreeMap<_, _>>();
            let descendant_of = |mut key, includes: &dyn Fn(usize) -> bool| {
                while let Some(parent) = parents[&key] {
                    if includes(parent) { return true; }
                    key = parent;
                }
                false
            };
            let dragged = |key| event.keys.contains(&key);
            let moves = |key| dragged(key) || descendant_of(key, &dragged);
            if moves(target) { return; }
            let parent = if position == DropPosition::On { Some(target) } else { parents[&target] };
            let mut remaining = order.iter().copied().filter(|(key, _)| !moves(*key)).collect::<alloc::vec::Vec<_>>();
            let at = remaining.iter().position(|(key, _)| *key == target).expect("target was not moved");
            let insert = if position == DropPosition::Before { at } else {
                at + 1 + remaining[at + 1..].iter().take_while(|(key, _)| descendant_of(*key, &|key| key == target)).count()
            };
            let block = order.iter().copied().filter(|(key, _)| moves(*key)).map(|(key, was)| {
                (key, if descendant_of(key, &dragged) { was } else { parent })
            });
            remaining.splice(insert..insert, block);
            remaining
        };
        cx[structure] = next;
    });
    let tree = TableTree::new(1, move |cx| cx[structure].clone())
        .default_expanded(if nested { alloc::vec![0, 1] } else { alloc::vec![4] });
    let table = Table::new(files).tree(tree).label(TableSample::FileTree).rtl(rtl)
        .selection(cx.input(alloc::vec::Vec::<usize>::new()))
        .row_label(|_, file| TableSample::Row(String::from(file.name)))
        .column(|c| c.view_with_row(TableSample::DragColumn, |_, _, row| {
            row.drag_handle(TableSample::DragFile(String::from(FILES[*row.key()].name))).into()
        }).width(px(48.0)))
        .column(|c| c.text(TableSample::FileName, |_, file| Text::data(file.name)).row_header().flex(1.0))
        .column(|c| c.text(TableSample::FileType, |_, file| file.kind.clone()).width(px(72.0)))
        .column(|c| c.text(TableSample::FileDate, |_, file| Text::data(file.date)).width(px(92.0)))
        .drag_and_drop(drag);
    rx::column().w_full().items_start().gap_1()
        .child(Button::new(TableSample::BeforeFileTree).outline())
        .child(rx::div().w_full().h(px(352.0)).child(table)).into()
}

fn table_spans_sample<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    let fruit = cx.keyed::<u32, Fruit>();
    stock_fruit(cx, fruit);
    let table = Table::new(fruit).label(TableSample::Fruit).id(Ids::Group)
        .row_label(|_, item| TableSample::Row(craft_ui::strings::text(&item.name)))
        .column(|c| c.text(TableSample::FruitColumn, |_, item: &Fruit| Text::from(item.name.clone()))
            .width(px(72.0)).row_header().span_columns(|key| match key { 3 => 4, 4 => 3, _ => 1 }))
        .column(|c| c.text(TableSample::Bin, |_, item: &Fruit| TableSample::FruitBin(craft_ui::strings::text(&item.name)))
            .width(px(64.0)).span_columns(|key| if *key == 1 { 2 } else { 1 }))
        .column(|c| c.text(TableSample::Aisle, |_, item: &Fruit| TableSample::FruitAisle(craft_ui::strings::text(&item.name)))
            .width(px(64.0)))
        .column(|c| c.text(TableSample::Cost, |_, item: &Fruit| TableSample::FruitCost(craft_ui::strings::text(&item.name)))
            .width(px(64.0)));
    rx::column().gap_2().items_start().w_full()
        .child(Button::new(TableSample::Before).outline())
        .child(rx::div().w_full().h(px(220.0)).child(table)).into()
}

fn fruit_table<'b>(inventory: impl rx::Shown<'b, u32, Fruit> + 'b, numbered: bool, cell_focus: bool) -> Table<'b, u32, Fruit> {
    use craft_ui::rx::collection::FocusMode;
    let table = Table::new(inventory).label(TableSample::Fruit).id(Ids::Group)
        .row_label(|_, item| TableSample::Row(craft_ui::strings::text(&item.name)))
        .column(move |c| c.text(TableSample::FruitColumn, move |_, item: &Fruit| {
            if numbered { Text::from(TableSample::NamedFruit(craft_ui::strings::text(&item.name))) } else { Text::from(item.name.clone()) }
        }).width(px(140.0)).sort_by_key(|item| craft_ui::strings::text(&item.name)))
        .column(|c| c.text(TableSample::InventoryColumn, |_, item: &Fruit| item.inventory.clone()).width(px(120.0)));
    let table = if cell_focus { table.focus_mode(FocusMode::Cell) } else { table };
    if numbered { table.search_text(|_, item| Text::from(item.name.clone())) } else { table }
}

fn table_keyboard_sample<'b>(cx: &mut rx::Ui<'b>, sample: u8, cell_focus: bool, empty: rx::Input<'b, bool>) -> rx::View<'b> {
    if sample == 4 {
        let opened = cx.input(false);
        return rx::column().items_start()
            .child(Button::new(TableSample::OpenChooser).on_click(move |cx| cx[opened] = true))
            .child(Dialog::new(opened).title(TableSample::ChooseFruit).content(move |cx| {
                let fruit = cx.keyed::<u32, Fruit>();
                stock_fruit(cx, fruit);
                let chosen = cx.input(Some(1u32));
                rx::column().gap_2().child(Button::new(TableSample::Before))
                    .child(rx::div().w_full().h(px(220.0)).child(fruit_table(fruit, false, cell_focus).selection(chosen).disallow_empty())).into()
            })).into();
    }
    let fruit = cx.keyed::<u32, Fruit>();
    if sample != 6 { stock_fruit(cx, fruit); }
    let inventory = cx.filter(fruit, move |cx, _| !cx[empty]);
    let (loading, loaded) = (cx.input(sample >= 5), cx.input(sample != 6));
    let checked = cx.input(alloc::vec::Vec::<u32>::new());
    let make_table = move || {
        let table = fruit_table(inventory, sample == 2, cell_focus);
        if sample >= 5 { table.checked(checked).loading(move |cx| cx[loading]).empty(TableSample::NoFruit).page_size(4) } else { table }
    };
    let before = if sample == 3 {
        Button::new(TableSample::ScheduleRemoval).on_click(move |cx| {
            cx.task(craft_ui::tasks::sleep(2600.0), move |cx, ()| { cx.remove(fruit, &2); });
        })
    } else { Button::new(TableSample::Before) };
    let mut panel = rx::column().gap_2().items_start().w_full().child(before.outline())
        .child(rx::div().w_full().h(px(220.0)).child(make_table()));
    if sample >= 5 {
        panel = panel.child(rx::div().id(Ids::Count).child(rx::text(move |cx| M::CheckedCount(cx[checked].len()))))
            .child(rx::show(move |cx| !cx[loaded]).then(move |_| Button::new(TableSample::LoadFruit)
                .on_click(move |cx| cx.task(craft_ui::tasks::sleep(900.0), move |cx, ()| {
                    stock_fruit(cx, fruit);
                    cx[loaded] = true;
                    cx[loading] = false;
                })).into()))
            .child(rx::show(move |cx| cx[loaded]).then(move |_| Button::new(TableSample::FinishLoading)
                .on_click(move |cx| cx[loading] = false).into()))
            .child(Button::new(TableSample::LoadAnotherPage).on_click(move |cx| cx[loading] = true));
    }
    panel.into()
}

pub(super) const BADGE: Spec = Spec {
    group: Group::Display, title: M::BadgeStory, name: "Badge", key: "badge count notification dot", icon: GalleryIcon::Badge, about: M::BadgeAbout,
    parts: badge,
};

fn badge<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let count = cx.input(3usize);
    let dot = cx.input(false);
    let canvas = rx::row().gap_6().items_center().p_4()
        .child(dynamic(move |cx| cx[dot], move |_, dot| {
            let b = Badge::new().count(move |cx| cx[count]).max(9).child(Button::blank().icon(IconName::Bell).tooltip(M::InboxStr).ghost());
            if dot { b.dot().into() } else { b.into() }
        }))
        .child(Button::new(M::AddMessage).outline().on_click(move |cx| cx[count] += 4))
        .into();
    let code = cx.derive(move |cx| format!("Badge::new().count(move |cx| cx[unread]).max(9){}\n    .child(Button::blank().icon(IconName::Bell).tooltip(\"Inbox\").ghost())", if cx[dot] { ".dot()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(dot, Arg::Dot)] }
}

pub(super) const SEPARATOR: Spec = Spec {
    group: Group::Display, title: M::SeparatorStory, name: "Separator", key: "separator divider rule line", icon: GalleryIcon::Separator, about: M::SeparatorAbout,
    parts: separator,
};

fn separator<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (vertical, dashed, decorative) = (cx.input(false), cx.input(false), cx.input(false));
    let canvas = rx::div().w_full().max_w(px(320.0)).child(dynamic(move |cx| (cx[vertical], cx[dashed], cx[decorative]), move |_, (vertical, dashed, decorative)| {
        let line = if vertical { Separator::vertical() } else { Separator::horizontal() }.id(Ids::Subject);
        let line = if dashed { line.dashed() } else { line };
        let line = if decorative { line.decorative() } else { line };
        let (a, b) = (rx::div().text_sm().child(rx::label(M::Above)), rx::div().text_sm().child(rx::label(M::Below)));
        if vertical { rx::row().gap_3().h(px(40.0)).items_center().child(a).child(line).child(b).into() } else { rx::column().gap_3().child(a).child(line).child(b).into() }
    })).into();
    let code = cx.derive(move |cx| format!("Separator::{}(){}{}", if cx[vertical] { "vertical" } else { "horizontal" }, if cx[dashed] { ".dashed()" } else { "" }, if cx[decorative] { ".decorative()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(vertical, Arg::Vertical), bool_arg(dashed, Arg::Dashed), bool_arg(decorative, Arg::Decorative)] }
}

pub(super) const SKELETON: Spec = Spec {
    group: Group::Display, title: M::SkeletonStory, name: "Skeleton", key: "skeleton loading placeholder shimmer", icon: GalleryIcon::Skeleton, about: M::SkeletonAbout,
    parts: skeleton_story,
};

fn skeleton_story<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let loading = cx.input(true);
    let canvas = rx::row().gap_3().items_center().w_full().max_w(px(320.0))
        .child(rx::show(move |cx| cx[loading]).then_element(|_| rx::row().gap_3().items_center().w_full()
            .child(skeleton().size(craft_ui::style::Axes::BOTH, px(40.0)).rounded_full())
            .child(rx::column().gap_2().flex_1().child(skeleton().h(px(12.0)).w_full()).child(skeleton().h(px(12.0)).w(px(120.0))))))
        .child(rx::show(move |cx| !cx[loading]).then_element(|_| rx::row().gap_3().items_center()
            .child(Avatar::new().name(M::AdaLovelace)).child(rx::div().text_sm().child(rx::label(M::Loaded)))))
        .into();
    let code = cx.derive(move |cx| String::from(if cx[loading] {
        "row().gap_3().items_center().w_full()\n    .child(skeleton().size(Axes::BOTH, px(40.0)).rounded_full())\n    .child(column().gap_2().flex_1()\n        .child(skeleton().h(px(12.0)).w_full())\n        .child(skeleton().h(px(12.0)).w(px(120.0))))"
    } else {
        "row().gap_3().items_center()\n    .child(Avatar::new().name(\"Ada Lovelace\"))\n    .child(label(\"Ada Lovelace, mathematician\"))"
    }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(loading, Arg::Loading)] }
}

pub(super) const EMPTY: Spec = Spec {
    group: Group::Display, title: M::EmptyStory, name: "Empty", key: "empty state nothing placeholder", icon: GalleryIcon::Empty, about: M::EmptyAbout,
    parts: empty,
};

fn empty<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let composing = cx.input(false);
    let canvas = rx::column().gap_3().w_full().max_w(px(360.0))
        .child(Empty::new().media(rx::icon(IconName::Inbox)).title(M::NoMessages).description(M::NoMessagesYet)
            .action(Button::new(M::Compose).primary().on_click(move |cx| cx[composing] = true)))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| if cx[composing] { M::Composing } else { M::Waiting })))
        .into();
    let code = cx.derive(|_| String::from("Empty::new()\n    .media(icon(IconName::Inbox))\n    .title(\"No messages\")\n    .description(\"When someone writes to you, it shows here.\")\n    .action(Button::new(\"Compose\").primary())"));
    Parts { canvas, code, controls: alloc::vec![] }
}

pub(super) const DESCRIPTION_LIST: Spec = Spec {
    group: Group::Display, title: M::DescriptionListStory, name: "Description list", key: "description list details key value", icon: GalleryIcon::DescriptionList, about: M::DescriptionListAbout,
    parts: description_list,
};

fn description_list<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (vertical, bordered, columns) = (cx.input(false), cx.input(true), cx.input(1u8));
    let canvas = rx::div().w_full().max_w(px(520.0)).child(dynamic(move |cx| (cx[vertical], cx[bordered], cx[columns]), move |_, (vertical, bordered, columns)| {
        let d = DescriptionList::new().columns(columns as usize + 1).bordered(bordered)
            .item(M::NameLabel, rx::label(M::AdaLovelace), 1).item(M::BornLabel, rx::label(Text::data(String::from("1815"))), 1).item(M::KnownFor, rx::label(M::FirstProgram), 1);
        if vertical { d.vertical().into() } else { d.into() }
    })).into();
    let code = cx.derive(move |cx| format!("DescriptionList::new().columns({}).bordered({}){}\n    .item(\"Name\", label(\"Ada Lovelace\"), 1)\n    .item(\"Born\", label(\"1815\"), 1)\n    .item(\"Known for\", label(\"The first program\"), 1)",
        cx[columns] + 1, cx[bordered], if cx[vertical] { ".vertical()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![choice(columns, Arg::Columns, &[M::One, M::Two, M::Three]), bool_arg(vertical, Arg::Vertical), bool_arg(bordered, Arg::Bordered)] }
}

pub(super) const CAROUSEL: Spec = Spec {
    group: Group::Display, title: M::CarouselStory, name: "Carousel", key: "carousel slides slideshow gallery swipe", icon: GalleryIcon::Carousel, about: M::CarouselAbout,
    parts: carousel,
};

fn carousel<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let index = cx.input(0usize);
    let (vertical, looping) = (cx.input(false), cx.input(false));
    let canvas = rx::column().gap_3().w_full().max_w(px(360.0))
        .child(dynamic(move |cx| (cx[vertical], cx[looping]), move |_, (vertical, looping)| {
            let mut carousel = Carousel::new(index).label(M::Places)
                .slide(slide(M::Mountains, 0x4f46e5)).slide(slide(M::Lakes, 0x0e7490)).slide(slide(M::Forests, 0x15803d));
            if vertical { carousel = carousel.vertical(); }
            if looping { carousel = carousel.looping(); }
            rx::div().id(Ids::Subject).w_full().h(px(200.0)).child(carousel).into()
        }))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| M::OnSlide(cx[index] + 1))))
        .into();
    let code = cx.derive(move |cx| format!("Carousel::new(index).label(\"Places\"){}{}\n    .slide(mountains)\n    .slide(lakes)\n    .slide(forests)",
        if cx[vertical] { ".vertical()" } else { "" }, if cx[looping] { ".looping()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(vertical, Arg::Vertical), bool_arg(looping, Arg::Looping)] }
}

/// A carousel's slide: a name on a color.
fn slide<'b>(name: M, color: u32) -> rx::Element<'b> {
    rx::div().size_full().items_center().justify_center().rounded_lg().bg(rgb(color)).text_color(rgb(0xffffff)).text_xl().font_semibold().child(rx::label(name))
}

pub(super) const CHART: Spec = Spec {
    group: Group::Display, title: M::ChartStory, name: "Chart", key: "chart graph bar line area pie radar sankey plot", icon: GalleryIcon::Chart, about: M::ChartAbout,
    parts: chart,
};

/// A week's visits, by day.
const WEEK: [(M, f32); 5] = [(M::Mon, 12.0), (M::Tue, 18.0), (M::Wed, 9.0), (M::Thu, 22.0), (M::Fri, 15.0)];

fn chart<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let kind = cx.input(0u8);
    let canvas = rx::div().id(Ids::Subject).w_full().max_w(px(420.0)).h(px(240.0)).child(dynamic(move |cx| cx[kind], move |_, kind| match kind {
        0 => Chart::bars(|_| WEEK.to_vec()).into(),
        1 => Chart::lines(|_| WEEK.to_vec()).into(),
        2 => Chart::areas(|_| WEEK.to_vec()).into(),
        3 => Chart::pies(|_| WEEK.to_vec()).inner_radius(0.5).into(),
        4 => Chart::radars(|_| WEEK.to_vec()).into(),
        _ => Sankey::new(|_| alloc::vec![(M::Visits, M::Signups, 40.0f32), (M::Visits, M::Left, 60.0), (M::Signups, M::Paid, 12.0)], |_, n: &M| n.clone()).into(),
    })).into();
    let code = cx.derive(move |cx| String::from(match cx[kind] {
        0 => "Chart::bars(|_| week())", 1 => "Chart::lines(|_| week())", 2 => "Chart::areas(|_| week())",
        3 => "Chart::pies(|_| week()).inner_radius(0.5)", 4 => "Chart::radars(|_| week())",
        _ => "Sankey::new(|_| vec![\n    (\"Visits\", \"Sign-ups\", 40.0),\n    (\"Visits\", \"Left\", 60.0),\n    (\"Sign-ups\", \"Paid\", 12.0),\n], |_, name| name.clone())",
    }));
    Parts { canvas, code, controls: alloc::vec![choice(kind, Arg::Kind, &[M::Bars, M::Lines, M::Areas, M::Pie, M::Radar, M::Flow])] }
}

pub(super) const MARKDOWN: Spec = Spec {
    group: Group::Display, title: M::MarkdownStory, name: "Markdown", key: "markdown commonmark gfm rich text document prose readme", icon: GalleryIcon::Markdown, about: M::MarkdownAbout,
    parts: markdown,
};

fn markdown<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let source = cx.translated_input(M::MarkdownSample);
    let opened = cx.input(None::<String>);
    let selection = cx.input(craft_ui::markdown::Selection::new());
    // Streaming: the marks the document ends in shown closed, and the
    // source cut mid-way, as a document arriving shows partway in.
    let (close_partial, cut) = (cx.input(true), cx.input(false));
    // The sample's picture, drawn here and freed with the story.
    let picture = gradient(320, 96);
    cx.on_cleanup(move |_| craft_ui::image::remove(picture));
    let args = move |cx: &rx::Ctx<'b>| (cx[close_partial], cx[cut].then(|| half(&cx[source])));
    let canvas = rx::column().gap_3().w_full().max_w(px(560.0))
        .child(dynamic(args, move |_, (close, cut)| {
            let images = move |url: &str| (url == "gradient.png").then_some(picture);
            let doc = match cut { Some(part) => Markdown::new(Binding::Own(part)), None => Markdown::new(source) };
            rx::div().id(Ids::Subject).w_full().child(doc.label(M::MarkdownStory).images(images).close_partial(close).selection(selection)
                .on_link(move |cx, url| cx[opened] = Some(String::from(url)))).into()
        }))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| match &cx[opened] { Some(url) => rx::Text::from(M::OpenedFile(url.clone())), None => rx::Text::from(M::NoLinkYet) })))
        .child(rx::row().gap_2().items_center().flex_wrap()
            // The app sets the selection too: the title's words.
            .child(Button::new(M::SelectTitle).outline().with_size(Size::Small).on_click(move |cx| cx[selection].select_in_run(0, 0..13)))
            .child(rx::div().id(Ids::Count).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| match cx[selection].text() { Some(t) => M::SelectedText(String::from(t)), None => M::NothingSelected }))))
        .into();
    let code = cx.derive(move |cx| format!("Markdown::new({}).label(\"Markdown\")\n    .close_partial({})\n    .selection(selection) // a drag, a double or triple click; or the app\n    .images(|url| pictures.get(url).copied())\n    .on_link(|cx, url| open(url))",
        if cx[cut] { "Binding::Own(half(&source))" } else { "source" }, cx[close_partial]));
    let field = rx::components::TextInput::new(source).multiline(8).label(Arg::Source.label()).id(Arg::Source);
    Parts { canvas, code, controls: alloc::vec![ArgControl::new(Arg::Source, field), bool_arg(close_partial, Arg::ClosePartial), bool_arg(cut, Arg::Cut)] }
}

/// The first half of `text`, cut at a character's start.
fn half(text: &str) -> String {
    let mut at = text.len() / 2;
    while !text.is_char_boundary(at) { at -= 1; }
    String::from(&text[..at])
}

/// A picture of `w` × `h` pixels, blue at the left to violet at the right.
fn gradient(w: u32, h: u32) -> craft_ui::image::ImageId {
    let (from, to) = ([37.0f32, 99.0, 235.0], [147.0f32, 51.0, 234.0]);
    let mut rgba = alloc::vec::Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..h {
        for x in 0..w {
            let t = x as f32 / (w.max(2) - 1) as f32;
            for c in 0..3 { rgba.push((from[c] + (to[c] - from[c]) * t) as u8); }
            rgba.push(255);
        }
    }
    craft_ui::image::add(w, h, rgba)
}


pub(super) const DIFF_VIEW: Spec = Spec {
    group: Group::Display, title: M::DiffViewStory, name: "DiffView", key: "diff view changes compare unified side by side patch review moved", icon: GalleryIcon::DiffView, about: M::DiffViewAbout,
    parts: diff_view,
};

/// The changes the story shows: a real one from this repository (the
/// highlighter's colors split from its tokenizer, so craft_syntax's tokens
/// can be drawn too) and a JSON one with a moved key.
const DIFF_SAMPLES: [(craft_ui::highlight::Language, &str, &str); 2] = [
    (craft_ui::highlight::Language::Rust, include_str!("samples/highlight_before.rs.txt"), include_str!("samples/highlight_after.rs.txt")),
    (craft_ui::highlight::Language::Json, include_str!("samples/config_before.json.txt"), include_str!("samples/config_after.json.txt")),
];

fn diff_view<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::highlight::Language;
    let (layout, structural, language, sample, live_edit) = (cx.input(0u8), cx.input(true), cx.input(0u8), cx.input(0u8), cx.input(false));
    let language_of = move |language: u8, sample: u8| match language { 1 => Language::Rust, 2 => Language::Json, 3 => Language::Plain, _ => DIFF_SAMPLES[sample as usize].0 };
    let canvas = rx::column().gap_3().w_full()
        .child(dynamic(move |cx| (cx[structural], cx[language], cx[sample], cx[live_edit]), move |cx, (structural, language, sample, live_edit)| {
            let (_, before, after) = DIFF_SAMPLES[sample as usize];
            let (before, after) = (cx.input(String::from(before)), cx.input(String::from(after)));
            let mode = Binding::split(move |cx| if cx[layout] == 1 { DiffMode::SideBySide } else { DiffMode::Unified }, move |cx, m| cx[layout] = (m == DiffMode::SideBySide) as u8);
            let view = DiffView::new(before, after).mode(mode).language(language_of(language, sample)).structural(structural).live(live_edit).rows(18);
            rx::div().id(Ids::Subject).w_full().child(view).into()
        }))
        .into();
    let code = cx.derive(move |cx| {
        let lang = match language_of(cx[language], cx[sample]) { Language::Rust => "Rust", Language::Json => "Json", _ => "Plain" };
        let mut code = format!("let mode = cx.input(DiffMode::{});\nDiffView::new(before, after)\n    .mode(mode)\n    .language(Language::{lang})", if cx[layout] == 1 { "SideBySide" } else { "Unified" });
        code += &format!("\n    .structural({})", cx[structural]);
        code += &format!("\n    .live({})", cx[live_edit]);
        code + "\n    .rows(18)"
    });
    Parts { canvas, code, controls: alloc::vec![
        choice(layout, Arg::DiffLayout, &[M::DiffUnified, M::DiffSideBySide]),
        choice(sample, Arg::Sample, &[M::SampleRust, M::SampleJson]),
        choice(language, Arg::Language, &[M::LangOfSample, M::LangRust, M::LangJson, M::LangPlain]),
        // Plain text has no structure.
        bool_arg(structural, Arg::Structural).when(move |cx| cx[language] != 3),
        bool_arg(live_edit, Arg::LiveEdit),
    ] }
}
