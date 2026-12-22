use super::{Harness, TestApp, graph};
use crate::debug::Work;
use alloc::{boxed::Box, collections::BTreeSet, string::String, vec::Vec};
use core::fmt::Debug;

/// One element binding observed by the inspector.
#[derive(Debug)]
pub struct BindingUpdate {
    /// Stable identity of the mounted element.
    pub element: u64,
    /// The part computed, e.g. text or style.
    pub property: &'static str,
    /// Actual evaluations during the interaction.
    pub runs: u64,
    /// Last direct dependencies as pairs of family and slot.
    pub sources: Vec<(u32, u32)>,
}

/// End-to-end observations across one interaction and its checked frame.
/// Mounted and removed elements compare the two endpoints by generation,
/// so equal-sized replacements are visible. Short-lived intermediate nodes
/// that exist at neither endpoint are excluded.
#[derive(Debug)]
pub struct UpdateTrace {
    /// New attached elements, including hidden ones.
    pub mounted: usize,
    /// Removed elements.
    pub unmounted: usize,
    /// Engine counters for this interval.
    pub work: Work,
    /// Watches that changed, with their old and new debug values.
    pub changed: Vec<(&'static str, String, String)>,
    /// Watches whose debug values stayed equal.
    pub unchanged: Vec<&'static str>,
    /// Direct binding observations on surviving and newly mounted
    /// elements, when built with the inspector feature.
    pub recomputed: Vec<BindingUpdate>,
}

struct Snapshot {
    attached: BTreeSet<u64>,
    work: Work,
    watches: Vec<String>,
    bindings: Vec<BindingUpdate>,
}

impl TestApp {
    /// Track a named value in subsequent traces. The callback is a read-only
    /// observation of the harness, e.g. `|h| h.bounds(id).width`.
    pub fn watch<T: Debug>(&mut self, name: &'static str, read: impl Fn(&Harness) -> T + 'static) {
        assert!(
            !self.watches.iter().any(|(key, _)| *key == name),
            "duplicate watch {name}"
        );
        self.watches
            .push((name, Box::new(move |h| format!("{:?}", read(h)))));
    }

    fn snapshot(&mut self) -> Snapshot {
        let h = self
            .web
            .as_mut()
            .expect("mount a view before tracing")
            .harness();
        h.enter_window();
        crate::app::settle();
        let watches = self.watches.iter().map(|(_, read)| read(h)).collect();
        h.enter_window();
        graph::with(|g| {
            let mut stack = vec![g.elements().root()];
            let mut attached = BTreeSet::new();
            let bindings = Vec::new();
            #[cfg(feature = "inspector")]
            let mut bindings = bindings;
            while let Some(el) = stack.pop() {
                attached.insert(el.id());
                stack.extend(g.elements().children(el));
                #[cfg(feature = "inspector")]
                if let Some(observations) = g.tools.bindings.as_ref().and_then(|t| t.get(&el)) {
                    bindings.extend(observations.iter().map(|o| o.snapshot(el.id())));
                }
            }
            Snapshot {
                attached,
                work: g.tools.work,
                watches,
                bindings,
            }
        })
        .expect("missing graph")
    }

    /// Measure one interaction. Does not consume the harness work counters
    /// or toggle update flashes. Leave the window mounted and avoid resetting
    /// counters with Harness::work inside the callback.
    pub fn trace_updates(&mut self, interact: impl FnOnce(&mut Self)) -> UpdateTrace {
        self.expect_valid_frames();
        let before = self.snapshot();
        interact(self);
        self.expect_valid_frames();
        let after = self.snapshot();
        let mut changed = Vec::new();
        let mut unchanged = Vec::new();
        assert_eq!(
            before.watches.len(),
            after.watches.len(),
            "watch set changed while tracing"
        );
        for ((name, _), (old, new)) in self
            .watches
            .iter()
            .zip(before.watches.into_iter().zip(after.watches))
        {
            if old == new {
                unchanged.push(*name);
            } else {
                changed.push((*name, old, new));
            }
        }
        // Each element may have several bindings of the same kind. Match
        // them by registration order within the stable element identity.
        let mut previous = alloc::collections::BTreeMap::new();
        for b in before.bindings.into_iter().rev() {
            previous
                .entry((b.element, b.property))
                .or_insert_with(Vec::new)
                .push(b.runs);
        }
        let recomputed = after
            .bindings
            .into_iter()
            .filter_map(|mut b| {
                b.runs -= previous
                    .get_mut(&(b.element, b.property))
                    .and_then(Vec::pop)
                    .unwrap_or(0);
                (b.runs > 0).then_some(b)
            })
            .collect();
        UpdateTrace {
            mounted: after.attached.difference(&before.attached).count(),
            unmounted: before.attached.difference(&after.attached).count(),
            work: Work {
                layout: after.work.layout - before.work.layout,
                painted: after.work.painted - before.work.painted,
                reused: after.work.reused - before.work.reused,
            },
            changed,
            unchanged,
            recomputed,
        }
    }
}
