//! The shell: a sidebar of pages, the theme switch, the density setting,
//! and the page that is showing.

use crate::pages::{self, Density, Task};
use crate::ui::t;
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
    Content,
}

impl craft_ui::name::IdKey for Ids {}

impl craft_ui::name::IdKey for Page {}

craft_ui::messages! {
/// What the shell says: page titles and settings.
pub enum ShellMsg in shell_msg_views {
    Dashboard => "Dashboard",
    Tasks => "Tasks",
    AsyncData => "Async data",
    Overlays => "Overlays",
    VirtualList => "Virtual list",
    Reactivity => "Reactivity",
    Notebook => "Notebook",
    Design => "Design",
    Controls => "Controls",
    Product => "craft_ui",
    PatternGallery => "Pattern gallery",
    DarkTheme => "Dark theme",
    CompactRows => "Compact rows",
    Count(usize) => "{0}",
}
}

craft_ui::message_root! {
    /// Everything the gallery says: the kit's words and each page's.
    pub enum GalleryMessage {
        Kit(KitMessage),
        Shell(ShellMsg),
        Dashboard(crate::pages::dashboard::DashboardMsg),
        Tasks(crate::pages::tasks::TasksMsg),
        Data(crate::pages::data::DataMsg),
        Overlays(crate::pages::overlays::OverlaysMsg),
        OverlaysChoice(crate::pages::overlays::OverlaysChoice),
        Lists(crate::pages::lists::ListsMsg),
        Team(crate::pages::lists::Team),
        Controls(crate::pages::controls::ControlsMsg),
        Reactive(crate::pages::reactive::ReactiveMsg),
        Notebook(crate::pages::notebook::NotebookMsg),
        Design(crate::pages::design::DesignMsg),
        DesignShape(crate::pages::design::DesignShape),
    }
}


/// The gallery's pages, which are also the ids of their navigation links
/// (`Page::Controls`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Dashboard,
    Tasks,
    Data,
    Overlays,
    Lists,
    Controls,
    Reactive,
    Notebook,
    Design,
}


impl Page {
    pub const ALL: [Page; 9] = [Page::Dashboard, Page::Tasks, Page::Notebook, Page::Design, Page::Controls, Page::Data, Page::Reactive, Page::Overlays, Page::Lists];

    fn title(self) -> ShellMsg {
        match self {
            Page::Dashboard => ShellMsg::Dashboard,
            Page::Tasks => ShellMsg::Tasks,
            Page::Data => ShellMsg::AsyncData,
            Page::Overlays => ShellMsg::Overlays,
            Page::Lists => ShellMsg::VirtualList,
            Page::Controls => ShellMsg::Controls,
            Page::Reactive => ShellMsg::Reactivity,
            Page::Notebook => ShellMsg::Notebook,
            Page::Design => ShellMsg::Design,
        }
    }

    fn icon(self) -> IconName {
        match self {
            Page::Dashboard => IconName::LayoutDashboard,
            Page::Tasks => IconName::CircleCheck,
            Page::Data => IconName::Globe,
            Page::Overlays => IconName::PanelRight,
            Page::Lists => IconName::ChartBar,
            Page::Controls => IconName::Settings,
            Page::Reactive => IconName::Clock,
            Page::Notebook => IconName::BookOpen,
            Page::Design => IconName::Palette,
        }
    }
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
            set_theme(if dark { Theme::dark() } else { Theme::light() });
        }
    });
    // Rows anywhere style themselves by the density preference.
    choose_pref(Density::Comfortable);
    let compact = cx.input(false);
    cx.effect(move |cx| cx[compact], |_, on| choose_pref(if on { Density::Compact } else { Density::Comfortable }));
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
        let mounted = rx::show(move |cx| cx[visited].contains(&this), move |cx| match this {
            Page::Dashboard => pages::dashboard::page(cx),
            Page::Tasks => pages::tasks::page(cx, tasks),
            Page::Data => pages::data::page(cx),
            Page::Overlays => pages::overlays::page(cx),
            Page::Lists => pages::lists::page(cx),
            Page::Controls => pages::controls::page(cx, toasts),
            Page::Reactive => pages::reactive::page(cx),
            Page::Notebook => pages::notebook::page(cx),
            Page::Design => pages::design::page(cx),
        });
        content = content.child(rx::div().style_with(move |cx, s| if cx[page] == this { s } else { s.hidden() }).child(mounted));
    }
    rx::row().items_center()
        .size_full()
        .items_stretch()
        .bg(colors().muted)
        .bounds(size)
        .style_with(move |cx, s| if cx[narrow] { s.flex_col() } else { s })
        .child(sidebar(page, visited, dark, compact, tasks, narrow))
        .item(rx::div().id(Ids::Content).min_w_0().min_h_0().scroll_y().child(rx::div().p_8().max_w(px(1100.0)).style_with(move |cx, s| if cx[narrow] { s.p_4() } else { s }).child(content)), |it| it.flex_1())
        .child(rx::components::toaster(toasts))
        .into()
}

/// The links to the pages.
fn nav<'c>(page: &'c rx::Input<'static, Page>, visited: &'c rx::Input<'static, Vec<Page>>, tasks: &'c rx::Input<'static, Vec<Task>>, narrow: &'c rx::Derived<'static, bool>) -> rx::Element<'c> {
    let mut list = rx::div().gap_1().scroll_x().style_with(move |cx, s| if cx[narrow] { s.flex_row().w_full() } else { s });
    for this in Page::ALL {
        let selected = move |cx: &rx::Ctx| cx[page] == this;
        let mut link = rx::button()
            .id(this)
            .role(craft_ui::a11y::Role::Button)
            .focusable()
            // Named by its page; the count beside the title is not part of it.
            .aria_label(&t(this.title()))
            .flex_row().items_center()
            .gap_3()
            .px_3()
            .h_9()
            .rounded_md()
            .text_sm()
            .font_medium()
            .cursor_pointer()
            .hover(|s| s.bg(colors().accent))
            .style_with(move |cx, s| if selected(cx) { s.bg(colors().accent).text_color(colors().foreground) } else { s.text_color(colors().muted_foreground) })
            .on_click(move |cx| {
                cx[page] = this;
                if !cx[visited].contains(&this) { cx[visited].push(this); }
            })
            .child(rx::icon(this.icon()).size(px(16.0)))
            // In the strip, a label keeps to one line.
            .item(rx::div().style_with(move |cx, s| if cx[narrow] { s.text_no_wrap() } else { s }).child(rx::msg(this.title())), |it| it.flex_1());
        if this == Page::Tasks {
            link = link.child(rx::div().px_1p5().rounded_full().bg(colors().muted).text_xs().font_semibold().text_color(colors().muted_foreground)
                .child(rx::text(move |cx| t(ShellMsg::Count(cx[tasks].iter().filter(|task| !task.done).count())))));
        }
        list = list.child(link);
    }
    list
}

fn sidebar<'b>(page: &'b rx::Input<'static, Page>, visited: &'b rx::Input<'static, Vec<Page>>, dark: &'b rx::Input<'static, bool>, compact: &'b rx::Input<'static, bool>, tasks: &'b rx::Input<'static, Vec<Task>>, narrow: &'b rx::Derived<'static, bool>) -> rx::Element<'b> {
    use rx::components::{Separator, Toggle};
    let wide_only = move |cx: &rx::Ctx, s: StyleRefinement| if cx[narrow] { s.hidden() } else { s };
    rx::div()
        .w(px(232.0))
        .p_4()
        .gap_1()
        .border_r_1()
        .border_color(colors().border)
        .bg(colors().background)
        .style_with(move |cx, s| if cx[narrow] { s.w_full().flex_row().flex_wrap().items_center().justify_between().px_3().py_2().gap_2().border_r_0().border_b_1() } else { s })
        .child(
            rx::row().items_center()
                .gap_2()
                .px_2()
                .pb_4()
                .style_with(move |cx, s| if cx[narrow] { s.pb_0() } else { s })
                .child(rx::row().size_8().rounded_lg().bg(linear_gradient(135.0, rgb(0x6366f1), rgb(0xec4899))).items_center().justify_center().child(rx::icon(IconName::Palette).size(px(16.0)).text_color(rgb(0xffffff))))
                .child(rx::div().child(rx::div().text_sm().font_bold().child(rx::msg(ShellMsg::Product))).child(rx::div().text_xs().text_color(colors().muted_foreground).child(rx::msg(ShellMsg::PatternGallery)))),
        )
        // The pages: a list down the sidebar, or, in the top bar, a strip
        // on a line of its own after the settings, scrolling sideways.
        .child(rx::show(move |cx| !cx[narrow], move |_| nav(page, visited, tasks, narrow).into()))
        .item(rx::div().style_with(wide_only), |it| it.flex_1())
        .child(rx::div().style_with(wide_only).child(Separator::horizontal()))
        .child(
            rx::div()
                .gap_2()
                .pt_3()
                .style_with(move |cx, s| if cx[narrow] { s.flex_row().pt_0() } else { s })
                .child(setting(ShellMsg::DarkTheme, Toggle::new(dark).id(Ids::Theme).icon(IconName::Moon), narrow))
                .child(setting(ShellMsg::CompactRows, Toggle::new(compact).id(Ids::Density).icon(IconName::Menu), narrow)),
        )
        .child(rx::show(move |cx| cx[narrow], move |_| nav(page, visited, tasks, narrow).into()))
}

/// A setting: its label beside its control, or, in the top bar, the
/// control alone (its icon says what it is, and it keeps its name).
fn setting<'b>(label: ShellMsg, control: impl rx::IntoView<'b>, narrow: &'b rx::Derived<'static, bool>) -> rx::Element<'b> {
    rx::row().items_center().justify_between().px_2()
        .style_with(move |cx, s| if cx[narrow] { s.px_0() } else { s })
        .child(rx::div().text_sm().text_color(colors().muted_foreground).style_with(move |cx, s| if cx[narrow] { s.hidden() } else { s }).child(rx::msg(label)))
        .child(control)
}
