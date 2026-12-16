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
    /// The phone's app bar's theme switch (the settings in Browse have
    /// their own).
    BarTheme,
    RunEvery,
    RunStrip,
    StopRun,
    CloseRun,
    PauseRun,
    StepRun,
    RerunFailed,
    RunCounts,
    Failure(u16),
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
    #[text("Run every test")] RunEvery,
    #[text("Testing {0} of {1}")] Testing(usize, usize),
    #[text("{0} of {1} tests passed")] TestsPassed(usize, usize),
    #[text("Stopped: {0} of {1} tests passed")] TestsStopped(usize, usize),
    #[text("Stop")] Stop,
    #[text("Close")] Close,
    #[text("Pause")] Pause,
    #[text("Resume")] Resume,
    #[text("Next step")] NextStep,
    #[text("Re-run failed")] RerunFailed,
    #[text("Paused before step {0} of {1}")] PausedAt(usize, usize),
    #[text("{0} passed")] PassedCount(usize),
    #[text("{0} failed")] FailedCount(usize),
    #[text("{0} to go")] LeftCount(usize),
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
    // Every story's tests, for the script protocol (`tests.list`).
    craft_ui::script::catalog(stories::all_scripts);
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
    // A story is built afresh each time one of its tests starts (`runs`),
    // so every test starts from the story as it opens, whoever started it:
    // its Run, Run all, Run every test, or the script protocol.
    let runs = cx.input(0u32);
    let strip = cx.input(false);
    use craft_ui::script::Playing;
    cx.effect(move |cx| env::get(cx, Playing).map(|p| (p.suite, p.name, p.run)), move |cx, now| {
        let Some((suite, _, (index, _))) = now else { return };
        if let Some(story) = Story::named(suite) {
            go(cx, nav, Open::Story(story));
            cx[runs] += 1;
        }
        if index == 0 { cx[strip] = true; }
    });
    // One region for every story, so opening another replaces the one
    // open (never two at once, with the same ids).
    content = content.child(rx::for_each(move |cx| match cx[open] { Open::Story(story) => alloc::vec![(story, cx[runs])], _ => alloc::vec![] })
        .key(|open: &(Story, u32)| *open)
        .row(move |rx::Row { cx, item, .. }| { let (story, _) = *cx.untracked(item); stories::view(cx, story, narrow.within(), themes.within()) }));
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
        .child(rx::div().min_w_0().min_h_0().flex_1()
            .child(rx::show(move |cx| cx[strip]).then(move |_| run_strip(nav.within(), strip.within()).into()))
            .child(rx::div().id(Ids::Content).min_w_0().min_h_0().scroll_y()
                .child(rx::div().w_full().max_w(px(1120.0)).px_10().pt_8().pb_16()
                    .style_with(move |cx, s| if cx[narrow] { s.px_4().pt_5().pb_8() } else { s })
                    .child(content).mx_auto()).flex_1()))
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
        Open::Story(story) => link = link.id(story).child(story_status(story)),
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
    list = list.child(group_heading(stories::StoryMsg::Components))
        .child(rx::div().px_2().pb_1().child(rx::components::Button::new(ShellMsg::RunEvery).outline().with_size(Size::Small).icon(IconName::Play).id(Ids::RunEvery).w_full()
            .on_click(|_| craft_ui::script::play_all(stories::all_scripts()))));
    for group in Group::ALL {
        let any = move |cx: &rx::Ctx<'b>| Story::ALL.iter().any(|s| s.group() == group && matches(&cx[nav.query], s.key()));
        list = list.child(rx::div().px_2().pt_2().pb_0p5().text_xs().font_semibold().text_color(colors().muted_foreground)
            .style_with(move |cx, s| if any(cx) { s } else { s.hidden() })
            .child(rx::label(group.title())));
        for story in Story::ALL.iter().copied().filter(|s| s.group() == group) {
            list = list.child(link(nav, Open::Story(story), story.icon(), group.colors(), story.title().into(), story.key()));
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
        .child(settings.themes.dark_toggle().id(Ids::BarTheme).icon(IconName::Moon))
}

/// A story's mark in the explorer: how its tests went in the last run
/// (a dot while one plays), nothing before they ran.
fn story_status<'b>(story: Story) -> rx::Element<'b> {
    use craft_ui::script::Outcome;
    let status = move |cx: &rx::Ctx<'b>| stories::status(cx, story);
    rx::div().size_2().rounded_full().flex_shrink_0()
        .style_with(move |cx, s| match status(cx) {
            Outcome::Passed => s.bg(rgb(0x22c55e)),
            Outcome::Failed(_) => s.bg(rgb(0xef4444)),
            Outcome::Running => s.bg(colors().primary),
            Outcome::Waiting => s.hidden(),
        })
}

/// The run of every test, above the content while it plays and after: how
/// far it is and how it goes (passed, failed, to go, time), the test
/// playing, controls to pause it, step it a step at a time, stop it or run
/// its failures again, and the failures, each opening its story.
fn run_strip<'b>(nav: Nav<'b>, shown: rx::Input<'b, bool>) -> rx::Element<'b> {
    use craft_ui::script::{self, Outcome, Playing, Results};
    use rx::components::{Button, Progress};
    let running = move |cx: &rx::Ctx<'b>| env::get(cx, Playing).is_some_and(|p| !(p.done && p.run.0 + 1 == p.run.1));
    let paused = move |cx: &rx::Ctx<'b>| running(cx) && env::get(cx, Playing).is_some_and(|p| p.paused);
    let tally = move |cx: &rx::Ctx<'b>, want: fn(&Outcome) -> bool| env::get(cx, Results).iter().filter(|r| want(&r.outcome)).count();
    let passed = move |cx: &rx::Ctx<'b>| tally(cx, |o| *o == Outcome::Passed);
    let failed = move |cx: &rx::Ctx<'b>| tally(cx, |o| matches!(o, Outcome::Failed(_)));
    let count = move |cx: &rx::Ctx<'b>| env::get(cx, Results).len();
    let summary = move |cx: &rx::Ctx<'b>| -> rx::Text {
        match env::get(cx, Playing) {
            Some(p) if paused(cx) => ShellMsg::PausedAt(p.at + 1, p.steps.len()).into(),
            Some(p) if running(cx) => rx::Text::from(ShellMsg::Testing(p.run.0 + 1, p.run.1)),
            Some(_) => ShellMsg::TestsPassed(passed(cx), count(cx)).into(),
            None => ShellMsg::TestsStopped(passed(cx), count(cx)).into(),
        }
    };
    let now = move |cx: &rx::Ctx<'b>| -> rx::Text {
        match env::get(cx, Playing) { Some(p) if running(cx) => rx::Text::data(alloc::format!("{} › {}", p.suite, p.name)), _ => rx::Text::default() }
    };
    // Passed, failed and to go, each in its color, and the time so far.
    let pill = |text: Box<dyn Fn(&rx::Ctx<'b>) -> rx::Text + 'b>, color: u32| rx::row().items_center().gap_1().text_xs().font_semibold()
        .child(rx::div().size_2().rounded_full().bg(rgb(color)))
        .child(rx::text(move |cx| text(cx)));
    let counts = rx::row().id(Ids::RunCounts).items_center().gap_3().flex_wrap()
        .child(pill(Box::new(move |cx| ShellMsg::PassedCount(passed(cx)).into()), 0x22c55e))
        .child(pill(Box::new(move |cx| ShellMsg::FailedCount(failed(cx)).into()), 0xef4444))
        .child(pill(Box::new(move |cx| ShellMsg::LeftCount(count(cx) - passed(cx) - failed(cx)).into()), 0x94a3b8))
        .child(rx::row().items_center().gap_1().text_xs().text_color(colors().muted_foreground)
            .child(rx::icon(IconName::Clock).size(Axes::BOTH, px(12.0)))
            .child(rx::text(move |cx| rx::Text::data(stories::duration(env::get(cx, Results).iter().map(|r| r.ms).sum())))));
    // The failures, each opening its story; a few shown, the rest scroll.
    let failures = rx::for_each(move |cx| env::get(cx, Results).iter().enumerate()
        .filter_map(|(i, r)| match &r.outcome { Outcome::Failed(why) => Some((i as u16, r.suite, r.name, alloc::format!("step {}: {why}", r.step + 1))), _ => None })
        .collect::<Vec<_>>())
        .key(|f: &(u16, &'static str, &'static str, String)| f.0)
        .row(move |rx::Row { cx, item, .. }| {
            let (i, suite, name, why) = cx.untracked(item).clone();
            rx::button().id(Ids::Failure(i)).role(craft_ui::a11y::Role::Button).focusable().cursor_pointer()
                .flex_row().items_start().gap_2().px_2().py_1().rounded_md().text_sm().text_left()
                .when(State::Hover, |s| s.bg(colors().accent))
                .on(Click, move |cx, _| if let Some(story) = Story::named(suite) { go(cx, nav, Open::Story(story)) })
                .child(rx::div().text_color(rgb(0xef4444)).font_semibold().flex_shrink_0().child(rx::label(rx::Text::data(alloc::format!("✗ {suite} › {name}")))))
                .child(rx::div().text_color(colors().muted_foreground).min_w_0().flex_1().child(rx::label(rx::Text::data(why))))
                .into()
        });
    fn small<'c>(label: ShellMsg, icon: IconName, id: Ids) -> rx::components::Button<'c> { rx::components::Button::new(label).ghost().with_size(Size::Small).icon(icon).id(id) }
    let controls = rx::row().items_center().gap_1().flex_shrink_0()
        .child(rx::show(move |cx| running(cx) && !paused(cx)).then(move |_| small(ShellMsg::Pause, IconName::Pause, Ids::PauseRun).on_click(|_| script::pause()).into()))
        .child(rx::show(move |cx| paused(cx)).then(move |_| small(ShellMsg::Resume, IconName::Play, Ids::PauseRun).on_click(|_| script::resume()).into()))
        .child(rx::show(move |cx| paused(cx)).then(move |_| small(ShellMsg::NextStep, IconName::ChevronsRight, Ids::StepRun).on_click(|_| script::step()).into()))
        .child(rx::show(move |cx| running(cx)).then(|_| Button::new(ShellMsg::Stop).with_size(Size::Small).id(Ids::StopRun).on_click(|_| script::stop()).into()))
        .child(rx::show(move |cx| !running(cx) && failed(cx) > 0).then(move |_| small(ShellMsg::RerunFailed, IconName::Refresh, Ids::RerunFailed)
            .on_click(|cx| {
                let failed: Vec<(&str, &str)> = env::get(cx, Results).iter().filter(|r| matches!(r.outcome, Outcome::Failed(_))).map(|r| (r.suite, r.name)).collect();
                script::play_all(stories::all_scripts().into_iter().filter(|s| failed.contains(&(s.suite, s.name))).collect());
            }).into()))
        .child(rx::show(move |cx| !running(cx)).then(move |_| Button::new(ShellMsg::Close).ghost().with_size(Size::Small).id(Ids::CloseRun).on_click(move |cx| cx[shown] = false).into()));
    rx::div().id(Ids::RunStrip).flex_shrink_0().gap_1p5().px_4().py_2().bg(colors().background).border_b_1().border_color(Sides::ALL, colors().border)
        .child(rx::row().items_center().gap_3()
            .child(rx::icon(IconName::Play).size(Axes::BOTH, px(16.0)).text_color(colors().primary).flex_shrink_0())
            .child(rx::div().text_sm().font_semibold().min_w_0().truncate().flex_1().child(rx::text(summary)))
            .child(controls))
        // The test playing, under: the controls keep their place.
        .child(rx::div().text_sm().text_color(colors().muted_foreground).truncate()
            .style_with(move |cx, s| if running(cx) { s } else { s.hidden() })
            .child(rx::text(now)))
        .child(Progress::fraction(move |cx| { let n = count(cx); Some(if n == 0 { 0.0 } else { (passed(cx) + failed(cx)) as f32 / n as f32 }) }))
        .child(counts)
        .child(rx::div().gap_0p5().max_h(px(160.0)).scroll_y().child(failures))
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
