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
    /// A preference was chosen (`condition::choose_pref`).
    Prefs,
    /// A `HostCell` was set.
    Host,
    /// The window's theme (`theme::set_theme`).
    Theme,
    /// The formatting region (`intl::set_region`).
    Region,
}

const COUNT: usize = 4;

crate::local::ui_local! {
    static VERSIONS: core::cell::Cell<[Option<NonNull<Input<'static, u64>>>; COUNT]> = core::cell::Cell::new([None; COUNT]);
    /// How many times each value changed: app-wide, shared by every window.
    static CHANGES: core::cell::Cell<[u64; COUNT]> = core::cell::Cell::new([0; COUNT]);
    /// How many of those changes this window's versions have taken in.
    static SEEN: core::cell::Cell<[u64; COUNT]> = core::cell::Cell::new([0; COUNT]);
}

/// The versions, made with the root.
pub(super) fn install(root: &mut Ctx) {
    let versions = core::array::from_fn(|_| Some(NonNull::from(root.input(0u64))));
    VERSIONS.with(|v| v.set(versions));
    SEEN.with(|s| s.set(CHANGES.with(|c| c.get())));
}

/// `env` changed: rules reading it, in every window, run again on that
/// window's next settle pass.
pub(crate) fn changed(env: Env) {
    CHANGES.with(|c| { let mut n = c.get(); n[env as usize] += 1; c.set(n); });
}

/// Reads `env`'s version: the rule follows its changes.
pub(crate) fn track(cx: &Ctx, env: Env) {
    if let Some(version) = VERSIONS.with(|v| v.get())[env as usize] {
        // SAFETY: a cell of the root, which outlives every rule and is never
        // freed before it.
        let _ = cx[unsafe { version.as_ref() }];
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

/// One window's versions (`root::Saved`).
pub(crate) struct Saved { versions: [Option<NonNull<Input<'static, u64>>>; COUNT], seen: [u64; COUNT] }

pub(super) fn save() -> Saved {
    let changes = CHANGES.with(|c| c.get());
    Saved { versions: VERSIONS.with(|v| v.replace([None; COUNT])), seen: SEEN.with(|s| s.replace(changes)) }
}

/// A window coming back takes in what changed while it was away on its
/// next pass.
pub(super) fn restore(s: Saved) {
    VERSIONS.with(|v| v.set(s.versions));
    SEEN.with(|seen| seen.set(s.seen));
}
