//! The screens, and the current route.

pub mod board;
pub mod dashboard;
pub mod detail;
pub mod issues;
pub mod new_issue;
pub mod projects;
pub mod settings;

use crate::model::{Data, Route, Store};
use craft_ui::rx::components::Toasts;
use craft_ui::prelude::*;

impl<'b> Store<'b> {
    /// Selecting a different route replaces the current screen. Each issue
    /// id owns its own editing state.
    #[component('b)]
    pub(crate) fn content(self, toasts: &'b Toasts<'b>, data: Data) {
        column().p_6().gap_4().scroll_y().child(dynamic(
            move |cx| cx[self.route],
            move |cx, route| self.scoped(cx, |cx, this| match route {
                Route::Dashboard => this.dashboard(cx),
                Route::Issues => this.issues_page(cx, toasts),
                Route::Issue(id) => this.detail(cx, toasts, data.clone(), id),
                Route::Board => this.board(cx),
                Route::Projects => this.projects_page(cx, toasts),
                Route::Settings => settings::screen(),
            }),
        ))
    }
}
