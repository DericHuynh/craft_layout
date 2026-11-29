//! Notifications, after GPUI-Kit's `Notification` and gpui-base's
//! `ToastManager`: messages stacked in a corner of the window that close on
//! their own after a while (not while the pointer is over them), or with
//! their close button.
//!
//! Make the list once, near the root, and show it with a [`Toaster`]:
//!
//! ```ignore
//! let notifications = cx.notifications();
//! cx.provide_ref(notifications);
//! // anywhere below:
//! use_context::<Notifications>().unwrap().push(Notification::success("Saved"));
//! ```

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::alert::AlertVariant;
use super::button::Button;
use super::icon::{Icon, IconName};
use crate::a11y::Role;
use crate::reactive::{Cx, Scope, Signal, now, sleep};
use crate::style::{Styled, StyledExt, px};
use crate::theme::colors;
use crate::view::{FluentBuilder, InteractiveElement, IntoView, ParentElement, View, div, dynamic, h_flex, portal, scoped, v_flex};
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

/// How long toasts take to come and go, in milliseconds.
#[derive(Clone, Copy, Debug)]
pub struct ToastMotion {
    /// The entrance: a toast is present once it has passed.
    pub duration: f64,
    /// The exit: an ending toast stays mounted this long.
    pub exit_duration: f64,
}

impl ToastMotion {
    /// The shadcn/Sonner timings.
    pub fn sonner() -> Self {
        Self { duration: 400.0, exit_duration: 200.0 }
    }
}

impl Default for ToastMotion {
    fn default() -> Self {
        Self::sonner()
    }
}

/// Options for a toast as it is added.
#[derive(Clone, Copy, Debug, Default)]
pub struct ToastOptions {
    /// Time present before it closes itself; `None` stays until closed.
    pub timeout: Option<f64>,
}

/// Where a toast is in its life.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastTransitionStatus {
    /// Just added: entering.
    #[default]
    Starting,
    Present,
    /// Closing, mounted until its exit has run.
    Ending,
}

#[derive(Debug)]
struct ManagedToast<I, T> {
    id: I,
    value: T,
    status: ToastTransitionStatus,
    timeout_remaining: Option<f64>,
    transition_elapsed: f64,
    last_advance: f64,
}

/// What advancing the clock changed.
#[derive(Debug)]
pub struct ToastAdvance<I, T> {
    /// Whether any toast changed phase or left.
    pub changed: bool,
    /// Toasts whose entrance finished.
    pub presented: Vec<I>,
    /// Toasts that began closing.
    pub ending: Vec<I>,
    /// Toasts removed once their exit finished.
    pub removed: Vec<(I, T)>,
}

/// Toasts in order, with their lifecycles: entrance, timeout (paused on
/// request), exit, removal. The same rules as gpui-base's, on a clock in
/// milliseconds.
#[derive(Debug)]
pub struct ToastManager<I, T> {
    entries: VecDeque<ManagedToast<I, T>>,
    transition_duration: f64,
    exit_duration: f64,
}

impl<I, T> ToastManager<I, T> {
    pub fn new(motion: ToastMotion) -> Self {
        Self { entries: VecDeque::new(), transition_duration: motion.duration, exit_duration: motion.exit_duration }
    }

    /// Mounted toasts, ending ones included.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Mounted toasts in display order: oldest first.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&I, &T, ToastTransitionStatus)> {
        self.entries.iter().map(|entry| (&entry.id, &entry.value, entry.status))
    }

    /// The newest `limit` active toasts, and every ending one.
    pub fn visible(&self, limit: usize) -> impl Iterator<Item = (&I, &T, ToastTransitionStatus)> {
        let first = self.entries.iter().filter(|entry| entry.status != ToastTransitionStatus::Ending).count().saturating_sub(limit);
        let mut active_index = 0usize;
        self.entries.iter().filter_map(move |entry| {
            let visible = if entry.status == ToastTransitionStatus::Ending {
                true
            } else {
                let keep = active_index >= first;
                active_index += 1;
                keep
            };
            visible.then_some((&entry.id, &entry.value, entry.status))
        })
    }

    pub fn get(&self, id: &I) -> Option<&T>
    where
        I: Eq,
    {
        self.entries.iter().find_map(|entry| (&entry.id == id).then_some(&entry.value))
    }
}

impl<I: Clone + Eq, T> ToastManager<I, T> {
    /// Add a newest toast; one with the same id is replaced (and returned).
    pub fn push(&mut self, id: I, value: T, options: ToastOptions, now: f64) -> Option<T> {
        let replaced = self.entries.iter().position(|entry| entry.id == id).and_then(|index| self.entries.remove(index)).map(|entry| entry.value);
        self.entries.push_back(ManagedToast { id, value, status: ToastTransitionStatus::Starting, timeout_remaining: options.timeout, transition_elapsed: 0.0, last_advance: now });
        replaced
    }

    /// Start a toast's exit; whether that changed anything.
    pub fn dismiss(&mut self, id: &I, now: f64) -> bool {
        let Some(entry) = self.entries.iter_mut().find(|entry| &entry.id == id) else { return false };
        if entry.status == ToastTransitionStatus::Ending {
            return false;
        }
        entry.status = ToastTransitionStatus::Ending;
        entry.transition_elapsed = 0.0;
        entry.last_advance = now;
        true
    }

    /// Start every active toast's exit.
    pub fn dismiss_all(&mut self, now: f64) -> Vec<I> {
        let mut changed = Vec::new();
        for entry in &mut self.entries {
            if entry.status != ToastTransitionStatus::Ending {
                entry.status = ToastTransitionStatus::Ending;
                entry.transition_elapsed = 0.0;
                entry.last_advance = now;
                changed.push(entry.id.clone());
            }
        }
        changed
    }

    /// Advance to `now`; timeouts don't run while `paused`.
    pub fn advance(&mut self, now: f64, paused: bool) -> ToastAdvance<I, T> {
        let mut ending = Vec::new();
        let mut presented = Vec::new();
        let mut changed = false;
        for entry in &mut self.entries {
            let delta = (now - entry.last_advance).max(0.0);
            entry.last_advance = now;
            match entry.status {
                ToastTransitionStatus::Starting => {
                    entry.transition_elapsed += delta;
                    if entry.transition_elapsed >= self.transition_duration {
                        entry.status = ToastTransitionStatus::Present;
                        entry.transition_elapsed = 0.0;
                        presented.push(entry.id.clone());
                        changed = true;
                    }
                }
                ToastTransitionStatus::Present if !paused => {
                    if let Some(remaining) = &mut entry.timeout_remaining {
                        *remaining = (*remaining - delta).max(0.0);
                        if *remaining == 0.0 {
                            entry.status = ToastTransitionStatus::Ending;
                            entry.transition_elapsed = 0.0;
                            ending.push(entry.id.clone());
                            changed = true;
                        }
                    }
                }
                ToastTransitionStatus::Ending => entry.transition_elapsed += delta,
                ToastTransitionStatus::Present => {}
            }
        }
        let mut removed = Vec::new();
        let mut index = 0;
        while index < self.entries.len() {
            if self.entries[index].status == ToastTransitionStatus::Ending && self.entries[index].transition_elapsed >= self.exit_duration {
                let entry = self.entries.remove(index).expect("the index is in range");
                removed.push((entry.id, entry.value));
                changed = true;
            } else {
                index += 1;
            }
        }
        ToastAdvance { changed, presented, ending, removed }
    }
}

/// A message to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    id: Option<String>,
    kind: AlertVariant,
    title: Option<String>,
    message: String,
    autohide: Option<f64>,
}

impl Notification {
    pub fn new(message: impl Into<String>) -> Self {
        Self { id: None, kind: AlertVariant::Info, title: None, message: message.into(), autohide: Some(5000.0) }
    }

    pub fn info(message: impl Into<String>) -> Self {
        Self::new(message)
    }

    pub fn success(message: impl Into<String>) -> Self {
        Self { kind: AlertVariant::Success, ..Self::new(message) }
    }

    pub fn warning(message: impl Into<String>) -> Self {
        Self { kind: AlertVariant::Warning, ..Self::new(message) }
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self { kind: AlertVariant::Error, ..Self::new(message) }
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// A key: pushing another with the same id replaces this one.
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Close after `ms` milliseconds shown (5000 by default); `None` stays
    /// until closed.
    pub fn autohide(mut self, ms: Option<f64>) -> Self {
        self.autohide = ms;
        self
    }

    pub fn kind(&self) -> AlertVariant {
        self.kind
    }
}

/// A notification's key in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotificationKey {
    Auto(u64),
    Named(String),
}

/// The notifications shown in a window, made with `cx.notifications()`.
pub struct Notifications<'a> {
    manager: RefCell<ToastManager<NotificationKey, Notification>>,
    /// Bumped on every change the toaster shows.
    version: &'a Signal<u64>,
    next: Cell<u64>,
    paused: Cell<bool>,
    running: Cell<bool>,
    /// How many show at once.
    limit: usize,
    cx: Cx<'a>,
    /// Itself, for the clock task: set once made.
    me: Cell<Option<&'a Notifications<'a>>>,
}

impl<'a, 'p> Scope<'a, 'p> {
    /// A list of notifications, shown by a [`Toaster`].
    pub fn notifications(self) -> &'a Notifications<'a> {
        // A scope is covariant in its parent's lifetime.
        let cx: Cx<'a> = self;
        let version = self.signal(0u64);
        let list = self.alloc(Notifications { manager: RefCell::new(ToastManager::new(ToastMotion::sonner())), version, next: Cell::new(0), paused: Cell::new(false), running: Cell::new(false), limit: 5, cx, me: Cell::new(None) });
        list.me.set(Some(list));
        list
    }
}

impl<'a> Notifications<'a> {
    /// Show `notification`; one with the same id is replaced.
    pub fn push(&self, notification: Notification) {
        let key = match &notification.id {
            Some(id) => NotificationKey::Named(id.clone()),
            None => {
                self.next.set(self.next.get() + 1);
                NotificationKey::Auto(self.next.get())
            }
        };
        let options = ToastOptions { timeout: notification.autohide };
        self.manager.borrow_mut().push(key, notification, options, now());
        self.changed();
        self.run();
    }

    /// Close the notification with `key`.
    pub fn dismiss(&self, key: &NotificationKey) {
        if self.manager.borrow_mut().dismiss(key, now()) {
            self.changed();
            self.run();
        }
    }

    /// Close every notification.
    pub fn clear(&self) {
        if !self.manager.borrow_mut().dismiss_all(now()).is_empty() {
            self.changed();
            self.run();
        }
    }

    /// How many are mounted, closing ones included. Reactive.
    pub fn len(&self) -> usize {
        self.version.get();
        self.manager.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn changed(&self) {
        self.version.set_with(|version| version + 1);
    }

    /// The clock, while anything is mounted.
    fn run(&self) {
        let Some(list) = self.me.get() else { return };
        if self.running.replace(true) {
            return;
        }
        self.cx.spawn(async move {
            loop {
                sleep(50.0).await;
                let advance = list.manager.borrow_mut().advance(now(), list.paused.get());
                if advance.changed {
                    list.changed();
                }
                if list.manager.borrow().is_empty() {
                    break;
                }
            }
            list.running.set(false);
        });
    }
}

/// The context key for a window's notifications: provide them once,
/// `cx.provide_scoped::<Toasts>(cx.notifications())`, and push from any
/// scope inside with `cx.with_scoped::<Toasts, _>(|list| …)`.
pub struct Toasts;

impl crate::reactive::ScopedKey for Toasts {
    type Value<'a> = Notifications<'a>;
}

/// Where the notifications show: the bottom-right corner, newest at the
/// bottom. Put one in the app, once.
pub struct Toaster<'a> {
    notifications: &'a Notifications<'a>,
}

impl<'a> Toaster<'a> {
    pub fn new(notifications: &'a Notifications<'a>) -> Self {
        Self { notifications }
    }
}

impl<'a> IntoView<'a> for Toaster<'a> {
    fn into_view(self) -> View<'a> {
        let list = self.notifications;
        scoped(move |_| {
            portal(
                v_flex()
                    .id("notifications")
                    // Above dialogs and sheets.
                    .z_index(100)
                    .absolute()
                    .bottom(px(16.0))
                    .right(px(16.0))
                    .w(px(356.0))
                    .gap_2()
                    .on_hover(move |over| list.paused.set(over))
                    .child(dynamic(move || {
                        list.version.get();
                        let manager = list.manager.borrow();
                        let toasts: Vec<View<'_>> = manager.visible(list.limit).map(|(key, notification, status)| toast(list, key.clone(), notification.clone(), status)).collect();
                        v_flex().gap_2().children(toasts)
                    })),
            )
            .into_view()
        })
    }
}

/// One notification.
fn toast<'a>(list: &'a Notifications<'a>, key: NotificationKey, notification: Notification, status: ToastTransitionStatus) -> View<'a> {
    let color = match notification.kind {
        AlertVariant::Info => colors().info,
        AlertVariant::Success => colors().success,
        AlertVariant::Warning => colors().warning,
        AlertVariant::Error => colors().danger,
    };
    let icon = match notification.kind {
        AlertVariant::Info => IconName::Info,
        AlertVariant::Success => IconName::CircleCheck,
        AlertVariant::Warning => IconName::TriangleAlert,
        AlertVariant::Error => IconName::CircleX,
    };
    let close_id = match &key {
        NotificationKey::Auto(n) => alloc::format!("notification-{n}-close"),
        NotificationKey::Named(name) => alloc::format!("notification-{name}-close"),
    };
    h_flex()
        .role(Role::Alert)
        .items_start()
        .gap_3()
        .p_4()
        .rounded_lg()
        .border_1()
        .border_color(colors().border)
        .bg(colors().popover)
        .text_color(colors().popover_foreground)
        .shadow_lg()
        .when(status == ToastTransitionStatus::Ending, |toast| toast.opacity(0.0))
        .child(div().pt_0p5().text_color(color).child(Icon::new(icon)))
        .child(
            v_flex()
                .flex_1()
                .gap_1()
                .text_sm()
                .when_some(notification.title, |column, title| column.child(div().font_semibold().child(title)))
                .child(div().text_color(colors().muted_foreground).child(notification.message)),
        )
        .child(Button::new(close_id).ghost().compact().icon(IconName::Close).tooltip("Close").on_click(move |_| list.dismiss(&key)))
        .into_view()
}

#[cfg(test)]
mod tests {
    use super::*;

    // gpui-base: toast.rs
    #[test]
    fn manager_pauses_timeout_and_removes_only_after_exit() {
        let motion = ToastMotion::sonner();
        let start = 1000.0;
        let mut manager = ToastManager::new(motion);
        manager.push("a", 1, ToastOptions { timeout: Some(5000.0) }, start);
        manager.advance(start + motion.duration, false);
        manager.advance(start + motion.duration + 4000.0, true);
        assert_eq!(manager.iter().next().unwrap().2, ToastTransitionStatus::Present);
        let ending = manager.advance(start + motion.duration + 9000.0, false);
        assert_eq!(ending.ending, alloc::vec!["a"]);
        assert!(ending.removed.is_empty());
        let removed = manager.advance(start + motion.duration + motion.exit_duration + 9000.0, false);
        assert_eq!(removed.removed, alloc::vec![("a", 1)]);
    }

    #[test]
    fn manager_limit_keeps_ending_toasts_mounted() {
        let now = 0.0;
        let mut manager = ToastManager::new(ToastMotion::sonner());
        for id in ["a", "b", "c"] {
            manager.push(id, id, ToastOptions::default(), now);
        }
        manager.dismiss(&"a", now);
        assert_eq!(manager.visible(1).map(|(id, _, _)| *id).collect::<Vec<_>>(), alloc::vec!["a", "c"]);
    }

    #[test]
    fn manager_replaces_duplicate_ids_as_the_newest_toast() {
        let now = 0.0;
        let mut manager = ToastManager::new(ToastMotion::sonner());
        manager.push("a", 1, ToastOptions::default(), now);
        manager.push("b", 2, ToastOptions::default(), now);
        assert_eq!(manager.push("a", 3, ToastOptions::default(), now), Some(1));
        assert_eq!(manager.iter().map(|(id, value, _)| (*id, *value)).collect::<Vec<_>>(), alloc::vec![("b", 2), ("a", 3)]);
    }

    #[test]
    fn manager_resets_clock_when_reused_after_becoming_empty() {
        let motion = ToastMotion::sonner();
        let start = 0.0;
        let mut manager = ToastManager::new(motion);
        manager.push("old", 1, ToastOptions::default(), start);
        manager.dismiss(&"old", start);
        manager.advance(start + motion.exit_duration, false);
        let later = start + 60_000.0;
        manager.push("new", 2, ToastOptions::default(), later);
        manager.advance(later + 50.0, false);
        assert_eq!(manager.iter().next().unwrap().2, ToastTransitionStatus::Starting);
    }

    #[test]
    fn newly_pushed_toast_does_not_inherit_existing_entry_clock() {
        let motion = ToastMotion::sonner();
        let start = 0.0;
        let mut manager = ToastManager::new(motion);
        manager.push("old", 1, ToastOptions::default(), start);
        let later = start + 60_000.0;
        manager.push("new", 2, ToastOptions::default(), later);
        manager.advance(later + 50.0, false);
        assert_eq!(manager.iter().find(|(id, _, _)| **id == "new").map(|(_, _, status)| status), Some(ToastTransitionStatus::Starting));
    }
}
