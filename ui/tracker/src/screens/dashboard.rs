//! The dashboard: counts, progress per project, my open issues, and what
//! changed recently.

use crate::model::{Priority, Route, Status, Store, go};
use crate::Ids;
use craft_ui::rx::components::{Button, Progress, Tag};
use craft_ui::prelude::*;
use craft_ui::rx::style;

fn card() -> StyleRefinement {
    style().p_4().gap_1().rounded_lg().border_1().border_color(Sides::ALL, ColorToken::Border).bg(ColorToken::Card)
}

impl<'b> Store<'b> {
    #[component]
    pub(super) fn dashboard(self, cx: &mut Ui<'b>) {
        // Counts over all issues: each a derived value.
        let count = |cx: &mut Ui<'b>, keep: fn(&crate::model::Issue, u32) -> bool| {
            let me = self.me;
            cx.derive(move |cx| cx.iter(self.issues).filter(|(_, i)| keep(i, me)).count())
        };
        let open = count(cx, |i, _| i.status != Status::Done);
        let doing = count(cx, |i, _| i.status == Status::InProgress);
        let done = count(cx, |i, _| i.status == Status::Done);
        let unassigned = count(cx, |i, _| i.assignee.is_none() && i.status != Status::Done);
        let stat = move |n: u8, title: &'static str, value: Derived<'b, usize>| {
            column()
                .style(card())
                .id(Ids::Stat(n))
                .child(label(Text::data(title)).text_sm().text_color(ColorToken::MutedForeground))
                .child(text(move |cx| craft_ui::rx::Text::data(cx[value].to_string())).text_2xl().font_bold())
        };
        // My open issues, most urgent first: a selection of the collection.
        let me = self.me;
        let mine = cx.select(self.issues, move |_, i| (i.assignee == Some(me) && i.status != Status::Done).then_some(i.priority));
        // The 8 most recently updated.
        let by_recency = cx.sort_by(self.issues, |_, i| core::cmp::Reverse(i.updated));
        let recent = cx.first(by_recency, 8);

        // Activity comes from the server: fetched when the screen opens, again
        // on Retry. The fake server fails every other time.
        let attempts = cx.input(0u32);
        let activity = cx.resource(move |cx| cx[attempts], move |attempt| async move {
            craft_ui::tasks::sleep(400.0).await;
            if attempt % 2 == 1 { Err(String::from("The server didn't answer")) } else { Ok(vec![String::from("Ada closed #12"), String::from("Grace commented on #40"), String::from("Alan moved #7 to In review")]) }
        });
        column()
            .gap_6()
            .child(column().style(card()).gap_2().id(Ids::Activity)
                .child(row().child(label(Text::untranslated("Activity")).font_semibold()).child(spacer())
                    .child(Button::new(Text::untranslated("Retry")).ghost().compact().id(Ids::Retry).on_click(move |cx| cx[attempts] += 1)))
                .child(show(move |cx| activity.loading(cx)).then_element(|_| label(Text::untranslated("Loading…")).text_sm().text_color(ColorToken::MutedForeground)))
                .child(text(move |cx| craft_ui::rx::Text::data(match activity.loaded(cx) { Some(Err(e)) => e.clone(), _ => String::new() })).text_sm().text_color(ColorToken::Danger))
                .child(for_each(move |cx| match activity.loaded(cx) { Some(Ok(lines)) => lines.clone(), _ => Vec::new() }).key(|line| line.clone()).row_element(|Row { cx, item, .. }| label(Text::data(cx[item].clone())).text_sm())))
            .child(grid().grid_cols(4).gap_4()
                .child(stat(0, "Open", open))
                .child(stat(1, "In progress", doing))
                .child(stat(2, "Done", done))
                .child(stat(3, "Unassigned", unassigned)))
            .child(grid().grid_cols(2).gap_6()
                .child(column().style(card()).gap_3()
                    .child(label(Text::untranslated("Projects")).font_semibold())
                    .child(for_each_in(self.projects).row_element(move |EntryRow { cx, item, .. }| {
                        let project = *item.key();
                        let progress = cx.derive(move |cx| {
                            let (all, finished) = cx.iter(self.issues).filter(|(_, i)| i.project == project).fold((0, 0), |(a, d), (_, i)| (a + 1, d + (i.status == Status::Done) as u32));
                            if all == 0 { 0.0 } else { finished as f32 / all as f32 }
                        });
                        column().id(Ids::ProjectProgress(project)).gap_1()
                            .child(row().child(text(move |cx| craft_ui::rx::Text::data(cx[item].name.clone())).text_sm()).child(spacer()).child(text(move |cx| craft_ui::rx::Text::data(format!("{:.0}%", cx[progress] * 100.0))).text_sm()))
                            // Progress takes 0 to 100, not a fraction.
                            .child(Progress::fraction(move |cx| Some(cx[progress])))
                    })))
                .child(column().style(card()).gap_2()
                    .child(label(Text::untranslated("My open issues")).font_semibold())
                    .child(for_each_in(mine).row(move |EntryRow { cx, item, .. }| {
                        let id = *item.key();
                        row().id(Ids::MyIssue(id)).gap_2().items_center().px_2().py_1().rounded_md()
                            .when(State::Hover, |s| s.bg(ColorToken::Accent))
                            .on(Click, move |cx, _| go(cx, self, Route::Issue(id)))
                            .child({ let tag = Tag::new(Text::data(&cx[item].priority.to_string())); match cx[item].priority { Priority::Urgent => tag.danger(), Priority::High => tag.warning(), _ => tag } })
                            .child(text(move |cx| craft_ui::rx::Text::data(cx[item].title.clone())).text_sm().flex_1())
                            .into()
                    }))))
            .child(column().style(card()).gap_2()
                .child(label(Text::untranslated("Recently updated")).font_semibold())
                .child(for_each_in(recent).row_element(move |EntryRow { cx: _, item, .. }| {
                    let id = *item.key();
                    row().id(Ids::Recent(id)).gap_2().on(Click, move |cx, _| go(cx, self, Route::Issue(id)))
                        .child(text(move |cx| craft_ui::rx::Text::data(cx[item].title.clone())).text_sm())
                })))
    }
}
