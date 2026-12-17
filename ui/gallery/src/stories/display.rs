//! The display stories.

use alloc::format;
use alloc::string::String;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::{AlertVariant, IconName, Size};
use crate::round;
use super::{Spec, Case, Group, Parts, Ids, Arg, M, live, choice, text_arg, bool_arg, quoted, code_says, C, Side, s, see};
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

/// The progress variants, by the order of the variant control.
const PROGRESS_VARIANTS: [(ProgressVariant, &str); 4] = [(ProgressVariant::Default, "Default"), (ProgressVariant::Success, "Success"), (ProgressVariant::Warning, "Warning"), (ProgressVariant::Danger, "Danger")];

fn progress<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let value = cx.input(64.0f32);
    let variant = cx.input(0u8);
    let canvas = rx::div().w_full().max_w(px(360.0)).gap_2()
        .child(rx::row().justify_between().text_sm().child(rx::label(M::Progress)).child(rx::div().font_semibold().child(rx::text(move |cx| M::Percent(round(cx[value]) as u32)))))
        .child(live(move |cx| cx[variant], move |_, variant| Progress::new(move |cx| Some(cx[value])).label(M::Progress).variant(PROGRESS_VARIANTS[variant as usize].0).into()))
        .into();
    let code = cx.derive(move |cx| {
        let variant = match cx[variant] { 0 => String::new(), v => format!("\n    .variant(ProgressVariant::{})", PROGRESS_VARIANTS[v as usize].1) };
        format!("Progress::new(move |cx| cx[done]).label(M::Progress){variant} // {:.0}", cx[value])
    });
    Parts { canvas, code, controls: alloc::vec![
        (Arg::Value, Slider::new(value).range(0.0, 100.0).label(Arg::Value.label()).id(Arg::Value).into()),
        choice(variant, Arg::Variant, &[M::DefaultTone, M::Success, M::Warning, M::Danger]),
    ] }
}

const PROGRESS_CASES: &[Case] = &[
    Case { name: "Value", steps: || [
        vec![
            see("Done as far as 64%").check(C::shows("64%")),
            s("click:#Arg::Value", "Take the value's slider"),
            s("key:End", "Finish it").check(C::shows("100%")),
            s("key:Home", "Start over").check(C::shows("0%")),
        ],
        code_says(&["cx[done]).label(M::Progress) // 0"]),
    ].concat() },
    Case { name: "Variant", steps: || [
        vec![
            s("click:Success", "Done well").check(C::selected("Success")),
            s("click:Danger", "Running out").check(C::selected("Danger")).check(C::shows("64%")),
        ],
        code_says(&[".variant(ProgressVariant::Danger)"]),
    ].concat() },
];

pub(super) const SPINNER: Spec = Spec {
    group: Group::Display, title: M::Spinner, name: "Spinner", key: "spinner loading busy", icon: IconName::Loader, about: M::SpinnerAbout,
    parts: spinner, cases: SPINNER_CASES,
};

/// The spinner variants, by the order of the variant control.
const SPINNER_VARIANTS: [(SpinnerVariant, &str); 5] = [(SpinnerVariant::Arc, "Arc"), (SpinnerVariant::Dots, "Dots"), (SpinnerVariant::Braille, "Braille"), (SpinnerVariant::BrailleCounter, "BrailleCounter"), (SpinnerVariant::Ellipsis, "Ellipsis")];

fn spinner<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let variant = cx.input(0u8);
    let paused = cx.input(false);
    let canvas = live(move |cx| cx[variant], move |_, variant| {
        rx::div().id(Ids::Subject).child(Spinner::new().variant(SPINNER_VARIANTS[variant as usize].0).paused(move |cx| cx[paused])).into()
    });
    let code = cx.derive(move |cx| format!("Spinner::new().variant(SpinnerVariant::{}){}", SPINNER_VARIANTS[cx[variant] as usize].1, if cx[paused] { "\n    .paused(|_| true)" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![
        choice(variant, Arg::Variant, &[M::Arc, M::Dots, M::Braille, M::BrailleCounter, M::EllipsisFrames]),
        bool_arg(paused, Arg::Paused),
    ] }
}

const SPINNER_CASES: &[Case] = &[
    Case { name: "Variant", steps: || [
        vec![
            see("A busy arc, read as loading").check(C::shows("@Loading")),
            s("click:Braille", "Text frames").check(C::selected("Braille")),
            s("click:Dots", "Three dots").check(C::selected("Dots")).check(C::shows("@Loading")),
        ],
        code_says(&["SpinnerVariant::Dots"]),
    ].concat() },
    Case { name: "Braille counter", steps: || [
        vec![s("click:Braille counter", "A braille cell counting through its patterns").check(C::selected("Braille counter")).check(C::shows("@Loading"))],
        code_says(&["SpinnerVariant::BrailleCounter"]),
    ].concat() },
    Case { name: "Pause", steps: || [
        vec![s("click:#Arg::Paused", "Hold it still").check(C::checked("#Arg::Paused", true))],
        code_says(&[".paused(|_| true)"]),
    ].concat() },
];

pub(super) const ALERT: Spec = Spec {
    group: Group::Display, title: M::Alert, name: "Alert", key: "alert", icon: IconName::TriangleAlert, about: M::AlertAbout,
    parts: alert, cases: ALERT_CASES,
};

fn alert<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    const VARIANTS: [(AlertVariant, &str); 5] = [(AlertVariant::Info, "Info"), (AlertVariant::Success, "Success"), (AlertVariant::Warning, "Warning"), (AlertVariant::Error, "Error"), (AlertVariant::Neutral, "Neutral")];
    let variant = cx.input(0u8);
    let title = cx.input(String::from("Heads up"));
    let icon = cx.input(true);
    let dismissible = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| (cx[variant], cx[title].clone(), cx[icon], cx[dismissible]);
    let canvas = rx::div().w_full().max_w(px(480.0)).child(live(args, |_, (variant, title, icon, dismissible)| {
        let mut alert = Alert::new(VARIANTS[variant as usize].0, M::AlertAbout).title(Text::data(title));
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
    Case { name: "Close", steps: || vec![
        s("click:#Arg::Dismissible", "Let it be closed").check(C::shows("@Dismiss")),
        s("click:@Dismiss", "Close it").check(C::hides("@Dismiss")),
    ] },
    Case { name: "Neutral, without its icon", steps: || [
        vec![
            s("click:Neutral", "A plain note").check(C::selected("Neutral")),
            s("click:#Arg::Icon", "Drop its icon"),
        ],
        code_says(&["AlertVariant::Neutral", ".no_icon()"]),
    ].concat() },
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
    let combo = cx.input(false);
    let canvas = live(move |cx| (cx[keys].clone(), cx[combo]), |_, (keys, combo)| {
        let shortcut = craft_ui::keymap::Shortcut::parse(&keys).ok();
        let kbd = match (shortcut, combo) {
            (Some(s), true) => Kbd::combo(s.caps().into_iter().map(Text::data)),
            (s, _) => Kbd::new(Text::data(s.map(|s| s.symbols()).unwrap_or(keys))),
        };
        rx::div().id(Ids::Subject).child(kbd).into()
    });
    let code = cx.derive(move |cx| if cx[combo] {
        format!("Kbd::combo(shortcut!({}).caps())", quoted(&cx[keys]))
    } else {
        format!("Kbd::new(shortcut!({}).symbols())", quoted(&cx[keys]))
    });
    Parts { canvas, code, controls: alloc::vec![text_arg(keys, Arg::Keys), bool_arg(combo, Arg::Combo)] }
}

const KBD_CASES: &[Case] = &[
    Case { name: "Edit the keys", steps: || vec![
        see("The keys of the shortcut").check(C::contains("#Ids::Subject", "P")),
        s("click:#Arg::Keys", "Put the caret in the keys"),
        s("key:End", "Go to their end"),
        s("key:Backspace", "Take off the last key"),
        s("type:k", "Type another").check(C::contains("#Ids::Subject", "K")),
    ] },
    Case { name: "Keys one by one", steps: || [
        vec![s("click:#Arg::Combo", "A cap for each key").check(C::checked("#Arg::Combo", true)).check(C::contains("#Ids::Subject", "P"))],
        code_says(&["Kbd::combo(", ".caps())"]),
    ].concat() },
];

pub(super) const TYPOGRAPHY: Spec = Spec {
    group: Group::Display, title: M::Typography, name: "Typography", key: "typography heading text paragraph quote", icon: IconName::Bold, about: M::TypographyAbout,
    parts: typography, cases: TYPOGRAPHY_CASES,
};

/// The kinds, by the order of the kind control: each one's constructor.
const KINDS: [&str; 9] = ["h1", "h2", "h3", "h4", "paragraph", "lead", "small", "blockquote", "code"];

fn typography<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::components::{TextKind, TextTone};
    let text = cx.input(String::from("The quick brown fox jumps over the lazy dog"));
    let kind = cx.input(1u8);
    let tone = cx.input(0u8);
    let truncate = cx.input(false);
    let bold = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| (cx[text].clone(), cx[kind], cx[tone], cx[truncate], cx[bold]);
    let canvas = rx::div().w_full().max_w(px(480.0)).id(Ids::Subject).child(live(args, |_, (text, kind, tone, truncate, bold)| {
        let kinds = [TextKind::H1, TextKind::H2, TextKind::H3, TextKind::H4, TextKind::Paragraph, TextKind::Lead, TextKind::Small, TextKind::Blockquote, TextKind::Code];
        let mut t = Typography::new(kinds[kind as usize], Text::data(text));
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

const TYPOGRAPHY_CASES: &[Case] = &[
    Case { name: "Kind and tone", steps: || [
        vec![
            see("A section's heading").check(C::shows("The quick brown fox jumps over the lazy dog")),
            s("click:H1", "Make it the page's title").check(C::selected("H1")),
            s("click:Danger", "In the danger tone").check(C::selected("Danger")).check(C::painted("#Ids::Subject", ColorToken::Danger)),
            s("click:Quote", "Set it as a quote").check(C::selected("Quote")),
        ],
        code_says(&["Typography::blockquote(", ".danger()"]),
    ].concat() },
    Case { name: "Muted and accent tones", steps: || vec![
        see("In the text's own color").check(C::unpainted("#Ids::Subject", ColorToken::MutedForeground)),
        s("click:Muted", "In the muted tone").check(C::painted("#Ids::Subject", ColorToken::MutedForeground)),
        s("click:Accent", "In the accent tone").check(C::painted("#Ids::Subject", ColorToken::LinkForeground)).check(C::unpainted("#Ids::Subject", ColorToken::MutedForeground)),
    ] },
    Case { name: "Edit the text", steps: || vec![
        s("click:#Arg::Text", "Put the caret in the text"),
        s("key:End", "Go to its end"),
        s("type:!", "Type more").check(C::shows("The quick brown fox jumps over the lazy dog!")),
        s("key:Backspace", "Delete it again").check(C::shows("The quick brown fox jumps over the lazy dog")),
    ] },
    Case { name: "Code, in bold", steps: || [
        vec![
            s("click:Inline code", "Set it as code").check(C::selected("Inline code")),
            s("click:#Arg::Bold", "In bold").check(C::checked("#Arg::Bold", true)),
        ],
        code_says(&["Typography::code(", ".bold()"]),
    ].concat() },
];

pub(super) const TOAST: Spec = Spec {
    group: Group::Display, title: M::ToastStory, name: "Toast", key: "toast notification snackbar", icon: IconName::Bell, about: M::ToastAbout,
    parts: toast, cases: TOAST_CASES,
};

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
    let canvas = rx::column().gap_3().items_start()
        // The toast's Undo runs from its toaster, here, up.
        .on(Trash::Undo, move |cx, _| cx[undone] += 1)
        // A toaster per corner: the button and its toasts, built again
        // as the corner changes.
        .child(live(move |cx| cx[corner], move |cx, corner| {
            let toasts = Toasts::new(cx);
            rx::column().gap_3().items_start()
                .child(Button::new(M::ShowToast).on_click(move |cx| {
                    let mut n = Notification::success(M::MovedToTrash);
                    if cx[action] { n = n.action(M::UndoIt, Trash::Undo); }
                    if !cx[icon] { n = n.no_icon(); }
                    toasts.push(cx, n);
                }))
                .child(toaster_at(toasts, CORNERS[corner as usize].0))
                .into()
        }))
        .child(rx::div().id(Ids::Subject).text_sm().child(rx::text(move |cx| M::Undone(cx[undone]))))
        .into();
    let code = cx.derive(move |cx| format!(
        "toasts.push(cx, Notification::success(\"Moved to trash\"){}{});\ntoaster_at(toasts, ToastPosition::{})",
        if cx[action] { "\n    .action(\"Undo\", Trash::Undo)" } else { "" },
        if cx[icon] { "" } else { "\n    .no_icon()" },
        CORNERS[cx[corner] as usize].1,
    ));
    Parts { canvas, code, controls: alloc::vec![
        choice(corner, Arg::Position, &[M::BottomRight, M::BottomLeft, M::TopRight, M::TopLeft]),
        bool_arg(action, Arg::Action),
        bool_arg(icon, Arg::Icon),
    ] }
}

/// The first toast shown since the corner was last picked.
const FIRST_TOAST: &str = "#Ids::Stage / Part::Toaster / ToastId::Auto(1)";

const TOAST_CASES: &[Case] = &[
    Case { name: "Show and undo", steps: || vec![
        s("click:Show toast", "Show a toast").check(C::shows("Moved to trash")),
        s("click:Undo", "Undo from it").check(C::text("#Ids::Subject", "Undone: 1")).check(C::hides("Moved to trash")),
    ] },
    Case { name: "Corner", steps: || [
        vec![
            s("click:Show toast", "At the bottom right first").check(C::near(FIRST_TOAST, Side::Bottom)).check(C::near(FIRST_TOAST, Side::Right)),
            s("click:Top left", "Show toasts at the top left").check(C::selected("Top left")),
            s("click:Show toast", "Show one there").check(C::near(FIRST_TOAST, Side::Top)).check(C::near(FIRST_TOAST, Side::Left)),
        ],
        code_says(&["ToastPosition::TopLeft"]),
    ].concat() },
    Case { name: "Other corners", steps: || [
        vec![
            s("click:Bottom left", "At the bottom left").check(C::selected("Bottom left")),
            s("click:Show toast", "Show one there").check(C::near(FIRST_TOAST, Side::Bottom)).check(C::near(FIRST_TOAST, Side::Left)),
            s("click:Top right", "At the top right").check(C::selected("Top right")),
            s("click:Show toast", "Show one there").check(C::near(FIRST_TOAST, Side::Top)).check(C::near(FIRST_TOAST, Side::Right)),
        ],
        code_says(&["ToastPosition::TopRight"]),
    ].concat() },
    Case { name: "Without its icon", steps: || [
        vec![
            s("click:Show toast", "With its icon, in the success color").check(C::painted(FIRST_TOAST, ColorToken::Success)),
            s("click:#Arg::Icon", "No icon").check(C::checked("#Arg::Icon", false)),
            s("click:Show toast", "Show one without").check(C::unpainted("#Ids::Stage / Part::Toaster / ToastId::Auto(2)", ColorToken::Success)),
        ],
        code_says(&[".no_icon()"]),
    ].concat() },
    Case { name: "Without its button", steps: || vec![
        s("click:#Arg::Action", "No undo button").check(C::checked("#Arg::Action", false)),
        s("click:Show toast", "Show a toast").check(C::shows("Moved to trash")).check(C::hides("Undo")),
    ] },
];

pub(super) const TABLE: Spec = Spec {
    group: Group::Display, title: M::TableStory, name: "Table", key: "table data grid rows columns checkbox", icon: IconName::LayoutDashboard, about: M::TableAbout,
    parts: table, cases: TABLE_CASES,
};

#[derive(Clone, PartialEq, Debug)]
struct Plan { id: u32, name: &'static str, price: u32, best_for: &'static str }

const PLANS: [Plan; 4] = [
    Plan { id: 1, name: "Hobby", price: 0, best_for: "Side projects and trying things out" },
    Plan { id: 2, name: "Pro", price: 20, best_for: "One person shipping to customers" },
    Plan { id: 3, name: "Team", price: 50, best_for: "A team sharing projects and reviews" },
    Plan { id: 4, name: "Enterprise", price: 200, best_for: "Single sign-on, audit logs and support" },
];

fn table<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let checkboxes = cx.input(true);
    let empty = cx.input(false);
    // The "Best for" column wraps its words onto more lines, else cuts
    // them short with an ellipsis.
    let wrap = cx.input(false);
    let checked = cx.input(alloc::vec::Vec::<u32>::new());
    let plans = cx.keyed::<u32, Plan>();
    for p in PLANS { cx.insert(plans, p.id, p); }
    let shown = cx.filter(plans, move |cx, _| !cx[empty]);
    let canvas = rx::column().gap_3().w_full().max_w(px(560.0))
        .child(live(move |cx| (cx[checkboxes], cx[wrap]), move |_, (checkboxes, wrap)| {
            let table = Table::new(shown).label(M::Plans).empty(M::NoPlans)
                .column(|c| c.text(M::PlanCol, |_, p: &Plan| Text::data(p.name)).width(px(96.0)))
                .column(move |c| { let c = c.text(M::BestForCol, |_, p: &Plan| Text::data(p.best_for)).width(px(96.0)).flex(1.0); if wrap { c.wrap() } else { c } })
                .column(|c| c.text(M::PriceCol, |_, p: &Plan| Text::data(format!("${}", p.price))).width(px(64.0)).align(Align::End));
            let table = if checkboxes { table.checked(checked) } else { table };
            rx::div().h(px(if wrap { 320.0 } else { 220.0 })).w_full().child(table).into()
        }))
        .child(rx::div().id(Ids::Subject).text_sm().child(rx::text(move |cx| M::CheckedCount(cx[checked].len()))))
        .into();
    let code = cx.derive(move |cx| format!(
        "Table::new({}).empty(\"No plans yet\")\n    .column(|c| c.text(\"Plan\", |_, p| p.name))\n    .column(|c| c.text(\"Best for\", |_, p| p.best_for).flex(1.0){})\n    .column(|c| c.text(\"Price\", |_, p| price(p)).align(Align::End)){}",
        if cx[empty] { "none" } else { "plans" },
        if cx[wrap] { ".wrap()" } else { "" },
        if cx[checkboxes] { "\n    .checked(checked)" } else { "" },
    ));
    Parts { canvas, code, controls: alloc::vec![bool_arg(checkboxes, Arg::Checkboxes), bool_arg(wrap, Arg::Wrap), bool_arg(empty, Arg::Empty)] }
}

const TABLE_CASES: &[Case] = &[
    Case { name: "Check every row", steps: || vec![
        see("Nothing is checked").check(C::text("#Ids::Subject", "0 checked")),
        s("click:@Select all rows", "Check them all").check(C::text("#Ids::Subject", "4 checked")).check(C::checked("Select all rows", true)),
        s("click:@Select all rows", "And none").check(C::text("#Ids::Subject", "0 checked")),
    ] },
    Case { name: "Space checks a row", steps: || vec![
        s("click:Team", "Select Team"),
        s("key:Space", "Check it").check(C::text("#Ids::Subject", "1 checked")),
        s("key:Down", "Down to Enterprise"),
        s("key:Space", "Check it too").check(C::text("#Ids::Subject", "2 checked")),
    ] },
    Case { name: "Shift checks a run", steps: || vec![
        s("click:Hobby", "Select Hobby: the run starts there"),
        s("key:shift-Down", "Shift+Down checks Hobby and Pro").check(C::text("#Ids::Subject", "2 checked")),
        s("key:shift-Down", "And on to Team").check(C::text("#Ids::Subject", "3 checked")),
        s("key:shift-Up", "Back up: the run is Hobby and Pro again").check(C::text("#Ids::Subject", "2 checked")),
    ] },
    Case { name: "Wrap a column", steps: || [
        vec![
            see("Long words are cut short").check(C::shows("Side projects and trying things out")),
            s("click:#Arg::Wrap", "Wrap them onto more lines").check(C::checked("#Arg::Wrap", true)).check(C::shows("Side projects and trying things out")),
        ],
        code_says(&[".wrap()"]),
    ].concat() },
    Case { name: "No rows", steps: || vec![
        s("click:#Arg::Empty", "Take the rows away").check(C::shows("No plans yet")).check(C::hides("Hobby")),
        s("click:#Arg::Empty", "Bring them back").check(C::hides("No plans yet")).check(C::shows("Hobby")),
    ] },
];

pub(super) const BADGE: Spec = Spec {
    group: Group::Display, title: M::BadgeStory, name: "Badge", key: "badge count notification dot", icon: IconName::Bell, about: M::BadgeAbout,
    parts: badge, cases: BADGE_CASES,
};

fn badge<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let count = cx.input(3usize);
    let dot = cx.input(false);
    let canvas = rx::row().gap_6().items_center().p_4()
        .child(live(move |cx| cx[dot], move |_, dot| {
            let b = Badge::new().count(move |cx| cx[count]).max(9).child(Button::blank().icon(IconName::Bell).tooltip(M::InboxStr).ghost());
            if dot { b.dot().into() } else { b.into() }
        }))
        .child(Button::new(M::AddMessage).outline().on_click(move |cx| cx[count] += 4))
        .into();
    let code = cx.derive(move |cx| format!("Badge::new().count(move |cx| cx[unread]).max(9){}\n    .child(Button::blank().icon(IconName::Bell))", if cx[dot] { ".dot()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(dot, Arg::Dot)] }
}

const BADGE_CASES: &[Case] = &[
    Case { name: "Count and cap", steps: || vec![
        see("It shows the count").check(C::shows("3")),
        s("click:Add a message", "Add more").check(C::shows("7")),
        s("click:Add a message", "Past its cap").check(C::shows("9+")).check(C::hides("11")),
    ] },
    Case { name: "Just a dot", steps: || [
        vec![
            s("click:Add a message", "Add more").check(C::shows("7")),
            s("click:#Arg::Dot", "Show only a dot").check(C::hides("7")),
        ],
        code_says(&[".dot()"]),
    ].concat() },
];

pub(super) const SEPARATOR: Spec = Spec {
    group: Group::Display, title: M::SeparatorStory, name: "Separator", key: "separator divider rule line", icon: IconName::Minus, about: M::SeparatorAbout,
    parts: separator, cases: SEPARATOR_CASES,
};

fn separator<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (vertical, dashed) = (cx.input(false), cx.input(false));
    let canvas = rx::div().w_full().max_w(px(320.0)).child(live(move |cx| (cx[vertical], cx[dashed]), move |_, (vertical, dashed)| {
        let line = if vertical { Separator::vertical() } else { Separator::horizontal() };
        let line = if dashed { line.dashed() } else { line };
        let (a, b) = (rx::div().text_sm().child(rx::label(M::Above)), rx::div().text_sm().child(rx::label(M::Below)));
        if vertical { rx::row().gap_3().h(px(40.0)).items_center().child(a).child(line).child(b).into() } else { rx::column().gap_3().child(a).child(line).child(b).into() }
    })).into();
    let code = cx.derive(move |cx| format!("Separator::{}(){}", if cx[vertical] { "vertical" } else { "horizontal" }, if cx[dashed] { ".dashed()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(vertical, Arg::Vertical), bool_arg(dashed, Arg::Dashed)] }
}

const SEPARATOR_CASES: &[Case] = &[
    Case { name: "Across and down", steps: || [
        vec![
            see("A line between two blocks").check(C::shows("Above the line")).check(C::shows("Below the line")),
            s("click:#Arg::Vertical", "Draw it down").check(C::checked("#Arg::Vertical", true)),
            s("click:#Arg::Dashed", "Dash it").check(C::checked("#Arg::Dashed", true)),
        ],
        code_says(&["Separator::vertical().dashed()"]),
    ].concat() },
];

pub(super) const SKELETON: Spec = Spec {
    group: Group::Display, title: M::SkeletonStory, name: "Skeleton", key: "skeleton loading placeholder shimmer", icon: IconName::Loader, about: M::SkeletonAbout,
    parts: skeleton_story, cases: SKELETON_CASES,
};

fn skeleton_story<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let loading = cx.input(true);
    let canvas = rx::row().gap_3().items_center().w_full().max_w(px(320.0))
        .child(rx::show(move |cx| cx[loading]).then(|_| rx::row().gap_3().items_center().w_full()
            .child(skeleton().size(craft_ui::style::Axes::BOTH, px(40.0)).rounded_full())
            .child(rx::column().gap_2().flex_1().child(skeleton().h(px(12.0)).w_full()).child(skeleton().h(px(12.0)).w(px(120.0)))).into()))
        .child(rx::show(move |cx| !cx[loading]).then(|_| rx::row().gap_3().items_center()
            .child(Avatar::new().name(M::AdaLovelace)).child(rx::div().text_sm().child(rx::label(M::Loaded))).into()))
        .into();
    let code = cx.derive(|_| String::from("row()\n    .child(skeleton().size(Axes::BOTH, px(40.0)).rounded_full())\n    .child(skeleton().h(px(12.0)).w_full())"));
    Parts { canvas, code, controls: alloc::vec![bool_arg(loading, Arg::Loading)] }
}

const SKELETON_CASES: &[Case] = &[
    Case { name: "Loads", steps: || vec![
        see("Blocks stand in for the content").check(C::hides("Ada Lovelace, mathematician")),
        s("click:#Arg::Loading", "Finish loading").check(C::shows("Ada Lovelace, mathematician")),
    ] },
];

pub(super) const EMPTY: Spec = Spec {
    group: Group::Display, title: M::EmptyStory, name: "Empty", key: "empty state nothing placeholder", icon: IconName::Inbox, about: M::EmptyAbout,
    parts: empty, cases: EMPTY_CASES,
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

const EMPTY_CASES: &[Case] = &[
    Case { name: "Says what to do", steps: || vec![
        see("It says why it is empty").check(C::shows("No messages")).check(C::shows("When someone writes to you, it shows here.")),
        s("click:Compose", "Do what it offers").check(C::text("#Ids::Value", "Composing")),
    ] },
];

pub(super) const DESCRIPTION_LIST: Spec = Spec {
    group: Group::Display, title: M::DescriptionListStory, name: "Description list", key: "description list details key value", icon: IconName::BookOpen, about: M::DescriptionListAbout,
    parts: description_list, cases: DESCRIPTION_LIST_CASES,
};

fn description_list<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (vertical, bordered, columns) = (cx.input(false), cx.input(true), cx.input(1u8));
    let canvas = rx::div().w_full().max_w(px(520.0)).child(live(move |cx| (cx[vertical], cx[bordered], cx[columns]), move |_, (vertical, bordered, columns)| {
        let d = DescriptionList::new().columns(columns as usize + 1).bordered(bordered)
            .item(M::NameLabel, rx::label(M::AdaLovelace), 1).item(M::BornLabel, rx::label(Text::data(String::from("1815"))), 1).item(M::KnownFor, rx::label(M::FirstProgram), 1);
        if vertical { d.vertical().into() } else { d.into() }
    })).into();
    let code = cx.derive(move |cx| format!("DescriptionList::new().columns({}){}{}\n    .item(\"Name\", \"Ada Lovelace\", 1)\n    .item(\"Born\", \"1815\", 1)\n    .item(\"Known for\", \"The first program\", 1)",
        cx[columns] + 1, if cx[bordered] { "" } else { ".bordered(false)" }, if cx[vertical] { ".vertical()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![choice(columns, Arg::Columns, &[M::One, M::Two, M::Three]), bool_arg(vertical, Arg::Vertical), bool_arg(bordered, Arg::Bordered)] }
}

const DESCRIPTION_LIST_CASES: &[Case] = &[
    Case { name: "Labels and values", steps: || [
        vec![
            see("Each label with its value").check(C::shows("Born")).check(C::shows("1815")),
            s("click:#Arg::Vertical", "Values under their labels").check(C::checked("#Arg::Vertical", true)).check(C::shows("The first program")),
            s("click:1", "One column").check(C::selected("1")),
        ],
        code_says(&[".columns(1)", ".vertical()"]),
    ].concat() },
];

pub(super) const CAROUSEL: Spec = Spec {
    group: Group::Display, title: M::CarouselStory, name: "Carousel", key: "carousel slides slideshow gallery swipe", icon: IconName::Image, about: M::CarouselAbout,
    parts: carousel, cases: CAROUSEL_CASES,
};

fn carousel<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let index = cx.input(0usize);
    let (vertical, looping) = (cx.input(false), cx.input(false));
    let canvas = rx::column().gap_3().w_full().max_w(px(360.0))
        .child(live(move |cx| (cx[vertical], cx[looping]), move |_, (vertical, looping)| {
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

const CAROUSEL_CASES: &[Case] = &[
    Case { name: "Arrows move and stop at the ends", steps: || vec![
        see("The first slide").check(C::text("#Ids::Value", "Slide 1")).check(C::shows("Mountains")),
        s("click:@Next", "Go to the next").check(C::text("#Ids::Value", "Slide 2")),
        s("click:@Next", "And the last").check(C::text("#Ids::Value", "Slide 3")),
        s("click:@Next", "At the end it stops").check(C::text("#Ids::Value", "Slide 3")),
        s("click:@Previous", "Back one").check(C::text("#Ids::Value", "Slide 2")),
    ] },
    Case { name: "Looping goes around", steps: || [
        vec![
            s("click:#Arg::Looping", "Let it loop").check(C::checked("#Arg::Looping", true)),
            s("click:@Previous", "Back from the first: the last").check(C::text("#Ids::Value", "Slide 3")),
            s("click:@Next", "On from the last: the first").check(C::text("#Ids::Value", "Slide 1")),
        ],
        code_says(&[".looping()"]),
    ].concat() },
    Case { name: "Vertical", steps: || [
        vec![
            s("click:#Arg::Vertical", "Stack the slides").check(C::checked("#Arg::Vertical", true)),
            s("click:@Next", "Its arrows still move").check(C::text("#Ids::Value", "Slide 2")),
        ],
        code_says(&[".vertical()"]),
    ].concat() },
];

pub(super) const CHART: Spec = Spec {
    group: Group::Display, title: M::ChartStory, name: "Chart", key: "chart graph bar line area pie radar sankey plot", icon: IconName::ChartBar, about: M::ChartAbout,
    parts: chart, cases: CHART_CASES,
};

/// A week's visits, by day.
const WEEK: [(M, f32); 5] = [(M::Mon, 12.0), (M::Tue, 18.0), (M::Wed, 9.0), (M::Thu, 22.0), (M::Fri, 15.0)];

fn chart<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let kind = cx.input(0u8);
    let canvas = rx::div().id(Ids::Subject).w_full().max_w(px(420.0)).h(px(240.0)).child(live(move |cx| cx[kind], move |_, kind| match kind {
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
        _ => "Sankey::new(|_| vec![(\"Visits\", \"Sign-ups\", 40.0), …], |_, n| n)",
    }));
    Parts { canvas, code, controls: alloc::vec![choice(kind, Arg::Kind, &[M::Bars, M::Lines, M::Areas, M::Pie, M::Radar, M::Flow])] }
}

const CHART_CASES: &[Case] = &[
    Case { name: "Every kind draws", steps: || [
        vec![
            see("Bars, named for a reader").check(C::shows("@Chart")),
            s("click:Lines", "Lines").check(C::selected("Lines")).check(C::shows("@Chart")),
            s("click:Areas", "Areas").check(C::shows("@Chart")),
            s("click:Pie", "A pie").check(C::shows("@Chart")),
            s("click:Radar", "A radar").check(C::shows("@Chart")),
            s("click:Flow", "A flow between stages").check(C::selected("Flow")),
        ],
        code_says(&["Sankey::new"]),
    ].concat() },
];

pub(super) const MARKDOWN: Spec = Spec {
    group: Group::Display, title: M::MarkdownStory, name: "Markdown", key: "markdown commonmark gfm rich text document prose readme", icon: IconName::File, about: M::MarkdownAbout,
    parts: markdown, cases: MARKDOWN_CASES,
};

fn markdown<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let source = cx.input(rx::Text::from(M::MarkdownSample).into_words());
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
        .child(live(args, move |_, (close, cut)| {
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
    let code = cx.derive(move |cx| format!("Markdown::new({})\n    .close_partial({})\n    .selection(selection) // a drag, a double or triple click; or the app\n    .images(|url| pictures.get(url).copied())\n    .on_link(|cx, url| open(url))",
        if cx[cut] { "source[..source.len() / 2]" } else { "source" }, cx[close_partial]));
    let field = rx::components::TextInput::new(source).multiline(8).label(Arg::Source.label()).id(Arg::Source).into();
    Parts { canvas, code, controls: alloc::vec![(Arg::Source, field), bool_arg(close_partial, Arg::ClosePartial), bool_arg(cut, Arg::Cut)] }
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

const MARKDOWN_CASES: &[Case] = &[
    Case { name: "Blocks are what they are", steps: || vec![
        see("Headings, marks, lists, a quote, a table and code").check(C::shows("Release notes")).check(C::shows("What is new"))
            .check(C::shows("nested lists too")).check(C::shows("Quotes, set off by a rule.")).check(C::shows("600 lines")),
        see("An image the app has is a picture, named by its words").check(C::shows("@A gradient from blue to violet")),
        see("Task items show their boxes").check(C::checked("Write the parser", true)).check(C::checked("Color the syntax", false)),
    ] },
    Case { name: "A link reports its address", steps: || vec![
        s("click:Read the guide", "Click the link").check(C::text("#Ids::Value", "Opened https://example.com/guide")),
    ] },
    Case { name: "Alerts, footnotes and strikes", steps: || vec![
        see("A quote marked [!NOTE] is a note").check(C::shows("Note")).check(C::shows("Alerts are quotes with a kind.")),
        see("And [!WARNING] a warning").check(C::shows("Warning")).check(C::shows("Old themes need a new token.")),
        see("And [!CAUTION] a caution").check(C::shows("Caution")).check(C::shows("Back up before you upgrade.")),
        see("A footnote's mark, and the note at the end").check(C::contains("#Ids::Subject", "[spec]")).check(C::contains("#Ids::Subject", "CommonMark 0.31, with GitHub's extensions.")),
        see("One tilde strikes, as two do").check(C::contains("#Ids::Subject", "one tilde")).check(C::hides("~one tilde~")),
    ] },
    Case { name: "Streaming in", steps: || [
        vec![
            s("click:#Arg::Cut", "Cut the source mid-way, as a stream arriving").check(C::checked("#Arg::Cut", true))
                .check(C::shows("Release notes")).check(C::hides("600 lines")),
            s("click:#Arg::Cut", "All of it again").check(C::shows("600 lines")),
            s("click:#Arg::Source", "Into the source"),
            s("key:ctrl-End", "To its end"),
            s("type:\n\nStill **arriv", "A bold that has not closed yet: shown bold already").check(C::contains("#Ids::Subject", "Still arriv")),
            s("click:#Arg::ClosePartial", "Leave the marks open").check(C::checked("#Arg::ClosePartial", false)).check(C::contains("#Ids::Subject", "Still **arriv")),
        ],
        code_says(&[".close_partial(false)"]),
    ].concat() },
    Case { name: "Select its text", steps: || vec![
        see("Nothing selected").check(C::text("#Ids::Count", "Nothing selected")),
        s("click:Select the title", "The app selects the title's words").check(C::text("#Ids::Count", "Selected: Release notes")),
        s("click:Alerts are quotes with a kind.", "A press on other words clears it").check(C::text("#Ids::Count", "Nothing selected")),
    ] },
    Case { name: "Edits show as typed", steps: || vec![
        s("click:#Arg::Source", "Into the source").check(C::focused("#Arg::Source")),
        s("key:ctrl-End", "To its end"),
        s("type:\n\n## Typed heading", "Write a heading").check(C::shows("Typed heading")),
    ] },
];
