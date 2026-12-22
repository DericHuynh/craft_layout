//! The layout stories.

use crate::icons::GalleryIcon;
use alloc::format;
use alloc::string::String;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::{IconName, Size};
use super::{Spec, Group, Parts, ArgControl, Ids, Arg, M, choice, text_arg, bool_arg, quoted};


pub(super) const CARD: Spec = Spec {
    group: Group::Layout, title: M::Card, name: "Card", key: "card panel", icon: GalleryIcon::Card, about: M::CardAbout,
    parts: card,
};

fn card<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (title, title_text) = cx.translated_draft(M::ProPlan);
    let (description, description_text) = cx.translated_draft(M::BilledMonthly);
    let footer = cx.input(true);
    let upgraded = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| (cx[title_text].words(), cx[description_text].words(), cx[footer]);
    let canvas = rx::div().w_full().max_w(px(380.0)).id(Ids::Subject).child(dynamic(args, move |cx, (_, _, footer)| {
        let card = Card::new().title(cx.untracked(title_text).clone()).description(cx.untracked(description_text).clone())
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

pub(super) const ASPECT_RATIO: Spec = Spec {
    group: Group::Layout, title: M::AspectRatio, name: "Aspect ratio", key: "aspect ratio video image", icon: GalleryIcon::AspectRatio, about: M::AspectRatioAbout,
    parts: aspect_ratio,
};

/// The presets, by the order of the ratio control: each one's sides, and
/// its constructor.
const RATIOS: [(u32, u32, &str); 5] = [(1, 1, "square"), (4, 3, "standard"), (16, 9, "video"), (3, 4, "portrait"), (21, 9, "ultrawide")];

fn aspect_ratio<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let ratio = cx.input(2u8);
    let contain = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| (cx[ratio], cx[contain]);
    let canvas = rx::div().w_full().max_w(px(420.0)).child(dynamic(args, |_, (ratio, contain)| {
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

pub(super) const COLLAPSIBLE: Spec = Spec {
    group: Group::Layout, title: M::CollapsibleStory, name: "Collapsible", key: "collapsible disclosure expand", icon: GalleryIcon::Collapsible, about: M::CollapsibleAbout,
    parts: collapsible,
};

fn collapsible<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (open, boxes) = (cx.input(false), cx.input(false));
    let indicator = cx.input(true);
    let disabled = cx.input(false);
    let copied = cx.input(0u64);
    let canvas = rx::column().gap_2().w_full().max_w(px(420.0)).child(dynamic(move |cx| cx[indicator], move |_, indicator| {
        Collapsible::new(open).trigger_label(M::OrderDetails).show_indicator(indicator)
            .disabled(move |cx| cx[disabled])
            .beside(Button::icon_only(IconName::Copy, M::CopyOrderNumber).ghost().on_click(move |cx| cx[copied] += 1))
            .content(move |_| rx::column().pt_2().gap_2()
                .child(rx::div().text_sm().id(Ids::Subject).child(rx::label(M::OrderBody)))
                // Another inside it, opening on its own.
                .child(Collapsible::new(boxes).trigger_label(M::BoxesInOrder)
                    .content(|_| rx::div().pt_2().text_sm().id(Ids::Value).child(rx::label(M::BoxesBody)).into()))
                .into())
            .into()
    }))
        .child(rx::div().text_xs().id(Ids::Count).text_color(craft_ui::theme::colors().muted_foreground).child(rx::text(move |cx| M::CopiedTimes(cx[copied]))))
        .into();
    let code = cx.derive(move |cx| format!("let open = cx.input({});\nCollapsible::new(open)\n    .trigger_label(\"Order details\"){}\n    .disabled(|_| {})\n    .beside(Button::icon_only(IconName::Copy, \"Copy order number\").ghost())\n    .content(|_| column()\n        .child(details())\n        .child(Collapsible::new(boxes).trigger_label(\"Boxes\")\n            .content(|_| boxes_list()))\n        .into())", cx[open], if cx[indicator] { "" } else { "\n    .show_indicator(false)" }, cx[disabled]));
    Parts { canvas, code, controls: alloc::vec![bool_arg(open, Arg::Checked), bool_arg(indicator, Arg::Indicator), bool_arg(disabled, Arg::Disabled)] }
}

pub(super) const CONTROL_SIZES: Spec = Spec {
    group: Group::Layout, title: M::ControlSizesStory, name: "Control sizes", key: "control size toolbar small large density", icon: GalleryIcon::ControlSizes, about: M::ControlSizesAbout,
    parts: control_sizes,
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
    let canvas = rx::div().w_full().id(Ids::Subject).child(dynamic(move |cx| (cx[size], cx[scale]), move |_, (size, scale)| {
        env::provide_rule(env::Theme, move |cx| {
            let theme = env::get(cx, env::Theme);
            if scale == 1 { alloc::rc::Rc::new((*theme).clone().with_controls(roomy())) } else { theme }
        }, move |_| env::provide(env::ControlSize, Some(SIZES[size as usize]), move |_| rx::row().gap_2().flex_wrap().items_center()
            .child(Button::new(M::Upgrade).primary())
            .child(Tag::new(M::ProPlan).primary())
            .child(Kbd::combo([Text::from(craft_ui::strings::KitMessage::ControlKey), Text::data("K")]))
            .child(Checkbox::new(agree).label(M::Agree))
            .child(Switch::new(wifi).label(M::Wifi))
            .child(ButtonGroup::new().selected(bold).option(0, Button::new(M::Bold)).option(1, Button::new(M::Italic)))
            .child(RadioGroup::new(plan).horizontal().option(0, M::Free).option(1, M::TeamPlan))
            .child(TabBar::new(tab).tab(0u8, M::Overview).tab(1, M::Activity).segmented())
            .child(TextInput::new(name).placeholder(M::SayAName).w(px(160.0)))
            .child(rx::div().w(px(140.0)).child(Slider::new(level).accessibility_label(M::ArgValue)))))
    })).into();
    let code = cx.derive(move |cx| format!(
        "{}env::provide(env::ControlSize, Some(Size::{:?}), |_| row()\n    .child(Button::new(\"Upgrade\").primary())\n    .child(Tag::new(\"Pro plan\").primary())\n    .child(Checkbox::new(agree).label(\"I agree to the terms\"))\n    .child(Switch::new(wifi).label(\"Wi-Fi\"))\n    .child(TextInput::new(name).placeholder(\"Say what to call you\"))\n    // .with_size(..) on one control wins\n)",
        if cx[scale] == 1 { "// Every size taller and wider, through the theme:\n// theme.with_controls(roomy_scale)\n" } else { "" },
        SIZES[cx[size] as usize]));
    Parts { canvas, code, controls: alloc::vec![choice(size, Arg::Size, &[M::XSmall, M::Small, M::Medium, M::Large]), choice(scale, Arg::Scale, &[M::KitScale, M::RoomyScale])] }
}

pub(super) const ACCORDION: Spec = Spec {
    group: Group::Layout, title: M::AccordionStory, name: "Accordion", key: "accordion disclosure faq sections", icon: GalleryIcon::Accordion, about: M::AccordionAbout,
    parts: accordion,
};

fn accordion<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let open = cx.input(alloc::vec::Vec::<u8>::new());
    let inner = cx.input(alloc::vec::Vec::<u8>::new());
    let (multiple, bordered, disabled) = (cx.input(false), cx.input(true), cx.input(false));
    let canvas = rx::div().w_full().max_w(px(420.0)).child(dynamic(move |cx| (cx[multiple], cx[bordered]), move |_, (multiple, bordered)| Accordion::new(open).multiple(multiple).bordered(bordered)
        .disabled(move |cx| cx[disabled])
        .section(0u8, M::ShippingQ, |_| rx::label(M::ShippingA).into())
        // Another accordion inside a section, opening on its own.
        .section(1, M::ReturnsQ, move |_| rx::column().gap_2().child(rx::label(M::ReturnsA))
            .child(Accordion::new(inner).bordered(false)
                .section(0u8, M::ReturnsByMail, |_| rx::label(M::ByMailA).into())
                .section(1, M::ReturnsInStore, |_| rx::label(M::InStoreA).into()))
            .into())
        .disabled_section(2, M::WarrantyQ)
        .into())).into();
    let code = cx.derive(move |cx| format!("Accordion::new(open){}{}{}\n    .section(0, \"Shipping\", |_| shipping())\n    .section(1, \"Returns\", |_| column()\n        .child(label(\"Send it back within thirty days.\"))\n        .child(Accordion::new(ways).bordered(false)\n            .section(0, \"By mail\", |_| by_mail())\n            .section(1, \"In a store\", |_| in_store())).into())\n    .disabled_section(2, \"Warranty\")",
        if cx[multiple] { ".multiple(true)" } else { "" }, if cx[bordered] { "" } else { ".bordered(false)" }, if cx[disabled] { ".disabled(|_| true)" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(multiple, Arg::Multiple), bool_arg(bordered, Arg::Bordered), bool_arg(disabled, Arg::Disabled)] }
}

pub(super) const GROUP_BOX: Spec = Spec {
    group: Group::Layout, title: M::GroupBoxStory, name: "Group box", key: "group box frame settings section", icon: GalleryIcon::GroupBox, about: M::GroupBoxAbout,
    parts: group_box,
};

fn group_box<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::components::GroupBoxVariant;
    let variant = cx.input(0u8);
    let (wifi, agree) = (cx.input(true), cx.input(false));
    let canvas = rx::div().w_full().max_w(px(360.0)).child(dynamic(move |cx| cx[variant], move |_, variant| GroupBox::new()
        .with_variant([GroupBoxVariant::Normal, GroupBoxVariant::Fill, GroupBoxVariant::Outline][variant as usize]).title(M::Connectivity)
        .child(Switch::new(wifi).label(M::Wifi)).child(Checkbox::new(agree).label(M::Agree)).into())).into();
    let code = cx.derive(move |cx| format!("GroupBox::new().with_variant(GroupBoxVariant::{}).title(\"Connectivity\")\n    .child(Switch::new(wifi).label(\"Wi-Fi\"))\n    .child(Checkbox::new(agree).label(\"I agree to the terms\"))", ["Normal", "Fill", "Outline"][cx[variant] as usize]));
    Parts { canvas, code, controls: alloc::vec![choice(variant, Arg::GroupVariant, &[M::Normal, M::Fill, M::Outline])] }
}

pub(super) const TOOLBAR: Spec = Spec {
    group: Group::Layout, title: M::ToolbarStory, name: "Toolbar", key: "toolbar tools roving arrows", icon: GalleryIcon::Toolbar, about: M::ToolbarAbout,
    parts: toolbar,
};

#[messages]
pub enum ToolbarExample {
    #[text("Formatting")] Formatting,
    #[text("Keyboard entry with kit buttons")] KeyboardKit,
    #[text("Keyboard entry with native buttons")] KeyboardNative,
    #[text("Scrolling tools")] Scroll,
    #[text("Mixed tools")] Mixed,
    #[text("Tools")] Tools,
    #[text("Before tools")] Before,
    #[text("After tools")] After,
    #[text("First tool")] First,
    #[text("Second tool")] Second,
    #[text("Last tool")] Last,
    #[text("Start in view")] StartInView,
    #[text("End revealed")] EndRevealed,
    #[text("Input before toolbar")] InputBefore,
    #[text("B")] Bold,
    #[text("U")] Underline,
    #[text("I")] Italic,
    #[text("Night mode")] NightMode,
    #[text("Help")] Help,
}

fn toolbar<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (bold, italic) = (cx.input(false), cx.input(false));
    let undone = cx.input(false);
    let example = cx.input(0u8);
    let (vertical, rtl, disabled) = (cx.input(false), cx.input(false), cx.input(false));
    let args = move |cx: &rx::Ctx<'b>| (cx[vertical], cx[rtl], cx[disabled], cx[example]);
    let canvas = rx::column().gap_3().items_start()
        .child(dynamic(args, move |cx, (vertical, rtl, disabled, example)| {
            match example {
                1 | 2 => return toolbar_keyboard(cx, example == 2),
                3 => return toolbar_scrolling(cx),
                4 => return toolbar_mixed(cx),
                _ => {}
            }
            let mut bar = Toolbar::new().id(Ids::Subject)
                .child(ToolbarGroup::new(M::TextStyle)
                    .child(Toggle::new(bold).icon(IconName::Bold).label(M::Bold))
                    .child(Toggle::new(italic).icon(IconName::Italic).label(M::Italic)))
                .child((if vertical { Separator::horizontal() } else { Separator::vertical() }).id(Ids::Inner))
                .child(Button::new(M::UndoTool).icon(IconName::Undo).ghost().on_click(move |cx| cx[undone] = true));
            if disabled { bar = bar.child(Button::new(M::RedoStr).icon(IconName::Redo).ghost().disabled(|_| true)); }
            if vertical { bar = bar.vertical(); }
            rx::column().gap_3().items_start().child(super::directed(rtl, bar.into()))
                .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| if cx[undone] { M::UndidIt } else { M::Waiting }))).into()
        }))
        .into();
    let code = cx.derive(move |cx| {
        let (vertical, rtl, disabled, example) = args(cx);
        if example > 0 {
            let ends = if example >= 3 { ".no_wrap()" } else { "" };
            let tools = match example {
                1 => ".child(Button::new(\"First tool\").node_ref(first).on_click(focus_first))\n    .child(Button::new(\"Second tool\"))",
                2 => ".child(button().node_ref(first).on(Click, |cx, _| focus_first(cx)).child(label(\"First tool\")))\n    .child(button().child(label(\"Second tool\")))",
                3 => ".child(Button::new(\"First tool\").w(px(100.0)).flex_none())\n    .child(div().w(px(220.0)).flex_none())\n    .child(Button::new(\"Last tool\").w(px(100.0)).flex_none())",
                _ => ".child(Toggle::new(bold).label(\"B\").icon(IconName::Bold))\n    .child(Toggle::new(underline).label(\"U\").icon(IconName::Underline))\n    .child(Toggle::new(italic).label(\"I\").icon(IconName::Italic))\n    .child(Checkbox::new(night).label(\"Night mode\"))\n    .child(Link::new(\"Help\").href(Url::from_static(\"https://example.com/toolbar-help\")))",
            };
            return format!("Toolbar::new().label(\"Tools\").roving_tab_stop(){ends}\n    {tools}");
        }
        super::directed_code(rtl, format!("Toolbar::new(){}\n    .child(ToolbarGroup::new(\"Text style\")\n        .child(Toggle::new(bold).icon(IconName::Bold).label(\"Bold\"))\n        .child(Toggle::new(italic).icon(IconName::Italic).label(\"Italic\")))\n    .child(Separator::{}())\n    .child(Button::new(\"Undo\").icon(IconName::Undo).ghost()){}",
            if vertical { ".vertical()" } else { "" }, if vertical { "horizontal" } else { "vertical" },
            if disabled { "\n    .child(Button::new(\"Redo\").icon(IconName::Redo).ghost().disabled(|_| true))" } else { "" }))
    });
    use ToolbarExample as E;
    let variants = TabBar::new(example).pill().wrap().id(Arg::Variant)
        .tab(0, E::Formatting).tab(1, E::KeyboardKit).tab(2, E::KeyboardNative).tab(3, E::Scroll).tab(4, E::Mixed);
    let formats = move |cx: &rx::Ctx<'b>| cx[example] == 0;
    Parts { canvas, code, controls: alloc::vec![ArgControl::new(Arg::Variant, variants), bool_arg(vertical, Arg::Vertical).when(formats), bool_arg(rtl, Arg::Rtl).when(formats), bool_arg(disabled, Arg::Disabled).when(formats)] }
}

fn toolbar_keyboard<'b>(cx: &mut rx::Ui<'b>, native: bool) -> rx::View<'b> {
    use ToolbarExample as E;
    let first = cx.node_ref();
    let choose_first = move |cx: &mut rx::Ui<'b>| if let Some(first) = cx[first] { first.focus(); };
    let mut tools = Toolbar::new().id(Ids::Subject).label(E::Tools).roving_tab_stop();
    if native {
        tools = tools.child(rx::button().node_ref(first).on(rx::Click, move |cx, _| choose_first(cx)).child(rx::label(E::First)))
            .child(rx::button().child(rx::label(E::Second)));
    } else {
        tools = tools.child(Button::new(E::First).node_ref(first).on_click(choose_first))
            .child(Button::new(E::Second));
    }
    rx::column().gap_3().items_start().child(Button::new(E::Before)).child(tools).child(Button::new(E::After)).into()
}

fn toolbar_scrolling<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    use ToolbarExample as E;
    let offset = cx.input((0.0, 0.0));
    let tools = Toolbar::new().id(Ids::Subject).label(E::Tools).roving_tab_stop().no_wrap()
        .child(Button::new(E::First).w(px(100.0)).flex_none())
        .child(rx::div().w(px(220.0)).flex_none())
        .child(Button::new(E::Last).w(px(100.0)).flex_none());
    rx::column().gap_3().items_start()
        .child(Button::new(E::Before))
        .child(rx::row().id(Ids::Scroller).w(px(170.0)).scroll_x().scroll_offset(offset)
            .child(tools.w(px(436.0)).flex_none()))
        .child(rx::div().id(Ids::Value).child(rx::text(move |cx| if cx[offset].0 > 8.0 { E::EndRevealed } else { E::StartInView })))
        .into()
}

fn toolbar_mixed<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    use ToolbarExample as E;
    let input = cx.input(String::new());
    let (bold, underline, italic, night) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false));
    let tools = Toolbar::new().id(Ids::Subject).label(E::Tools).roving_tab_stop().no_wrap()
        .child(Toggle::new(bold).label(E::Bold).icon(IconName::Bold))
        .child(Toggle::new(underline).label(E::Underline).icon(IconName::Underline))
        .child(Toggle::new(italic).label(E::Italic).icon(IconName::Italic))
        .child(Checkbox::new(night).label(E::NightMode))
        .child(Link::new(E::Help).href(craft_ui::url::Url::from_static("https://example.com/toolbar-help")));
    rx::column().gap_3().items_start().child(TextInput::new(input).label(E::InputBefore)).child(tools).into()
}

pub(super) const RESIZABLE: Spec = Spec {
    group: Group::Layout, title: M::ResizableStory, name: "Resizable", key: "resizable split panes panels splitter", icon: GalleryIcon::Resizable, about: M::ResizableAbout,
    parts: resizable,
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
        .child(dynamic(move |cx| (cx[vertical], cx[label].clone(), cx[size]), move |_, (vertical, label, size)| {
            let mut group = if vertical { Split::vertical() } else { Split::horizontal() };
            if !label.is_empty() { group = group.label(Text::data(label)); }
            // Stacked, the group is taller: each panel keeps room for the
            // other's default minimum (three control heights).
            let navigator_pane = pane(M::Navigator).constrain(80.0..=240.0);
            let navigator_pane = if vertical { navigator_pane.height(112.0) } else { navigator_pane.width(112.0) };
            rx::div().id(Ids::Subject).w_full().h(px(if vertical { 280.0 } else { 200.0 })).rounded_lg().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
                .child(group.with_size(RESIZABLE_SIZES[size as usize])
                    .panel(navigator_pane)
                    .panel(pane(M::Editor))
                    .on_resize(move |cx, sizes| { cx[resized] += 1; cx[navigator] = sizes[0]; }))
                .into()
        }))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| M::Resizes(cx[resized]))))
        .child(rx::div().id(Ids::Count).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::NavigatorWidth(crate::round(cx[navigator]) as u32))))
        .into();
    let code = cx.derive(move |cx| {
        let mut s = format!("Resizable::{}()", if cx[vertical] { "vertical" } else { "horizontal" });
        if !cx[label].is_empty() { s += &format!("\n    .label({})", quoted(&cx[label])); }
        s += &format!("\n    .with_size(Size::{:?})", RESIZABLE_SIZES[cx[size] as usize]);
        let axis = if cx[vertical] { "height" } else { "width" };
        s + &format!("\n    .panel(navigator.{axis}(112.0).constrain(80.0..=240.0))\n    .panel(editor)\n    .on_resize(|cx, sizes| cx[navigator] = sizes[0])")
    });
    Parts { canvas, code, controls: alloc::vec![bool_arg(vertical, Arg::Vertical), text_arg(label, Arg::Label), choice(size, Arg::Size, &[M::XSmall, M::Small, M::Medium])] }
}

/// A resizable story's panel: its name, centered.
fn pane<'b>(name: M) -> rx::Element<'b> {
    rx::div().fill().p_3().center().bg(colors().muted).text_sm().child(rx::label(name))
}

pub(super) const SCROLL_AREA: Spec = Spec {
    group: Group::Layout, title: M::ScrollAreaStory, name: "Scroll area", key: "scroll area scrollbar overflow", icon: GalleryIcon::ScrollArea, about: M::ScrollAreaAbout,
    parts: scroll_area,
};

fn scroll_area<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let always = cx.input(0u8);
    // Built again when the bar's setting changes: the area starts at the top.
    let canvas = rx::div().w_full().max_w(px(320.0)).child(dynamic(move |cx| cx[always], move |cx, always| {
        let offset = cx.input((0.0f32, 0.0f32));
        let mut lines = rx::column();
        for i in 1..=30usize { lines = lines.child(rx::div().px_3().py_1().text_sm().child(rx::label(M::LineN(i)))); }
        rx::column().gap_3()
            .child(rx::div().id(Ids::Subject).w_full().h(px(180.0)).rounded_lg().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
                .child(ScrollArea::new(lines).offset(offset).show(if always == 1 { ScrollbarShow::Always } else { ScrollbarShow::Scrolling })))
            .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| M::ScrolledBy((cx[offset].1 + 0.5) as u32))))
            .into()
    })).into();
    let code = cx.derive(move |cx| format!("ScrollArea::new(lines).offset(offset){}", if cx[always] == 1 { ".show(ScrollbarShow::Always)" } else { ".show(ScrollbarShow::Scrolling)" }));
    Parts { canvas, code, controls: alloc::vec![choice(always, Arg::Scrollbar, &[M::WhileScrolling, M::Always])] }
}

pub(super) const TITLE_BAR: Spec = Spec {
    group: Group::Layout, title: M::TitleBarStory, name: "Title bar", key: "title bar window chrome frame", icon: GalleryIcon::TitleBar, about: M::TitleBarAbout,
    parts: title_bar,
};

fn title_bar<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (title, title_text) = cx.translated_draft(M::Untitled);
    let canvas = rx::div().id(Ids::Subject).w_full().rounded_lg().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
        .child(TitleBar::new().child(rx::div().flex_1().px_3().text_sm().font_medium().child(rx::text(move |cx| cx[title_text].clone()))))
        .child(rx::div().h(px(120.0)).bg(colors().muted))
        .into();
    let code = cx.derive(move |cx| format!("TitleBar::new().child(label({}))", quoted(&cx[title])));
    Parts { canvas, code, controls: alloc::vec![text_arg(title, Arg::Title)] }
}

pub(super) const STATUS_BAR: Spec = Spec {
    group: Group::Layout, title: M::StatusBarStory, name: "Status bar", key: "status bar footer editor", icon: GalleryIcon::StatusBar, about: M::StatusBarAbout,
    parts: status_bar,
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
    let code = cx.derive(|_| String::from("StatusBar::new()\n    .left(row().child(icon(IconName::CircleCheck)).child(label(\"Ready\")))\n    .right(label(\"Ln 4, Col 12\"))\n    .right(Button::new(\"Encoding\").ghost().with_size(Size::XSmall).on_click(|cx| cx[wide] = !cx[wide]))\n    .right(text(|cx| if cx[wide] { \"UTF-16\" } else { \"UTF-8\" }))"));
    Parts { canvas, code, controls: alloc::vec![] }
}

pub(super) const HEADER: Spec = Spec {
    group: Group::Layout, title: M::HeaderStory, name: "Header", key: "header app bar top bar navigation", icon: GalleryIcon::Header, about: M::HeaderAbout,
    parts: header,
};

fn header<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (title, title_text) = cx.translated_draft(M::InboxStr);
    let back = cx.input(false);
    let canvas = rx::column().gap_3().w_full().max_w(px(420.0))
        .child(rx::div().id(Ids::Subject).w_full().rounded_lg().border_1().border_color(Sides::ALL, colors().border).overflow_hidden()
            .child(dynamic(move |cx| cx[title_text].words(), move |cx, _| Header::new()
                .start(Button::new(M::Back).icon(IconName::ChevronLeft).ghost().on_click(move |cx| cx[back] = true))
                .title(cx.untracked(title_text).clone())
                .end(Button::new(M::EditStr).ghost())
                .into())))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| if cx[back] { M::WentBack } else { M::Waiting })))
        .into();
    let code = cx.derive(move |cx| format!("Header::new()\n    .start(Button::new(\"Back\").icon(IconName::ChevronLeft).ghost())\n    .title({})\n    .end(Button::new(\"Edit\").ghost())", quoted(&cx[title])));
    Parts { canvas, code, controls: alloc::vec![text_arg(title, Arg::Title)] }
}


pub(super) const FOCUS_GROUP: Spec = Spec {
    group: Group::Layout, title: M::FocusGroupStory, name: "Focus group", key: "focus group scope manager arrow keys", icon: GalleryIcon::FocusGroup, about: M::FocusGroupAbout,
    parts: focus_group,
};

fn focus_group<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::focus::{self, Move};
    let (wrap, tabbable, skip) = (cx.input(false), cx.input(false), cx.input(false));
    let canvas = rx::column().gap_2().items_start().focus_group()
        .on(rx::KeyDown, move |cx, event| {
            let accept = move |id: Option<craft_ui::name::Id>| id.and_then(|id| id.last::<Ids>()) != Some(Ids::Control);
            let how = Move { wrap: cx[wrap], tabbable: cx[tabbable], accept: if cx[skip] { Some(&accept) } else { None } };
            let moved = match event.key {
                Key::Down => focus::next(how),
                Key::Up => focus::previous(how),
                Key::Home => focus::first(how),
                Key::End => focus::last(how),
                _ => return,
            };
            let _ = moved;
            event.stop_propagation();
        })
        .child(Button::new(M::ItemOne))
        .child(rx::column().gap_2().p_2().border_1().border_color(Sides::ALL, colors().border).rounded_md()
            .child(Button::new(M::ItemTwo).id(Ids::Control))
            // Focusable, but Tab passes it.
            .child(rx::div().role(craft_ui::a11y::Role::Button).focusable().tab_stop(|_| false).px_3().py_1().rounded_md().border_1().border_color(Sides::ALL, colors().border).text_sm().child(rx::label(M::ItemThree))))
        .child(Button::new(M::ItemFour).disabled(|_| true))
        .child(Button::new(M::ItemFive))
        .into();
    let code = cx.derive(move |cx| format!(
        "column().focus_group()\n    .on(KeyDown, |cx, e| {{\n        let how = Move {{ wrap: {}, tabbable: {}, accept: {} }};\n        match e.key {{ Key::Down => focus::next(how), Key::Up => focus::previous(how),\n            Key::Home => focus::first(how), Key::End => focus::last(how), _ => return }};\n    }})\n    .child(one).child(column().child(two).child(three.tab_stop(|_| false)))\n    .child(four.disabled(|_| true)).child(five)",
        cx[wrap], cx[tabbable], if cx[skip] { "Some(&|id| not_two(id))" } else { "None" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(wrap, Arg::Wrap), bool_arg(tabbable, Arg::Tabbable), bool_arg(skip, Arg::Skip)] }
}
