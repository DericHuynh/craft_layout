//! The screens, and the switch between them.

pub mod board;
pub mod dashboard;
pub mod detail;
pub mod issues;
pub mod new_issue;
pub mod projects;
pub mod settings;

use crate::model::{Data, Route, Store};
use craft_ui::rx::components::Toasts;
use craft_ui::rx::prelude::*;

/// The current screen: one at a time, each built when it shows; the issue
/// screen again for each issue.
pub fn content<'b>(store: &'b Store<'b>, toasts: &'b Toasts<'b>, data: Data) -> Element<'b> {
    column().p_6().gap_4().scroll_y().child(
        switch(move |cx| cx[store.route])
            .unmount_hidden()
            .content_or_default(Route::Dashboard, move |cx| dashboard::screen(cx, store))
            .content_case(Route::Issues, move |cx| issues::screen(cx, store, toasts))
            .content_match(|route: &Route| match route { Route::Issue(id) => Some(*id), _ => None }, move |cx, id| detail::screen(cx, store, toasts, data.clone(), id))
            .content_case(Route::Board, move |cx| board::screen(cx, store))
            .content_case(Route::Projects, move |cx| projects::screen(cx, store, toasts))
            .content_case(Route::Settings, move |cx| settings::screen(cx, store)),
    )
}
