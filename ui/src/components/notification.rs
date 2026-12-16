//! A notification's content ([`Notification`]) and its toast's id
//! ([`ToastId`]), shown by `rx::components::toaster`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;

use super::alert::AlertVariant;
use crate::open_enum;











/// Where a toast is in its life.
#[open_enum]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastTransitionStatus {
    /// Just added: entering.
    #[default]
    Starting,
    /// Entered and showing.
    Present,
    /// Closing, mounted until its exit has run.
    Ending,
}

/// A message to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    pub(crate) id: Option<crate::name::Id>,
    pub(crate) kind: AlertVariant,
    pub(crate) title: Option<crate::rx::Text>,
    pub(crate) message: crate::rx::Text,
    pub(crate) autohide: Option<f64>,
    /// Its own icon, or none (`Some(None)`); the kind's when unset.
    pub(crate) icon: Option<Option<super::IconName>>,
    /// A button that runs an action (a keymap action's name) and closes it.
    pub(crate) action: Option<(crate::rx::Text, crate::name::NameId)>,
    /// The action run when it closes, however it closes.
    pub(crate) on_dismiss: Option<crate::name::NameId>,
}

impl Notification {
    /// An info notification showing `message`, closing after 5 seconds.
    pub fn new(message: impl Into<crate::rx::Text>) -> Self {
        Self { id: None, kind: AlertVariant::Info, title: None, message: message.into(), autohide: Some(5000.0), icon: None, action: None, on_dismiss: None }
    }

    /// An info notification: the same as [`Notification::new`].
    pub fn info(message: impl Into<crate::rx::Text>) -> Self {
        Self::new(message)
    }

    /// A notification that something succeeded.
    pub fn success(message: impl Into<crate::rx::Text>) -> Self {
        Self { kind: AlertVariant::Success, ..Self::new(message) }
    }

    /// A warning notification.
    pub fn warning(message: impl Into<crate::rx::Text>) -> Self {
        Self { kind: AlertVariant::Warning, ..Self::new(message) }
    }

    /// An error notification.
    pub fn error(message: impl Into<crate::rx::Text>) -> Self {
        Self { kind: AlertVariant::Error, ..Self::new(message) }
    }

    /// A plain notification, in no tone.
    pub fn neutral(message: impl Into<crate::rx::Text>) -> Self {
        Self { kind: AlertVariant::Neutral, ..Self::new(message) }
    }

    /// Another icon than its kind's.
    pub fn icon(mut self, icon: super::IconName) -> Self {
        self.icon = Some(Some(icon));
        self
    }

    /// No icon.
    pub fn no_icon(mut self) -> Self {
        self.icon = Some(None);
        self
    }

    /// A button saying `label` that runs `action` (a keymap action, as a
    /// menu item's) and closes the toast: Undo, View.
    pub fn action(mut self, label: impl Into<crate::rx::Text>, action: impl crate::keymap::Action) -> Self {
        self.action = Some((label.into(), crate::name::intern(&action)));
        self
    }

    /// Runs `action` when it closes, by its close button, its action, its
    /// time running out, or the app.
    pub fn on_dismiss(mut self, action: impl crate::keymap::Action) -> Self {
        self.on_dismiss = Some(crate::name::intern(&action));
        self
    }

    /// A heading shown above the message.
    pub fn title(mut self, title: impl Into<crate::rx::Text>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// A key: pushing another with the same id replaces this one.
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Notification>) -> Self {
        self.id = Some(crate::name::Id::under(None, crate::name::intern(&key)));
        self
    }

    /// Close after `ms` milliseconds shown (5000 by default); `None` stays
    /// until closed.
    pub fn autohide(mut self, ms: Option<f64>) -> Self {
        self.autohide = ms;
        self
    }

    /// Its kind: info, success, warning or error.
    pub fn kind(&self) -> AlertVariant {
        self.kind
    }
}

/// A notification's key in the list, and its toast's id part.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ToastId {
    /// A notification pushed without an id, by a number the toaster gives it.
    Auto(u64),
    /// A notification pushed with `.id(key)`.
    Named(crate::name::Id),
}

impl crate::name::Names<crate::name::kind::Id> for ToastId {}

impl ToastId {
    /// The id of a notification pushed with `.id(key)`.
    pub fn named(key: impl crate::name::Names<crate::name::kind::Notification>) -> Self {
        ToastId::Named(crate::name::Id::under(None, crate::name::intern(&key)))
    }
}
