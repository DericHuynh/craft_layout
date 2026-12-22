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
use crate::open_enum;

/// A [`Button`](crate::rx::components::Button).
pub struct Button;

/// What a button's look depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct ButtonOptions {
    /// The button's color variant.
    pub variant: ButtonVariant,
    /// Outlined instead of filled.
    pub outline: bool,
    /// The button's size.
    pub size: Size,
    /// Little horizontal padding, for tight spaces.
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
        // The gap and corners are the size's (`ControlMetrics`): 6 and 6
        // at the default size, as the theme's radius.
        look.flex_row().items_center()
            .justify_center()
            .gap(crate::style::Axes::BOTH, px(o.size.gap()))
            .h(px(height))
            .px(px(padding))
            .rounded(px(o.size.radius()))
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

/// Which panel a [`Surface`] is.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurfaceKind {
    /// A popover.
    Popover,
    /// A menu.
    Menu,
    /// A select's list of options.
    Listbox,
    /// A tooltip.
    Tooltip,
    /// A hover card.
    HoverCard,
    /// A dialog.
    Dialog,
    /// A sheet, sliding in from an edge.
    Sheet,
    /// A notification.
    Toast,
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
    /// The alert's kind, which picks its color.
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

/// What a tag's look depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct TagOptions {
    /// The tag's color variant.
    pub variant: ButtonVariant,
    /// The tag's size.
    pub size: Size,
    /// Outlined instead of filled.
    pub outline: bool,
    /// Fully rounded ends.
    pub rounded_full: bool,
}

impl Styleable for Tag {
    type Options = TagOptions;
}

fn text_mark(look: Look) -> Look { look.w_fit().text_xs().font_medium() }

impl Recipe<Tag> for Kit {
    fn look(&self, o: &TagOptions, look: Look) -> Look {
        let (bg, fg, _, _) = o.variant.colors();
        let bg = bg.unwrap_or(colors().secondary);
        let look = text_mark(look).h_fit().gap_1().px_2().border_1();
        let look = match o.size {
            Size::XSmall | Size::Small => look.py_0(),
            _ => look.py_0p5(),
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

/// Which mark a [`Badge`] shows.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BadgeMark {
    /// A small dot.
    Dot,
    /// An icon.
    Icon,
    /// A number.
    Count,
}

/// A [`Badge`](crate::rx::components::Badge)'s mark on its child.
pub struct Badge;

/// What a badge's look depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct BadgeOptions {
    /// Which mark it shows: a dot, an icon or a count.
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
        let mark = look.rounded_full().bg(o.color);
        match o.mark {
            BadgeMark::Dot => mark.size_2(),
            BadgeMark::Icon => mark.size_4().text_color(c.danger_foreground).flex_row().items_center().justify_center(),
            BadgeMark::Count => text_mark(mark).h_4().min_w_4().px_1().text_no_wrap().text_color(c.danger_foreground).line_height(px(16.0)),
        }
    }
}

/// The parts of a checkbox, switch or radio button.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChoicePart {
    /// The row holding the control and its label (its `disabled` style
    /// applies while disabled).
    Row,
    /// A checkbox's box (its `selected` style while checked).
    Box,
    /// A switch's track (its `selected` style while on).
    Track,
    /// A switch's thumb (its `selected` style while on).
    Thumb,
    /// A radio button's circle.
    Circle,
    /// The dot inside a chosen radio button.
    Dot,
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
            // The thumb at the track's end when on: placed by layout, not a
            // transform (the window's first transform repaints it whole).
            ChoicePart::Track => look.w_9().h_5().p(px(2.0)).rounded_full().bg(c.input).flex_row().selected(|s| s.bg(c.primary).justify_end()),
            ChoicePart::Thumb => look.size_4().rounded_full().bg(c.background).shadow_xs(),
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

/// The parts of a tab bar.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TabPart {
    /// The whole bar (with prefix and suffix).
    Bar,
    /// The row of tabs.
    List,
    /// One tab (its `selected` style while selected, `disabled` while
    /// disabled).
    Tab,
}

/// A [`TabBar`](crate::rx::components::TabBar).
pub struct Tabs;

/// What a tab bar's look depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct TabsOptions {
    /// The tab bar's variant.
    pub variant: crate::components::TabVariant,
    /// Which part is styled.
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

/// The parts of an accordion.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccordionPart {
    /// The whole accordion.
    Root,
    /// Between a section and the next.
    Divider,
    /// A section's header (its `disabled` style while disabled).
    Header,
    /// The chevron in a section's header.
    Chevron,
    /// A section's open content.
    Body,
}

/// An [`Accordion`](crate::rx::components::Accordion).
pub struct Accordion;

/// What an accordion's look depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct AccordionOptions {
    /// A border around the accordion and between its sections.
    pub bordered: bool,
    /// Which part is styled.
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

/// The parts of a slider.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SliderPart {
    /// The whole control (its `disabled` style while disabled).
    Root,
    /// The track the thumb moves along.
    Track,
    /// The part of the track up to the value.
    Fill,
    /// The handle at the value (its `active` style while dragged).
    Thumb,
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
            // Dragged, a ring around it.
            SliderPart::Thumb => look.size_4().rounded_full().border_2().border_color(crate::style::Sides::ALL, c.primary).bg(c.background).shadow_xs()
                .active(|s| s.outline(4.0, c.ring.opacity(0.5))),
        }
    }
}

/// The parts of a group box.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GroupBoxPart {
    /// The whole group box.
    Root,
    /// Its title.
    Title,
    /// What it groups.
    Body,
}

/// A [`GroupBox`](crate::rx::components::GroupBox).
pub struct GroupBox;

/// What a group box's look depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GroupBoxOptions {
    /// The group box's variant.
    pub variant: crate::components::GroupBoxVariant,
    /// Which part is styled.
    pub part: GroupBoxPart,
}

impl Styleable for GroupBox {
    type Options = GroupBoxOptions;
}

fn panel_frame(look: Look) -> Look {
    look.rounded_lg().border_1().border_color(crate::style::Sides::ALL, colors().border)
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
                GroupBoxVariant::Outline => panel_frame(look).gap_3().p_4(),
            },
        }
    }
}

/// The parts of a card.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CardPart {
    /// The whole card.
    Root,
    /// What is above the title.
    Header,
    /// The heading and the body, in one padded column.
    Content,
    /// The title and description together.
    Heading,
    /// Its title.
    Title,
    /// The text under the title.
    Description,
    /// What it holds.
    Body,
    /// What is below the body.
    Footer,
}

/// A [`Card`](crate::rx::components::Card).
pub struct Card;

impl Styleable for Card {
    type Options = CardPart;
}

impl Recipe<Card> for Kit {
    fn look(&self, part: &CardPart, look: Look) -> Look {
        let c = colors();
        match part {
            CardPart::Root => panel_frame(look).bg(c.background).text_color(c.foreground).overflow_hidden().shadow_xs(),
            CardPart::Header => look.p_3().border_b_1().border_color(crate::style::Sides::ALL, c.border),
            CardPart::Content => look.p_3().gap_3(),
            CardPart::Heading => look.gap_1(),
            CardPart::Title => look.text_sm().font_semibold(),
            CardPart::Description => look.text_xs().text_color(c.muted_foreground),
            CardPart::Body => look.gap_2(),
            CardPart::Footer => look.p_3().gap_2().justify_end().border_t_1().border_color(crate::style::Sides::ALL, c.border),
        }
    }
}

/// A run of [`Typography`](crate::rx::components::Typography).
pub struct Typography;

/// What a run of typography's look depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct TypographyOptions {
    /// What the text is.
    pub kind: crate::components::TextKind,
    /// Its color, by what it says.
    pub tone: crate::components::TextTone,
}

impl Styleable for Typography {
    type Options = TypographyOptions;
}

impl Recipe<Typography> for Kit {
    fn look(&self, o: &TypographyOptions, look: Look) -> Look {
        use crate::components::{TextKind, TextTone};
        let c = colors();
        let look = match o.kind {
            TextKind::H1 => look.text_4xl().font_extrabold().tracking_tight(),
            TextKind::H2 => look.text_3xl().font_semibold().tracking_tight(),
            TextKind::H3 => look.text_2xl().font_semibold().tracking_tight(),
            TextKind::H4 => look.text_xl().font_semibold(),
            TextKind::Paragraph => look.text_base().leading_relaxed(),
            TextKind::Lead => look.text_xl(),
            TextKind::Small => look.text_sm().font_medium().leading_none(),
            TextKind::Blockquote => look.text_base().italic().pl_4().border_l_2().border_color(crate::style::Sides::ALL, c.border),
            TextKind::Code => look.font_mono().text_sm().px_1().rounded_sm().bg(c.muted).w_fit(),
        };
        match o.tone {
            TextTone::Default => look,
            TextTone::Muted => look.text_color(c.muted_foreground),
            TextTone::Danger => look.text_color(c.danger),
            // The theme's accent as it reads on its background (the links' color):
            // its primary is often the foreground's own near-black or near-white.
            TextTone::Accent => look.text_color(c.link),
        }
    }
}

/// The parts of an empty state.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EmptyPart {
    /// The whole empty state.
    Root,
    /// The title and description together.
    Header,
    /// Its title.
    Title,
    /// The text under the title.
    Description,
    /// The row of actions under them.
    Actions,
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

/// The parts of a menu's or a select's list.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListPart {
    /// A menu item (its `disabled` style while disabled).
    MenuItem,
    /// A select's option (its `disabled` style while disabled).
    Option,
    /// The icon before an item's label.
    ItemIcon,
    /// A line between groups of items.
    Separator,
    /// A heading over a group of items.
    Label,
    /// What a filtered list shows when nothing matches.
    Empty,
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

/// The parts of a select's trigger.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SelectPart {
    /// The button (its `disabled` style while disabled).
    Trigger,
    /// The placeholder shown while nothing is chosen.
    Placeholder,
    /// The chevron at the trigger's end.
    Chevron,
    /// An option in its list: over the kit's list option
    /// (`ListPart::Option`), for one instance's `.style_part`.
    Option,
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
            // A preferred size, so an explicit width or a narrow field wins.
            SelectPart::Trigger => look.items_center().justify_between().gap_2().h_9().px_3().w(px(180.0)).min_w_0().rounded_md().border_1().border_color(crate::style::Sides::ALL, c.input).bg(c.background).text_sm().shadow_xs().disabled(|s| s.opacity(0.5).cursor_not_allowed()),
            SelectPart::Placeholder => look.text_color(c.muted_foreground),
            SelectPart::Chevron => look.text_color(c.muted_foreground),
            // Options look like a list's; this part is for overrides.
            _ => look,
        }
    }
}

/// The parts of a text field.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextInputPart {
    /// The field's box.
    Field,
    /// Behind selected text.
    Selection,
    /// The placeholder shown while it is empty.
    Placeholder,
    /// The text cursor.
    Caret,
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
            TextInputPart::Field => look.px_3().py_2().text_sm().line_height(px(20.0)).border_1().rounded_md().border_color(crate::style::Sides::ALL, c.input).bg(c.background).disabled(|s| s.opacity(0.5).cursor_not_allowed()),
            TextInputPart::Selection => look.bg(c.selection),
            TextInputPart::Placeholder => look.text_color(c.muted_foreground),
            TextInputPart::Caret => look.w(px(1.0)).bg(c.caret),
        }
    }
}

/// The parts of a breadcrumb.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BreadcrumbPart {
    /// The whole breadcrumb.
    Root,
    /// A step before the current one (`hover` while it is a link).
    Step,
    /// The current, last step.
    Current,
    /// The mark between steps.
    Separator,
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

/// The parts of a separator.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SeparatorPart {
    /// The line itself.
    Line,
    /// The row of a labeled separator: line, label, line.
    Labeled,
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

/// What an [`Avatar`](crate::rx::components::Avatar) shows.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AvatarKind {
    /// A name's initials, on one of eight colors picked by the name.
    Initials,
    /// No name: a person icon.
    Placeholder,
    /// An avatar group's `+n`.
    Count,
}

/// What an avatar's look depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct AvatarOptions {
    /// Initials, a person icon or a count.
    pub kind: AvatarKind,
    /// The avatar's size.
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

/// The parts of a [`DescriptionList`](crate::rx::components::DescriptionList).
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DescriptionListPart {
    /// The whole list.
    Root,
    /// A row of items (its bottom border when the list is bordered).
    Row,
    /// The cell around one label and value.
    Cell,
    /// An item's label.
    Label,
    /// An item's value.
    Value,
    /// A line across the list between items.
    Divider,
}

/// What a description list's look depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct DescriptionListOptions {
    /// Which part is styled.
    pub part: DescriptionListPart,
    /// A border around the list and between its rows.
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

/// The parts of a [`Label`](crate::rx::components::Label).
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LabelPart {
    /// The label's row: its text and any secondary text.
    Root,
    /// The muted text after the label.
    Secondary,
    /// The mark of a required field.
    Required,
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
            LabelPart::Required => look.text_color(colors().danger),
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

/// The parts of a rating.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RatingPart {
    /// The row of stars (its `disabled` style while disabled).
    Root,
    /// The box around a star, which takes the pointer.
    Cell,
    /// A star, before the rating's color lights it.
    Star,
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

/// Where a step stands against the current one.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StepPhase {
    /// Before the current step.
    Done,
    /// The current step.
    Current,
    /// After it.
    Next,
}

/// The parts of a stepper.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StepperPart {
    /// A step and the line after it.
    Item,
    /// The step's button: its marker and text.
    Step,
    /// The circle with its number, icon or check.
    Marker,
    /// The step's title and description together.
    Text,
    /// The step's title.
    Title,
    /// The step's description, under its title.
    Description,
    /// The line from a step to the next.
    Line,
}

/// A [`Stepper`](crate::rx::components::Stepper)'s part, for a step in a
/// phase, across or down.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct StepperOptions {
    /// Which part is styled.
    pub part: StepperPart,
    /// The marker's and line's phase (a line is `Done` once its step is).
    pub phase: StepPhase,
    /// Steps run down instead of across.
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
                    StepPhase::Current => look.bg(c.background).border_color(crate::style::Sides::ALL, c.ring).text_color(c.foreground),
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

/// The parts of a one-time code field.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OtpPart {
    /// The row of boxes.
    Root,
    /// A digit's box (its `selected` style on the box the next digit
    /// goes in, while it has focus).
    Cell,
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
