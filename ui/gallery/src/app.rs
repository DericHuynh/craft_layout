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
use rx::components::{AppShell, Card, Collapsible, Field, Header, ScrollArea, Separator, Sidebar, SidebarGroup, SidebarItem, Tag, TextInput};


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
    #[text("Resize navigation")] ResizeNavigation,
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

/// What is open: a page, or a story.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Open { Page(Page), Story(Story), Designer }

/// Owned navigation preferences and session state. Controls bind directly
/// to individual fields, so resizing does not invalidate search or selection.
#[derive(Clone, PartialEq, Model, ModelDefault)]
struct Navigation {
    #[initial(Open::Page(Page::Dashboard))]
    open: Open,
    #[initial(alloc::vec![Page::Dashboard])]
    visited: Vec<Page>,
    query: String,
    rail: bool,
    #[initial(272.0)]
    width: f32,
}

impl ItemText for Open {
    fn item_text(&self) -> Text {
        match self {
            Open::Page(p) => p.title().into(),
            Open::Story(s) => s.title().into(),
            Open::Designer => themes::ThemeMsg::Designer.into(),
        }
    }
}

#[derive(Clone, PartialEq, Default, Model)]
struct Preferences {
    language: Option<Language>,
    compact: bool,
    settings_open: bool,
}

#[derive(Clone, Copy)]
struct Nav<'b> {
    state: ModelHandle<'b, Navigation>,
    tasks: rx::Input<'b, Vec<Task>>,
    narrow: rx::Derived<'b, bool>,
}

#[view]
fn shell(cx: &mut rx::Ui) {
    let state = cx.model(Navigation::default());
    let preferences = cx.model(Preferences::default());
    // Two scopes: the storybook's own UI, and the components (the pages
    // and a story's canvas). Each has its theme and its
    // update flashes.
    // Rows anywhere style themselves by the density preference.
    cx.effect(preferences.compact.read(), |_, on| {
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
    #[cfg(all(target_arch = "wasm32", feature = "gpu"))]
    let themes = Themes::browser(cx, flash);
    #[cfg(not(all(target_arch = "wasm32", feature = "gpu")))]
    let themes = Themes::new(cx, flash);
    cx.effect(themes.flash.read(), |_, scope| env::set(FlashUpdates, scope == FlashScope::Both));
    cx.effect(move |cx| env::get(cx, FlashUpdates), move |cx, on| {
        if on != (cx[themes.flash] == FlashScope::Both) { cx[themes.flash] = if on { FlashScope::Both } else { FlashScope::Off }; }
    });
    // Notifications pushed from any page show in one corner.
    let toasts = rx::components::Toasts::new(cx);
    // The tasks outlive the Tasks page: they stay while you browse, and the
    // explorer counts them.
    let tasks = cx.input(pages::tasks::starter());
    let narrow = cx.window_below(NARROW);
    let nav = Nav { state, tasks, narrow };
    // A phone starts with the rail: the content gets the width.
    cx.effect(narrow.read(), move |cx, narrow| if narrow && !cx[nav.state.rail] { cx[nav.state.rail] = true; });
    // A picker's "Design a theme…" opens the designer.
    cx.effect(themes.design.read(), move |cx, on| if on {
        cx[themes.design] = false;
        cx[state.open] = Open::Designer;
        if cx[narrow] { cx[state.rail] = true; }
    });
    let selected = cx.derive(move |cx| cx[preferences.language].unwrap_or_else(|| Language::for_tag(&env::get(cx, env::Region).tag())));
    let settings = Settings { themes, preferences, selected };
    let shell = Shell { nav, settings };
    crate::language::locales().provide(
        move |cx| cx[selected].region(env::get(cx, env::Region)),
        move |_| shell.view(toasts),
    )
}

#[derive(Clone, Copy)]
struct Shell<'b> {
    nav: Nav<'b>,
    settings: Settings<'b>,
}

/// The shared page viewport. Story tests use the same shell and insets as
/// the app, omitting navigation so every label and Tab stop belongs to
/// the story under test.
pub(crate) fn content_shell<'b>(content: impl rx::IntoView<'b>) -> AppShell<'b> {
    AppShell::new()
        .bg(colors().muted)
        .text_color(colors().foreground)
        .content(ScrollArea::new(
            rx::div().w_full().max_w(px(1240.0)).px_5().pt_4().pb_16()
                .below(NARROW, |s| s.px_2().pt_2().pb_8())
                .child(content).mx_auto()
        ).show(rx::components::ScrollbarShow::Always).id(Ids::Content))
}

impl<'b> Shell<'b> {
    #[view('b)]
    fn view(self, toasts: &'b rx::components::Toasts<'b>) {
        let themes = self.settings.themes;
        let narrow = self.nav.narrow;
        let content = self.content(toasts);
        themes.ui(move |_| content_shell(content)
            .flash_updates_with(move |cx| cx[themes.flash].ui())
            .header(rx::show(narrow.read()).then(move |_| app_bar(self.nav.state, themes)))
            .sidebar(self.sidebar())
            .toaster(toasts))
    }

    /// Visited pages keep their state and scroll position. Only the current
    /// story has a child scope with its own controls.
    #[view('b)]
    fn content(self, toasts: &'b rx::components::Toasts<'b>) {
        let open = self.nav.state.open;
        let mut content = rx::div();
        for page in Page::ALL {
            let mounted = rx::show(move |cx| cx[self.nav.state.visited].contains(&page))
                .then(move |_| self.settings.themes.components(move |cx| {
                    rx::div().bg(colors().muted).rounded_2xl().p_5()
                        .below(NARROW, |s| s.p_2().rounded_xl())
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

    /// Keep the same explorer mounted across phone, rail and desktop layouts.
    #[view('b)]
    fn sidebar(self) {
        let Self { nav, settings, .. } = self;
        let (rail, narrow) = (nav.state.rail, nav.narrow);
        let folded = move |cx: &rx::Ctx<'b>, s: StyleRefinement| if cx[rail] { s.hidden() } else { s };
        let head = rx::column().gap_3().p_2()
            .style_with(move |cx, s| if cx[rail] && cx[narrow] { s.hidden() } else if cx[rail] { s.px_0().items_center() } else { s })
            .child(rx::row().items_center().gap_3()
                .child(icons::brand().style_with(folded))
                .child(rx::column().min_w_0().flex_1().style_with(folded)
                    .child(rx::div().text_base().font_extrabold().tracking_tight().child(rx::label(ShellMsg::Product)))
                    .child(rx::div().text_xs().font_medium().text_color(colors().muted_foreground).child(rx::label(ShellMsg::PatternGallery))))
                .child(rx::show(move |cx| !cx[narrow]).then(move |_| menu(nav.state, Ids::Menu))))
            .child(rx::div().style_with(folded).child(TextInput::new(nav.state.query).search()
                .id(Ids::Search).placeholder(KitMessage::Search).label(ShellMsg::Search)
                .leading(rx::icon(IconName::Search).size_4()).w_full()));
        explorer(nav)
            .id(Ids::Sidebar).label(ShellMsg::Navigation)
            .resizable(nav.state.width).resize_label(ShellMsg::ResizeNavigation)
            .rail(rail)
            .overlay_below(NARROW).scrim_id(Ids::Scrim)
            .header(head)
            .footer(rx::div().style_with(folded).child(settings_card(nav, settings)))
    }
}

/// The phone header keeps its navigation and theme controls as the title changes.
#[view('b)]
fn app_bar<'b>(state: Bind<Navigation>, themes: Themes<'b>) {
    Header::new()
        .title_with(move |cx| cx[state.open].item_text())
        .leading(menu(state, Ids::BarMenu))
        .trailing(rx::components::Toggle::new(themes.dark_mode()).id(Ids::BarTheme).icon(IconName::Moon))
        .h_14().flex_shrink_0().z_order(1).shadow_md()
        .bg(colors().background).border_b_1().border_color(Sides::ALL, colors().border)
}

impl ItemText for FlashScope {
    fn item_text(&self) -> Text { self.label().into() }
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
    preferences: ModelHandle<'b, Preferences>,
    selected: rx::Derived<'b, Language>,
}

/// Navigation, filtering and the selected page share a single model.
fn link<'b>(nav: Nav<'b>, to: Open) -> SidebarItem<'b> {
    let (icon, keyword) = match to {
        Open::Page(p) => (p.icon(), p.key()),
        Open::Story(s) => (s.gallery_icon(), s.key()),
        Open::Designer => (GalleryIcon::ThemeDesigner, "theme designer colors palette"),
    };
    let item = SidebarItem::new(to.item_text())
        .keyword(keyword)
        .leading(icons::nav_icon(icon, move |cx| cx[nav.state.open] == to));
    match to {
        Open::Page(Page::Tasks) => item.id(Page::Tasks).trailing(dynamic(
            move |cx| cx[nav.tasks].iter().filter(|task| !task.done).count(),
            |_, count| Tag::new(ShellMsg::Count(count)).primary().rounded_full().with_size(Size::Small).into(),
        )),
        Open::Page(page) => item.id(page),
        Open::Story(story) => item.id(story).trailing(story_status(story)),
        Open::Designer => item.id(themes::ThemeIds::Designer),
    }
}

fn explorer<'b>(nav: Nav<'b>) -> Sidebar<'b, Open> {
    let mut sidebar = Sidebar::new()
        .selection(nav.state.open)
        .search(nav.state.query)
        .on_select(move |cx, &to| {
            if let Open::Page(page) = to && !cx[nav.state.visited].contains(&page) {
                cx[nav.state.visited].push(page);
            }
        })
        .empty(rx::label(ShellMsg::NoMatch))
        .group(SidebarGroup::new(ShellMsg::Examples)
            .items(Page::ALL.map(Open::Page)).render_item(|to| link(nav, to)))
        .group(SidebarGroup::new(themes::ThemeMsg::ThemeLabel)
            .child(link(nav, Open::Designer).value(Open::Designer)));
    let story_item = |story: Story| {
        let to = Open::Story(story);
        link(nav, to).value(to)
    };
    for group in Group::ALL {
        let mut section = SidebarGroup::new(group.title());
        for story in Story::ALL.iter().copied().filter(|s| s.group() == group) {
            match story {
                // One named group for the two presets, with both targets available.
                Story::TextField => {
                    sidebar = sidebar.group(section).group(SidebarGroup::new(stories::StoryMsg::TextInputStory)
                        .children([Story::TextField, Story::SearchField].map(story_item)));
                    section = SidebarGroup::untitled();
                }
                Story::SearchField => (),
                _ => section = section.child(story_item(story)),
            }
        }
        sidebar = sidebar.group(section);
    }
    sidebar
}

/// The settings, each a label and its switch.
#[view('b)]
fn settings_list<'b>(prefs: Bind<Preferences>, themes: Themes<'b>, selected: rx::Derived<'b, Language>) {
    use rx::components::Switch;
    rx::div().gap_1()
        .child(rx::components::Select::new(prefs.language)
            .fallback_with(selected.read())
            .id(Ids::Language).items(Language::ALL).accessibility_label(ShellMsg::Language).w_full())
        .child(themes.picker(Scope::Ui))
        .child(themes.picker(Scope::Components))
        .child(Separator::horizontal().my_1())
        .child(Field::labelled(ShellMsg::DarkTheme).control(Switch::new(themes.dark_mode()).id(Ids::Theme).self_end().h_8()).beside())
        .child(Field::labelled(ShellMsg::CompactRows).control(Switch::new(prefs.compact).id(Ids::Density).self_end().h_8()).beside())
        .child(Field::labelled(ShellMsg::FlashUpdates).control(rx::components::Select::new(themes.flash.optional())
            .id(Ids::Flash).items(FlashScope::ALL).accessibility_label(ShellMsg::FlashUpdates).w_full()))
}

/// Keep the explorer usable on phones by folding the settings.
#[view('b)]
fn settings_card<'b>(nav: Nav<'b>, settings: Settings<'b>) {
    Card::new().child(dynamic(move |cx| cx[nav.narrow], move |_, narrow| {
        if narrow {
            Collapsible::new(settings.preferences.settings_open).trigger_label(ShellMsg::Settings)
                .trigger_id(Ids::SettingsHeading)
                .content(move |_| settings_list(settings.preferences, settings.themes, settings.selected)).into()
        } else {
            settings_list(settings.preferences, settings.themes, settings.selected)
        }
    }))
}

/// The phone bar and explorer control the same model field.
#[view]
fn menu(state: Bind<Navigation>, id: Ids) {
    rx::components::SidebarTrigger::new(state.rail).id(id).label(ShellMsg::ToggleNavigation)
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
