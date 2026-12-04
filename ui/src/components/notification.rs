//! A notification's content ([`Notification`]) and its toast's id
//! ([`ToastId`]), shown by `rx::components::toaster`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;

use super::alert::AlertVariant;











crate::open_enum! {
/// Where a toast is in its life.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastTransitionStatus in toast_transition_status_views {
    /// Just added: entering.
    #[default]
    Starting,
    Present,
    /// Closing, mounted until its exit has run.
    Ending,
}
}

/// A message to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    pub(crate) id: Option<crate::name::Id>,
    pub(crate) kind: AlertVariant,
    pub(crate) title: Option<crate::rx::Text>,
    pub(crate) message: crate::rx::Text,
    pub(crate) autohide: Option<f64>,
}

impl Notification {
    pub fn new(message: impl Into<crate::rx::Text>) -> Self {
        Self { id: None, kind: AlertVariant::Info, title: None, message: message.into(), autohide: Some(5000.0) }
    }

    pub fn info(message: impl Into<crate::rx::Text>) -> Self {
        Self::new(message)
    }

    pub fn success(message: impl Into<crate::rx::Text>) -> Self {
        Self { kind: AlertVariant::Success, ..Self::new(message) }
    }

    pub fn warning(message: impl Into<crate::rx::Text>) -> Self {
        Self { kind: AlertVariant::Warning, ..Self::new(message) }
    }

    pub fn error(message: impl Into<crate::rx::Text>) -> Self {
        Self { kind: AlertVariant::Error, ..Self::new(message) }
    }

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

    pub fn kind(&self) -> AlertVariant {
        self.kind
    }
}

/// A notification's key in the list, and its toast's id part.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ToastId {
    Auto(u64),
    Named(crate::name::Id),
}

impl crate::name::Names<crate::name::kind::Id> for ToastId {}

impl ToastId {
    /// The id of a notification pushed with `.id(key)`.
    pub fn named(key: impl crate::name::Names<crate::name::kind::Notification>) -> Self {
        ToastId::Named(crate::name::Id::under(None, crate::name::intern(&key)))
    }
}
