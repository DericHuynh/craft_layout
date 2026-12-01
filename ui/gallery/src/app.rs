//! The shell: a sidebar of pages, the theme switch, the density setting,
//! and the page that is showing.

use crate::pages::{self, Density, Task};
use crate::ui::t;
use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::prelude::*;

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
}

craft_ui::cases!(mod page_cases for Page { Dashboard, Tasks, Data, Overlays, Lists, Controls });

impl Page {
    pub const ALL: [Page; 6] = [Page::Dashboard, Page::Tasks, Page::Controls, Page::Data, Page::Overlays, Page::Lists];

    fn title(self) -> ShellMsg {
        match self {
            Page::Dashboard => ShellMsg::Dashboard,
            Page::Tasks => ShellMsg::Tasks,
            Page::Data => ShellMsg::AsyncData,
            Page::Overlays => ShellMsg::Overlays,
            Page::Lists => ShellMsg::VirtualList,
            Page::Controls => ShellMsg::Controls,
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
        }
    }
}

/// The gallery app.
pub fn gallery<'a>(cx: Cx<'a>) -> View<'a> {
    let page = cx.signal(Page::Dashboard);
    let dark = cx.signal(false);
    // The theme follows the switch; the first run is the light default.
    cx.effect(move || dark.get(), |&dark, previous| {
        if previous.is_some() {
            set_theme(if dark { Theme::dark() } else { Theme::light() });
        }
    });
    // Rows anywhere style themselves by the density preference.
    choose_pref(Density::Comfortable);
    // Notifications pushed from any page show in one corner.
    let notifications = cx.notifications();
    cx.provide_scoped::<Toasts>(notifications);
    // The tasks outlive the Tasks page: they stay while you browse, and the
    // sidebar counts them.
    let tasks = cx.store(pages::tasks::starter());

    // A case per page, so a new page does not compile until it has one.
    // Pages stay mounted once visited: a page keeps its state (what was
    // typed, where it scrolled) when you come back to it.
    let content = switch(move || page.get(), page_cases::Cases {
        Dashboard: content(|cx| pages::dashboard::page(cx)),
        Tasks: content(move |cx| pages::tasks::page(cx, tasks)),
        Data: content(|cx| pages::data::page(cx)),
        Overlays: content(|cx| pages::overlays::page(cx)),
        Lists: content(|cx| pages::lists::page(cx)),
        Controls: content(|cx| pages::controls::page(cx)),
    });

    row().items_center()
        .size_full()
        .items_stretch()
        .bg(colors().muted)
        .child(sidebar(page, dark, tasks))
        .item(column().id(Ids::Content).min_w_0().overflow_y_scroll().child(column().p_8().max_w(px(1100.0)).child(content)), |it| it.flex_1())
        .child(Toaster::new(notifications))
        .into_view()
}

fn sidebar<'a>(page: &'a Signal<Page>, dark: &'a Signal<bool>, tasks: &'a Store<'_, Vec<Task>>) -> Div<'a> {
    let open = move || tasks.with(|tasks| tasks.iter().filter(|task| !task.done).count());
    let nav = Page::ALL.into_iter().map(move |this| {
        let selected = move || page.get() == this;
        button()
            .id(this)
            // Named by its page; the count beside the title is not part of it.
            .aria_label(msg(this.title()))
            .flex_row().items_center()
            .gap_3()
            .px_3()
            .h_9()
            .rounded_md()
            .text_sm()
            .font_medium()
            .hover(|s| s.bg(colors().accent))
            .reactive(move |s| if selected() { s.bg(colors().accent).text_color(colors().foreground) } else { s.text_color(colors().muted_foreground) })
            .on_click(move |_| page.set(this))
            .child(Icon::new(this.icon()).size(px(16.0)))
            .item(column().child(text(msg(this.title()))), |it| it.flex_1())
            .when(this == Page::Tasks, |item| item.child(column().px_1p5().rounded_full().bg(colors().muted).text_xs().font_semibold().text_color(colors().muted_foreground).child(text(move || t(ShellMsg::Count(open()))))))
    });
    column()
        .w(px(232.0))
        .p_4()
        .gap_1()
        .border_r_1()
        .border_color(colors().border)
        .bg(colors().background)
        .child(
            row().items_center()
                .gap_2()
                .px_2()
                .pb_4()
                .child(row().size_8().rounded_lg().bg(linear_gradient(135.0, rgb(0x6366f1), rgb(0xec4899))).items_center().justify_center().child(Icon::new(IconName::Palette).size(px(16.0)).text_color(rgb(0xffffff))))
                .child(column().child(column().text_sm().font_bold().child(text(msg(ShellMsg::Product)))).child(column().text_xs().text_color(colors().muted_foreground).child(text(msg(ShellMsg::PatternGallery))))),
        )
        .children(nav)
        .item(column(), |it| it.flex_1())
        .child(Separator::horizontal())
        .child(
            column()
                .gap_2()
                .pt_3()
                .child(setting(ShellMsg::DarkTheme, Toggle::new().id(Ids::Theme).icon(IconName::Moon).checked(dark)))
                .child(setting(ShellMsg::CompactRows, Toggle::new().id(Ids::Density).icon(IconName::Menu).checked(controlled(move || pref(Density::Compact), move |on| choose_pref(if on { Density::Compact } else { Density::Comfortable }))))),
        )
}

fn setting<'a>(label: ShellMsg, control: impl IntoView<'a>) -> Div<'a> {
    row().items_center().justify_between().px_2().child(column().text_sm().text_color(colors().muted_foreground).child(text(msg(label)))).child(control)
}
