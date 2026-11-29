//! The shell: a sidebar of pages, the theme switch, the density setting,
//! and the page that is showing.

use crate::pages::{self, Density, Task};
use alloc::format;
use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::prelude::*;

/// The gallery's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    Tasks,
    Data,
    Overlays,
    Lists,
    Controls,
}

impl Page {
    const ALL: [Page; 6] = [Page::Dashboard, Page::Tasks, Page::Controls, Page::Data, Page::Overlays, Page::Lists];

    fn title(self) -> &'static str {
        match self {
            Page::Dashboard => "Dashboard",
            Page::Tasks => "Tasks",
            Page::Data => "Async data",
            Page::Overlays => "Overlays",
            Page::Lists => "Virtual list",
            Page::Controls => "Controls",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Page::Dashboard => "nav-dashboard",
            Page::Tasks => "nav-tasks",
            Page::Data => "nav-data",
            Page::Overlays => "nav-overlays",
            Page::Lists => "nav-lists",
            Page::Controls => "nav-controls",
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
    // Rows anywhere below read the density from context.
    let density = cx.signal(Density::Comfortable);
    cx.provide_ref(density);
    // Notifications pushed from any page show in one corner.
    let notifications = cx.notifications();
    cx.provide_scoped::<Toasts>(notifications);
    // The tasks outlive the Tasks page: they stay while you browse, and the
    // sidebar counts them.
    let tasks = cx.store(pages::tasks::starter());

    let content = Page::ALL.into_iter().fold(switch(), |pages, this| {
        pages.case(move || page.get() == this, move |cx| match this {
            Page::Dashboard => pages::dashboard::page(cx),
            Page::Tasks => pages::tasks::page(cx, tasks),
            Page::Data => pages::data::page(cx),
            Page::Overlays => pages::overlays::page(cx),
            Page::Lists => pages::lists::page(cx),
            Page::Controls => pages::controls::page(cx),
        })
    });

    h_flex()
        .size_full()
        .items_stretch()
        .bg(colors().muted)
        .child(sidebar(page, dark, density, tasks))
        .child(v_flex().id("content").flex_1().min_w_0().overflow_y_scroll().child(div().p_8().max_w(px(1100.0)).child(content)))
        .child(Toaster::new(notifications))
        .into_view()
}

fn sidebar<'a>(page: &'a Signal<Page>, dark: &'a Signal<bool>, density: &'a Signal<Density>, tasks: &'a Store<'_, Vec<Task>>) -> Div<'a> {
    let open = move || tasks.with(|tasks| tasks.iter().filter(|task| !task.done).count());
    let nav = Page::ALL.into_iter().map(move |this| {
        let selected = move || page.get() == this;
        button()
            .id(this.id())
            .h_flex()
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
            .child(div().flex_1().child(this.title()))
            .when(this == Page::Tasks, |item| item.child(div().px_1p5().rounded_full().bg(colors().muted).text_xs().font_semibold().text_color(colors().muted_foreground).child(text(move || format!("{}", open())))))
    });
    v_flex()
        .w(px(232.0))
        .flex_shrink_0()
        .p_4()
        .gap_1()
        .border_r_1()
        .border_color(colors().border)
        .bg(colors().background)
        .child(
            h_flex()
                .gap_2()
                .px_2()
                .pb_4()
                .child(div().size_8().rounded_lg().bg(linear_gradient(135.0, rgb(0x6366f1), rgb(0xec4899))).flex().items_center().justify_center().child(Icon::new(IconName::Palette).size(px(16.0)).text_color(rgb(0xffffff))))
                .child(v_flex().child(div().text_sm().font_bold().child("craft_ui")).child(div().text_xs().text_color(colors().muted_foreground).child("Pattern gallery"))),
        )
        .children(nav)
        .child(div().flex_1())
        .child(Separator::horizontal())
        .child(
            v_flex()
                .gap_2()
                .pt_3()
                .child(setting("Dark theme", Toggle::new("theme").icon(IconName::Moon).checked(dark).on_click(move |on| dark.set(on))))
                .child(setting("Compact rows", Toggle::new("density").icon(IconName::Menu).checked(move || density.get() == Density::Compact).on_click(move |on| density.set(if on { Density::Compact } else { Density::Comfortable })))),
        )
}

fn setting<'a>(label: &'a str, control: impl IntoView<'a>) -> Div<'a> {
    h_flex().justify_between().px_2().child(div().text_sm().text_color(colors().muted_foreground).child(label)).child(control)
}
