//! Separate live logs for polite and assertive announcements.

use crate::a11y::Role;
use crate::rx::{self, Ctx, Input, Text, Ui, View};
use crate::style::{Styled, tailwind::{Tailwind, TailwindContainer}};
use alloc::vec::Vec;

/// When assistive technology should read a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LivePriority {
    /// Wait for the reader to finish speaking.
    Polite,
    /// Interrupt current speech.
    Assertive,
}

type Entries<'b> = Input<'b, Vec<(u64, Text)>>;

/// A scope's two announcement queues. Mount a region for each priority
/// the scope announces, then send messages from its handlers.
#[derive(Clone, Copy)]
pub struct LiveAnnouncer<'b> {
    polite: Entries<'b>,
    assertive: Entries<'b>,
    next: Input<'b, u64>,
}

impl<'b> LiveAnnouncer<'b> {
    /// Create empty queues.
    pub fn new(cx: &mut Ui<'b>) -> Self {
        Self { polite: cx.input(Vec::new()), assertive: cx.input(Vec::new()), next: cx.input(0) }
    }

    fn entries(self, priority: LivePriority) -> Entries<'b> {
        match priority {
            LivePriority::Polite => self.polite,
            LivePriority::Assertive => self.assertive,
        }
    }

    /// Add a message to the chosen priority.
    pub fn announce<'c>(self, cx: &mut Ctx<'c>, priority: LivePriority, message: impl Into<Text>) where 'b: 'c {
        let key = cx[self.next];
        cx[self.next] += 1;
        cx[self.entries(priority)].push((key, message.into()));
    }

    /// Clear just this priority's messages, retaining both live regions.
    pub fn clear<'c>(self, cx: &mut Ctx<'c>, priority: LivePriority) where 'b: 'c {
        cx[self.entries(priority)].clear();
    }

    /// Mount one named live log. Each message expires seven seconds after
    /// appearing. Clearing the queue removes its messages and their timers.
    pub fn region(self, priority: LivePriority, label: impl Into<Text>) -> View<'b> {
        self.log(priority, label.into()).visually_hidden().pointer_events_none().into()
    }

    /// Show the same named live log on screen while its messages are active.
    pub fn visible_region(self, priority: LivePriority, label: impl Into<Text>) -> View<'b> {
        let label = label.into();
        rx::column().gap_1().text_sm()
            .child(rx::div().font_medium().child(label.clone().element()))
            .child(self.log(priority, label))
            .into()
    }

    fn log(self, priority: LivePriority, label: Text) -> rx::Element<'b> {
        let entries = self.entries(priority);
        let log = rx::div().role(Role::Log).aria_label(label);
        let log = match priority {
            LivePriority::Polite => log.live(),
            LivePriority::Assertive => log.live_assertive(),
        };
        log.child(rx::for_each(move |cx| cx[entries].clone()).key(|entry: &(u64, Text)| entry.0)
            .row(move |row| {
                let key = row.cx.untracked(row.item).0;
                row.cx.task(crate::tasks::sleep(7_000.0), move |cx, ()| cx[entries].retain(|entry| entry.0 != key));
                rx::text(move |cx| cx[row.item].1.clone()).into()
            }))
    }
}
