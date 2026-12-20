//! Reactive presentation of authorization decisions. Services enforce
//! authorization on protected data and operations. A decision stored here
//! controls which views are mounted.

use alloc::{boxed::Box, sync::Arc};

use super::{Ctx, Element, IntoView, Keyed, Sub, Ui, View, dynamic};

/// The decision available to a view for its current request.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub enum Decision {
    /// A current decision has yet to arrive.
    #[default]
    Pending,
    /// The policy permits the request.
    Allowed,
    /// The policy denies the request.
    Denied,
    /// The decision provider could not answer.
    Unavailable,
}

impl Decision {
    /// Whether the view can mount or a corresponding control can be enabled.
    pub fn allows(self) -> bool { self == Self::Allowed }
}

/// A policy result retains the request identity so that changing to a
/// different allowed resource also replaces its protected subtree.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Resolved<K> {
    key: K,
    decision: Decision,
}

impl<K> From<Resolved<K>> for Decision {
    fn from(result: Resolved<K>) -> Self { result.decision }
}

/// A typed policy rule. Application methods can return `impl Permission<MyRequest>`
/// and keep the decision store out of the component API.
pub trait Permission<K>: for<'c> Fn(&Ctx<'c>) -> Resolved<K> + Clone + 'static {}
impl<K, F: for<'c> Fn(&Ctx<'c>) -> Resolved<K> + Clone + 'static> Permission<K> for F {}

/// Look up a typed request in the nearest [`Decisions::provide`] scope.
/// Missing providers are unavailable. Missing entries are pending.
pub fn permission<K: Ord + Clone + 'static>(key: K) -> impl Permission<K> {
    move |cx: &Ctx<'_>| {
        let decision = super::with_context::<Provider<K>, _>(|provider| provider.0.decision(cx, &key))
            .unwrap_or(Decision::Unavailable);
        Resolved { key: key.clone(), decision }
    }
}

// Private so the erased handle can only be read inside the provided subtree.
struct Provider<K: 'static>(Decisions<'static, K>);

type Branch<'b> = Box<dyn for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b>;

/// A lazy permission gate. Only the current branch owns a mounted scope.
/// Omitted branches render nothing.
#[must_use = "add the gate to a view to mount it"]
pub struct Access<'b, K = (), D = Decision> {
    key: Box<dyn Fn(&Ctx<'b>) -> K + 'b>,
    decide: Box<dyn Fn(&Ctx<'b>) -> D + 'b>,
    allowed: Option<Branch<'b>>,
    pending: Option<Branch<'b>>,
    denied: Option<Branch<'b>>,
    unavailable: Option<Branch<'b>>,
}

/// Present a reactive permission decision. Typed permissions carry the
/// resource key. For raw decisions, use [`Access::keyed`] when the session
/// or resource can change while the decision remains the same.
///
/// ```
/// use craft_ui::prelude::*;
/// use craft_ui::rx::components::Spinner;
/// #[messages]
/// enum Msg {
///     #[text("Report")] Report,
///     #[text("Access denied")] AccessDenied,
///     #[text("Try again")] Retry,
/// }
/// #[derive(Clone, Ord, PartialOrd, PartialEq, Eq)]
/// enum Document { Read(u32) }
/// impl Document {
///     fn read(id: u32) -> impl Permission<Self> { permission(Self::Read(id)) }
/// }
/// let app = Harness::rx(300.0, 100.0, |cx| {
///     let decisions = Decisions::new(cx);
///     let check = decisions.begin(cx, Document::Read(7));
///     decisions.resolve(cx, check, Decision::Allowed);
///     decisions.provide(|_| access(Document::read(7))
///         .allowed(|| Msg::Report)
///         .pending(|| Spinner::new())
///         .denied(|| Msg::AccessDenied)
///         .unavailable(|| Msg::Retry))
/// });
/// assert!(app.exists("Report"));
/// ```
///
/// A plain decision rule can also build elements directly.
///
/// ```
/// use craft_ui::prelude::*;
/// let app = Harness::rx(300.0, 100.0, |cx| {
///     let decisions = Decisions::new(cx);
///     #[messages]
///     enum Msg { #[text("Publish")] Publish, #[text("Checking access")] Checking }
///     column().child(access(decisions.for_key("publish"))
///         .allowed_element(|_| label(Msg::Publish))
///         .pending_element(|_| label(Msg::Checking))).into()
/// });
/// assert!(app.exists("Checking access"));
/// ```
pub fn access<'b, D: Into<Decision> + Ord + Clone + 'static>(decide: impl Fn(&Ctx<'b>) -> D + 'b) -> Access<'b, (), D> {
    Access {
        key: Box::new(|_| ()), decide: Box::new(decide),
        allowed: None, pending: None, denied: None, unavailable: None,
    }
}

impl<'b, K, D> Access<'b, K, D> {
    /// Rebuild the active branch in a fresh scope whenever this identity changes.
    pub fn keyed<T: Ord + Clone + 'static>(self, key: impl Fn(&Ctx<'b>) -> T + 'b) -> Access<'b, T, D> {
        Access {
            key: Box::new(key), decide: self.decide, allowed: self.allowed,
            pending: self.pending, denied: self.denied, unavailable: self.unavailable,
        }
    }

    /// Build the protected branch directly as an element in its child scope.
    pub fn allowed_element(mut self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> Element<'c> + 'b) -> Self {
        self.allowed = Some(Box::new(move |cx| build(cx).into_view()));
        self
    }

    /// Build the loading branch directly as an element in its child scope.
    pub fn pending_element(mut self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> Element<'c> + 'b) -> Self {
        self.pending = Some(Box::new(move |cx| build(cx).into_view()));
        self
    }

    /// Build the denial branch directly as an element in its child scope.
    pub fn denied_element(mut self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> Element<'c> + 'b) -> Self {
        self.denied = Some(Box::new(move |cx| build(cx).into_view()));
        self
    }

    /// Build the provider failure branch directly as an element in its child scope.
    pub fn unavailable_element(mut self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> Element<'c> + 'b) -> Self {
        self.unavailable = Some(Box::new(move |cx| build(cx).into_view()));
        self
    }
}

/// Typed gates accept ordinary component factories. Their output is built
/// anew in the active child scope. No child handle escapes the builder.
impl<'b, K, R> Access<'b, K, Resolved<R>> {
    /// Construct the protected component on admission.
    pub fn allowed<V: for<'c> IntoView<'c>>(mut self, build: impl Fn() -> V + 'b) -> Self {
        self.allowed = Some(Box::new(move |_| build().into_view()));
        self
    }

    /// Construct a public component while the policy is loading.
    pub fn pending<V: for<'c> IntoView<'c>>(mut self, build: impl Fn() -> V + 'b) -> Self {
        self.pending = Some(Box::new(move |_| build().into_view()));
        self
    }

    /// Construct a public component on denial.
    pub fn denied<V: for<'c> IntoView<'c>>(mut self, build: impl Fn() -> V + 'b) -> Self {
        self.denied = Some(Box::new(move |_| build().into_view()));
        self
    }

    /// Construct a public component on provider failure.
    pub fn unavailable<V: for<'c> IntoView<'c>>(mut self, build: impl Fn() -> V + 'b) -> Self {
        self.unavailable = Some(Box::new(move |_| build().into_view()));
        self
    }
}

impl<'b, K> Access<'b, K> {
    /// Build protected content only with a current allow.
    pub fn allowed(mut self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> Self {
        self.allowed = Some(Box::new(build));
        self
    }

    /// Public content shown while waiting for a decision.
    pub fn pending(mut self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> Self {
        self.pending = Some(Box::new(build));
        self
    }

    /// Public content for an explicit denial.
    pub fn denied(mut self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> Self {
        self.denied = Some(Box::new(build));
        self
    }

    /// Public content when the policy provider cannot answer.
    pub fn unavailable(mut self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> Self {
        self.unavailable = Some(Box::new(build));
        self
    }
}

impl<'b, K, D> crate::rx::Component<'b> for Access<'b, K, D>
where K: Ord + Clone + 'static, D: Into<Decision> + Ord + Clone + 'static {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        let Access { key, decide, allowed, pending, denied, unavailable } = self;
        dynamic(move |cx| (key(cx), decide(cx)), move |cx, (_, decision)| {
            let branch = match decision.into() {
                Decision::Allowed => &allowed,
                Decision::Pending => &pending,
                Decision::Denied => &denied,
                Decision::Unavailable => &unavailable,
            };
            branch.as_ref().map_or_else(View::empty, |build| build(cx))
        })
    }
}

/// Mounts `build` only while `decide` allows the current key. Revocation
/// unmounts the subtree, including portals and scope-owned work. A different
/// allowed key gets a fresh scope. There is no exit animation or retained
/// hidden state.
///
/// Include the session, tenant, resource, action and any applicable policy
/// context in the key. `decide` should read reactive state prepared by the
/// app's policy adapter. Protected reads and mutations still require service
/// authorization against the current request.
pub fn gated_view<'b, K: Ord + Clone + 'static>(
    key: impl Fn(&Ctx<'b>) -> K + 'b,
    decide: impl Fn(&Ctx<'b>, &K) -> Decision + 'b,
    build: impl for<'c> Fn(&mut Sub<'c, 'b>, K) -> View<'c> + 'b,
) -> View<'b> {
    dynamic(move |cx| {
        let key = key(cx);
        decide(cx, &key).allows().then_some(key)
    }, move |cx, key| match key {
        Some(key) => build(cx, key),
        None => View::empty(),
    })
}

enum Entry {
    Checking(Arc<()>),
    Decided(Decision),
}

/// Identifies one in-flight check for a [`Decisions`] store. An adapter
/// carries it alongside a request and returns it with the corresponding reply.
pub struct Check<K> {
    key: K,
    ticket: Arc<()>,
}

impl<K> Check<K> {
    /// The request this reply is for.
    pub fn key(&self) -> &K { &self.key }
}

/// App-owned decisions, observed per request key. The store belongs in the
/// scope that owns the applicable session or set of requests.
pub struct Decisions<'b, K: 'static>(Keyed<'b, K, Entry>);

impl<K> Copy for Decisions<'_, K> {}

impl<K> Clone for Decisions<'_, K> {
    fn clone(&self) -> Self { *self }
}

impl<'b, K: Ord + Clone + 'static> Decisions<'b, K> {
    /// Creates an empty store. Every lookup initially returns pending.
    pub fn new(cx: &mut Ui<'b>) -> Self { Self(cx.keyed()) }

    /// Provide this store to typed permission rules in the subtree. Register
    /// actions inside the builder so they capture the same provider as the UI.
    pub fn provide<'c, V: IntoView<'c>>(self, build: impl FnOnce(&mut Ui<'c>) -> V + 'c) -> View<'c>
    where 'b: 'c {
        // SAFETY: like a provided environment cell, this handle is only
        // read by descendants of this scope and never exposed to callers.
        let store: Decisions<'static, K> = Decisions(unsafe { super::erase(self.0) });
        super::provide_with(Provider(store), move |cx| build(cx).into_view())
    }

    /// A reusable rule for `access`, controls and authorized actions.
    pub fn for_key<'c>(self, key: K) -> impl Fn(&Ctx<'c>) -> Decision + Clone + 'c where 'b: 'c {
        move |cx| self.decision(cx, &key)
    }

    /// Reads one request's decision. An absent or in-flight request is pending.
    pub fn decision<'c>(self, cx: &Ctx<'c>, key: &K) -> Decision where 'b: 'c {
        match cx.get(self.0, key) {
            Some(Entry::Decided(decision)) => *decision,
            _ => Decision::Pending,
        }
    }

    /// Begins a check and withdraws any previous decision for this key.
    pub fn begin<'c>(self, cx: &mut Ctx<'c>, key: K) -> Check<K> where 'b: 'c {
        let ticket = Arc::new(());
        cx.insert(self.0, key.clone(), Entry::Checking(ticket.clone()));
        Check { key, ticket }
    }

    /// Publishes a final result for the current check. Returns false for a
    /// superseded, invalidated or foreign check, or for a pending result.
    pub fn resolve<'c>(self, cx: &mut Ctx<'c>, check: Check<K>, decision: Decision) -> bool where 'b: 'c {
        if decision == Decision::Pending { return false; }
        let current = cx.get(self.0, &check.key);
        if !matches!(current, Some(Entry::Checking(ticket)) if Arc::ptr_eq(ticket, &check.ticket)) { return false; }
        cx.insert(self.0, check.key, Entry::Decided(decision));
        true
    }

    /// Withdraws the decision and invalidates any in-flight check for `key`.
    pub fn invalidate<'c>(self, cx: &mut Ctx<'c>, key: &K) where 'b: 'c { cx.remove(self.0, key); }
}
