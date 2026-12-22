//! Choosing project teams and assigning code reviewers.
use crate::ui::rx::{caption, card, card_title, heading};
use alloc::{collections::BTreeSet, vec, vec::Vec};
use craft_ui::prelude::*;
use craft_ui::rx::{
    self,
    components::{
        MentionOption, Mentions, Segment, TokenField, TransferList, TransferSide, TreeItem,
        TreeSelect,
    },
};

#[messages]
pub enum PickersMsg {
    #[text("Project teams")]
    Title,
    #[text("Choose teams, mention a teammate and assign reviewers.")]
    Subtitle,
    #[text("Teams")]
    Teams,
    #[text("Choose teams")]
    Choose,
    #[text("Search by name. Checking a group selects the visible teams.")]
    TeamsHint,
    #[text("Selected teams ({0})")]
    Selected(usize),
    #[text("Engineering")]
    Engineering,
    #[text("Platform")]
    Platform,
    #[text("Mobile")]
    Mobile,
    #[text("Design")]
    Design,
    #[text("Research")]
    Research,
    #[text("Visual identity")]
    Identity,
    #[text("Mentions")]
    Mentions,
    #[text("Team message")]
    Message,
    #[text("Suggestions")]
    Suggestions,
    #[text("Type @ for people or # for channels. Use the arrow keys and press Enter.")]
    MentionHint,
    #[text("Reviewers")]
    Reviewers,
    #[text("Available")]
    Available,
    #[text("Assigned")]
    Assigned,
    #[text("Assign selected")]
    Assign,
    #[text("Remove selected")]
    Remove,
    #[text("Reviewers added ({0})")]
    Added(usize),
    #[text("Reviewers removed ({0})")]
    Removed(usize),
}
use PickersMsg as M;

const PEOPLE: [&str; 5] = ["@ada", "@aya", "@kai", "@noor", "@sam"];
const CHANNELS: [&str; 3] = ["#dev", "#ops", "#ux"];

#[view]
pub fn page<'b>(cx: &mut rx::Ui<'b>) {
    let teams = cx.input(BTreeSet::from([1u8]));
    let message = cx.input(Vec::<Segment>::new());
    let reviewers = cx.input(BTreeSet::from([PEOPLE[1], PEOPLE[3]]));

    let picker = TreeSelect::multiple(M::Choose, teams, |_| {
        vec![
            TreeItem::new(0, M::Engineering)
                .expanded(true)
                .child(TreeItem::new(1, M::Platform))
                .child(TreeItem::new(2, M::Mobile)),
            TreeItem::new(3, M::Design)
                .child(TreeItem::new(4, M::Research))
                .child(TreeItem::new(5, M::Identity)),
        ]
    });
    let mentions = Mentions::new(M::Suggestions, ['@', '#'], |_, query| {
        let data: &[&str] = if query.trigger == '@' {
            &PEOPLE
        } else {
            &CHANNELS
        };
        let prefix = query.prefix.to_lowercase();
        data.iter()
            .copied()
            .filter(|handle| handle[1..].starts_with(&prefix))
            .map(|handle| {
                MentionOption::new(
                    craft_ui::strings::KitMessage::Formatted(handle.into()),
                    handle,
                )
            })
            .collect()
    });
    let transfer = TransferList::new(
        reviewers,
        |_| PEOPLE.to_vec(),
        |_, handle| Text::from(craft_ui::strings::KitMessage::Formatted((*handle).into())),
        [
            TransferSide::new(M::Available, M::Assign),
            TransferSide::new(M::Assigned, M::Remove),
        ],
        |assign, n| if assign { M::Added(n) } else { M::Removed(n) },
    );
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Subtitle))
        .child(
            rx::row()
                .gap_5()
                .flex_wrap()
                .items_stretch()
                .child(
                    card()
                        .flex_1()
                        .min_w_0()
                        .flex_basis(px(340.0))
                        .child(card_title(
                            M::Teams,
                            caption(rx::text(move |cx| M::Selected(cx[teams].len())))
                                .font_medium().tabular_nums().live(),
                        ).flex_wrap())
                        .child(picker)
                        .child(caption(rx::label(M::TeamsHint))),
                )
                .child(
                    card()
                        .flex_1()
                        .min_w_0()
                        .flex_basis(px(340.0))
                        .child(card_title(M::Mentions, rx::div()))
                        .child(
                            TokenField::new(message)
                                .label(M::Message)
                                .placeholder(M::Message)
                                .multiline(2)
                                .mentions(mentions)
                                .description(M::MentionHint),
                        )
                        .child(caption(rx::label(M::MentionHint))),
                ),
        )
        .child(
            card()
                .child(card_title(M::Reviewers, rx::div()))
                .child(transfer),
        )
}
