//! What can be styled by a recipe (see [`crate::recipe`]): a marker per
//! component or shared surface, its options, and the kit's look for it.
//!
//! An app restyles one with `env::refine(env::Looks::<looks::Button>::KEY, Brand, ..)`,
//! where `Brand: Recipe<looks::Button>`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::components::{ButtonVariant, Size};
use crate::recipe::{Kit, Look, Recipe, Styleable};
use crate::style::{Styled, px};
use crate::theme::colors;
use crate::view::FluentBuilder;

/// A [`Button`](crate::rx::components::Button).
pub struct Button;

/// What a button's look depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct ButtonOptions {
    pub variant: ButtonVariant,
    pub outline: bool,
    pub size: Size,
    pub compact: bool,
    /// Only an icon: square, named by its label or tooltip.
    pub icon_only: bool,
}

impl Styleable for Button {
    type Options = ButtonOptions;
}

impl Recipe<Button> for Kit {
    fn look(&self, o: &ButtonOptions, look: Look) -> Look {
        let (bg, fg, hover, active) = o.variant.colors();
        let border = colors().border;
        let (text_size, leading) = o.size.text();
        let padding = if o.compact || o.icon_only { 4.0 } else { o.size.padding_x() };
        let height = o.size.height();
        let (variant, outline) = (o.variant, o.outline);
        look.flex_row().items_center()
            .justify_center()
            .gap_1p5()
            .h(px(height))
            .px(px(padding))
            .rounded_theme()
            .text_size(px(text_size))
            .line_height(px(leading))
            .font_medium()
            .text_color(fg)
            .when(o.icon_only, |s| s.w(px(height)).px_0())
            .when(variant == ButtonVariant::Text || variant == ButtonVariant::Link, |s| s.px_0().h_auto())
            .when(!outline, |s| s.when_some(bg, |s, bg| s.bg(bg)))
            .when(outline, |s| s.border_1().border_color(crate::style::Sides::ALL, border))
            .when(variant == ButtonVariant::Secondary && !outline, |s| s.shadow_xs())
            .hover(|s| match (variant, hover) {
                (ButtonVariant::Link, _) => s.underline(),
                (_, Some(hover)) if !outline => s.bg(hover),
                (_, _) if outline => s.bg(colors().accent),
                _ => s,
            })
            .active(|s| match active {
                Some(active) if !outline => s.bg(active),
                _ => s,
            })
            .selected(|s| s.when_some(active, |s, active| s.bg(active)))
            .disabled(|s| s.opacity(0.5).cursor_not_allowed())
    }
}

crate::open_enum! {
/// Which panel a [`Surface`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurfaceKind in surface_kind_views {
    Popover,
    Menu,
    /// A select's list of options.
    Listbox,
    Tooltip,
    HoverCard,
    Dialog,
    Sheet,
    /// A notification.
    Toast,
}
}

/// The panel of an overlay: popovers, menus, a select's list, tooltips,
/// dialogs, sheets and toasts. One recipe restyles them all.
pub struct Surface;

impl Styleable for Surface {
    type Options = SurfaceKind;
}

impl Recipe<Surface> for Kit {
    fn look(&self, kind: &SurfaceKind, look: Look) -> Look {
        let c = colors();
        // Panels keep their content off their rounded corners (`GEOMETRY.md`
        // §4, decision 3).
        let look = look.avoid_corners();
        match kind {
            SurfaceKind::Dialog | SurfaceKind::Sheet => look
                .bg(c.background)
                .text_color(c.foreground)
                .border_1()
                .border_color(crate::style::Sides::ALL, c.border)
                .shadow_lg()
                .when(*kind == SurfaceKind::Dialog, |s| s.rounded_lg()),
            SurfaceKind::Toast => look.rounded_lg().border_1().border_color(crate::style::Sides::ALL, c.border).bg(c.popover).text_color(c.popover_foreground).shadow_lg(),
            SurfaceKind::Tooltip => look.popover_style().rounded_md().shadow_md(),
            _ => look.popover_style(),
        }
    }
}

/// The ring a focused element shows when focus came from the keyboard.
pub struct FocusIndicator;

impl Styleable for FocusIndicator {
    type Options = ();
}

impl Recipe<FocusIndicator> for Kit {
    fn look(&self, _: &(), look: Look) -> Look {
        // Offset from the element, so the page shows between them and the
        // ring reads against any fill (a white or a red button).
        look.outline(2.0, colors().ring).outline_offset(2.0)
    }
}

/// An [`Alert`](crate::rx::components::Alert): the box, and the icon's color.
pub struct Alert;

/// What an alert's look depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct AlertOptions {
    pub variant: crate::components::AlertVariant,
    /// The box, or the icon beside the text.
    pub icon: bool,
}

impl Styleable for Alert {
    type Options = AlertOptions;
}

impl Recipe<Alert> for Kit {
    fn look(&self, o: &AlertOptions, look: Look) -> Look {
        let color = o.variant.color();
        if o.icon {
            return look.pt_0p5().text_color(color);
        }
        look.items_start().gap_3().px_4().py_3().rounded_lg().border_1().border_color(crate::style::Sides::ALL, color.opacity(0.4)).bg(color.opacity(0.08))
    }
}

/// A [`Tag`](crate::rx::components::Tag).
pub struct Tag;

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct TagOptions {
    pub variant: ButtonVariant,
    pub size: Size,
    pub outline: bool,
    pub rounded_full: bool,
}

impl Styleable for Tag {
    type Options = TagOptions;
}

impl Recipe<Tag> for Kit {
    fn look(&self, o: &TagOptions, look: Look) -> Look {
        let (bg, fg, _, _) = o.variant.colors();
        let bg = bg.unwrap_or(colors().secondary);
        let look = look.w_fit().h_fit().gap_1().px_2().border_1().font_medium();
        let look = match o.size {
            Size::XSmall | Size::Small => look.py_0().text_xs(),
            _ => look.py_0p5().text_xs(),
        };
        let look = if o.outline { look.border_color(crate::style::Sides::ALL, bg).text_color(bg) } else { look.bg(bg).border_color(crate::style::Sides::ALL, bg).text_color(fg) };
        if o.rounded_full { look.rounded_full() } else { look.rounded_md() }
    }
}

/// [`Kbd`](crate::rx::components::Kbd) key caps.
pub struct Kbd;

impl Styleable for Kbd {
    type Options = ();
}

impl Recipe<Kbd> for Kit {
    fn look(&self, _: &(), look: Look) -> Look {
        let c = colors();
        look.px_1().h_5().min_w_5().justify_center().rounded_sm().border_1().border_color(crate::style::Sides::ALL, c.border).bg(c.muted).text_color(c.muted_foreground).text_xs()
    }
}

/// A [`Link`](crate::rx::components::Link).
pub struct Link;

impl Styleable for Link {
    type Options = ();
}

impl Recipe<Link> for Kit {
    fn look(&self, _: &(), look: Look) -> Look {
        let c = colors();
        look.cursor_pointer().text_color(c.link).hover(|s| s.text_color(c.link_hover).underline()).active(|s| s.text_color(c.link_active))
    }
}

/// A [`Progress`](crate::rx::components::Progress) bar: its track, or the part
/// filled.
pub struct Progress;

impl Styleable for Progress {
    /// `true`: the filled part.
    type Options = bool;
}

impl Recipe<Progress> for Kit {
    fn look(&self, fill: &bool, look: Look) -> Look {
        let c = colors();
        if *fill {
            look.h_full().rounded_full().bg(c.progress_bar)
        } else {
            look.w_full().h_2().rounded_full().overflow_hidden().bg(c.progress_bar.opacity(0.2))
        }
    }
}

crate::open_enum! {
/// Which mark a [`Badge`] shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BadgeMark in badge_mark_views {
    Dot,
    Icon,
    Count,
}
}

/// A [`Badge`](crate::rx::components::Badge)'s mark on its child.
pub struct Badge;

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct BadgeOptions {
    pub mark: BadgeMark,
    /// Its color (the danger color unless one was set).
    pub color: crate::style::Color,
}

impl Styleable for Badge {
    type Options = BadgeOptions;
}

impl Recipe<Badge> for Kit {
    fn look(&self, o: &BadgeOptions, look: Look) -> Look {
        let c = colors();
        match o.mark {
            BadgeMark::Dot => look.size_2().rounded_full().bg(o.color),
            BadgeMark::Icon => look.size_4().rounded_full().bg(o.color).text_color(c.danger_foreground).flex_row().items_center().justify_center(),
            BadgeMark::Count => look.w_fit().h_4().min_w_4().px_1().text_no_wrap().rounded_full().bg(o.color).text_color(c.danger_foreground).text_xs().line_height(px(16.0)).font_medium(),
        }
    }
}

crate::open_enum! {
/// The parts of a checkbox, switch or radio button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChoicePart in choice_part_views {
    /// The row holding the control and its label (its `disabled` style
    /// applies while disabled).
    Row,
    /// A checkbox's box (its `selected` style while checked).
    Box,
    /// A switch's track and thumb (their `selected` styles while on).
    Track,
    Thumb,
    /// A radio button's circle and the dot inside it when chosen.
    Circle,
    Dot,
}
}

/// Checkboxes, switches and radio buttons.
pub struct Choice;

impl Styleable for Choice {
    type Options = ChoicePart;
}

impl Recipe<Choice> for Kit {
    fn look(&self, part: &ChoicePart, look: Look) -> Look {
        let c = colors();
        match part {
            ChoicePart::Row => look.flex_row().items_center().gap_2().items_center().disabled(|s| s.opacity(0.5).cursor_not_allowed()),
            ChoicePart::Box => look
                .size_4()
                .rounded_sm()
                .border_1()
                .flex_row()
                .items_center()
                .justify_center()
                .border_color(crate::style::Sides::ALL, c.input)
                .selected(|s| s.bg(c.primary).border_color(crate::style::Sides::ALL, c.primary).text_color(c.primary_foreground)),
            ChoicePart::Track => look.w_9().h_5().p(px(2.0)).rounded_full().bg(c.input).selected(|s| s.bg(c.primary)),
            ChoicePart::Thumb => look.size_4().rounded_full().bg(c.background).shadow_xs().translate_x(0.0).selected(|s| s.translate_x(16.0)),
            ChoicePart::Circle => look
                .size_4()
                .rounded_full()
                .border_1()
                .flex_row()
                .items_center()
                .justify_center()
                .border_color(crate::style::Sides::ALL, c.input)
                .selected(|s| s.border_color(crate::style::Sides::ALL, c.primary)),
            ChoicePart::Dot => look.size_2().rounded_full().bg(c.primary),
        }
    }
}

crate::open_enum! {
/// The parts of a tab bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TabPart in tab_part_views {
    /// The whole bar (with prefix and suffix).
    Bar,
    /// The row of tabs.
    List,
    /// One tab (its `selected` style while selected, `disabled` while
    /// disabled).
    Tab,
}
}

/// A [`TabBar`](crate::rx::components::TabBar).
pub struct Tabs;

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct TabsOptions {
    pub variant: crate::components::TabVariant,
    pub part: TabPart,
}

impl Styleable for Tabs {
    type Options = TabsOptions;
}

impl Recipe<Tabs> for Kit {
    fn look(&self, o: &TabsOptions, look: Look) -> Look {
        use crate::components::TabVariant;
        let c = colors();
        let clear = crate::style::Color::Fixed(crate::style::Rgba::TRANSPARENT);
        match o.part {
            TabPart::Bar => look.items_center().gap_2().when(o.variant == TabVariant::Underline, |bar| bar.border_b_1().border_color(crate::style::Sides::ALL, c.border)),
            TabPart::List => look
                .items_center()
                .when(o.variant == TabVariant::Segmented, |list| list.p_1().gap_1().rounded_lg().bg(c.muted))
                .when(o.variant == TabVariant::Pill || o.variant == TabVariant::Outline, |list| list.gap_1()),
            TabPart::Tab => {
                let look = look.items_center().justify_center().gap_1p5().h_8().px_3().text_sm().disabled(|s| s.opacity(0.5).cursor_not_allowed());
                match o.variant {
                    TabVariant::Underline => look.text_color(c.muted_foreground).border_b_2().border_color(crate::style::Sides::ALL, clear).selected(|s| s.text_color(c.foreground).border_b_2().border_color(crate::style::Sides::ALL, c.primary).font_medium()),
                    TabVariant::Pill => look.rounded_full().text_color(c.muted_foreground).selected(|s| s.rounded_full().bg(c.primary).text_color(c.primary_foreground)),
                    TabVariant::Segmented => look.h_7().rounded_md().text_color(c.muted_foreground).selected(|s| s.h_7().rounded_md().bg(c.background).shadow_xs().text_color(c.foreground)),
                    TabVariant::Outline => look.rounded_md().border_1().border_color(crate::style::Sides::ALL, clear).text_color(c.muted_foreground).selected(|s| s.rounded_md().border_1().border_color(crate::style::Sides::ALL, c.border).bg(c.background).text_color(c.foreground)),
                }
            }
        }
    }
}

crate::open_enum! {
/// The parts of an accordion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccordionPart in accordion_part_views {
    Root,
    /// Between a section and the next.
    Divider,
    /// A section's header (its `disabled` style while disabled).
    Header,
    Chevron,
    /// A section's open content.
    Body,
}
}

/// An [`Accordion`](crate::rx::components::Accordion).
pub struct Accordion;

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct AccordionOptions {
    pub bordered: bool,
    pub part: AccordionPart,
}

impl Styleable for Accordion {
    type Options = AccordionOptions;
}

impl Recipe<Accordion> for Kit {
    fn look(&self, o: &AccordionOptions, look: Look) -> Look {
        let c = colors();
        match o.part {
            AccordionPart::Root => look.when(o.bordered, |root| root.px_4().rounded_lg().border_1().border_color(crate::style::Sides::ALL, c.border)),
            AccordionPart::Divider => look.when(o.bordered, |section| section.border_b_1().border_color(crate::style::Sides::ALL, c.border)),
            AccordionPart::Header => look.items_center().gap_2().py_3().text_sm().font_medium().disabled(|s| s.opacity(0.5).cursor_not_allowed()),
            AccordionPart::Chevron => look.text_color(c.muted_foreground),
            AccordionPart::Body => look.pb_3().text_sm(),
        }
    }
}

crate::open_enum! {
/// The parts of a slider.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SliderPart in slider_part_views {
    /// The whole control (its `disabled` style while disabled).
    Root,
    Track,
    /// The part of the track up to the value.
    Fill,
    Thumb,
}
}

/// A [`Slider`](crate::rx::components::Slider).
pub struct Slider;

impl Styleable for Slider {
    type Options = SliderPart;
}

impl Recipe<Slider> for Kit {
    fn look(&self, part: &SliderPart, look: Look) -> Look {
        let c = colors();
        match part {
            SliderPart::Root => look.w_full().h_5().flex_row().items_center().cursor_pointer().disabled(|s| s.opacity(0.5).cursor_not_allowed()),
            SliderPart::Track => look.w_full().h_1p5().rounded_full().bg(c.muted),
            SliderPart::Fill => look.h_full().rounded_full().bg(c.primary),
            // The slider places it on the track's middle, at its value.
            SliderPart::Thumb => look.size_4().rounded_full().border_2().border_color(crate::style::Sides::ALL, c.primary).bg(c.background).shadow_xs(),
        }
    }
}

crate::open_enum! {
/// The parts of a group box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GroupBoxPart in group_box_part_views {
    Root,
    Title,
    /// What it groups.
    Body,
}
}

/// A [`GroupBox`](crate::rx::components::GroupBox).
pub struct GroupBox;

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GroupBoxOptions {
    pub variant: crate::components::GroupBoxVariant,
    pub part: GroupBoxPart,
}

impl Styleable for GroupBox {
    type Options = GroupBoxOptions;
}

impl Recipe<GroupBox> for Kit {
    fn look(&self, o: &GroupBoxOptions, look: Look) -> Look {
        use crate::components::GroupBoxVariant;
        let c = colors();
        match o.part {
            GroupBoxPart::Root => look.gap_2(),
            GroupBoxPart::Title => look.text_sm().font_medium().text_color(c.muted_foreground),
            GroupBoxPart::Body => match o.variant {
                GroupBoxVariant::Normal => look.gap_3(),
                GroupBoxVariant::Fill => look.gap_3().p_4().rounded_lg().bg(c.group_box),
                GroupBoxVariant::Outline => look.gap_3().p_4().rounded_lg().border_1().border_color(crate::style::Sides::ALL, c.border),
            },
        }
    }
}

crate::open_enum! {
/// The parts of an empty state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EmptyPart in empty_part_views {
    Root,
    /// The title and description together.
    Header,
    Title,
    Description,
    /// The row of actions under them.
    Actions,
}
}

/// An [`Empty`](crate::rx::components::Empty) state.
pub struct Empty;

impl Styleable for Empty {
    type Options = EmptyPart;
}

impl Recipe<Empty> for Kit {
    fn look(&self, part: &EmptyPart, look: Look) -> Look {
        match part {
            EmptyPart::Root => look.items_center().justify_center().text_center().gap_4().p_8(),
            EmptyPart::Header => look.items_center().gap_1().max_w(px(360.0)),
            EmptyPart::Title => look.text_base().font_semibold(),
            EmptyPart::Description => look.text_sm().text_color(colors().muted_foreground),
            EmptyPart::Actions => look.gap_2().flex_wrap().justify_center(),
        }
    }
}

crate::open_enum! {
/// The parts of a menu's or a select's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListPart in list_part_views {
    /// A menu item (its `disabled` style while disabled).
    MenuItem,
    /// A select's option (its `disabled` style while disabled).
    Option,
    /// The icon before an item's label.
    ItemIcon,
    Separator,
    /// A heading over a group of items.
    Label,
    /// What a filtered list shows when nothing matches.
    Empty,
}
}

/// The rows of a [`PopupMenu`](crate::rx::components::PopupMenu) and a
/// [`Select`](crate::rx::components::Select)'s list.
pub struct List;

impl Styleable for List {
    type Options = ListPart;
}

impl Recipe<List> for Kit {
    fn look(&self, part: &ListPart, look: Look) -> Look {
        let c = colors();
        let row = |look: Look| look.items_center().gap_2().h_8().px_2().rounded_md().text_sm().disabled(|s| s.opacity(0.5));
        match part {
            ListPart::MenuItem => row(look).hover(|s| s.bg(c.accent).text_color(c.accent_foreground)).focus(|s| s.bg(c.accent).text_color(c.accent_foreground)),
            ListPart::Option => row(look).hover(|s| s.bg(c.accent)).focus(|s| s.bg(c.accent)).selected(|s| s.bg(c.accent).font_medium()),
            ListPart::ItemIcon => look.text_color(c.muted_foreground),
            ListPart::Separator => look.h_px().bg(c.border),
            ListPart::Label => look.px_2().py_1p5().text_xs().font_medium().text_color(c.muted_foreground),
            ListPart::Empty => look.px_2().py_3().text_sm().text_color(c.muted_foreground),
        }
    }
}

crate::open_enum! {
/// The parts of a select's trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SelectPart in select_part_views {
    /// The button (its `disabled` style while disabled).
    Trigger,
    /// The placeholder shown while nothing is chosen.
    Placeholder,
    Chevron,
}
}

/// A [`Select`](crate::rx::components::Select)'s trigger.
pub struct Select;

impl Styleable for Select {
    type Options = SelectPart;
}

impl Recipe<Select> for Kit {
    fn look(&self, part: &SelectPart, look: Look) -> Look {
        let c = colors();
        match part {
            SelectPart::Trigger => look.items_center().justify_between().gap_2().h_9().px_3().min_w(px(180.0)).rounded_md().border_1().border_color(crate::style::Sides::ALL, c.input).bg(c.background).text_sm().shadow_xs().disabled(|s| s.opacity(0.5).cursor_not_allowed()),
            SelectPart::Placeholder => look.text_color(c.muted_foreground),
            SelectPart::Chevron => look.text_color(c.muted_foreground),
        }
    }
}

crate::open_enum! {
/// The parts of a text field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextInputPart in text_input_part_views {
    Field,
    /// Behind selected text.
    Selection,
    Placeholder,
    Caret,
}
}

/// A [`TextInput`](crate::rx::components::TextInput) or text area.
pub struct TextInput;

impl Styleable for TextInput {
    type Options = TextInputPart;
}

impl Recipe<TextInput> for Kit {
    fn look(&self, part: &TextInputPart, look: Look) -> Look {
        let c = colors();
        match part {
            TextInputPart::Field => look.px_3().py_2().text_sm().line_height(px(20.0)).border_1().rounded_md().border_color(crate::style::Sides::ALL, c.input).bg(c.background),
            TextInputPart::Selection => look.bg(c.selection),
            TextInputPart::Placeholder => look.text_color(c.muted_foreground),
            TextInputPart::Caret => look.w(px(1.0)).bg(c.caret),
        }
    }
}

crate::open_enum! {
/// The parts of a breadcrumb.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BreadcrumbPart in breadcrumb_part_views {
    Root,
    /// A step before the current one (`hover` while it is a link).
    Step,
    /// The current, last step.
    Current,
    Separator,
}
}

/// A [`Breadcrumb`](crate::rx::components::Breadcrumb).
pub struct Breadcrumb;

impl Styleable for Breadcrumb {
    type Options = BreadcrumbPart;
}

impl Recipe<Breadcrumb> for Kit {
    fn look(&self, part: &BreadcrumbPart, look: Look) -> Look {
        let c = colors();
        let step = |look: Look| look.items_center().gap_1().px_1().rounded_sm();
        match part {
            BreadcrumbPart::Root => look.items_center().gap_1p5().text_sm(),
            BreadcrumbPart::Step => step(look).text_color(c.muted_foreground).hover(|s| s.text_color(c.foreground)),
            BreadcrumbPart::Current => step(look).text_color(c.foreground).font_medium(),
            BreadcrumbPart::Separator => look.text_color(c.muted_foreground),
        }
    }
}

crate::open_enum! {
/// The parts of a separator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SeparatorPart in separator_part_views {
    /// The line itself.
    Line,
    /// The row of a labeled separator: line, label, line.
    Labeled,
}
}

/// A [`Separator`](crate::rx::components::Separator).
pub struct Separator;

impl Styleable for Separator {
    type Options = SeparatorPart;
}

impl Recipe<Separator> for Kit {
    fn look(&self, part: &SeparatorPart, look: Look) -> Look {
        let c = colors();
        match part {
            SeparatorPart::Line => look.border_color(crate::style::Sides::ALL, c.border),
            SeparatorPart::Labeled => look.w_full().gap_2().text_xs().text_color(c.muted_foreground),
        }
    }
}

crate::open_enum! {
/// What an [`Avatar`](crate::rx::components::Avatar) shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AvatarKind in avatar_kind_views {
    /// A name's initials, on one of eight colors picked by the name.
    Initials,
    /// No name: a person icon.
    Placeholder,
    /// An avatar group's `+n`.
    Count,
}
}

/// What an avatar's look depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct AvatarOptions {
    pub kind: AvatarKind,
    pub size: Size,
    /// Which of eight colors the name picks (0 to 7), for `Initials`.
    pub tint: u8,
}

/// An [`Avatar`](crate::rx::components::Avatar).
pub struct Avatar;

impl Styleable for Avatar {
    type Options = AvatarOptions;
}

/// The colors initials sit on, picked by the name.
/// 700 shades, so white initials meet WCAG AA on every one (4.9 to 7.1).
pub const AVATAR_TINTS: [u32; 8] = [0x1d4ed8, 0x6d28d9, 0xbe185d, 0xc2410c, 0x047857, 0x0e7490, 0xa16207, 0xb91c1c];

/// The side of an avatar of `size`, in pixels.
pub fn avatar_side(size: Size) -> f32 {
    match size {
        Size::XSmall => 20.0,
        Size::Small => 24.0,
        Size::Medium => 32.0,
        Size::Large => 48.0,
    }
}

impl Recipe<Avatar> for Kit {
    fn look(&self, o: &AvatarOptions, look: Look) -> Look {
        let c = colors();
        let side = avatar_side(o.size);
        let look = look.size(crate::style::Axes::BOTH, px(side)).rounded_full().items_center().justify_center().overflow_hidden();
        match o.kind {
            AvatarKind::Initials => look.bg(crate::style::rgb(AVATAR_TINTS[usize::from(o.tint % 8)])).text_color(crate::style::rgb(0xffffff)).font_semibold().text_size(px(side * 0.4)),
            AvatarKind::Placeholder => look.bg(c.muted).text_color(c.muted_foreground),
            AvatarKind::Count => look.bg(c.muted).text_color(c.muted_foreground).text_xs().font_medium(),
        }
    }
}

crate::open_enum! {
/// The parts of a [`DescriptionList`](crate::rx::components::DescriptionList).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DescriptionListPart in description_list_part_views {
    Root,
    /// A row of items (its bottom border when the list is bordered).
    Row,
    /// The cell around one label and value.
    Cell,
    Label,
    Value,
    /// A line across the list between items.
    Divider,
}
}

/// What a description list's look depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct DescriptionListOptions {
    pub part: DescriptionListPart,
    pub bordered: bool,
}

/// A [`DescriptionList`](crate::rx::components::DescriptionList).
pub struct DescriptionList;

impl Styleable for DescriptionList {
    type Options = DescriptionListOptions;
}

impl Recipe<DescriptionList> for Kit {
    fn look(&self, o: &DescriptionListOptions, look: Look) -> Look {
        let c = colors();
        match o.part {
            DescriptionListPart::Root => look.text_sm().when(o.bordered, |s| s.rounded_lg().border_1().border_color(crate::style::Sides::ALL, c.border)),
            DescriptionListPart::Row => look.when(o.bordered, |s| s.border_b_1().border_color(crate::style::Sides::ALL, c.border)),
            DescriptionListPart::Cell => look.px_3().py_2(),
            DescriptionListPart::Label => look.text_color(c.muted_foreground),
            DescriptionListPart::Value => look,
            DescriptionListPart::Divider => look.h_px().bg(c.border),
        }
    }
}

/// A [`Skeleton`](crate::rx::components::skeleton): the block (its pulse is the
/// component's).
pub struct Skeleton;

impl Styleable for Skeleton {
    type Options = ();
}

impl Recipe<Skeleton> for Kit {
    fn look(&self, _: &(), look: Look) -> Look {
        look.h_4().rounded_md().bg(colors().skeleton)
    }
}

crate::open_enum! {
/// The parts of a [`Label`](crate::rx::components::Label).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LabelPart in label_part_views {
    Root,
    /// The muted text after the label.
    Secondary,
}
}

/// A [`Label`](crate::rx::components::Label).
pub struct Label;

impl Styleable for Label {
    type Options = LabelPart;
}

impl Recipe<Label> for Kit {
    fn look(&self, part: &LabelPart, look: Look) -> Look {
        match part {
            LabelPart::Root => look.items_center().gap_1(),
            LabelPart::Secondary => look.text_color(colors().muted_foreground),
        }
    }
}


/// A [`Toolbar`](crate::rx::components::Toolbar): its row of controls.
pub struct Toolbar;

impl Styleable for Toolbar {
    /// `true`: it runs down.
    type Options = bool;
}

impl Recipe<Toolbar> for Kit {
    fn look(&self, vertical: &bool, look: Look) -> Look {
        // Across, its controls wrap onto another line where they do not fit.
        if *vertical { look.flex_col().items_stretch().gap_1() } else { look.flex_row().items_center().flex_wrap().gap_1() }
    }
}

/// A [`StatusBar`](crate::rx::components::StatusBar) along an edge.
pub struct StatusBar;

impl Styleable for StatusBar {
    type Options = ();
}

impl Recipe<StatusBar> for Kit {
    fn look(&self, _: &(), look: Look) -> Look {
        let c = colors();
        look.w_full().items_center().gap_3().px_3().py_1().text_xs().text_color(c.muted_foreground).bg(c.background).border_t_1().border_color(crate::style::Sides::ALL, c.border)
    }
}

crate::open_enum! {
/// The parts of a rating.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RatingPart in rating_part_views {
    /// The row of stars (its `disabled` style while disabled).
    Root,
    /// The box around a star, which takes the pointer.
    Cell,
    /// A star, before the rating's color lights it.
    Star,
}
}

/// A [`Rating`](crate::rx::components::Rating).
pub struct Rating;

impl Styleable for Rating {
    type Options = RatingPart;
}

impl Recipe<Rating> for Kit {
    fn look(&self, part: &RatingPart, look: Look) -> Look {
        let c = colors();
        match part {
            RatingPart::Root => look.flex_row().items_center().rounded_md().disabled(|s| s.cursor_not_allowed()),
            RatingPart::Cell => look.p_0p5().cursor_pointer(),
            RatingPart::Star => look.size_5().text_color(c.muted_foreground),
        }
    }
}

crate::open_enum! {
/// Where a step stands against the current one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StepPhase in step_phase_views {
    /// Before the current step.
    Done,
    Current,
    /// After it.
    Next,
}
}

crate::open_enum! {
/// The parts of a stepper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StepperPart in stepper_part_views {
    /// A step and the line after it.
    Item,
    /// The step's button: its marker and text.
    Step,
    /// The circle with its number, icon or check.
    Marker,
    Text,
    Title,
    Description,
    /// The line from a step to the next.
    Line,
}
}

/// A [`Stepper`](crate::rx::components::Stepper)'s part, for a step in a
/// phase, across or down.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct StepperOptions {
    pub part: StepperPart,
    /// The marker's and line's phase (a line is `Done` once its step is).
    pub phase: StepPhase,
    pub vertical: bool,
}

/// A [`Stepper`](crate::rx::components::Stepper).
pub struct Stepper;

impl Styleable for Stepper {
    type Options = StepperOptions;
}

impl Recipe<Stepper> for Kit {
    fn look(&self, o: &StepperOptions, look: Look) -> Look {
        let c = colors();
        match o.part {
            StepperPart::Item if o.vertical => look.flex_col().items_start(),
            StepperPart::Item => look.flex_row().items_center(),
            // Down, the text beside the marker; across, under it, so steps
            // stay narrow enough for a phone.
            StepperPart::Step if o.vertical => look.flex_row().items_center().gap_2().p_1().rounded_md().hover(|s| s.bg(c.accent)).disabled(|s| s.cursor_not_allowed()),
            StepperPart::Step => look.flex_col().items_center().text_center().gap_1().p_1().rounded_md().hover(|s| s.bg(c.accent)).disabled(|s| s.cursor_not_allowed()),
            StepperPart::Marker => {
                let look = look.size_7().rounded_full().flex_row().items_center().justify_center().text_xs().font_semibold().border_1();
                match o.phase {
                    StepPhase::Done => look.bg(c.primary).border_color(crate::style::Sides::ALL, c.primary).text_color(c.primary_foreground),
                    StepPhase::Current => look.bg(c.background).border_color(crate::style::Sides::ALL, c.primary).text_color(c.primary),
                    _ => look.bg(c.background).border_color(crate::style::Sides::ALL, c.border).text_color(c.muted_foreground),
                }
            }
            // A step's text wraps between words, never inside one; the
            // lines between steps give first.
            StepperPart::Text if o.vertical => look.flex_col().min_w_content(),
            StepperPart::Text => look.flex_col().items_center().min_w_content(),
            StepperPart::Title => look.text_sm().font_medium().text_color(c.foreground),
            StepperPart::Description => look.text_xs().text_color(c.muted_foreground),
            StepperPart::Line => {
                let look = if o.vertical { look.w(crate::style::px(1.0)).h_6().translate_x(17.5) } else { look.h(crate::style::px(1.0)).min_w(crate::style::px(12.0)).translate_y(17.5) };
                look.bg(if o.phase == StepPhase::Done { c.primary } else { c.border })
            }
        }
    }
}

crate::open_enum! {
/// The parts of a one-time code field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OtpPart in otp_part_views {
    /// The row of boxes.
    Root,
    /// A digit's box (its `selected` style on the box the next digit
    /// goes in, while it has focus).
    Cell,
}
}

/// An [`OtpInput`](crate::rx::components::OtpInput).
pub struct Otp;

impl Styleable for Otp {
    type Options = OtpPart;
}

impl Recipe<Otp> for Kit {
    fn look(&self, part: &OtpPart, look: Look) -> Look {
        let c = colors();
        match part {
            OtpPart::Root => look.flex_row().items_center().gap_2().cursor_text(),
            OtpPart::Cell => look.size_10().flex_row().items_center().justify_center().rounded_md().border_1().border_color(crate::style::Sides::ALL, c.input).bg(c.background).text_lg().font_medium().text_color(c.foreground)
                .selected(|s| s.border_color(crate::style::Sides::ALL, c.ring).border_2()),
        }
    }
}
