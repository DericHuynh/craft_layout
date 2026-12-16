//! Themes, scoped: the storybook's own UI (explorer, bars, a story's
//! header and panels) and the components (the example pages and a story's
//! canvas) each take a theme of their own, chosen from a picker that shows
//! every theme's colors. The designer makes a custom theme (light or dark,
//! an accent, a radius) with a live preview and its palette, and applies
//! it to the UI, the components, or both.
//!
//! Each scope is an `env::provide_rule(env::Theme, ..)`: everything under
//! it reads that theme, so the two never mix, and changing one repaints
//! only what is under it.

use alloc::rc::Rc;
use alloc::string::String;
use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::Toggle;
use craft_ui::style::Rgba;
use craft_ui::theme::ColorToken;
use crate::round;

/// A theme to pick: a preset, or the one made in the designer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Preset { Dark, Light, Midnight, Ocean, Forest, Rose, Sunset, Wireframe, Custom }

impl Preset {
    pub const ALL: [Preset; 9] = [Preset::Dark, Preset::Light, Preset::Midnight, Preset::Ocean, Preset::Forest, Preset::Rose, Preset::Sunset, Preset::Wireframe, Preset::Custom];

    pub fn title(self) -> ThemeMsg {
        match self {
            Preset::Dark => ThemeMsg::Dark,
            Preset::Light => ThemeMsg::Light,
            Preset::Midnight => ThemeMsg::Midnight,
            Preset::Ocean => ThemeMsg::Ocean,
            Preset::Forest => ThemeMsg::Forest,
            Preset::Rose => ThemeMsg::Rose,
            Preset::Sunset => ThemeMsg::Sunset,
            Preset::Wireframe => ThemeMsg::Wireframe,
            Preset::Custom => ThemeMsg::Custom,
        }
    }

    /// Its theme; `Custom` is the designer's.
    pub fn theme(self, custom: &Custom) -> Theme {
        match self {
            Preset::Dark => Theme::dark(),
            Preset::Light => Theme::light(),
            Preset::Midnight => Theme::dark().with_accent(rgb(0x818cf8).into()),
            Preset::Ocean => Theme::light().with_accent(rgb(0x0369a1).into()),
            Preset::Forest => Theme::dark().with_accent(rgb(0x10b981).into()),
            Preset::Rose => Theme::light().with_accent(rgb(0xe11d48).into()),
            Preset::Sunset => Theme::dark().with_accent(rgb(0xf97316).into()),
            Preset::Wireframe => Theme::wireframe(),
            Preset::Custom => custom.theme(),
        }
    }
}

/// The designer's theme: a base, an accent, a radius.
#[derive(Clone, PartialEq, Debug)]
pub struct Custom { pub dark: bool, pub accent: Rgba, pub radius: f32 }

impl Custom {
    pub fn theme(&self) -> Theme {
        let base = if self.dark { Theme::dark() } else { Theme::light() };
        let mut theme = base.with_accent(self.accent);
        theme.radius = self.radius;
        theme
    }
}

/// The accents the designer offers in one press.
const ACCENTS: [u32; 8] = [0x6366f1, 0x8b5cf6, 0xec4899, 0xe11d48, 0xf97316, 0xeab308, 0x10b981, 0x0ea5e9];

#[messages]
pub enum ThemeMsg {
    #[text("Dark")] Dark,
    #[text("Light")] Light,
    #[text("Midnight")] Midnight,
    #[text("Ocean")] Ocean,
    #[text("Forest")] Forest,
    #[text("Rose")] Rose,
    #[text("Sunset")] Sunset,
    #[text("Wireframe")] Wireframe,
    #[text("Custom")] Custom,
    #[text("Storybook")] Ui,
    #[text("Components")] Components,
    #[text("Theme designer")] Designer,
    #[text("Design a theme…")] DesignATheme,
    #[text("Make a theme: a base, an accent and a radius. The preview and the palette follow as you go; apply it to the storybook, the components, or both.")] DesignerAbout,
    #[text("Base")] Base,
    #[text("Accent")] Accent,
    #[text("Radius")] Radius,
    #[text("{0} px")] Px(u32),
    #[text("Apply to")] ApplyTo,
    #[text("Storybook")] UseUi,
    #[text("Components")] UseComponents,
    #[text("Both")] UseBoth,
    #[text("Preview")] Preview,
    #[text("Palette")] Palette,
    #[text("Create account")] PreviewTitle,
    #[text("Pick a name; you can change it later.")] PreviewAbout,
    #[text("Name")] PreviewName,
    #[text("Continue")] PreviewContinue,
    #[text("Cancel")] PreviewCancel,
    #[text("Email me updates")] PreviewUpdates,
    #[text("New")] PreviewNew,
    #[text("Setup")] PreviewSetup,
    #[text("Background")] TBackground,
    #[text("Foreground")] TForeground,
    #[text("Primary")] TPrimary,
    #[text("On primary")] TOnPrimary,
    #[text("Muted")] TMuted,
    #[text("Muted text")] TMutedText,
    #[text("Accent")] TAccent,
    #[text("Border")] TBorder,
    #[text("Ring")] TRing,
    #[text("Danger")] TDanger,
    #[text("Theme")] ThemeLabel,
}

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ThemeIds { UiTheme, ComponentTheme, Pick(Scope, Preset), DesignerLink, Designer, UseUi, UseComponents, UseBoth, Base, Radius, Preview, Accent(u32) }

impl Names<kind::Id> for ThemeIds {}

/// Where a theme applies.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Scope { Ui, Components }

/// Which scopes flash their updates: the storybook's UI, the components
/// (pages, a story's canvas, the designer's preview), both, or neither.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FlashScope { Off, Ui, Components, Both }

impl FlashScope {
    pub fn ui(self) -> bool { matches!(self, FlashScope::Ui | FlashScope::Both) }
    pub fn components(self) -> bool { matches!(self, FlashScope::Components | FlashScope::Both) }
}

/// The scopes' cells: what theme each has picked, the designer's, and
/// which flash their updates.
#[derive(Clone, Copy)]
pub struct Themes<'b> {
    pub ui: rx::Input<'b, Preset>,
    pub components: rx::Input<'b, Preset>,
    pub base: rx::Input<'b, u8>,
    pub accent: rx::Input<'b, Option<Rgba>>,
    pub radius: rx::Input<'b, f32>,
    pub custom: rx::Derived<'b, Custom>,
    pub ui_theme: rx::Derived<'b, Rc<Theme>>,
    pub components_theme: rx::Derived<'b, Rc<Theme>>,
    /// Whether each picker's list is open.
    open_ui: rx::Input<'b, bool>,
    open_components: rx::Input<'b, bool>,
    /// Set when a picker's "Design a theme…" is pressed: the shell opens
    /// the designer.
    pub design: rx::Input<'b, bool>,
    /// Which scopes flash their updates.
    pub flash: rx::Input<'b, FlashScope>,
}

impl<'b> Themes<'b> {
    /// `flash`: which scopes flash their updates at first.
    pub fn new(cx: &mut rx::Ui<'b>, flash: FlashScope) -> Self {
        let (ui, components) = (cx.input(Preset::Dark), cx.input(Preset::Dark));
        let (base, accent, radius) = (cx.input(1u8), cx.input(Some(rgb(0x8b5cf6).into())), cx.input(10.0f32));
        let custom = cx.derive(move |cx| Custom { dark: cx[base] == 1, accent: cx[accent].unwrap_or(rgb(0x8b5cf6).into()), radius: round(cx[radius]) });
        let ui_theme = cx.derive(move |cx| Rc::new(cx[ui].theme(&cx[custom])));
        let components_theme = cx.derive(move |cx| Rc::new(cx[components].theme(&cx[custom])));
        Themes { ui, components, base, accent, radius, custom, ui_theme, components_theme, open_ui: cx.input(false), open_components: cx.input(false), design: cx.input(false), flash: cx.input(flash) }
    }

    pub fn within<'c>(self) -> Themes<'c> where 'b: 'c {
        Themes {
            ui: self.ui.within(), components: self.components.within(), base: self.base.within(), accent: self.accent.within(),
            radius: self.radius.within(), custom: self.custom.within(), ui_theme: self.ui_theme.within(), components_theme: self.components_theme.within(),
            open_ui: self.open_ui.within(), open_components: self.open_components.within(), design: self.design.within(), flash: self.flash.within(),
        }
    }

    fn picked(self, scope: Scope) -> rx::Input<'b, Preset> { match scope { Scope::Ui => self.ui, Scope::Components => self.components } }

    /// `children` in the components' scope: their theme, and their update
    /// flashes (which hold under it, whatever the storybook's say).
    pub fn components<V: rx::IntoView<'b>>(self, children: impl FnOnce(&mut rx::Ui<'b>) -> V + 'b) -> rx::View<'b> {
        let flash = self.flash;
        env::provide_rule(env::Theme, move |cx| cx[self.components_theme].clone(), move |cx| {
            rx::div().text_color(colors().foreground).flash_updates_with(move |cx| cx[flash].components()).child(children(cx))
        })
    }

    /// `children` in the storybook's own theme.
    pub fn ui<V: rx::IntoView<'b>>(self, children: impl FnOnce(&mut rx::Ui<'b>) -> V + 'b) -> rx::View<'b> {
        env::provide_rule(env::Theme, move |cx| cx[self.ui_theme].clone(), children)
    }

    /// The quick switch: dark or light, for the UI and the components.
    pub fn dark_toggle(self) -> rx::components::Toggle<'b> {
        let ui = self.ui;
        let components = self.components;
        Toggle::new(rx::components::Binding::split(move |cx| cx[ui].theme(&cx[self.custom]).dark, move |cx, dark: bool| {
            let to = if dark { Preset::Dark } else { Preset::Light };
            cx[ui] = to;
            cx[components] = to;
        }))
    }
}

/// A theme's colors in a row of dots: its background, foreground,
/// primary, accent and border.
fn swatch<'b>(theme: impl Fn(&rx::Ctx<'b>) -> Rc<Theme> + Clone + 'b) -> rx::Element<'b> {
    let mut row = rx::row().items_center().p_1().gap_1().rounded_full().border_1().border_color(Sides::ALL, colors().border)
        .style_with({ let theme = theme.clone(); move |cx, s| s.bg(theme(cx).color(ColorToken::Background)) });
    for token in [ColorToken::Foreground, ColorToken::Primary, ColorToken::Muted, ColorToken::Border] {
        let theme = theme.clone();
        row = row.child(rx::div().size_3().rounded_full().style_with(move |cx, s| s.bg(theme(cx).color(token))));
    }
    row
}

fn preset_theme<'b>(themes: Themes<'b>, preset: Preset) -> impl Fn(&rx::Ctx<'b>) -> Rc<Theme> + Clone + 'b {
    move |cx| Rc::new(preset.theme(&cx[themes.custom]))
}

/// A scope's picker: a button showing the theme in use, its colors and its
/// name, that opens the list of themes, each with its colors; and, last,
/// the designer.
pub fn picker<'b>(themes: Themes<'b>, scope: Scope) -> rx::Element<'b> {
    use rx::components::Popover;
    let open = match scope { Scope::Ui => themes.open_ui, Scope::Components => themes.open_components };
    let picked = themes.picked(scope);
    let current = move |cx: &rx::Ctx<'b>| match scope { Scope::Ui => cx[themes.ui_theme].clone(), Scope::Components => cx[themes.components_theme].clone() };
    let trigger = rx::button().id(match scope { Scope::Ui => ThemeIds::UiTheme, Scope::Components => ThemeIds::ComponentTheme })
        .role(craft_ui::a11y::Role::Button).focusable().cursor_pointer()
        .aria_label(match scope { Scope::Ui => ThemeMsg::Ui, Scope::Components => ThemeMsg::Components })
        .flex_row().items_center().gap_2().w_full().px_2().h_10().rounded_lg().text_sm()
        .when(State::Hover, |s| s.bg(colors().accent))
        .child(rx::div().text_color(colors().muted_foreground).child(rx::label(match scope { Scope::Ui => ThemeMsg::Ui, Scope::Components => ThemeMsg::Components })).flex_1())
        .child(swatch(current))
        .child(rx::div().font_medium().child(rx::text(move |cx| Text::from(cx[picked].title()))))
        .child(rx::icon(IconName::ChevronDown).size(Axes::BOTH, px(14.0)).text_color(colors().muted_foreground));
    rx::div().child(Popover::new().open(open).placement(Placement::BottomStart).trigger(trigger).content(move |_| {
        let (themes, picked, open) = (themes.within(), picked.within(), open.within());
        let mut list = rx::div().w(px(240.0)).gap_0p5();
        for preset in Preset::ALL {
            list = list.child(rx::button().id(ThemeIds::Pick(scope, preset)).role(craft_ui::a11y::Role::MenuItem).focusable().cursor_pointer()
                .aria_label(preset.title())
                .flex_row().items_center().gap_3().px_2().py_1p5().rounded_md().text_sm()
                .when(State::Hover, |s| s.bg(colors().accent))
                .style_with(move |cx, s| if cx[picked] == preset { s.bg(colors().accent).font_semibold() } else { s })
                .child(swatch(preset_theme(themes, preset)))
                .child(rx::div().child(rx::label(preset.title())).flex_1())
                .child(rx::icon(IconName::Check).size(Axes::BOTH, px(14.0)).style_with(move |cx, s| if cx[picked] == preset { s } else { s.invisible() }))
                .on(Click, move |cx, _| { cx[picked] = preset; cx[open] = false; }));
        }
        list.child(rx::div().h(px(1.0)).my_1().bg(colors().border))
            .child(rx::button().id(ThemeIds::DesignerLink).role(craft_ui::a11y::Role::MenuItem).focusable().cursor_pointer()
                .flex_row().items_center().gap_3().px_2().py_1p5().rounded_md().text_sm()
                .when(State::Hover, |s| s.bg(colors().accent))
                .child(rx::icon(IconName::Palette).size(Axes::BOTH, px(16.0)))
                .child(rx::label(ThemeMsg::DesignATheme))
                .on(Click, move |cx, _| { cx[open] = false; cx[themes.design] = true; }))
            .into()
    }))
}

/// The designer: its controls, the preview in the theme it makes, and the
/// theme's palette.
pub fn designer<'b>(cx: &mut rx::Ui<'b>, themes: Themes<'b>) -> rx::View<'b> {
    use rx::components::{Button, ColorPicker, Slider, TabBar};
    let custom_theme = cx.derive(move |cx| Rc::new(cx[themes.custom].theme()));
    let mut chips = rx::row().gap_2().flex_wrap();
    for hex in ACCENTS {
        chips = chips.child(rx::button().id(ThemeIds::Accent(hex)).role(craft_ui::a11y::Role::Radio).focusable().cursor_pointer()
            .aria_label(Text::data(rx::components::hex_code(rgb(hex).into())))
            .size_8().rounded_full().bg(rgb(hex)).border_2()
            .style_with(move |cx, s| if cx[themes.accent] == Some(rgb(hex).into()) { s.border_color(Sides::ALL, colors().foreground) } else { s.border_color(Sides::ALL, colors().background) })
            .on(Click, move |cx, _| cx[themes.accent] = Some(rgb(hex).into())));
    }
    let row = |name: ThemeMsg, control: rx::Element<'b>| rx::div().gap_2().child(rx::div().text_sm().font_medium().child(rx::label(name))).child(control);
    let controls = rx::div().gap_5().p_5().rounded_2xl().border_1().border_color(Sides::ALL, colors().border).bg(colors().background).shadow_sm()
        .child(row(ThemeMsg::Base, rx::div().child(TabBar::new(themes.base).id(ThemeIds::Base).segmented().tab(0u8, ThemeMsg::Light).tab(1, ThemeMsg::Dark))))
        .child(row(ThemeMsg::Accent, rx::div().gap_3().child(chips).child(ColorPicker::new(themes.accent).id(ThemeIds::Accent(0)))))
        .child(row(ThemeMsg::Radius, rx::row().items_center().gap_3()
            .child(Slider::new(themes.radius).label(ThemeMsg::Radius).id(ThemeIds::Radius).range(0.0, 20.0).step(1.0).flex_1())
            .child(rx::div().w(px(48.0)).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| ThemeMsg::Px(round(cx[themes.radius]) as u32))))))
        .child(row(ThemeMsg::ApplyTo, rx::row().gap_2().flex_wrap()
            .child(Button::new(ThemeMsg::UseUi).id(ThemeIds::UseUi).outline().icon(IconName::PanelLeft).on_click(move |cx| cx[themes.ui] = Preset::Custom))
            .child(Button::new(ThemeMsg::UseComponents).id(ThemeIds::UseComponents).outline().icon(IconName::Square).on_click(move |cx| cx[themes.components] = Preset::Custom))
            .child(Button::new(ThemeMsg::UseBoth).id(ThemeIds::UseBoth).primary().icon(IconName::Check).on_click(move |cx| { cx[themes.ui] = Preset::Custom; cx[themes.components] = Preset::Custom; }))));
    // The preview and the palette, in the theme being made.
    let flash = themes.flash;
    let preview = env::provide_rule(env::Theme, move |cx| cx[custom_theme].clone(), move |cx| {
        let name = cx.input(String::from("Ada"));
        let updates = cx.input(true);
        let tab = cx.input(0u8);
        let done = cx.input(62.0f32);
        let card = rx::div().id(ThemeIds::Preview).gap_4().p_6().rounded_theme().border_1().border_color(Sides::ALL, colors().border)
            .bg(colors().background).text_color(colors().foreground).shadow_md()
            .child(rx::row().items_center().justify_between().gap_2()
                .child(rx::div().text_lg().font_semibold().child(rx::label(ThemeMsg::PreviewTitle)))
                .child(rx::components::Tag::new(ThemeMsg::PreviewNew).primary()))
            .child(rx::div().text_sm().text_color(colors().muted_foreground).child(rx::label(ThemeMsg::PreviewAbout)))
            .child(TabBar::new(tab).tab(0u8, ThemeMsg::PreviewName).tab(1, ThemeMsg::PreviewSetup))
            .child(rx::components::TextInput::new(name).label(ThemeMsg::PreviewName))
            .child(rx::components::Checkbox::new(updates).label(ThemeMsg::PreviewUpdates))
            .child(rx::components::Progress::new(move |cx| cx[done]))
            .child(rx::row().justify_end().gap_2()
                .child(Button::new(ThemeMsg::PreviewCancel).ghost())
                .child(Button::new(ThemeMsg::PreviewContinue).primary().icon(IconName::ArrowRight)));
        let mut palette = rx::grid().gap_3().grid_cols(2);
        for (token, name) in [
            (ColorToken::Background, ThemeMsg::TBackground), (ColorToken::Foreground, ThemeMsg::TForeground),
            (ColorToken::Primary, ThemeMsg::TPrimary), (ColorToken::PrimaryForeground, ThemeMsg::TOnPrimary),
            (ColorToken::Muted, ThemeMsg::TMuted), (ColorToken::MutedForeground, ThemeMsg::TMutedText),
            (ColorToken::Accent, ThemeMsg::TAccent), (ColorToken::Border, ThemeMsg::TBorder),
            (ColorToken::Ring, ThemeMsg::TRing), (ColorToken::Danger, ThemeMsg::TDanger),
        ] {
            palette = palette.child(rx::row().items_center().gap_3().min_w_0()
                .child(rx::div().size_9().rounded_lg().border_1().border_color(Sides::ALL, colors().border).flex_shrink_0()
                    .style_with(move |cx, s| s.bg(cx[custom_theme].color(token))))
                .child(rx::div().min_w_0()
                    .child(rx::div().text_sm().font_medium().child(rx::label(name)))
                    .child(rx::div().text_xs().font_mono().text_color(colors().muted_foreground)
                        .child(rx::text(move |cx| Text::data(rx::components::hex_code(cx[custom_theme].color(token))))))));
        }
        rx::div().gap_4().p_5().rounded_2xl().bg(colors().muted).text_color(colors().foreground).flash_updates_with(move |cx| cx[flash].components())
            .child(rx::div().text_xs().font_semibold().tracking_wide().text_color(colors().muted_foreground).child(rx::label(ThemeMsg::Preview)))
            .child(card)
            .child(rx::div().text_xs().font_semibold().tracking_wide().text_color(colors().muted_foreground).child(rx::label(ThemeMsg::Palette)))
            .child(rx::div().p_4().rounded_xl().bg(colors().background).border_1().border_color(Sides::ALL, colors().border).child(palette))
    });
    let size = cx.bounds_cell();
    rx::div().gap_6()
        .child(rx::div().gap_2()
            .child(rx::row().items_center().gap_3()
                .child(rx::row().size_10().rounded_xl().items_center().justify_center().bg(linear_gradient(135.0, rgb(0x6366f1), rgb(0xec4899))).shadow_md()
                    .child(rx::icon(IconName::Palette).size(Axes::BOTH, px(20.0)).text_color(rgb(0xffffff))))
                .child(rx::div().text_3xl().font_extrabold().tracking_tight().child(rx::label(ThemeMsg::Designer))))
            .child(rx::div().text_base().text_color(colors().muted_foreground).child(rx::label(ThemeMsg::DesignerAbout))))
        .child(rx::grid().gap_6().bounds(size)
            .style_with(move |cx, s| s.grid_cols(if cx[size].width > 820.0 { 2 } else { 1 }))
            .child(controls)
            .child(preview))
        .into()
}
