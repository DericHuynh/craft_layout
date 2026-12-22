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

mod preferences;
use preferences::{Choice, Preferences};
use alloc::rc::Rc;
use alloc::string::String;
use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::Binding;
use craft_ui::style::Rgba;
use craft_ui::theme::ColorToken;
use crate::round;
use crate::icons::{self, GalleryIcon, IconStyle};

/// The shell, demo surfaces and menus use the same set of neutral tones.
/// Keep chart and status colors distinguishable even when a custom accent
/// is very close to the canvas color.
fn gallery_theme(dark: bool, accent: Rgba) -> Theme {
    use ColorToken::*;
    let base = if dark { Theme::dark() } else { Theme::light() };
    let tone = |night, day| Rgba::from(rgb(if dark { night } else { day }));
    let canvas = tone(0x0e1219, 0xf3f6f9);
    let surface = tone(0x191f29, 0xffffff);
    let panel = tone(0x131922, 0xfcfdff);
    let text = tone(0xf3f6fc, 0x141d2c);
    let muted = tone(0xa9b6c9, 0x526278);
    let edge = tone(0x2c3543, 0xdce3eb);
    let secondary = tone(0x273140, 0xe9eef4);
    let hover = secondary.mix(accent, 0.06);
    let selected = panel.mix(accent, if dark { 0.13 } else { 0.09 });
    let ink = if accent.contrast_ratio(selected) >= 4.5 { accent } else { text };
    let good = tone(0x56dbac, 0x00744e);
    let bad = tone(0xff91a1, 0xb62349);
    let on_status = if dark { canvas } else { Rgba::WHITE };
    let mut theme = craft_ui::theme::ThemeEdit::new().radius(8.0).apply(&base);
    for (key, color) in [
        (Background, surface), (Foreground, text), (Muted, canvas), (MutedForeground, muted),
        (Sidebar, panel), (SidebarForeground, text), (SidebarBorder, edge),
        (SidebarAccent, selected), (SidebarAccentForeground, ink),
        (Border, edge), (InputBorder, tone(0x465367, 0xc2ccd9)),
        (Popover, surface), (PopoverForeground, text),
        (Secondary, secondary), (SecondaryForeground, text),
        (SecondaryHover, hover), (SecondaryActive, selected),
        (Accent, hover), (AccentForeground, text),
        (TabBar, canvas), (TabBarSegmented, canvas), (Tab, canvas),
        (TabForeground, muted), (TabActive, surface), (TabActiveForeground, text),
        (List, surface), (ListEven, panel), (ListHead, panel), (ListHover, hover), (ListActive, selected),
        (Table, surface), (TableEven, panel), (TableHead, panel), (TableHeadForeground, muted),
        (TableHover, hover), (TableActive, selected), (TableRowBorder, edge),
        (Success, good), (SuccessForeground, on_status), (Danger, bad), (DangerForeground, on_status),
        (Info, tone(0x91bfff, 0x285caa)), (InfoForeground, on_status),
        (Warning, tone(0xffc572, 0x935100)), (WarningForeground, on_status),
        (ProgressBar, accent), (SliderBar, accent), (Skeleton, tone(0x425066, 0xd4dee9)),
        (ChartGrid, edge), (ChartBullish, good), (ChartBearish, bad),
        (Chart1, tone(0x75b9ff, 0x276dc0)), (Chart2, tone(0x51d6b7, 0x008975)),
        (Chart3, tone(0xa196ff, 0x7561d2)), (Chart4, tone(0xffbf72, 0xc4781c)),
        (Chart5, tone(0xf68daa, 0xca4776)),
    ] {
        theme = theme.with(key, color);
    }
    theme.with_accent(accent)
}

pub(crate) fn dark_theme() -> Theme {
    gallery_theme(true, rgb(0x62e0c2).into())
}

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
            Preset::Dark => dark_theme(),
            Preset::Light => gallery_theme(false, rgb(0x006b60).into()),
            Preset::Midnight => gallery_theme(true, rgb(0x818cf8).into()),
            Preset::Ocean => gallery_theme(false, rgb(0x0369a1).into()).with_extension(IconStyle::Detailed),
            Preset::Forest => gallery_theme(true, rgb(0x10b981).into()),
            Preset::Rose => gallery_theme(false, rgb(0xe11d48).into()),
            Preset::Sunset => gallery_theme(true, rgb(0xf97316).into()),
            Preset::Wireframe => Theme::wireframe().with_extension(IconStyle::Diagram),
            Preset::Custom => custom.theme(),
        }
    }
}

/// The designer's theme: a base, an accent, a radius.
#[derive(Clone, PartialEq, Debug)]
pub struct Custom { pub dark: bool, pub accent: Rgba, pub radius: f32 }

impl Custom {
    pub fn theme(&self) -> Theme {
        craft_ui::theme::ThemeEdit::new().radius(self.radius).apply(&gallery_theme(self.dark, self.accent))
    }
}

/// The accents the designer offers in one press.
const ACCENTS: [u32; 8] = [0x6366f1, 0x8b5cf6, 0xec4899, 0xe11d48, 0xf97316, 0xeab308, 0x10b981, 0x0ea5e9];

#[messages]
pub enum ThemeMsg {
    #[text("System")] System,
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
pub enum ThemeIds { UiTheme, ComponentTheme, Pick(Scope, Preset), System(Scope), DesignerLink, Designer, UseUi, UseComponents, UseBoth, Base, Radius, Preview, Accent(u32) }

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
    ui: rx::Input<'b, Choice>,
    components: rx::Input<'b, Choice>,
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
        Self::with_preferences(cx, flash, Preferences::new(Choice::Fixed(Preset::Dark)))
    }

    /// Only the live browser shell persists preferences. A test running
    /// inside its own harness cannot read or overwrite the user's settings.
    #[cfg(all(target_arch = "wasm32", feature = "gpu"))]
    pub fn browser(cx: &mut rx::Ui<'b>, flash: FlashScope) -> Self {
        let initial = Preferences::load();
        let themes = Self::with_preferences(cx, flash, initial.clone());
        let previous = core::cell::RefCell::new(initial);
        cx.effect(move |cx| Preferences {
            ui: cx[themes.ui], components: cx[themes.components], custom: cx[themes.custom].clone(),
        }, move |_, next| {
            if *previous.borrow() != next {
                next.save();
                previous.replace(next);
            }
        });
        themes
    }

    fn with_preferences(cx: &mut rx::Ui<'b>, flash: FlashScope, pref: Preferences) -> Self {
        let (ui, components) = (cx.input(pref.ui), cx.input(pref.components));
        let (base, accent, radius) = (cx.input(pref.custom.dark as u8), cx.input(Some(pref.custom.accent)), cx.input(pref.custom.radius));
        let custom = cx.derive(move |cx| Custom { dark: cx[base] == 1, accent: cx[accent].unwrap_or(rgb(0x8b5cf6).into()), radius: round(cx[radius]) });
        let ui_theme = cx.derive(move |cx| Rc::new(cx[ui].resolve(cx, &cx[custom])));
        let components_theme = cx.derive(move |cx| Rc::new(cx[components].resolve(cx, &cx[custom])));
        Themes { ui, components, base, accent, radius, custom, ui_theme, components_theme, open_ui: cx.input(false), open_components: cx.input(false), design: cx.input(false), flash: cx.input(flash) }
    }

    fn picked(self, scope: Scope) -> rx::Input<'b, Choice> { match scope { Scope::Ui => self.ui, Scope::Components => self.components } }

    /// `children` in the components' scope: their theme, and their update
    /// flashes (which hold under it, whatever the storybook's say).
    #[view('b)]
    pub fn components<V: rx::IntoView<'b>>(self, children: impl FnOnce(&mut rx::Ui<'b>) -> V + 'b) {
        let flash = self.flash;
        env::provide_rule(env::Theme, move |cx| cx[self.components_theme].clone(), move |cx| {
            rx::div().text_color(colors().foreground).flash_updates_with(move |cx| cx[flash].components()).child(children(cx))
        })
    }

    /// `children` in the storybook's own theme.
    #[view('b)]
    pub fn ui<V: rx::IntoView<'b>>(self, children: impl FnOnce(&mut rx::Ui<'b>) -> V + 'b) {
        env::provide_rule(env::Theme, move |cx| cx[self.ui_theme].clone(), children)
    }

    /// The quick switch: dark or light, for the UI and the components.
    pub fn dark_mode(self) -> Binding<'b, bool> {
        let ui = self.ui;
        let components = self.components;
        Binding::split(move |cx| cx[self.ui_theme].dark, move |cx, dark: bool| {
            let to = Choice::Fixed(if dark { Preset::Dark } else { Preset::Light });
            cx[ui] = to;
            cx[components] = to;
        })
    }
}

/// Keep the main pair in the sidebar so long names leave room for the
/// chevron. The open menu shows the full palette.
fn swatch<'b>(theme: impl Fn(&rx::Ctx<'b>) -> Rc<Theme> + Clone + 'b, compact: bool) -> rx::Element<'b> {
    let mut row = rx::row().items_center().rounded_full().border_1().border_color(Sides::ALL, colors().border)
        .style_with({ let theme = theme.clone(); move |cx, s| s.bg(theme(cx).color(ColorToken::Background)) });
    let tokens = [ColorToken::Foreground, ColorToken::Primary, ColorToken::Muted, ColorToken::Border];
    let (padding, size, count) = if compact { (2., 10., 2) } else { (4., 12., tokens.len()) };
    row = row.p(px(padding)).gap(Axes::BOTH, px(padding));
    for token in tokens.into_iter().take(count) {
        let theme = theme.clone();
        row = row.child(rx::div().size(Axes::BOTH, px(size)).rounded_full().style_with(move |cx, s| s.bg(theme(cx).color(token))));
    }
    row
}

fn preset_theme<'b>(themes: Themes<'b>, preset: Choice) -> impl Fn(&rx::Ctx<'b>) -> Rc<Theme> + Clone + 'b {
    move |cx| Rc::new(preset.resolve(cx, &cx[themes.custom]))
}

impl<'b> Themes<'b> {
    /// A scope's picker: a button showing the theme in use, its colors and its
    /// name, that opens the list of themes, each with its colors; and, last,
    /// the designer.
    #[view('b)]
    pub fn picker(self, scope: Scope) {
        use rx::components::Popover;
        let open = self.open(scope);
        let picked = self.picked(scope);
        let current = move |cx: &rx::Ctx<'b>| match scope { Scope::Ui => cx[self.ui_theme].clone(), Scope::Components => cx[self.components_theme].clone() };
        let trigger = rx::button().id(match scope { Scope::Ui => ThemeIds::UiTheme, Scope::Components => ThemeIds::ComponentTheme })
            .role(craft_ui::a11y::Role::Button).focusable().cursor_pointer()
            .aria_label(match scope { Scope::Ui => ThemeMsg::Ui, Scope::Components => ThemeMsg::Components })
            .flex_row().items_center().gap_1p5().w_full().px_1().h_9().rounded_lg().text_sm()
            .when(State::Hover, |s| s.bg(colors().accent))
            .child(rx::label(match scope { Scope::Ui => ThemeMsg::Ui, Scope::Components => ThemeMsg::Components })
                .text_color(colors().muted_foreground).flex_1().min_w_0().text_no_wrap().overflow_hidden().text_ellipsis())
            .child(swatch(current, true))
            .child(rx::text(move |cx| Text::from(cx[picked].title())).font_medium().text_no_wrap())
            .child(rx::icon(IconName::ChevronDown).size(Axes::BOTH, px(14.0)).text_color(colors().muted_foreground));
        rx::div().child(Popover::new().open(open).placement(Placement::BottomStart).trigger(trigger)
            .content(move |_| self.presets(scope)))
    }

    fn open(self, scope: Scope) -> rx::Input<'b, bool> {
        match scope { Scope::Ui => self.open_ui, Scope::Components => self.open_components }
    }

    #[view('b)]
    fn presets(self, scope: Scope) {
        let picked = self.picked(scope);
        let open = self.open(scope);
        let mut list = rx::div().w(px(240.0)).gap_0p5();
        for preset in core::iter::once(Choice::System).chain(Preset::ALL.map(Choice::Fixed)) {
            let id = match preset {
                Choice::System => ThemeIds::System(scope),
                Choice::Fixed(p) => ThemeIds::Pick(scope, p),
            };
            list = list.child(rx::button().id(id).role(craft_ui::a11y::Role::MenuItem).focusable().cursor_pointer()
                .aria_label(preset.title())
                .flex_row().items_center().gap_3().px_2().py_1p5().rounded_md().text_sm()
                .when(State::Hover, |s| s.bg(colors().accent))
                .style_with(move |cx, s| if cx[picked] == preset { s.bg(colors().accent).font_semibold() } else { s })
                .child(swatch(preset_theme(self, preset), false))
                .child(rx::div().child(rx::label(preset.title())).flex_1())
                .child(rx::icon(IconName::Check).size(Axes::BOTH, px(14.0)).style_with(move |cx, s| if cx[picked] == preset { s } else { s.invisible() }))
                .on(Click, move |cx, _| { cx[picked] = preset; cx[open] = false; }));
        }
        list.child(rx::div().h(px(1.0)).my_1().bg(colors().border))
            .child(rx::button().id(ThemeIds::DesignerLink).role(craft_ui::a11y::Role::MenuItem).focusable().cursor_pointer()
                .flex_row().items_center().gap_3().px_2().py_1p5().rounded_md().text_sm()
                .when(State::Hover, |s| s.bg(colors().accent))
                .child(icons::glyph(GalleryIcon::ThemeDesigner, 16.0))
                .child(rx::label(ThemeMsg::DesignATheme))
                .on(Click, move |cx, _| { cx[open] = false; cx[self.design] = true; }))
    }

    /// The designer: its controls, the preview in the theme it makes, and the
    /// theme's palette.
    #[view]
    pub fn designer(self, cx: &mut rx::Ui<'b>) {
        use rx::components::{Button, ColorPicker, Slider, TabBar};
        let custom_theme = cx.derive(move |cx| Rc::new(cx[self.custom].theme()));
        let mut chips = rx::row().gap_2().flex_wrap();
        for hex in ACCENTS {
            chips = chips.child(rx::button().id(ThemeIds::Accent(hex)).role(craft_ui::a11y::Role::Radio).focusable().cursor_pointer()
                .aria_label(Text::data(rx::components::hex_code(rgb(hex).into())))
                .size_8().rounded_full().bg(rgb(hex)).border_2()
                .style_with(move |cx, s| if cx[self.accent] == Some(rgb(hex).into()) { s.border_color(Sides::ALL, colors().foreground) } else { s.border_color(Sides::ALL, colors().background) })
                .on(Click, move |cx, _| cx[self.accent] = Some(rgb(hex).into())));
        }
        let row = |name: ThemeMsg, control: rx::Element<'b>| rx::div().gap_2().child(rx::div().text_sm().font_medium().child(rx::label(name))).child(control);
        let controls = rx::div().gap_5().p_5().rounded_2xl().border_1().border_color(Sides::ALL, colors().border).bg(colors().background).shadow_sm()
            .child(row(ThemeMsg::Base, rx::div().child(TabBar::new(self.base).id(ThemeIds::Base).segmented().tab(0u8, ThemeMsg::Light).tab(1, ThemeMsg::Dark))))
            .child(row(ThemeMsg::Accent, rx::div().gap_3().child(chips).child(ColorPicker::new(self.accent).id(ThemeIds::Accent(0)))))
            .child(row(ThemeMsg::Radius, rx::row().items_center().gap_3()
                .child(Slider::new(self.radius).label(ThemeMsg::Radius).id(ThemeIds::Radius).range(0.0, 20.0).step(1.0).flex_1())
                .child(rx::div().w(px(48.0)).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| ThemeMsg::Px(round(cx[self.radius]) as u32))))))
            .child(row(ThemeMsg::ApplyTo, rx::row().gap_2().flex_wrap()
                .child(Button::new(ThemeMsg::UseUi).id(ThemeIds::UseUi).outline().icon(IconName::PanelLeft).on_click(move |cx| cx[self.ui] = Choice::Fixed(Preset::Custom)))
                .child(Button::new(ThemeMsg::UseComponents).id(ThemeIds::UseComponents).outline().icon(IconName::Square).on_click(move |cx| cx[self.components] = Choice::Fixed(Preset::Custom)))
                .child(Button::new(ThemeMsg::UseBoth).id(ThemeIds::UseBoth).primary().icon(IconName::Check).on_click(move |cx| { cx[self.ui] = Choice::Fixed(Preset::Custom); cx[self.components] = Choice::Fixed(Preset::Custom); }))));
        // The preview and the palette, in the theme being made.
        let flash = self.flash;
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
                    .child(icons::tile(GalleryIcon::ThemeDesigner, 40.0))
                    .child(rx::div().text_3xl().font_bold().tracking_tight().child(rx::label(ThemeMsg::Designer))))
                .child(rx::div().text_sm().text_color(colors().muted_foreground).child(rx::label(ThemeMsg::DesignerAbout))))
            .child(rx::grid().gap_6().bounds(size)
                .style_with(move |cx, s| s.grid_cols(if cx[size].width > 820.0 { 2 } else { 1 }))
                .child(controls)
                .child(preview))
    }
}
