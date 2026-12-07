//! What the host changes under the app: preferences, values set from
//! outside (`HostCell`), the window's theme and the formatting region. Each
//! is an [`Env`] key with a version, a cell of the root: a rule that reads
//! the value tracks its version ([`track`]); a change counts it,
//! app-wide ([`changed`]), and each window's next settle pass bumps the
//! versions of what changed since its last one, in one transaction
//! ([`apply`]).

#[allow(unused_imports)]
use super::*;

/// A value the host changes under the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Env {
    /// A preference was chosen (`env::Pref`).
    Prefs,
    /// A `HostCell` was set.
    Host,
    /// The window's theme (`env::set(env::Theme, ..)`).
    Theme,
    /// The formatting region (`env::set(env::Region, ..)`).
    Region,
    /// The locale, the layout defaults or reduced motion.
    Settings,
    /// An app's own environment value (`craft_ui::env::set`).
    App,
}

const COUNT: usize = 6;

crate::local::ui_local! {
    /// How many times each value changed: app-wide, shared by every window.
    static CHANGES: core::cell::Cell<[u64; COUNT]> = core::cell::Cell::new([0; COUNT]);
}

crate::local::window_local! {
    /// How many of those changes this window's versions have taken in.
    static SEEN: core::cell::Cell<[u64; COUNT]> = core::cell::Cell::new([0; COUNT]);
}

crate::local::window_local! {
    static VERSIONS: core::cell::Cell<[Option<NonNull<Input<'static, u64>>>; COUNT]> = core::cell::Cell::new([None; COUNT]);
}

/// The versions, made with the root.
pub(super) fn install(root: &mut Ctx<'_>) {
    let versions = core::array::from_fn(|_| Some(NonNull::from(root.input(0u64))));
    VERSIONS.with(|v| v.set(versions));
    SEEN.with(|s| s.set(CHANGES.with(|c| c.get())));
}

/// `env` changed: rules reading it, in every window, run again on that
/// window's next settle pass.
pub(crate) fn changed(env: Env) {
    CHANGES.with(|c| { let mut n = c.get(); n[env as usize] += 1; c.set(n); });
}

/// Reads `env`'s version: the rule follows its changes. An effect that
/// resolves against `env` in its apply returns it, so a change applies
/// (effects skip equal results).
pub(crate) fn track(cx: &Ctx<'_>, env: Env) -> u64 {
    match VERSIONS.with(|v| v.get())[env as usize] {
        // SAFETY: a cell of the root, which outlives every rule and is never
        // freed before it.
        Some(version) => cx[unsafe { version.as_ref() }],
        None => 0,
    }
}

/// Bumps the versions of what changed, in one transaction.
pub(super) fn apply() {
    let changes = CHANGES.with(|c| c.get());
    let seen = SEEN.with(|s| s.replace(changes));
    let due: [bool; COUNT] = core::array::from_fn(|i| changes[i] != seen[i]);
    if !due.contains(&true) { return; }
    let versions = VERSIONS.with(|v| v.get());
    with_root(|cx| cx.transaction(|cx| {
        for (i, version) in versions.iter().enumerate() {
            if due[i] && let Some(version) = version {
                // SAFETY: as in `track`.
                let v = unsafe { version.as_ref() };
                cx[v] += 1;
            }
        }
    }));
}
