//! The shell: a sidebar of pages, the theme switch, the density setting,
//! the update flashes switch, and the page that is showing.

use crate::pages::{self, Density, Task};
use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::rx;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Theme,
    Density,
    Flash,
    Content,
}

impl Names<kind::Id> for Ids {}

/// What the shell says beside the pages' titles: the product and settings.
#[messages]
pub enum ShellMsg {
    #[text("craft_ui")] Product,
    #[text("Pattern gallery")] PatternGallery,
    #[text("Dark theme")] DarkTheme,
    #[text("Compact rows")] CompactRows,
    #[text("Flash updates")] FlashUpdates,
    #[text("{0}")] Count(usize),
}

/// What every page's view may take from the shell.
struct Shared<'b, 'p> {
    tasks: rx::Input<'b, Vec<Task>>,
    toasts: &'p rx::components::Toasts<'p>,
}

/// The pages, in the sidebar's order, each once: its id, its title, its
/// icon, its view, and the messages it says. Adding a page is a module in
/// `pages/` and a line here.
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
            /// Everything the gallery says: the kit's words and each page's.
            pub enum GalleryMessage {
                Kit(KitMessage),
                Shell(ShellMsg),
                Title(PageTitle),
                $($($msgs($mty),)*)*
            }
        }

        impl Page {
            pub const ALL: [Page; [$(Page::$page),*].len()] = [$(Page::$page),*];
            fn title(self) -> PageTitle { match self { $(Page::$page => PageTitle::$page),* } }
            fn icon(self) -> IconName { match self { $(Page::$page => IconName::$icon),* } }
            fn view<'c, 'p: 'c>(self, cx: &mut rx::Ui<'c>, shared: &Shared<'c, 'p>) -> rx::View<'c> {
                match self { $(Page::$page => (|$cx: &mut rx::Ui<'c>, $shared: &Shared<'c, 'p>| $view)(cx, shared)),* }
            }
        }
    };
}

pages! {
    Dashboard => "Dashboard", LayoutDashboard, |cx, _s| pages::dashboard::page(cx), [Dashboard(crate::pages::dashboard::DashboardMsg)];
    Tasks => "Tasks", CircleCheck, |cx, s| pages::tasks::page(cx, s.tasks), [Tasks(crate::pages::tasks::TasksMsg)];
    Notebook => "Notebook", BookOpen, |cx, _s| pages::notebook::page(cx), [Notebook(crate::pages::notebook::NotebookMsg)];
    Design => "Design", Palette, |cx, _s| pages::design::page(cx), [Design(crate::pages::design::DesignMsg), DesignShape(crate::pages::design::DesignShape)];
    Controls => "Controls", Settings, |cx, s| pages::controls::page(cx, s.toasts), [Controls(crate::pages::controls::ControlsMsg)];
    Data => "Async data", Globe, |cx, _s| pages::data::page(cx), [Data(crate::pages::data::DataMsg)];
    Reactive => "Reactivity", Clock, |cx, _s| pages::reactive::page(cx), [Reactive(crate::pages::reactive::ReactiveMsg)];
    Overlays => "Overlays", PanelRight, |cx, _s| pages::overlays::page(cx), [Overlays(crate::pages::overlays::OverlaysMsg), OverlaysChoice(crate::pages::overlays::OverlaysChoice)];
    Lists => "Virtual list", ChartBar, |cx, _s| pages::lists::page(cx), [Lists(crate::pages::lists::ListsMsg), Team(crate::pages::lists::Team)];
}

/// The gallery app (`craft_ui::rx`), for a host that runs one
/// (`Harness::rx`, `WebApp::rx`, `export_app!`).
pub fn app<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    shell(cx)
}

/// The width (logical pixels) below which the shell's sidebar is a top bar.
pub const NARROW: f32 = 700.0;

fn shell<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    let page = cx.input(Page::Dashboard);
    let visited = cx.input(alloc::vec![Page::Dashboard]);
    let dark = cx.input(false);
    // The theme follows the switch; the first run is the light default.
    let first = cx.alloc(core::cell::Cell::new(true));
    cx.effect(move |cx| cx[dark], move |_, dark| {
        if !first.replace(false) {
            env::set(env::Theme, if dark { Theme::dark() } else { Theme::light() }.into());
        }
    });
    // Rows anywhere style themselves by the density preference.
    let compact = cx.input(false);
    cx.effect(move |cx| cx[compact], |_, on| {
        env::set(env::Pref(Density::Compact), on);
        env::set(env::Pref(Density::Comfortable), !on);
    });
    // Update flashes: each element that repaints gets an outline that
    // fades, colored by how often it repainted lately, and each that layout
    // moved a dashed one, as devtools highlight the components that
    // rendered. The page draws them (`craft_updates` in craft-canvas.js);
    // the app's root records them for everything under it, pages, popovers
    // and pages mounted later alike (`flash_updates_with` below). Starts as
    // the page set it (`?flash`), which the toggle then takes over from.
    let flash = cx.input(craft_ui::debug::flash_updates());
    cx.effect(move |cx| cx[flash], |_, _| craft_ui::debug::set_flash_updates(false));
    // Notifications pushed from any page show in one corner.
    let toasts = rx::components::Toasts::new(cx);
    // The tasks outlive the Tasks page: they stay while you browse, and the
    // sidebar counts them.
    let tasks = cx.input(pages::tasks::starter());
    // Below 700 px (a phone held upright) the sidebar becomes a bar across
    // the top: the product and settings on one line, the pages in a strip
    // that scrolls sideways. The same elements restyle, so pages keep their
    // state when the window crosses the width.
    let size = cx.bounds_cell();
    let narrow = cx.derive(move |cx| { let w = cx[size].width; w > 0.0 && w < NARROW });
    // Pages stay mounted once visited: a page keeps its state (what was
    // typed, where it scrolled) when you come back to it.
    let mut content = rx::div();
    for this in Page::ALL {
        let mounted = rx::show(move |cx| cx[visited].contains(&this)).then(move |Row { cx, .. }| this.view(cx, &Shared { tasks: tasks.within(), toasts }));
        content = content.child(rx::div().style_with(move |cx, s| if cx[page] == this { s } else { s.hidden() }).child(mounted));
    }
    rx::row().items_center()
        .size_full()
        .items_stretch()
        .bg(colors().muted)
        .bounds(size)
        .flash_updates_with(move |cx| cx[flash])
        .style_with(move |cx, s| if cx[narrow] { s.flex_col() } else { s })
        .child(sidebar(page, visited, dark, compact, flash, tasks, narrow))
        .item(rx::div().id(Ids::Content).min_w_0().min_h_0().scroll_y().child(rx::div().p_8().max_w(px(1100.0)).style_with(move |cx, s| if cx[narrow] { s.p_4() } else { s }).child(content)), |it| it.flex_1())
        .child(rx::components::toaster(toasts))
        .into()
}

/// The links to the pages.
fn nav<'c>(page: rx::Input<'c, Page>, visited: rx::Input<'c, Vec<Page>>, tasks: rx::Input<'c, Vec<Task>>, narrow: rx::Derived<'c, bool>) -> rx::Element<'c> {
    let mut list = rx::div().gap_1().scroll_x().style_with(move |cx, s| if cx[narrow] { s.flex_row().w_full() } else { s });
    for this in Page::ALL {
        let selected = move |cx: &rx::Ctx<'c>| cx[page] == this;
        let mut link = rx::button()
            .id(this)
            .role(craft_ui::a11y::Role::Button)
            .focusable()
            // Named by its page; the count beside the title is not part of it.
            .aria_label(this.title())
            .flex_row().items_center()
            .gap_3()
            .px_3()
            .h_9()
            .rounded_md()
            .text_sm()
            .font_medium()
            .cursor_pointer()
            .when(State::Hover, |s| s.bg(colors().accent))
            .style_with(move |cx, s| if selected(cx) { s.bg(colors().accent).text_color(colors().foreground) } else { s.text_color(colors().muted_foreground) })
            .on(Click, move |cx, _| {
                cx[page] = this;
                if !cx[visited].contains(&this) { cx[visited].push(this); }
            })
            .child(rx::icon(this.icon()).size(Axes::BOTH, px(16.0)))
            // In the strip, a label keeps to one line.
            .item(rx::div().style_with(move |cx, s| if cx[narrow] { s.text_no_wrap() } else { s }).child(rx::label(this.title())), |it| it.flex_1());
        if this == Page::Tasks {
            link = link.child(rx::div().px_1p5().rounded_full().bg(colors().muted).text_xs().font_semibold().text_color(colors().muted_foreground)
                .child(rx::text(move |cx| ShellMsg::Count(cx[tasks].iter().filter(|task| !task.done).count()))));
        }
        list = list.child(link);
    }
    list
}

fn sidebar<'b>(page: rx::Input<'b, Page>, visited: rx::Input<'b, Vec<Page>>, dark: rx::Input<'b, bool>, compact: rx::Input<'b, bool>, flash: rx::Input<'b, bool>, tasks: rx::Input<'b, Vec<Task>>, narrow: rx::Derived<'b, bool>) -> rx::Element<'b> {
    use rx::components::{Separator, Toggle};
    let wide_only = move |cx: &rx::Ctx<'b>, s: StyleRefinement| if cx[narrow] { s.hidden() } else { s };
    rx::div()
        .w(px(232.0))
        .p_4()
        .gap_1()
        .border_r_1()
        .border_color(Sides::ALL, colors().border)
        .bg(colors().background)
        .style_with(move |cx, s| if cx[narrow] { s.w_full().flex_row().flex_wrap().items_center().justify_between().px_3().py_2().gap_2().border_r_0().border_b_1() } else { s })
        .child(
            rx::row().items_center()
                .gap_2()
                .px_2()
                .pb_4()
                .style_with(move |cx, s| if cx[narrow] { s.pb_0() } else { s })
                .child(rx::row().size_8().rounded_lg().bg(linear_gradient(135.0, rgb(0x6366f1), rgb(0xec4899))).items_center().justify_center().child(rx::icon(IconName::Palette).size(Axes::BOTH, px(16.0)).text_color(rgb(0xffffff))))
                .child(rx::div().child(rx::div().text_sm().font_bold().child(rx::label(ShellMsg::Product))).child(rx::div().text_xs().text_color(colors().muted_foreground).child(rx::label(ShellMsg::PatternGallery)))),
        )
        // The pages: a list down the sidebar, or, in the top bar, a strip
        // on a line of its own after the settings, scrolling sideways.
        .child(rx::show(move |cx| !cx[narrow]).then(move |_| nav(page.within(), visited.within(), tasks.within(), narrow.within()).into()))
        .item(rx::div().style_with(wide_only), |it| it.flex_1())
        .child(rx::div().style_with(wide_only).child(Separator::horizontal()))
        .child(
            rx::div()
                .gap_2()
                .pt_3()
                .style_with(move |cx, s| if cx[narrow] { s.flex_row().pt_0() } else { s })
                .child(setting(ShellMsg::DarkTheme, Toggle::new(dark).id(Ids::Theme).icon(IconName::Moon), narrow))
                .child(setting(ShellMsg::CompactRows, Toggle::new(compact).id(Ids::Density).icon(IconName::Menu), narrow))
                .child(setting(ShellMsg::FlashUpdates, Toggle::new(flash).id(Ids::Flash).icon(IconName::Eye), narrow)),
        )
        .child(rx::show(move |cx| cx[narrow]).then(move |_| nav(page.within(), visited.within(), tasks.within(), narrow.within()).into()))
}

/// A setting: its label beside its control, or, in the top bar, the
/// control alone (its icon says what it is, and it keeps its name).
fn setting<'b>(label: ShellMsg, control: impl rx::IntoView<'b>, narrow: rx::Derived<'b, bool>) -> rx::Element<'b> {
    rx::row().items_center().justify_between().px_2()
        .style_with(move |cx, s| if cx[narrow] { s.px_0() } else { s })
        .child(rx::div().text_sm().text_color(colors().muted_foreground).style_with(move |cx, s| if cx[narrow] { s.hidden() } else { s }).child(rx::label(label)))
        .child(control)
}
