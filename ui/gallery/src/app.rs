//! The shell, as a storybook: an explorer of the example pages and the
//! component stories (searchable, in groups), the theme, density and
//! update-flash settings, and what is open.
//!
//! The explorer is a sidebar on the leading edge that collapses to a rail of
//! icons. On a wide window it sits beside the content, open or a rail by
//! its button. Below `NARROW` an app bar names what is open and holds the
//! button; the sidebar is a rail, and opened it lies over the content
//! until something is chosen, Escape is pressed or the content is tapped.
//! The same pages and stories show either way, and keep their state when
//! the window crosses the width.

use crate::Language;
use crate::icons::{self, GalleryIcon};
use crate::pages::{self, Density, Task};
use crate::stories::{self, Group, Story};
use crate::themes::{self, FlashScope, Scope, Themes};
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::rx;


/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Theme,
    /// The phone's app bar's theme switch (the sidebar's settings have
    /// their own).
    BarTheme,
    Language,
    Density,
    Flash,
    Content,
    Search,
    /// The sidebar.
    Sidebar,
    /// The button that opens the sidebar and folds it to a rail, at its
    /// head on a wide window.
    Menu,
    /// The phone's: in the app bar.
    BarMenu,
    /// What covers the content while a phone's sidebar is open over it.
    Scrim,
    /// A phone's settings' heading, that unfolds them.
    SettingsHeading,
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
    #[text("Pages and components")] Navigation,
    #[text("Settings")] Settings,
    #[text("Language")] Language,
    #[text("English")] English,
    #[text("Español")] Spanish,
    #[text("العربية")] Arabic,
    #[text("Show or hide the pages and components")] ToggleNavigation,
    #[text("Nothing matches")] NoMatch,
}

/// What every page's view may take from the shell.
struct Shared<'b, 'p> {
    tasks: rx::Input<'b, Vec<Task>>,
    toasts: &'p rx::components::Toasts<'p>,
}

/// The pages, in the explorer's order, each once: its id, its title, its
/// icon, its view, and the messages it says. Adding a page is
/// a module in `pages/` and a line here.
macro_rules! pages {
    ($( $page:ident => $title:literal, $icon:ident, |$cx:ident, $shared:ident| $view:expr, [$($msgs:ident($mty:ty)),*]; )*) => {
        /// The gallery's pages, which are also the ids of their navigation
        /// links (`Page::Controls`).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Page { $($page),* }

        impl Names<kind::Id> for Page {}

        /// The pages' titles.
        #[craft_ui::messages]
        pub enum PageTitle { $(#[text($title)] $page),* }

        craft_ui::message_root! {
          /// Everything the gallery says, including shared controls.
          pub enum GalleryMessage {
            Kit(KitMessage),
            ColorNames(rx::components::ColorNameMessage),
            Shell(ShellMsg),
            Title(PageTitle),
            Story(crate::stories::StoryMsg),
            FormatSummary(crate::story_messages::FormatSummary),
            SearchMenuMsg(crate::story_messages::SearchMenuMsg),
            MenuDialogMsg(crate::story_messages::MenuDialogMsg),
            VirtualMenuMsg(crate::story_messages::VirtualMenuMsg),
            DropZoneMsg(crate::story_messages::DropZoneMsg),
            SliderSample(crate::story_messages::SliderSample),
            ComboboxSample(crate::story_messages::ComboboxSample),
            CalendarSample(crate::story_messages::CalendarSample),
            NumberSample(crate::story_messages::NumberSample),
            TimeLocaleMsg(crate::story_messages::TimeLocaleMsg),
            ZonedDateCopy(crate::story_messages::ZonedDateCopy),
            ListboxMsg(crate::story_messages::ListboxMsg),
            GridListMsg(crate::story_messages::GridListMsg),
            Announcement(crate::story_messages::Announcement),
            TableSample(crate::story_messages::TableSample),
            FileKind(crate::story_messages::FileKind),
            ToolbarExample(crate::story_messages::ToolbarExample),
            WizardMessage(crate::story_messages::WizardMessage),
            DialogCopy(crate::story_messages::DialogCopy),
            FocusCopy(crate::story_messages::FocusCopy),
            SheetExample(crate::story_messages::SheetExample),
            Explorer(crate::explorer::ExplorerMsg),
            Theme(crate::themes::ThemeMsg),
            $($($msgs($mty),)*)*
          }
        }

        impl Page {
            pub const ALL: [Page; [$(Page::$page),*].len()] = [$(Page::$page),*];
            fn title(self) -> PageTitle { match self { $(Page::$page => PageTitle::$page),* } }
            fn icon(self) -> GalleryIcon { match self { $(Page::$page => GalleryIcon::$icon),* } }
            /// What the explorer's search matches.
            fn key(self) -> &'static str { match self { $(Page::$page => $title),* } }
            #[view]
            fn view<'c, 'p: 'c>(self, cx: &mut rx::Ui<'c>, shared: &Shared<'c, 'p>) {
                match self { $(Page::$page => (|$cx: &mut rx::Ui<'c>, $shared: &Shared<'c, 'p>| $view)(cx, shared)),* }
            }
        }
    };
}

pages! {
    Dashboard => "Dashboard", Dashboard, |cx, _s| pages::dashboard::page(cx), [Dashboard(crate::pages::dashboard::DashboardMsg)];
    Tasks => "Tasks", Tasks, |cx, s| pages::tasks::page(cx, s.tasks), [Tasks(crate::pages::tasks::TasksMsg)];
    Notebook => "Notebook", Notebook, |cx, _s| pages::notebook::page(cx), [Notebook(crate::pages::notebook::NotebookMsg)];
    Design => "Design", Design, |cx, _s| pages::design::page(cx), [Design(crate::pages::design::DesignMsg), DesignShape(crate::pages::design::DesignShape)];
    Controls => "Controls", Controls, |cx, s| pages::controls::page(cx, s.toasts), [Controls(crate::pages::controls::ControlsMsg)];
    Data => "Async data", AsyncData, |cx, _s| pages::data::page(cx), [Data(crate::pages::data::DataMsg)];
    Reactive => "Reactivity", Reactivity, |cx, _s| pages::reactive::page(cx), [Reactive(crate::pages::reactive::ReactiveMsg)];
    Overlays => "Overlays", Overlays, |cx, _s| pages::overlays::page(cx), [Overlays(crate::pages::overlays::OverlaysMsg), OverlaysChoice(crate::pages::overlays::OverlaysChoice)];
    Lists => "Virtual list", VirtualList, |cx, _s| pages::lists::page(cx), [Lists(crate::pages::lists::ListsMsg), Team(crate::pages::lists::Team)];
    Secure => "Password & inline edit", TextField, |cx, _s| pages::secure::page(cx), [Secure(crate::pages::secure::SecureMsg)];
    Series => "Interactive charts", Chart, |cx, _s| pages::series::page(cx), [Series(crate::pages::series::SeriesMsg)];
    Patterns => "Periods & navigation", Calendar, |cx, _s| pages::patterns::page(cx), [Patterns(crate::pages::patterns::PatternsMsg)];
    Grid => "Data grid", Table, |cx, _s| pages::grid::page(cx), [Grid(crate::pages::grid::GridMsg)];
    Workspace => "Dock & preview", Resizable, |cx, _s| pages::workspace::page(cx), [Workspace(crate::pages::workspace::WorkspaceMsg)];
    Tiles => "Virtual layouts", GridList, |cx, _s| pages::tiles::page(cx), [Tiles(crate::pages::tiles::TilesMsg)];
    Files => "File upload", DropZone, |cx, _s| pages::files::page(cx), [Files(crate::pages::files::FilesMsg)];
    Pickers => "Tree, mentions & transfer", Tree, |cx, _s| pages::pickers::page(cx), [Pickers(crate::pages::pickers::PickersMsg)];
    Rich => "Rich text", Markdown, |cx, _s| pages::rich::page(cx), [Rich(crate::pages::rich::RichMsg)];
    Tests => "Tests", Tests, |cx, _s| crate::explorer::page(cx), [];
}

/// The gallery app (`craft_ui::rx`), for a host that runs one
/// (`Harness::rx`, `WebApp::rx`, `export_app!`).
#[view]
pub fn app(cx: &mut rx::Ui) {
    // A panic says what failed, in the browser's console.
    #[cfg(all(target_arch = "wasm32", feature = "gpu"))]
    craft_ui_gpu::web::log_panics();
    // Every test, for the remote protocol (`tests.list`, `tests.run`).
    craft_ui::trace::offer(crate::tests::offered);
    shell(cx)
}

/// The width (logical pixels) below which the shell is a phone's.
pub const NARROW: f32 = 700.0;

/// The first frame has a viewport but no measured root yet. Starting a
/// phone with desktop padding would resize already fitted panels.
pub(crate) fn narrow_window<'b>(cx: &mut rx::Ui<'b>, size: rx::Derived<'b, Bounds>) -> rx::Derived<'b, bool> {
    let initial = craft_ui::viewport().x;
    cx.derive(move |cx| {
        let width = if cx[size].width > 0.0 { cx[size].width } else { initial };
        width > 0.0 && width < NARROW
    })
}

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
    /// The sidebar is a rail of icons (a phone's, unless opened over the
    /// content; a wide window's by its button).
    rail: rx::Input<'b, bool>,
    narrow: rx::Derived<'b, bool>,
}

/// Opens `to`; on a phone, folds the sidebar back to its rail.
fn go<'a, 'b: 'a>(cx: &mut rx::Ui<'a>, nav: Nav<'b>, to: Open) {
    cx[nav.open] = to;
    if let Open::Page(page) = to && !cx[nav.visited].contains(&page) { cx[nav.visited].push(page); }
    if cx[nav.narrow] && !cx[nav.rail] { cx[nav.rail] = true; }
}

/// A rail's width: its icons, and the padding around them.
const RAIL: f32 = 56.0;
/// The open sidebar's width.
const SIDEBAR: f32 = 272.0;

/// Whether `key` matches what is typed in the search.
fn matches(query: &str, key: &str, target: Open) -> bool {
    let q = query.trim();
    if q.is_empty() { return true; }
    let q = craft_ui::intl::fold(q);
    if craft_ui::intl::fold(key).contains(&q) { return true; }
    use craft_ui::strings::text;
    let title = match target {
        Open::Page(p) => text(&p.title()),
        Open::Story(s) => text(&s.title()),
        Open::Designer => text(&themes::ThemeMsg::Designer),
    };
    craft_ui::intl::fold(&title).contains(&q)
}

#[view]
fn shell(cx: &mut rx::Ui) {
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
    let narrow = narrow_window(cx, size);
    let nav = Nav { open, visited, tasks, query: cx.input(String::new()), rail: cx.input(false), narrow };
    // A phone starts with the rail: the content gets the width.
    cx.effect(move |cx| cx[narrow], move |cx, narrow| if narrow && !cx[nav.rail] { cx[nav.rail] = true; });
    // A picker's "Design a theme…" opens the designer.
    cx.effect(move |cx| cx[themes.design], move |cx, on| if on { cx[themes.design] = false; go(cx, nav, Open::Designer); });
    let language = cx.input(None);
    let selected = cx.derive(move |cx| cx[language].unwrap_or_else(|| Language::for_tag(&env::get(cx, env::Region).tag())));
    let settings = Settings { themes, compact, language, selected, shown: cx.input(false) };
    let shell = Shell { nav, settings, window: size };
    crate::language::locales().provide(
        move |cx| cx[selected].region(env::get(cx, env::Region)),
        move |_| shell.view(toasts),
    )
}

#[derive(Clone, Copy)]
struct Shell<'b> {
    nav: Nav<'b>,
    settings: Settings<'b>,
    window: rx::Derived<'b, Bounds>,
}

impl<'b> Shell<'b> {
    #[view('b)]
    fn view(self, toasts: &'b rx::components::Toasts<'b>) {
        let themes = self.settings.themes;
        let narrow = self.nav.narrow;
        let content = self.content(toasts);
        themes.ui(move |_| rx::column()
            .size_full()
            .bg(colors().muted)
            .text_color(colors().foreground)
            .bounds(self.window)
            .flash_updates_with(move |cx| cx[themes.flash].ui())
            .child(rx::show(move |cx| cx[narrow]).then(move |_| self.app_bar()))
            .child(rx::row().items_stretch().min_h_0().flex_1()
                .child(self.sidebar())
                .child(rx::div().min_w_0().min_h_0().flex_1()
                    .child(rx::div().id(Ids::Content).min_w_0().min_h_0().scroll_y()
                        .child(rx::div().w_full().max_w(px(1120.0)).px_10().pt_8().pb_16()
                            .style_with(move |cx, s| if cx[narrow] { s.px_4().pt_5().pb_8() } else { s })
                            .child(content).mx_auto()).flex_1())))
            .child(rx::components::toaster(toasts)))
    }

    /// Visited pages keep their state and scroll position. Only the current
    /// story has a child scope with its own controls.
    #[view('b)]
    fn content(self, toasts: &'b rx::components::Toasts<'b>) {
        let open = self.nav.open;
        let mut content = rx::div();
        for page in Page::ALL {
            let mounted = rx::show(move |cx| cx[self.nav.visited].contains(&page))
                .then(move |_| self.settings.themes.components(move |cx| {
                    rx::div().bg(colors().muted).rounded_2xl().p_6()
                        .style_with(move |cx, s| if cx[self.nav.narrow] { s.p_3().rounded_xl() } else { s })
                        .child(page.view(cx, &Shared { tasks: self.nav.tasks, toasts }))
                }));
            content = content.child(rx::div().style_with(move |cx, s| if cx[open] == Open::Page(page) { s } else { s.hidden() }).child(mounted));
        }
        content
            .child(dynamic(
                move |cx| match cx[open] { Open::Story(story) => Some(story), _ => None },
                move |cx, story| match story {
                    Some(story) => stories::view(cx, story, self.nav.narrow, self.settings.themes),
                    None => rx::View::empty(),
                },
            ))
            .child(rx::show(move |cx| cx[open] == Open::Designer)
                .then(move |row| self.settings.themes.designer(row.cx)))
    }

    /// The sidebar: the mark, the search, the explorer, and the settings; folded, a rail of the explorer's chips. Its slot in the flow
    /// is as wide as it is on a wide window, and a rail's width on a phone,
    /// where opened it lies over the content, above a scrim that closes it.
    #[view('b)]
    fn sidebar(self) {
        let Self { nav, settings, window } = self;
        use craft_ui::a11y::Role;
        let (rail, narrow) = (nav.rail, nav.narrow);
        let over = move |cx: &rx::Ctx<'b>| cx[narrow] && !cx[rail];
        let folded = move |cx: &rx::Ctx<'b>, s: StyleRefinement| if cx[rail] { s.hidden() } else { s };
        let head = rx::div().gap_4().px_4().pt_5().pb_3()
            .style_with(move |cx, s| if cx[rail] && cx[narrow] { s.hidden() } else if cx[rail] { s.px_0().items_center() } else { s })
            .child(rx::row().items_center().gap_3().px_1()
                .child(icons::tile(GalleryIcon::Gallery, 36.0).style_with(folded))
                .child(rx::div().min_w_0().flex_1().style_with(folded)
                    .child(rx::div().text_base().font_extrabold().tracking_tight().child(rx::label(ShellMsg::Product)))
                    .child(rx::div().text_xs().font_medium().text_color(colors().muted_foreground).child(rx::label(ShellMsg::PatternGallery))))
                // A phone's button is in the app bar.
                .child(rx::show(move |cx| !cx[narrow]).then(move |_| nav.menu(Ids::Menu))))
            .child(search(nav).style_with(folded));
        // Overlay insets follow the parent's origin, including in RTL.
        let panel = rx::column().id(Ids::Sidebar).role(Role::Navigation).aria_label(ShellMsg::Navigation)
            .border_r_1()
            .border_color(Sides::ALL, colors().border)
            .bg(colors().background)
            .place(rx::At::overlay(|at| at.top(px(0.0)).bottom(px(0.0)).left(px(0.0))))
            .style_with(move |cx, s| {
                let s = s.w(px(if cx[rail] { RAIL } else { SIDEBAR }));
                if over(cx) { s.z_order(2).shadow_lg() } else { s }
            })
            .on(KeyDown, move |cx, event| if event.key == Key::Escape && over(cx) { cx[rail] = true; event.stop_propagation(); })
            .child(head)
            .child(explorer_scroll(nav))
            .child(settings_card(nav, settings));
        let scrim = rx::div().id(Ids::Scrim).bg(rgb(0x000000).with_alpha(0.3)).z_order(1)
            .place(rx::At::overlay(|at| at.top(px(0.0)).bottom(px(0.0)).left(px(0.0))))
            .on(Click, move |cx, _| cx[rail] = true)
            .style_with(move |cx, s| if over(cx) { s.w(px(cx[window].width)) } else { s.hidden() });
        rx::column().flex_shrink_0()
            .style_with(move |cx, s| {
                let s = s.w(px(if cx[rail] || cx[narrow] { RAIL } else { SIDEBAR }));
                if over(cx) { s.z_order(1) } else { s }
            })
            .child(scrim)
            .child(panel)
    }

    /// The phone's bar at the top: the sidebar's button, the mark, what is
    /// open, and the theme.
    #[view('b)]
    fn app_bar(self) {
        let Self { nav, settings, .. } = self;
        let title = move |cx: &rx::Ctx<'b>| -> rx::Text { match cx[nav.open] { Open::Page(p) => p.title().into(), Open::Story(s) => s.title().into(), Open::Designer => themes::ThemeMsg::Designer.into() } };
        rx::row().items_center().gap_3().pl_2().pr_4().h_14().flex_shrink_0()
            // The fixed bar and its shadow paint over the scrolling content.
            .z_order(1).shadow_md()
            .bg(colors().background).border_b_1().border_color(Sides::ALL, colors().border)
            .child(nav.menu(Ids::BarMenu))
            .child(icons::tile(GalleryIcon::Gallery, 32.0))
            .child(rx::div().min_w_0()
                .child(rx::div().text_xs().font_semibold().text_color(colors().muted_foreground).child(rx::label(ShellMsg::Product)))
                .child(rx::div().text_base().font_bold().truncate().child(rx::text(title))).flex_1())
            .child(settings.themes.dark_toggle().id(Ids::BarTheme).icon(IconName::Moon))
    }
}

impl FlashScope {
    const ALL: [FlashScope; 4] = [FlashScope::Off, FlashScope::Ui, FlashScope::Components, FlashScope::Both];

    fn label(self) -> ShellMsg {
        match self { FlashScope::Off => ShellMsg::FlashOff, FlashScope::Ui => ShellMsg::FlashUi, FlashScope::Components => ShellMsg::FlashComponents, FlashScope::Both => ShellMsg::FlashBoth }
    }
}

/// The settings' cells.
#[derive(Clone, Copy)]
struct Settings<'b> {
    themes: Themes<'b>,
    compact: rx::Input<'b, bool>,
    language: rx::Input<'b, Option<Language>>,
    selected: rx::Derived<'b, Language>,
    /// A phone's settings are unfolded.
    shown: rx::Input<'b, bool>,
}

/// A group's heading in the explorer (none in the rail).
fn group_heading<'b>(nav: Nav<'b>, title: impl craft_ui::name::Message) -> rx::Element<'b> {
    rx::div().px_2().pt_4().pb_1().style_with(move |cx, s| if cx[nav.rail] { s.hidden() } else { s }).text_xs().font_bold().tracking_wider().text_color(colors().muted_foreground).child(rx::label(title))
}

/// One link in the explorer: its chip, its title, and what is beside it.
fn link<'b>(nav: Nav<'b>, to: Open, icon: GalleryIcon, title: rx::Text, key: &'static str) -> rx::Element<'b> {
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
            // In the rail: the chip alone, centered, and every link (the
            // search is folded away with the rest).
            if cx[nav.rail] { s.justify_center().px_0() } else if matches(&cx[nav.query], key, to) { s } else { s.hidden() }
        })
        .on(Click, move |cx, _| go(cx, nav, to))
        .child(icons::tile(icon, 26.0))
        .child(beside(nav, rx::div().min_w_0().truncate().child(rx::label(title)).flex_1()));
    match to {
        Open::Page(page) => {
            link = link.id(page);
            if page == Page::Tasks {
                link = link.child(beside(nav, rx::div().px_2().rounded_full().bg(rgb(0x047857)).text_xs().font_bold().text_color(rgb(0xffffff))
                    .child(rx::text(move |cx| ShellMsg::Count(cx[nav.tasks].iter().filter(|task| !task.done).count())))));
            }
        }
        Open::Story(story) => link = link.id(story).child(beside(nav, story_status(story))),
        Open::Designer => link = link.id(themes::ThemeIds::Designer),
    }
    link
}

/// What a link shows beside its chip: hidden in the rail.
fn beside<'b>(nav: Nav<'b>, element: rx::Element<'b>) -> rx::Element<'b> {
    element.style_with(move |cx, s| if cx[nav.rail] { s.hidden() } else { s })
}

/// Text and Search share a catalog entry, with each preset still directly addressable.
fn text_input_entry<'b>(nav: Nav<'b>) -> rx::Element<'b> {
    use stories::StoryMsg::TextInputStory;
    let presets = [Story::TextField, Story::SearchField];
    rx::div().role(craft_ui::a11y::Role::Group).aria_label(TextInputStory)
        .gap_0p5().rounded_lg().border_1().border_color(Sides::ALL, colors().border)
        .style_with(move |cx, s| {
            if cx[nav.rail] || presets.iter().any(|story| matches(&cx[nav.query], story.key(), Open::Story(*story))) { s } else { s.hidden() }
        })
        .child(beside(nav, rx::div().px_2().pt_1().text_xs().font_semibold()
            .text_color(colors().muted_foreground).child(rx::label(TextInputStory))))
        .children(presets.map(|story| link(nav, Open::Story(story), story.gallery_icon(), story.title().into(), story.key())))
}

/// The explorer: the example pages, then the stories by group, each
/// hidden while the search does not match it.
fn explorer<'b>(nav: Nav<'b>) -> rx::Element<'b> {
    let mut list = rx::div().gap_0p5().child(group_heading(nav, ShellMsg::Examples));
    for page in Page::ALL {
        list = list.child(link(nav, Open::Page(page), page.icon(), page.title().into(), page.key()));
    }
    list = list.child(group_heading(nav, themes::ThemeMsg::ThemeLabel))
        .child(link(nav, Open::Designer, GalleryIcon::ThemeDesigner, themes::ThemeMsg::Designer.into(), "theme designer colors palette"));
    list = list.child(group_heading(nav, stories::StoryMsg::Components));
    for group in Group::ALL {
        let any = move |cx: &rx::Ctx<'b>| Story::ALL.iter().any(|s| s.group() == group && matches(&cx[nav.query], s.key(), Open::Story(*s)));
        list = list.child(rx::div().px_2().pt_2().pb_0p5().text_xs().font_semibold().text_color(colors().muted_foreground)
            .style_with(move |cx, s| if any(cx) && !cx[nav.rail] { s } else { s.hidden() })
            .child(rx::label(group.title())));
        for story in Story::ALL.iter().copied().filter(|s| s.group() == group) {
            match story {
                Story::TextField => list = list.child(text_input_entry(nav)),
                Story::SearchField => (),
                _ => list = list.child(link(nav, Open::Story(story), story.gallery_icon(), story.title().into(), story.key())),
            }
        }
    }
    let none = move |cx: &rx::Ctx<'b>| {
        let query = &cx[nav.query];
        !Page::ALL.iter().any(|p| matches(query, p.key(), Open::Page(*p)))
            && !matches(query, "theme designer colors palette", Open::Designer)
            && !Story::ALL.iter().any(|s| matches(query, s.key(), Open::Story(*s)))
    };
    list.child(rx::div().px_2().py_6().text_sm().text_color(colors().muted_foreground).style_with(move |cx, s| if none(cx) && !cx[nav.rail] { s } else { s.hidden() }).child(rx::label(ShellMsg::NoMatch)))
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
        .child(rx::components::Select::labeled(
            rx::components::Binding::split(move |cx| Some(cx[s.selected]), move |cx, lang: Option<Language>| cx[s.language] = lang),
            |_, lang: &Language| lang.label())
            .id(Ids::Language).items(Language::ALL).accessibility_label(ShellMsg::Language).w_full())
        .child(s.themes.picker(Scope::Ui))
        .child(s.themes.picker(Scope::Components))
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

/// The explorer in its scroller, inset from the sidebar's edges.
fn explorer_scroll<'b>(nav: Nav<'b>) -> rx::Element<'b> {
    rx::div().min_h_0().scroll_y().px_3().flex_1()
        .style_with(move |cx, s| if cx[nav.rail] { s.px_2().pt_3().pb_4() } else { s })
        .child(explorer(nav))
}

/// The settings on their card at the sidebar's foot (none in the rail).
/// On a phone they fold behind a heading, so the explorer keeps the
/// height.
fn settings_card<'b>(nav: Nav<'b>, settings: Settings<'b>) -> rx::Element<'b> {
    let (narrow, shown) = (nav.narrow, settings.shown);
    let heading = rx::button().role(craft_ui::a11y::Role::Button).focusable().id(Ids::SettingsHeading)
        .aria_label(ShellMsg::Settings)
        .state(State::Expanded, move |cx| cx[shown])
        .flex_row().items_center().gap_2().px_2().h_9().rounded_lg().text_sm().font_semibold().cursor_pointer()
        .when(State::Hover, |s| s.bg(colors().accent))
        .style_with(move |cx, s| if cx[narrow] { s } else { s.hidden() })
        .on(Click, move |cx, _| cx[shown] = !cx[shown])
        .child(rx::icon(IconName::Settings).size(Axes::BOTH, px(16.0)).text_color(colors().muted_foreground))
        .child(rx::div().flex_1().child(rx::label(ShellMsg::Settings)))
        .child(rx::icon(IconName::ChevronDown).size(Axes::BOTH, px(16.0)).text_color(colors().muted_foreground)
            .style_with(move |cx, s| if cx[shown] { s.hidden() } else { s }))
        .child(rx::icon(IconName::ChevronUp).size(Axes::BOTH, px(16.0)).text_color(colors().muted_foreground)
            .style_with(move |cx, s| if cx[shown] { s } else { s.hidden() }));
    rx::div().p_2().rounded_xl().bg(colors().muted).flex_shrink_0().m_3()
        .style_with(move |cx, s| if cx[nav.rail] { s.hidden() } else { s })
        .child(heading)
        .child(settings_list(settings).style_with(move |cx, s| if cx[narrow] && !cx[shown] { s.hidden() } else { s }))
}

impl<'b> Nav<'b> {
    /// The button that opens the sidebar and folds it to its rail.
    #[view('b)]
    fn menu(self, id: Ids) {
        rx::components::SidebarTrigger::new(self.rail).id(id).label(ShellMsg::ToggleNavigation)
    }
}


/// A story's mark in the explorer: how its tests went in the last run
/// (a dot while they run), nothing before they ran.
fn story_status<'b>(story: Story) -> rx::Element<'b> {
    use crate::explorer::State;
    rx::div().size_2().rounded_full().flex_shrink_0()
        .style_with(move |cx, s| match crate::explorer::status(cx, story) {
            State::Passed => s.bg(rgb(0x22c55e)),
            State::Failed => s.bg(rgb(0xef4444)),
            State::Running | State::Queued => s.bg(colors().primary),
            State::NotRun => s.hidden(),
        })
}
