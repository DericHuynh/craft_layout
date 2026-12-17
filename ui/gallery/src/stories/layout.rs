//! The layout stories.

use alloc::format;
use alloc::string::String;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::{IconName, Size};
use super::{Spec, Case, Group, Parts, Ids, Arg, M, live, choice, text_arg, bool_arg, quoted, code_says, C, s, see};
use alloc::vec;

pub(super) const CARD: Spec = Spec {
    group: Group::Layout, title: M::Card, name: "Card", key: "card panel", icon: IconName::LayoutDashboard, about: M::CardAbout,
    parts: card, cases: CARD_CASES,
};

fn card<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let title = cx.input(String::from("Pro plan"));
    let description = cx.input(String::from("Billed monthly. Cancel at any time."));
    let footer = cx.input(true);
    let upgraded = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| (cx[title].clone(), cx[description].clone(), cx[footer]);
    let canvas = rx::div().w_full().max_w(px(380.0)).id(Ids::Subject).child(live(args, move |_, (title, description, footer)| {
        let card = Card::new().title(Text::data(title)).description(Text::data(description))
            .child(rx::div().text_sm().child(rx::text(move |cx| if cx[upgraded] { M::OnPro } else { M::ProPerks })));
        if !footer { return card.into(); }
        card.footer(rx::row().gap_2()
            .child(Button::new(M::NotNow).ghost().on_click(move |cx| cx[upgraded] = false))
            .child(Button::new(M::Upgrade).primary().on_click(move |cx| cx[upgraded] = true)))
            .into()
    })).into();
    let code = cx.derive(move |cx| {
        let (title, description, footer) = args(cx);
        let mut s = format!("Card::new()\n    .title({})\n    .description({})\n    .child(perks)", quoted(&title), quoted(&description));
        if footer { s += "\n    .footer(row().gap_2()\n        .child(Button::new(\"Not now\").ghost())\n        .child(Button::new(\"Upgrade\").primary()))"; }
        s
    });
    Parts { canvas, code, controls: alloc::vec![
        text_arg(title, Arg::Title),
        text_arg(description, Arg::Description),
        bool_arg(footer, Arg::Footer),
    ] }
}

const CARD_CASES: &[Case] = &[
    Case { name: "Actions", steps: || vec![
        see("The card shows its title and description").check(C::shows("Pro plan")).check(C::shows("Billed monthly. Cancel at any time.")),
        s("click:Upgrade", "Press its footer's action").check(C::shows("You're on Pro.")),
        s("click:Not now", "And the other one").check(C::shows("Unlimited projects, and help within a day.")),
    ] },
    Case { name: "Title and description", steps: || [
        vec![
            s("click:#Arg::Title", "Put the caret in the title"),
            s("key:End", "Go to its end"),
            s("type: (yearly)", "Type more").check(C::shows("Pro plan (yearly)")),
            s("click:#Arg::Description", "Put the caret in the description").check(C::focused("#Arg::Description")),
            s("key:End", "Go to its end"),
            s("key:shift-Home", "Select all of it"),
            s("type:Billed yearly.", "Type a new one").check(C::shows("Billed yearly.")).check(C::shows("Pro plan (yearly)")),
        ],
        code_says(&[".title(\"Pro plan (yearly)\")", ".description(\"Billed yearly.\")"]),
    ].concat() },
    Case { name: "No footer", steps: || vec![
        s("click:#Arg::Footer", "Turn the footer off").check(C::hides("Upgrade")),
        s("click:#Arg::Footer", "And on again").check(C::shows("Upgrade")),
    ] },
];

pub(super) const ASPECT_RATIO: Spec = Spec {
    group: Group::Layout, title: M::AspectRatio, name: "Aspect ratio", key: "aspect ratio video image", icon: IconName::Image, about: M::AspectRatioAbout,
    parts: aspect_ratio, cases: ASPECT_RATIO_CASES,
};

/// The presets, by the order of the ratio control: each one's sides, and
/// its constructor.
const RATIOS: [(u32, u32, &str); 5] = [(1, 1, "square"), (4, 3, "standard"), (16, 9, "video"), (3, 4, "portrait"), (21, 9, "ultrawide")];

fn aspect_ratio<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let ratio = cx.input(2u8);
    let contain = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| (cx[ratio], cx[contain]);
    let canvas = rx::div().w_full().max_w(px(420.0)).child(live(args, |_, (ratio, contain)| {
        let (w, h, _) = RATIOS[ratio as usize];
        let picture = rx::row().id(Ids::Subject).items_center().justify_center().p_4().rounded_lg()
            .bg(linear_gradient(135.0, rgb(0x4f46e5), rgb(0xdb2777))).text_color(rgb(0xffffff)).font_semibold()
            .child(rx::label(M::Ratio(w, h)));
        let a = AspectRatio::new(w as f32 / h as f32).rounded_lg().bg(colors().muted).child(picture);
        if contain { a.contain().into() } else { a.into() }
    })).into();
    let code = cx.derive(move |cx| format!("AspectRatio::{}(){}\n    .child(picture)", RATIOS[cx[ratio] as usize].2, if cx[contain] { "\n    .contain()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![
        choice(ratio, Arg::Ratio, &[M::Square, M::Standard, M::Video, M::Portrait, M::Ultrawide]),
        bool_arg(contain, Arg::Contain),
    ] }
}

const ASPECT_RATIO_CASES: &[Case] = &[
    Case { name: "Presets", steps: || [
        vec![
            see("Video: 16 by 9").check(C::aspect("#Ids::Subject", 16.0 / 9.0)),
            s("click:Square", "Make it square").check(C::aspect("#Ids::Subject", 1.0)).check(C::shows("1 : 1")),
            s("click:Portrait", "Stand it up").check(C::aspect("#Ids::Subject", 3.0 / 4.0)),
            s("click:Ultrawide", "Make it as wide as cinema").check(C::aspect("#Ids::Subject", 21.0 / 9.0)),
        ],
        code_says(&["AspectRatio::ultrawide()"]),
    ].concat() },
    Case { name: "Contain", steps: || [
        vec![s("click:#Arg::Contain", "Keep the picture's own size").check(C::checked("#Arg::Contain", true))],
        code_says(&[".contain()"]),
    ].concat() },
];

pub(super) const COLLAPSIBLE: Spec = Spec {
    group: Group::Layout, title: M::CollapsibleStory, name: "Collapsible", key: "collapsible disclosure expand", icon: IconName::ChevronDown, about: M::CollapsibleAbout,
    parts: collapsible, cases: COLLAPSIBLE_CASES,
};

fn collapsible<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let open = cx.input(false);
    let indicator = cx.input(true);
    let canvas = rx::div().w_full().max_w(px(420.0)).child(live(move |cx| cx[indicator], move |_, indicator| {
        Collapsible::new(open).trigger_label(M::OrderDetails).show_indicator(indicator)
            .content(|_| rx::div().pt_2().text_sm().id(Ids::Subject).child(rx::label(M::OrderBody)).into())
            .into()
    })).into();
    let code = cx.derive(move |cx| format!("let open = cx.input({});\nCollapsible::new(open)\n    .trigger_label(\"Order details\"){}\n    .content(|_| details())", cx[open], if cx[indicator] { "" } else { "\n    .show_indicator(false)" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(open, Arg::Checked), bool_arg(indicator, Arg::Indicator)] }
}

const COLLAPSIBLE_CASES: &[Case] = &[
    Case { name: "Open and close", steps: || vec![
        see("Closed").check(C::expanded("Order details", false)).check(C::hides("#Ids::Subject")),
        s("click:Order details", "Open it").check(C::expanded("Order details", true)).check(C::shows("#Ids::Subject")),
        s("key:Enter", "Enter closes it").check(C::hides("#Ids::Subject")),
        s("key:Space", "Space opens it").check(C::shows("#Ids::Subject")),
    ] },
    Case { name: "Without its chevron", steps: || [
        vec![s("click:#Arg::Indicator", "Drop the chevron").check(C::checked("#Arg::Indicator", false))],
        code_says(&[".show_indicator(false)"]),
    ].concat() },
];

pub(super) const CONTROL_SIZES: Spec = Spec {
    group: Group::Layout, title: M::ControlSizesStory, name: "Control sizes", key: "control size toolbar small large density", icon: IconName::Maximize, about: M::ControlSizesAbout,
    parts: control_sizes, cases: CONTROL_SIZES_CASES,
};

const SIZES: [Size; 4] = [Size::XSmall, Size::Small, Size::Medium, Size::Large];

/// A roomier control scale than the kit's: every size taller by 8 pixels
/// and padded by 4 more each side.
fn roomy() -> craft_ui::theme::ControlScale {
    let mut scale = craft_ui::theme::ControlScale::default();
    for size in SIZES {
        let m = scale.metrics_mut(size);
        m.height += 8.0;
        m.padding_x += 4.0;
    }
    scale
}

fn control_sizes<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let size = cx.input(2u8);
    // 0: the kit's control scale; 1: a roomier one, through the theme.
    let scale = cx.input(0u8);
    let (agree, wifi, bold, plan, tab, level) = (cx.input(false), cx.input(true), cx.input(0u8), cx.input(Some(0u8)), cx.input(0u8), cx.input(40.0f32));
    let name = cx.input(String::new());
    // Every control unsized: the row's size reaches them all.
    let canvas = rx::div().w_full().id(Ids::Subject).child(live(move |cx| (cx[size], cx[scale]), move |_, (size, scale)| {
        env::provide_rule(env::Theme, move |cx| {
            let theme = env::get(cx, env::Theme);
            if scale == 1 { alloc::rc::Rc::new((*theme).clone().with_controls(roomy())) } else { theme }
        }, move |_| env::provide(env::ControlSize, Some(SIZES[size as usize]), move |_| rx::row().gap_2().flex_wrap().items_center()
            .child(Button::new(M::Upgrade).primary())
            .child(Tag::new(M::ProPlan).primary())
            .child(Kbd::combo([Text::data(String::from("Ctrl")), Text::data(String::from("K"))]))
            .child(Checkbox::new(agree).label(M::Agree))
            .child(Switch::new(wifi).label(M::Wifi))
            .child(ButtonGroup::new().selected(bold).option(0, Button::new(M::Bold)).option(1, Button::new(M::Italic)))
            .child(RadioGroup::new(plan).horizontal().option(0, M::Free).option(1, M::TeamPlan))
            .child(TabBar::new(tab).tab(0u8, M::Overview).tab(1, M::Activity).segmented())
            .child(TextInput::new(name).placeholder(M::SayAName).w(px(160.0)))
            .child(rx::div().w(px(140.0)).child(Slider::new(level).accessibility_label(M::ArgValue)))))
    })).into();
    let code = cx.derive(move |cx| format!(
        "{}env::provide(env::ControlSize, Some(Size::{:?}), |_| row()\n    .child(Button::new(\"Upgrade\"))\n    .child(Checkbox::new(agree))\n    .child(TextInput::new(name))\n    // .with_size(..) on one control wins\n)",
        if cx[scale] == 1 { "// Every size taller and wider, through the theme:\n// theme.with_controls(roomy_scale)\n" } else { "" },
        SIZES[cx[size] as usize]));
    Parts { canvas, code, controls: alloc::vec![choice(size, Arg::Size, &[M::XSmall, M::Small, M::Medium, M::Large]), choice(scale, Arg::Scale, &[M::KitScale, M::RoomyScale])] }
}

const CONTROL_SIZES_CASES: &[Case] = &[
    Case { name: "Choose a size", steps: || [
        vec![
            see("The row is medium").check(C::selected("Medium")),
            s("click:Large", "Make the row large").check(C::selected("Large")),
            s("click:Extra small", "And extra small").check(C::selected("Extra small")),
        ],
        code_says(&["Size::XSmall", "env::ControlSize"]),
    ].concat() },
    Case { name: "Sized controls still work", steps: || vec![
        s("click:Large", "Make the row large").check(C::selected("Large")),
        s("click:I agree to the terms", "Tick the checkbox").check(C::checked("I agree to the terms", true)),
        s("click:Italic", "Choose in the group").check(C::selected("Italic")),
        s("click:Activity", "Choose a tab").check(C::selected("Activity")),
    ] },
    Case { name: "A roomier scale", steps: || [
        vec![
            see("The kit's scale").check(C::selected("Kit")),
            s("click:Roomy", "Every size taller and wider, through the theme").check(C::selected("Roomy")),
            s("click:I agree to the terms", "Its controls still work").check(C::checked("I agree to the terms", true)),
        ],
        code_says(&["with_controls"]),
    ].concat() },
];

pub(super) const ACCORDION: Spec = Spec {
    group: Group::Layout, title: M::AccordionStory, name: "Accordion", key: "accordion disclosure faq sections", icon: IconName::ChevronDown, about: M::AccordionAbout,
    parts: accordion, cases: ACCORDION_CASES,
};

fn accordion<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let open = cx.input(alloc::vec::Vec::<u8>::new());
    let (multiple, bordered) = (cx.input(false), cx.input(true));
    let canvas = rx::div().w_full().max_w(px(420.0)).child(live(move |cx| (cx[multiple], cx[bordered]), move |_, (multiple, bordered)| Accordion::new(open).multiple(multiple).bordered(bordered)
        .section(0u8, M::ShippingQ, |_| rx::label(M::ShippingA).into())
        .section(1, M::ReturnsQ, |_| rx::label(M::ReturnsA).into())
        .disabled_section(2, M::WarrantyQ)
        .into())).into();
    let code = cx.derive(move |cx| format!("Accordion::new(open){}{}\n    .section(0, \"Shipping\", |_| shipping())\n    .section(1, \"Returns\", |_| returns())\n    .disabled_section(2, \"Warranty\")",
        if cx[multiple] { ".multiple(true)" } else { "" }, if cx[bordered] { "" } else { ".bordered(false)" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(multiple, Arg::Multiple), bool_arg(bordered, Arg::Bordered)] }
}

const ACCORDION_CASES: &[Case] = &[
    Case { name: "One open at a time", steps: || vec![
        see("All closed").check(C::expanded("Shipping", false)).check(C::hides("We ship within two working days.")),
        s("click:Shipping", "Open a section").check(C::expanded("Shipping", true)).check(C::shows("We ship within two working days.")),
        s("click:Returns", "Open another: the first closes").check(C::shows("Send it back within thirty days.")).check(C::hides("We ship within two working days.")),
        s("click:Warranty", "A disabled section stays closed").check(C::expanded("Warranty", false)),
    ] },
    Case { name: "Several open", steps: || [
        vec![
            s("click:#Arg::Multiple", "Let several be open").check(C::checked("#Arg::Multiple", true)),
            s("click:Shipping", "Open one"),
            s("click:Returns", "And another").check(C::shows("We ship within two working days.")).check(C::shows("Send it back within thirty days.")),
        ],
        code_says(&[".multiple(true)"]),
    ].concat() },
];

pub(super) const GROUP_BOX: Spec = Spec {
    group: Group::Layout, title: M::GroupBoxStory, name: "Group box", key: "group box frame settings section", icon: IconName::Square, about: M::GroupBoxAbout,
    parts: group_box, cases: GROUP_BOX_CASES,
};

fn group_box<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::components::GroupBoxVariant;
    let variant = cx.input(0u8);
    let (wifi, agree) = (cx.input(true), cx.input(false));
    let canvas = rx::div().w_full().max_w(px(360.0)).child(live(move |cx| cx[variant], move |_, variant| GroupBox::new()
        .with_variant([GroupBoxVariant::Normal, GroupBoxVariant::Fill, GroupBoxVariant::Outline][variant as usize]).title(M::Connectivity)
        .child(Switch::new(wifi).label(M::Wifi)).child(Checkbox::new(agree).label(M::Agree)).into())).into();
    let code = cx.derive(move |cx| format!("GroupBox::new().with_variant(GroupBoxVariant::{}).title(\"Connectivity\")\n    .child(Switch::new(wifi).label(\"Wi-Fi\"))", ["Normal", "Fill", "Outline"][cx[variant] as usize]));
    Parts { canvas, code, controls: alloc::vec![choice(variant, Arg::GroupVariant, &[M::Normal, M::Fill, M::Outline])] }
}

const GROUP_BOX_CASES: &[Case] = &[
    Case { name: "Holds its controls", steps: || [
        vec![
            see("Its title and controls").check(C::shows("Connectivity")).check(C::checked("Wi-Fi", true)),
            s("click:Wi-Fi", "Its controls work").check(C::checked("Wi-Fi", false)),
            s("click:Outline", "Outline it").check(C::selected("Outline")),
        ],
        code_says(&["GroupBoxVariant::Outline"]),
    ].concat() },
];

pub(super) const TOOLBAR: Spec = Spec {
    group: Group::Layout, title: M::ToolbarStory, name: "Toolbar", key: "toolbar tools roving arrows", icon: IconName::Pencil, about: M::ToolbarAbout,
    parts: toolbar, cases: TOOLBAR_CASES,
};

fn toolbar<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (bold, italic) = (cx.input(false), cx.input(false));
    let undone = cx.input(false);
    let canvas = rx::column().gap_3().items_start()
        .child(Toolbar::new().id(Ids::Subject)
            .child(ToolbarGroup::new(M::TextStyle)
                .child(Toggle::new(bold).icon(IconName::Bold).label(M::Bold))
                .child(Toggle::new(italic).icon(IconName::Italic).label(M::Italic)))
            .child(Separator::vertical())
            .child(Button::new(M::UndoTool).icon(IconName::Undo).ghost().on_click(move |cx| cx[undone] = true)))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| if cx[undone] { M::UndidIt } else { M::Waiting })))
        .into();
    let code = cx.derive(|_| String::from("Toolbar::new()\n    .child(ToolbarGroup::new(\"Text style\")\n        .child(Toggle::new(bold).icon(IconName::Bold))\n        .child(Toggle::new(italic).icon(IconName::Italic)))\n    .child(Separator::vertical())\n    .child(Button::new(\"Undo\").icon(IconName::Undo))"));
    Parts { canvas, code, controls: alloc::vec![] }
}

const TOOLBAR_CASES: &[Case] = &[
    Case { name: "Arrow keys move between tools", steps: || vec![
        s("click:@Bold", "Press a tool").check(C::selected("Bold")).check(C::focused("@Bold")),
        s("key:Right", "Right moves to the next").check(C::focused("@Italic")),
        s("key:Right", "And the next").check(C::focused("@Undo")),
        s("key:Enter", "Use it").check(C::text("#Ids::Value", "Undone")),
    ] },
];

pub(super) const RESIZABLE: Spec = Spec {
    group: Group::Layout, title: M::ResizableStory, name: "Resizable", key: "resizable split panes panels splitter", icon: IconName::PanelLeft, about: M::ResizableAbout,
    parts: resizable, cases: RESIZABLE_CASES,
};

/// The resizable story's sizes, by the order of the size control.
const RESIZABLE_SIZES: [Size; 3] = [Size::XSmall, Size::Small, Size::Medium];

fn resizable<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let vertical = cx.input(false);
    let resized = cx.input(0usize);
    let navigator = cx.input(112.0f32);
    // The handle's name: the group's label, else the kit's.
    let label = cx.input(String::new());
    let size = cx.input(2u8);
    // At least room for the navigator a step wider and the editor at its
    // default minimum (three control heights), beside the handle.
    let canvas = rx::column().gap_3().w_full().min_w(px(272.0)).max_w(px(480.0))
        .child(live(move |cx| (cx[vertical], cx[label].clone(), cx[size]), move |_, (vertical, label, size)| {
            let mut group = if vertical { Resizable::vertical() } else { Resizable::horizontal() };
            if !label.is_empty() { group = group.label(Text::data(label)); }
            // Stacked, the group is taller: each panel keeps room for the
            // other's default minimum (three control heights).
            rx::div().id(Ids::Subject).w_full().h(px(if vertical { 280.0 } else { 200.0 })).rounded_lg().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
                .child(group.with_size(RESIZABLE_SIZES[size as usize])
                    .panel(ResizablePanel::new(pane(M::Navigator)).size(px(112.0)).range(80.0, 240.0))
                    .panel(ResizablePanel::new(pane(M::Editor)))
                    .on_resize(move |cx, sizes| { cx[resized] += 1; cx[navigator] = sizes[0]; }))
                .into()
        }))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| M::Resizes(cx[resized]))))
        .child(rx::div().id(Ids::Count).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::NavigatorWidth(cx[navigator].round() as u32))))
        .into();
    let code = cx.derive(move |cx| {
        let mut s = format!("Resizable::{}()", if cx[vertical] { "vertical" } else { "horizontal" });
        if !cx[label].is_empty() { s += &format!("\n    .label({})", quoted(&cx[label])); }
        s += &format!("\n    .with_size(Size::{:?})", RESIZABLE_SIZES[cx[size] as usize]);
        s + "\n    .panel(ResizablePanel::new(navigator).size(px(112.0)).range(80.0, 240.0))\n    .panel(ResizablePanel::new(editor))\n    .on_resize(|cx, sizes| …)"
    });
    Parts { canvas, code, controls: alloc::vec![bool_arg(vertical, Arg::Vertical), text_arg(label, Arg::Label), choice(size, Arg::Size, &[M::XSmall, M::Small, M::Medium])] }
}

/// A resizable story's panel: its name, centered.
fn pane<'b>(name: M) -> rx::Element<'b> {
    rx::div().size_full().p_3().items_center().justify_center().bg(colors().muted).text_sm().child(rx::label(name))
}

const RESIZABLE_CASES: &[Case] = &[
    Case { name: "Keys move the handle", steps: || vec![
        see("Two panels and a handle").check(C::shows("Navigator")).check(C::shows("Editor")).check(C::shows("@Resize")),
        s("click:@Resize", "Take the handle"),
        s("key:Right", "Right widens the first panel").check(C::text("#Ids::Value", "Resized 1 times")),
        s("key:Left", "Left narrows it").check(C::text("#Ids::Value", "Resized 2 times")),
    ] },
    Case { name: "Vertical", steps: || [
        vec![
            s("click:#Arg::Vertical", "Stack the panels").check(C::checked("#Arg::Vertical", true)),
            s("click:@Resize", "Take the handle"),
            s("key:Down", "Down moves it").check(C::text("#Ids::Value", "Resized 1 times")),
        ],
        code_says(&["Resizable::vertical()"]),
    ].concat() },
    Case { name: "An arrow moves it a control's height", steps: || [
        vec![
            s("click:@Resize", "Take the handle"),
            s("key:Right", "Medium: 32 pixels a step").check(C::text("#Ids::Count", "Navigator 144 px wide")),
            s("click:Small", "Small controls").check(C::selected("Small")),
            s("click:@Resize", "Take the handle"),
            s("key:Right", "Small: 24 pixels a step").check(C::text("#Ids::Count", "Navigator 136 px wide")),
            s("click:Extra small", "Extra small controls").check(C::selected("Extra small")),
            s("click:@Resize", "Take the handle"),
            s("key:Right", "Extra small: 20 pixels a step").check(C::text("#Ids::Count", "Navigator 132 px wide")),
        ],
        code_says(&[".with_size(Size::XSmall)"]),
    ].concat() },
    Case { name: "Name the handle", steps: || [
        vec![
            s("click:#Arg::Label", "Into the label"),
            s("type:Navigator width", "Name the group").check(C::shows("@Navigator width")).check(C::hides("@Resize")),
            s("click:@Navigator width", "The handle has its name"),
            s("key:Right", "And still moves").check(C::text("#Ids::Value", "Resized 1 times")),
        ],
        code_says(&[".label(\"Navigator width\")"]),
    ].concat() },
];

pub(super) const SCROLL_AREA: Spec = Spec {
    group: Group::Layout, title: M::ScrollAreaStory, name: "Scroll area", key: "scroll area scrollbar overflow", icon: IconName::ChevronsUpDown, about: M::ScrollAreaAbout,
    parts: scroll_area, cases: SCROLL_AREA_CASES,
};

fn scroll_area<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let always = cx.input(0u8);
    // Built again when the bar's setting changes: the area starts at the top.
    let canvas = rx::div().w_full().max_w(px(320.0)).child(live(move |cx| cx[always], move |cx, always| {
        let offset = cx.input((0.0f32, 0.0f32));
        let mut lines = rx::column();
        for i in 1..=30usize { lines = lines.child(rx::div().px_3().py_1().text_sm().child(rx::label(M::LineN(i)))); }
        rx::column().gap_3()
            .child(rx::div().id(Ids::Subject).w_full().h(px(180.0)).rounded_lg().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
                .child(ScrollArea::new(lines).offset(offset).show(if always == 1 { ScrollbarShow::Always } else { ScrollbarShow::Scrolling })))
            .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| M::ScrolledBy((cx[offset].1 + 0.5) as u32))))
            .into()
    })).into();
    let code = cx.derive(move |cx| format!("ScrollArea::new(lines).offset(offset){}", if cx[always] == 1 { ".show(ScrollbarShow::Always)" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![choice(always, Arg::Scrollbar, &[M::WhileScrolling, M::Always])] }
}

const SCROLL_AREA_CASES: &[Case] = &[
    Case { name: "Scrolls its content", steps: || vec![
        see("At the top").check(C::text("#Ids::Value", "Scrolled 0 px")),
        s("scroll:#Ids::Subject:120", "Scroll down").check(C::hides("Scrolled 0 px")),
        s("scroll:#Ids::Subject:-1000", "And back to the top").check(C::text("#Ids::Value", "Scrolled 0 px")),
    ] },
    Case { name: "A scrollbar always shown", steps: || [
        vec![s("click:Always", "Always show the bar").check(C::selected("Always"))],
        code_says(&["ScrollbarShow::Always"]),
    ].concat() },
];

pub(super) const TITLE_BAR: Spec = Spec {
    group: Group::Layout, title: M::TitleBarStory, name: "Title bar", key: "title bar window chrome frame", icon: IconName::Maximize, about: M::TitleBarAbout,
    parts: title_bar, cases: TITLE_BAR_CASES,
};

fn title_bar<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let title = cx.input(String::from("Untitled"));
    let canvas = rx::div().id(Ids::Subject).w_full().rounded_lg().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
        .child(TitleBar::new().child(rx::div().flex_1().px_3().text_sm().font_medium().child(rx::text(move |cx| Text::data(cx[title].clone())))))
        .child(rx::div().h(px(120.0)).bg(colors().muted))
        .into();
    let code = cx.derive(move |cx| format!("TitleBar::new().child(label({}))", quoted(&cx[title])));
    Parts { canvas, code, controls: alloc::vec![text_arg(title, Arg::Title)] }
}

const TITLE_BAR_CASES: &[Case] = &[
    Case { name: "Holds a title", steps: || [
        vec![
            see("Its title").check(C::shows("Untitled")),
            s("click:#Arg::Title", "Put the caret in the title"),
            s("key:End", "Go to its end"),
            s("key:shift-Home", "Select all of it"),
            s("type:Report.md", "Name the window").check(C::shows("Report.md")),
        ],
        code_says(&["\"Report.md\""]),
    ].concat() },
];

pub(super) const STATUS_BAR: Spec = Spec {
    group: Group::Layout, title: M::StatusBarStory, name: "Status bar", key: "status bar footer editor", icon: IconName::PanelBottom, about: M::StatusBarAbout,
    parts: status_bar, cases: STATUS_BAR_CASES,
};

fn status_bar<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let wide = cx.input(false);
    let canvas = rx::div().id(Ids::Subject).w_full().rounded_lg().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
        .child(rx::div().h(px(120.0)).bg(colors().background))
        .child(StatusBar::new()
            .left(rx::row().gap_1().items_center().text_xs().child(rx::icon(IconName::CircleCheck)).child(rx::label(M::Ready)))
            .right(rx::div().text_xs().child(rx::label(M::LineCol(4, 12))))
            .right(Button::new(rx::Text::from(M::Encoding)).ghost().with_size(Size::XSmall).id(Ids::Value)
                .on_click(move |cx| cx[wide] = !cx[wide]))
            .right(rx::div().text_xs().child(rx::text(move |cx| if cx[wide] { M::Utf16 } else { M::Utf8 }))))
        .into();
    let code = cx.derive(|_| String::from("StatusBar::new()\n    .left(row().child(icon(IconName::CircleCheck)).child(\"Ready\"))\n    .right(label(\"Ln 4, Col 12\"))\n    .right(Button::new(\"Encoding\").ghost())"));
    Parts { canvas, code, controls: alloc::vec![] }
}

const STATUS_BAR_CASES: &[Case] = &[
    Case { name: "Items at both ends", steps: || vec![
        see("Its items").check(C::shows("Ready")).check(C::shows("Ln 4, Col 12")).check(C::shows("UTF-8")),
        s("click:#Ids::Value", "Its controls work").check(C::shows("UTF-16")),
    ] },
];

pub(super) const HEADER: Spec = Spec {
    group: Group::Layout, title: M::HeaderStory, name: "Header", key: "header app bar top bar navigation", icon: IconName::PanelRight, about: M::HeaderAbout,
    parts: header, cases: HEADER_CASES,
};

fn header<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let title = cx.input(String::from("Inbox"));
    let back = cx.input(false);
    let canvas = rx::column().gap_3().w_full().max_w(px(420.0))
        .child(rx::div().id(Ids::Subject).w_full().rounded_lg().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
            .child(live(move |cx| cx[title].clone(), move |_, title| Header::new()
                .start(Button::new(M::Back).icon(IconName::ChevronLeft).ghost().on_click(move |cx| cx[back] = true))
                .title(Text::data(title))
                .end(Button::new(M::EditStr).ghost())
                .into())))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| if cx[back] { M::WentBack } else { M::Waiting })))
        .into();
    let code = cx.derive(move |cx| format!("Header::new()\n    .start(Button::new(\"Back\").icon(IconName::ChevronLeft).ghost())\n    .title({})\n    .end(Button::new(\"Edit\").ghost())", quoted(&cx[title])));
    Parts { canvas, code, controls: alloc::vec![text_arg(title, Arg::Title)] }
}

const HEADER_CASES: &[Case] = &[
    Case { name: "Start, title and end", steps: || [
        vec![
            see("Its title").check(C::shows("Inbox")),
            s("click:Back", "Its start button works").check(C::shows("Went back")),
            s("click:#Arg::Title", "Put the caret in the title"),
            s("key:End", "Go to its end"),
            s("type: (3)", "Change the title").check(C::shows("Inbox (3)")),
        ],
        code_says(&[".title(\"Inbox (3)\")"]),
    ].concat() },
];
