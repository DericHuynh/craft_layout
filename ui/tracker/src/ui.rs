//! The shell: the sidebar and the top bar.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use crate::model::{Route, Status, Store, back, go};
use crate::{Ids, Screen};
use craft_ui::rx::components::{Avatar, Badge, Button};
use craft_ui::prelude::*;
use craft_ui::rx::style;

/// A sidebar entry's look.
fn nav_style() -> StyleRefinement {
    style().w_full().px_3().py_2().rounded_md().items_center().gap_2()
}

pub fn sidebar<'b>(cx: &mut Ui<'b>, store: &'b Store<'b>) -> Element<'b> {
    let open = cx.derive(move |cx| cx.iter(store.issues).filter(|(_, i)| i.status != Status::Done).count());
    let entry = move |text: &'static str, screen: Screen, to: Route, count: Option<&'b Derived<'static, usize>>| {
        let mut item = row()
            .id(Ids::Nav(screen))
            .refine_style(nav_style())
            .hover(|s| s.bg(ColorToken::Accent))
            .style_with(move |cx, s| if Screen::of(cx[store.route]) == screen { s.bg(ColorToken::Secondary).font_semibold() } else { s })
            .on_click(move |cx| go(cx, store, to))
            .item(label(craft_ui::rx::Text::data(text)), |it| it.flex_1());
        if let Some(count) = count {
            item = item.child(Badge::new().count(move |cx| cx[count]));
        }
        item
    };
    column()
        .w(px(220.0))
        .h_full()
        .p_3()
        .gap_1()
        .border_r_1()
        .border_color(ColorToken::Border)
        .child(row().items_center().gap_2().px_3().py_3().child(label(craft_ui::rx::Text::fixed("Tracker")).text_lg().font_bold()))
        .child(entry("Dashboard", Screen::Dashboard, Route::Dashboard, None))
        .child(entry("Issues", Screen::Issues, Route::Issues, Some(open)))
        .child(entry("Board", Screen::Board, Route::Board, None))
        .child(entry("Projects", Screen::Projects, Route::Projects, None))
        .child(entry("Settings", Screen::Settings, Route::Settings, None))
        .item(div(), |it| it.flex_1())
        .child(row().items_center().gap_2().px_3().child(Avatar::new().name(craft_ui::rx::Text::fixed("Ada Lovelace"))).child(label(craft_ui::rx::Text::fixed("Ada Lovelace")).text_sm()))
}

pub fn topbar<'b>(store: &'b Store<'b>, creating: &'b Input<'static, bool>) -> Element<'b> {
    row()
        .h(px(56.0))
        .px_4()
        .gap_3()
        .items_center()
        .border_b_1()
        .border_color(ColorToken::Border)
        .child(Button::new(craft_ui::rx::Text::fixed("←")).ghost().compact().id(Ids::Back).disabled(move |cx| cx[store.history].is_empty()).on_click(move |cx| back(cx, store)))
        .item(text(move |cx| match cx[store.route] {
            Route::Dashboard => "Dashboard".to_string(),
            Route::Issues => "Issues".to_string(),
            Route::Issue(id) => format!("Issue #{id}"),
            Route::Board => "Board".to_string(),
            Route::Projects => "Projects".to_string(),
            Route::Settings => "Settings".to_string(),
        }).id(Ids::Title).text_lg().font_semibold(), |it| it.flex_1())
        .child(Button::new(craft_ui::rx::Text::fixed("New issue")).primary().id(Ids::NewIssue).on_click(move |cx| cx[creating] = true))
}
