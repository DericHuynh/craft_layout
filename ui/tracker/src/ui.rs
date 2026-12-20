//! The shell: the sidebar and the top bar.

use crate::messages::Msg;
use crate::model::{Route, Status, Store, back, go};
use crate::{Ids, Screen};
use craft_ui::rx::components::{Avatar, Badge, Button};
use craft_ui::prelude::*;
use craft_ui::rx::style;

/// A sidebar entry's look.
fn nav_style() -> StyleRefinement {
    style().w_full().px_3().py_2().rounded_md().items_center().gap_2()
}

impl<'b> Store<'b> {
    #[view]
    pub(crate) fn sidebar(self, cx: &mut Ui<'b>) {
        let open = cx.derive(move |cx| cx.iter(self.issues).filter(|(_, i)| i.status != Status::Done).count());
        let user = move |cx: &Ctx<'b>| Text::data(cx.get(self.people, &self.me).map(|person| person.name.clone()).unwrap_or_default());
        let entry = move |text: Msg, screen: Screen, to: Route, count: Option<Derived<'b, usize>>| {
            let mut item = row()
                .id(Ids::Nav(screen))
                .style(nav_style())
                .when(State::Hover, |s| s.bg(ColorToken::Accent))
                .style_with(move |cx, s| if Screen::of(cx[self.route]) == screen { s.bg(ColorToken::Secondary).font_semibold() } else { s })
                .on(Click, move |cx, _| go(cx, self, to))
                .child(label(text).flex_1());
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
            .border_color(Sides::ALL, ColorToken::Border)
            .child(row().items_center().gap_2().px_3().py_3().child(label(Msg::Tracker).text_lg().font_bold()))
            .child(entry(Msg::Dashboard, Screen::Dashboard, Route::Dashboard, None))
            .child(entry(Msg::Issues, Screen::Issues, Route::Issues, Some(open)))
            .child(entry(Msg::Board, Screen::Board, Route::Board, None))
            .child(entry(Msg::Projects, Screen::Projects, Route::Projects, None))
            .child(entry(Msg::Settings, Screen::Settings, Route::Settings, None))
            .child(spacer())
            .child(row().items_center().gap_2().px_3().child(Avatar::new().name(user(cx))).child(text(user).text_sm()))
    }

    #[view('b)]
    pub(crate) fn topbar(self, creating: Input<'b, bool>) {
        row()
            .h(px(56.0))
            .px_4()
            .gap_3()
            .items_center()
            .border_b_1()
            .border_color(Sides::ALL, ColorToken::Border)
            .child(Button::new(Msg::Left).ghost().compact().id(Ids::Back).disabled(move |cx| cx[self.history].is_empty()).on_click(move |cx| back(cx, self)))
            .child(text(move |cx| match cx[self.route] {
                Route::Dashboard => Msg::Dashboard,
                Route::Issues => Msg::Issues,
                Route::Issue(id) => Msg::Issue(id),
                Route::Board => Msg::Board,
                Route::Projects => Msg::Projects,
                Route::Settings => Msg::Settings,
            }).id(Ids::Title).text_lg().font_semibold().flex_1())
            .child(Button::new(Msg::NewIssue).primary().id(Ids::NewIssue).on_click(move |cx| cx[creating] = true))
    }
}
