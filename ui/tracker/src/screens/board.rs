//! The board: a column per status, cards moved left and right.

use crate::model::{Route, Status, Store, go};
use crate::Ids;
use craft_ui::rx::components::Button;
use craft_ui::prelude::*;

impl<'b> Store<'b> {
    #[component]
    pub(super) fn board(self, cx: &mut Ui<'b>) {
        let mut board = row().gap_4().items_start();
        for (n, status) in Status::ALL.into_iter().enumerate() {
            // A selection per column: its cards, most urgent first.
            let cards = cx.select(self.issues, move |_, i| (i.status == status).then_some(i.priority));
            let count = cx.derive(move |cx| cx.iter(self.issues).filter(|(_, i)| i.status == status).count());
            board = board.child(column()
                    .id(Ids::Column(n as u8))
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .bg(ColorToken::Muted)
                    .child(row().child(label(Text::data(status.to_string())).font_semibold()).child(spacer()).child(text(move |cx| craft_ui::rx::Text::data(cx[count].to_string())).text_sm()))
                    .child(for_each_in(cards).row_element(move |EntryRow { cx: _, item, .. }| {
                        let id = *item.key();
                        column()
                            .id(Ids::Card(id))
                            .gap_2()
                            .p_3()
                            .rounded_md()
                            .bg(ColorToken::Card)
                            .border_1()
                            .border_color(Sides::ALL, ColorToken::Border)
                            .when(State::Hover, |s| s.border_color(Sides::ALL, ColorToken::Ring))
                            .child(text(move |cx| craft_ui::rx::Text::data(cx[item].title.clone())).text_sm().on(Click, move |cx, _| go(cx, self, Route::Issue(id))))
                            .child(row().gap_1()
                                .child(text(move |cx| craft_ui::rx::Text::data(format!("#{id} · {}", cx[item].priority))).text_xs().text_color(ColorToken::MutedForeground))
                                .child(spacer())
                                .child(Button::new(Text::untranslated("←")).ghost().compact().id(Ids::Left(id)).disabled(move |cx| cx[item].status.previous().is_none()).on_click(move |cx| if let Some(s) = cx[item].status.previous() { cx[item].status = s }))
                                .child(Button::new(Text::untranslated("→")).ghost().compact().id(Ids::Right(id)).disabled(move |cx| cx[item].status.next().is_none()).on_click(move |cx| if let Some(s) = cx[item].status.next() { cx[item].status = s })))
                    })).flex_1(),);
        }
        board
    }
}
