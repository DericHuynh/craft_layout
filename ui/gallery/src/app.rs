//! The shell, as a storybook: an explorer of the example pages and the
//! component stories (searchable, in groups), the theme, density and
//! update-flash settings, and what is open.
//!
//! Phones come first: below `NARROW` an app bar names what is open, a tab
//! bar at the bottom holds the pages used most, and Browse opens a sheet
//! with the explorer and the settings. On a wide window the explorer is a
//! sidebar. The same pages and stories show either way, and keep their
//! state when the window crosses the width.

use crate::pages::{self, Density, Task};
use crate::stories::{self, Group, Story};
use crate::themes::{self, FlashScope, Scope, Themes};
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::rx;
use alloc::boxed::Box;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Theme,
    Density,
    Flash,
    Content,
    Search,
    Browse,
    BrowseSheet,
    TabBar,
}

impl Names<kind::Id> for Ids {}

/// What the shell says beside the pages' titles: the product and settings.
#[messages]
pub enum ShellMsg {
    #[text("craft_ui")] Product,
    #[text("Storybook")] PatternGallery,
    #[text("Dark theme")] DarkTheme,
    #[text("Compact rows")] CompactRows,
    #[text("Flash updates")] FlashUpdates,
    #[text("Off")] FlashOff,
    #[text("Storybook UI")] FlashUi,
    #[text("Components only")] FlashComponents,
    #[text("Storybook and components")] FlashBoth,
    #[text("{0}")] Count(usize),
    #[text("Examples")] Examples,
    #[text("Search pages and components")] Search,
    #[text("Browse")] Browse,
    #[text("Everything in the storybook")] BrowseAll,
    #[text("Settings")] Settings,
    #[text("Nothing matches")] NoMatch,
}

/// What every page's view may take from the shell.
struct Shared<'b, 'p> {
    tasks: rx::Input<'b, Vec<Task>>,
    toasts: &'p rx::components::Toasts<'p>,
}

/// The pages, in the explorer's order, each once: its id, its title, its
/// icon, its colors, its view, and the messages it says. Adding a page is
/// a module in `pages/` and a line here.
macro_rules! pages {
    ($( $page:ident => $title:literal, $icon:ident, $from:literal, $to:literal, |$cx:ident, $shared:ident| $view:expr, [$($msgs:ident($mty:ty)),*]; )*) => {
        /// The gallery's pages, which are also the ids of their navigation
        /// links (`Page::Controls`).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Page { $($page),* }

        impl Names<kind::Id> for Page {}

        /// The pages' titles.
        #[craft_ui::messages]
        pub enum PageTitle { $(#[text($title)] $page),* }

        craft_ui::message_root! {
            /// Everything the gallery says: the kit's words and each page's.
            pub enum GalleryMessage {
                Kit(KitMessage),
                Shell(ShellMsg),
                Title(PageTitle),
                Story(crate::stories::StoryMsg),
                Theme(crate::themes::ThemeMsg),
                $($($msgs($mty),)*)*
            }
        }

        impl Page {
            pub const ALL: [Page; [$(Page::$page),*].len()] = [$(Page::$page),*];
            fn title(self) -> PageTitle { match self { $(Page::$page => PageTitle::$page),* } }
            fn icon(self) -> IconName { match self { $(Page::$page => IconName::$icon),* } }
            /// What the explorer's search matches.
            fn key(self) -> &'static str { match self { $(Page::$page => $title),* } }
            /// Its icon's two colors.
            fn colors(self) -> (u32, u32) { match self { $(Page::$page => ($from, $to)),* } }
            fn view<'c, 'p: 'c>(self, cx: &mut rx::Ui<'c>, shared: &Shared<'c, 'p>) -> rx::View<'c> {
                match self { $(Page::$page => (|$cx: &mut rx::Ui<'c>, $shared: &Shared<'c, 'p>| $view)(cx, shared)),* }
            }
        }
    };
}

pages! {
    Dashboard => "Dashboard", LayoutDashboard, 0x6366f1, 0x8b5cf6, |cx, _s| pages::dashboard::page(cx), [Dashboard(crate::pages::dashboard::DashboardMsg)];
    Tasks => "Tasks", CircleCheck, 0x10b981, 0x14b8a6, |cx, s| pages::tasks::page(cx, s.tasks), [Tasks(crate::pages::tasks::TasksMsg)];
    Notebook => "Notebook", BookOpen, 0xf59e0b, 0xf97316, |cx, _s| pages::notebook::page(cx), [Notebook(crate::pages::notebook::NotebookMsg)];
    Design => "Design", Palette, 0xec4899, 0xf43f5e, |cx, _s| pages::design::page(cx), [Design(crate::pages::design::DesignMsg), DesignShape(crate::pages::design::DesignShape)];
    Controls => "Controls", Settings, 0x0ea5e9, 0x6366f1, |cx, s| pages::controls::page(cx, s.toasts), [Controls(crate::pages::controls::ControlsMsg)];
    Data => "Async data", Globe, 0x06b6d4, 0x3b82f6, |cx, _s| pages::data::page(cx), [Data(crate::pages::data::DataMsg)];
    Reactive => "Reactivity", Clock, 0x8b5cf6, 0xd946ef, |cx, _s| pages::reactive::page(cx), [Reactive(crate::pages::reactive::ReactiveMsg)];
    Overlays => "Overlays", PanelRight, 0x64748b, 0x334155, |cx, _s| pages::overlays::page(cx), [Overlays(crate::pages::overlays::OverlaysMsg), OverlaysChoice(crate::pages::overlays::OverlaysChoice)];
    Lists => "Virtual list", ChartBar, 0xef4444, 0xf59e0b, |cx, _s| pages::lists::page(cx), [Lists(crate::pages::lists::ListsMsg), Team(crate::pages::lists::Team)];
}

/// The pages the phone's tab bar holds; the rest are in Browse.
pub const TAB_PAGES: [Page; 4] = [Page::Dashboard, Page::Tasks, Page::Controls, Page::Lists];

/// The gallery app (`craft_ui::rx`), for a host that runs one
/// (`Harness::rx`, `WebApp::rx`, `export_app!`).
pub fn app<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    shell(cx)
}

/// The width (logical pixels) below which the shell is a phone's.
pub const NARROW: f32 = 700.0;

/// What is open: a page, or a story.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Open { Page(Page), Story(Story), Designer }

/// The state the explorer and the bars share.
#[derive(Clone, Copy)]
struct Nav<'b> {
    open: rx::Input<'b, Open>,
    visited: rx::Input<'b, Vec<Page>>,
    tasks: rx::Input<'b, Vec<Task>>,
    query: rx::Input<'b, String>,
    browse: rx::Input<'b, bool>,
    narrow: rx::Derived<'b, bool>,
}

impl<'b> Nav<'b> {
    fn within<'c>(self) -> Nav<'c> where 'b: 'c {
        Nav { open: self.open.within(), visited: self.visited.within(), tasks: self.tasks.within(), query: self.query.within(), browse: self.browse.within(), narrow: self.narrow.within() }
    }
}

/// Opens `to`, and closes Browse.
fn go<'a, 'b: 'a>(cx: &mut rx::Ui<'a>, nav: Nav<'b>, to: Open) {
    cx[nav.open] = to;
    if let Open::Page(page) = to && !cx[nav.visited].contains(&page) { cx[nav.visited].push(page); }
    if cx[nav.browse] { cx[nav.browse] = false; }
}

/// Whether `key` matches what is typed in the search.
fn matches(query: &str, key: &str) -> bool {
    let q = query.trim();
    q.is_empty() || key.to_lowercase().contains(&q.to_lowercase())
}

fn shell<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    let open = cx.input(Open::Page(Page::Dashboard));
    let visited = cx.input(alloc::vec![Page::Dashboard]);
    // Two scopes: the storybook's own UI, and the components (the pages
    // and a story's canvas). Each has its theme (both open dark) and its
    // update flashes.
    // Rows anywhere style themselves by the density preference.
    let compact = cx.input(false);
    cx.effect(move |cx| cx[compact], |_, on| {
        env::set(env::Pref(Density::Compact), on);
        env::set(env::Pref(Density::Comfortable), !on);
    });
    // Update flashes: each element that repaints gets an outline that
    // fades, colored by how often it repainted lately, and each that layout
    // moved a dashed one, as devtools highlight the components that
    // rendered. The page draws them (`craft_updates` in craft-canvas.js).
    // They are scoped: the storybook's UI (the root, popovers and toasts
    // included), the components (each under `themes.components`), both or
    // neither. The setting and the host's switch (`env::FlashUpdates`: a
    // page's `?flash` or `flashUpdates(..)`, the window's) are one: the
    // switch is on exactly while both are (the scopes say for their own
    // elements; the switch for the rest, and for what is gone), and turned
    // from outside, the setting follows.
    use craft_ui::env::{self as env, FlashUpdates};
    let flash = if craft_ui::debug::flash_updates() { FlashScope::Both } else { FlashScope::Off };
    let themes = Themes::new(cx, flash);
    cx.effect(move |cx| cx[themes.flash], |_, scope| env::set(FlashUpdates, scope == FlashScope::Both));
    cx.effect(move |cx| env::get(cx, FlashUpdates), move |cx, on| {
        if on != (cx[themes.flash] == FlashScope::Both) { cx[themes.flash] = if on { FlashScope::Both } else { FlashScope::Off }; }
    });
    // Notifications pushed from any page show in one corner.
    let toasts = rx::components::Toasts::new(cx);
    // The tasks outlive the Tasks page: they stay while you browse, and the
    // explorer counts them.
    let tasks = cx.input(pages::tasks::starter());
    let size = cx.bounds_cell();
    let narrow = cx.derive(move |cx| { let w = cx[size].width; w > 0.0 && w < NARROW });
    let nav = Nav { open, visited, tasks, query: cx.input(String::new()), browse: cx.input(false), narrow };
    // A picker's "Design a theme…" opens the designer.
    cx.effect(move |cx| cx[themes.design], move |cx, on| if on { cx[themes.design] = false; go(cx, nav, Open::Designer); });
    // Pages stay mounted once visited: a page keeps its state (what was
    // typed, where it scrolled) when you come back to it. A story is built
    // while it is open.
    let mut content = rx::div();
    for this in Page::ALL {
        let mounted = rx::show(move |cx| cx[visited].contains(&this)).then(move |_| themes.within().components(move |cx| {
            // On a surface of the components' theme, so a page reads the
            // same whatever the storybook's is.
            let narrow = nav.narrow.within();
            rx::div().bg(colors().muted).rounded_2xl().p_6().style_with(move |cx, s| if cx[narrow] { s.p_3().rounded_xl() } else { s })
                .child(this.view(cx, &Shared { tasks: tasks.within(), toasts }))
        }));
        content = content.child(rx::div().style_with(move |cx, s| if cx[open] == Open::Page(this) { s } else { s.hidden() }).child(mounted));
    }
    // A story is built afresh when its test runs (`runs`), so the test
    // starts where the suite's does.
    let runs = cx.input(0u32);
    for story in Story::ALL {
        content = content.child(rx::for_each(move |cx| if cx[open] == Open::Story(story) { alloc::vec![cx[runs]] } else { alloc::vec![] }).key(|r: &u32| *r)
            .row(move |rx::Row { cx, .. }| stories::view(cx, story, narrow.within(), themes.within(), runs.within())));
    }
    content = content.child(rx::show(move |cx| cx[open] == Open::Designer).then(move |rx::Row { cx, .. }| themes::designer(cx, themes.within())));
    let settings = Settings { themes, compact };
    themes.ui(move |_| rx::row()
        .size_full()
        .items_stretch()
        .bg(colors().muted)
        .text_color(colors().foreground)
        .bounds(size)
        .flash_updates_with(move |cx| cx[themes.flash].ui())
        .style_with(move |cx, s| if cx[narrow] { s.flex_col() } else { s })
        .child(rx::show(move |cx| !cx[narrow]).then(move |_| sidebar(nav.within(), settings.within()).into()))
        .child(rx::show(move |cx| cx[narrow]).then(move |_| app_bar(nav.within(), settings.within()).into()))
        .child(rx::div().id(Ids::Content).min_w_0().min_h_0().scroll_y()
            .child(rx::div().w_full().max_w(px(1120.0)).px_10().pt_8().pb_16()
                .style_with(move |cx, s| if cx[narrow] { s.px_4().pt_5().pb_8() } else { s })
                .child(content).mx_auto()).flex_1())
        .child(rx::show(move |cx| cx[narrow]).then(move |_| tab_bar(nav.within()).into()))
        .child(rx::show(move |cx| cx[narrow]).then(move |_| browse_sheet(nav.within(), settings.within())))
        .child(rx::components::toaster(toasts))
        // A story's test, played live: where each step acts and how it went.
        .child(craft_ui::script::follow()))
}

impl FlashScope {
    const ALL: [FlashScope; 4] = [FlashScope::Off, FlashScope::Ui, FlashScope::Components, FlashScope::Both];

    fn label(self) -> ShellMsg {
        match self { FlashScope::Off => ShellMsg::FlashOff, FlashScope::Ui => ShellMsg::FlashUi, FlashScope::Components => ShellMsg::FlashComponents, FlashScope::Both => ShellMsg::FlashBoth }
    }
}

/// The settings' cells.
#[derive(Clone, Copy)]
struct Settings<'b> { themes: Themes<'b>, compact: rx::Input<'b, bool> }

impl<'b> Settings<'b> {
    fn within<'c>(self) -> Settings<'c> where 'b: 'c { Settings { themes: self.themes.within(), compact: self.compact.within() } }
}

/// The product's mark: a gradient tile with the palette.
fn mark<'b>(size: f32) -> rx::Element<'b> {
    rx::row().size(Axes::BOTH, px(size)).rounded_xl().items_center().justify_center().shadow_md()
        .bg(linear_gradient(135.0, rgb(0x6366f1), rgb(0xec4899)))
        .child(rx::icon(IconName::Palette).size(Axes::BOTH, px(size * 0.5)).text_color(rgb(0xffffff)))
}

/// An item's icon on a tile of its colors.
fn chip<'b>(icon: IconName, (from, to): (u32, u32), size: f32) -> rx::Element<'b> {
    rx::row().size(Axes::BOTH, px(size)).flex_shrink_0().rounded_lg().items_center().justify_center()
        .bg(linear_gradient(135.0, rgb(from), rgb(to)))
        .child(rx::icon(icon).size(Axes::BOTH, px(size * 0.58)).text_color(rgb(0xffffff)))
}

/// A group's heading in the explorer.
fn group_heading<'b>(title: impl craft_ui::name::Message) -> rx::Element<'b> {
    rx::div().px_2().pt_4().pb_1().text_xs().font_bold().tracking_wider().text_color(colors().muted_foreground).child(rx::label(title))
}

/// One link in the explorer: its chip, its title, and what is beside it.
fn link<'b>(nav: Nav<'b>, to: Open, icon: IconName, colors_of: (u32, u32), title: rx::Text, key: &'static str) -> rx::Element<'b> {
    let selected = move |cx: &rx::Ctx<'b>| cx[nav.open] == to;
    let mut link = rx::button()
        .role(craft_ui::a11y::Role::Button)
        .focusable()
        .aria_label(title.clone())
        .flex_row().items_center().gap_3()
        .px_2().h_10()
        .rounded_lg()
        .text_sm()
        .cursor_pointer()
        .when(State::Hover, |s| s.bg(colors().accent))
        // The open page is the selected link, for a screen reader too.
        .state(State::Selected, selected)
        .style_with(move |cx, s| {
            let s = if selected(cx) { s.bg(colors().accent).font_semibold().text_color(colors().foreground) } else { s.font_medium().text_color(colors().muted_foreground) };
            if matches(&cx[nav.query], key) { s } else { s.hidden() }
        })
        .on(Click, move |cx, _| go(cx, nav, to))
        .child(chip(icon, colors_of, 26.0))
        .child(rx::div().min_w_0().truncate().child(rx::label(title)).flex_1());
    match to {
        Open::Page(page) => {
            link = link.id(page);
            if page == Page::Tasks {
                link = link.child(rx::div().px_2().rounded_full().bg(rgb(0x047857)).text_xs().font_bold().text_color(rgb(0xffffff))
                    .child(rx::text(move |cx| ShellMsg::Count(cx[nav.tasks].iter().filter(|task| !task.done).count()))));
            }
        }
        Open::Story(story) => link = link.id(story),
        Open::Designer => link = link.id(themes::ThemeIds::Designer),
    }
    link
}

/// The explorer: the example pages, then the stories by group, each
/// hidden while the search does not match it. `except`: pages linked
/// elsewhere (the tab bar).
fn explorer<'b>(nav: Nav<'b>, except: &'static [Page]) -> rx::Element<'b> {
    let mut list = rx::div().gap_0p5().child(group_heading(ShellMsg::Examples));
    for page in Page::ALL.into_iter().filter(|p| !except.contains(p)) {
        list = list.child(link(nav, Open::Page(page), page.icon(), page.colors(), page.title().into(), page.key()));
    }
    list = list.child(group_heading(themes::ThemeMsg::ThemeLabel))
        .child(link(nav, Open::Designer, IconName::Palette, (0x8b5cf6, 0xec4899), themes::ThemeMsg::Designer.into(), "theme designer colors palette"));
    list = list.child(group_heading(stories::StoryMsg::Components));
    let palette = [(0x6366f1, 0x8b5cf6), (0x0ea5e9, 0x22d3ee), (0xec4899, 0xf97316), (0x10b981, 0x84cc16)];
    for (g, group) in Group::ALL.into_iter().enumerate() {
        let any = move |cx: &rx::Ctx<'b>| Story::ALL.iter().any(|s| s.group() == group && matches(&cx[nav.query], s.key()));
        list = list.child(rx::div().px_2().pt_2().pb_0p5().text_xs().font_semibold().text_color(colors().muted_foreground)
            .style_with(move |cx, s| if any(cx) { s } else { s.hidden() })
            .child(rx::label(group.title())));
        for story in Story::ALL.into_iter().filter(|s| s.group() == group) {
            list = list.child(link(nav, Open::Story(story), story.icon(), palette[g], story.title().into(), story.key()));
        }
    }
    let none = move |cx: &rx::Ctx<'b>| !Page::ALL.iter().any(|p| matches(&cx[nav.query], p.key())) && !matches(&cx[nav.query], "theme designer colors palette") && !Story::ALL.iter().any(|s| matches(&cx[nav.query], s.key()));
    list.child(rx::div().px_2().py_6().text_sm().text_color(colors().muted_foreground).style_with(move |cx, s| if none(cx) { s } else { s.hidden() }).child(rx::label(ShellMsg::NoMatch)))
}

fn search<'b>(nav: Nav<'b>) -> rx::Element<'b> {
    // One frame: the field draws none of its own inside it.
    rx::row().items_center().gap_1().pl_3().h_10().rounded_lg().border_1().border_color(Sides::ALL, colors().border).bg(colors().background)
        .child(rx::icon(IconName::Search).size(Axes::BOTH, px(16.0)).text_color(colors().muted_foreground))
        .child(rx::components::TextInput::new(nav.query).id(Ids::Search).placeholder(ShellMsg::Search).label(ShellMsg::Search)
            .border_0().shadow_none().bg(colors().background).flex_1())
}

/// The settings, each a label and its switch.
fn settings_list<'b>(s: Settings<'b>) -> rx::Element<'b> {
    let flash = s.themes.flash;
    use rx::components::Toggle;
    rx::div().gap_1()
        .child(themes::picker(s.themes, Scope::Ui))
        .child(themes::picker(s.themes, Scope::Components))
        .child(rx::div().h(px(1.0)).mx_2().my_1().bg(colors().border))
        .child(setting(ShellMsg::DarkTheme, s.themes.dark_toggle().id(Ids::Theme).icon(IconName::Moon)))
        .child(setting(ShellMsg::CompactRows, Toggle::new(s.compact).id(Ids::Density).icon(IconName::Menu)))
        .child(rx::div().gap_1p5().px_2().py_1()
            .child(rx::row().items_center().gap_2().text_sm().text_color(colors().muted_foreground)
                .child(rx::icon(IconName::Eye).size(Axes::BOTH, px(16.0)))
                .child(rx::label(ShellMsg::FlashUpdates)))
            // A dropdown: it fits the sidebar in any language.
            .child(rx::components::Select::labeled(
                rx::components::Binding::split(move |cx| Some(cx[flash]), move |cx, scope: Option<FlashScope>| if let Some(scope) = scope { cx[flash] = scope }),
                |_, scope: &FlashScope| scope.label())
                .id(Ids::Flash).items(FlashScope::ALL).accessibility_label(ShellMsg::FlashUpdates).w_full()))
}

/// A setting: its label beside its control.
fn setting<'b>(label: ShellMsg, control: impl rx::IntoView<'b>) -> rx::Element<'b> {
    rx::row().items_center().justify_between().px_2().py_0p5()
        .child(rx::div().text_sm().text_color(colors().muted_foreground).child(rx::label(label)))
        .child(control)
}

/// The wide window's sidebar: the mark, the search, the explorer, and the
/// settings at its foot.
fn sidebar<'b>(nav: Nav<'b>, settings: Settings<'b>) -> rx::Element<'b> {
    rx::div()
        .w(px(272.0))
        .border_r_1()
        .border_color(Sides::ALL, colors().border)
        .bg(colors().background)
        .child(rx::div().gap_4().px_4().pt_5().pb_3()
            .child(rx::row().items_center().gap_3().px_1()
                .child(mark(36.0))
                .child(rx::div()
                    .child(rx::div().text_base().font_extrabold().tracking_tight().child(rx::label(ShellMsg::Product)))
                    .child(rx::div().text_xs().font_medium().text_color(colors().muted_foreground).child(rx::label(ShellMsg::PatternGallery)))))
            .child(search(nav)))
        .child(rx::div().min_h_0().scroll_y().px_3().pb_4().child(explorer(nav, &[])).flex_1())
        .child(rx::div().p_2().rounded_xl().bg(colors().muted).child(settings_list(settings)).m_3())
}

/// The phone's bar at the top: the mark, what is open, and the theme.
fn app_bar<'b>(nav: Nav<'b>, settings: Settings<'b>) -> rx::Element<'b> {
    let title = move |cx: &rx::Ctx<'b>| -> rx::Text { match cx[nav.open] { Open::Page(p) => p.title().into(), Open::Story(s) => s.title().into(), Open::Designer => themes::ThemeMsg::Designer.into() } };
    rx::row().items_center().gap_3().px_4().h_14().flex_shrink_0()
        .bg(colors().background).border_b_1().border_color(Sides::ALL, colors().border)
        .child(mark(32.0))
        .child(rx::div().min_w_0()
            .child(rx::div().text_xs().font_semibold().text_color(colors().muted_foreground).child(rx::label(ShellMsg::Product)))
            .child(rx::div().text_base().font_bold().truncate().child(rx::text(title))).flex_1())
        .child(settings.themes.dark_toggle().id(Ids::Theme).icon(IconName::Moon))
}

/// The phone's bar at the bottom: the pages used most, and Browse.
fn tab_bar<'b>(nav: Nav<'b>) -> rx::Element<'b> {
    let tab = |icon: IconName, title: rx::Text, on: Box<dyn Fn(&rx::Ctx<'b>) -> bool + 'b>| {
        let on = cx_alloc_free(on);
        let on2 = on.clone();
        rx::button().role(craft_ui::a11y::Role::Button).focusable().aria_label(title.clone())
            .flex_col().items_center().gap_1().py_2().min_w_0().cursor_pointer()
            .child(rx::row().px_4().py_1().rounded_full().items_center().justify_center()
                .style_with(move |cx, s| if on(cx) { s.bg(colors().accent) } else { s })
                .child(rx::icon(icon).size(Axes::BOTH, px(20.0))))
            .child(rx::div().text_xs().text_no_wrap().child(rx::label(title)))
            .style_with(move |cx, s| if on2(cx) { s.font_semibold().text_color(colors().foreground) } else { s.font_medium().text_color(colors().muted_foreground) })
    };
    let mut bar = rx::row().id(Ids::TabBar).items_stretch().px_1().pb_1().flex_shrink_0()
        .bg(colors().background).border_t_1().border_color(Sides::ALL, colors().border);
    for page in TAB_PAGES {
        bar = bar.child(tab(page.icon(), page.title().into(), Box::new(move |cx| cx[nav.open] == Open::Page(page))).id(page).on(Click, move |cx, _| go(cx, nav, Open::Page(page))).flex_1());
    }
    bar.child(tab(IconName::Menu, ShellMsg::Browse.into(), Box::new(move |cx| cx[nav.browse] || !matches!(cx[nav.open], Open::Page(p) if TAB_PAGES.contains(&p))))
        .id(Ids::Browse).on(Click, move |cx, _| cx[nav.browse] = true).flex_1())
}

/// A test of a tab: kept by the closure that styles it.
fn cx_alloc_free<'b>(f: Box<dyn Fn(&rx::Ctx<'b>) -> bool + 'b>) -> alloc::rc::Rc<dyn Fn(&rx::Ctx<'b>) -> bool + 'b> { alloc::rc::Rc::from(f) }

/// Browse, on a phone: a sheet from the bottom with the search, the pages
/// the tab bar does not hold, every story, and the settings.
fn browse_sheet<'b>(nav: Nav<'b>, settings: Settings<'b>) -> rx::View<'b> {
    use rx::components::Sheet;
    Sheet::new(nav.browse).id(Ids::BrowseSheet)
        .edge(Edge::Bottom)
        .size(px(620.0))
        .title(ShellMsg::Browse)
        .content(move |_| rx::div().gap_3()
            .child(search(nav.within()))
            .child(explorer(nav.within(), &TAB_PAGES))
            .child(group_heading(ShellMsg::Settings))
            .child(rx::div().p_1().rounded_xl().bg(colors().muted).child(settings_list(settings.within())))
            .into())
        .into()
}
