#![cfg(feature = "diagnostics")]

use craft_planes::{Cx, DependencyState, Model, fresh, root};

#[test]
fn follows_actual_edges_without_running_or_subscribing() {
    root(|cx| {
        let use_a = cx.input(true);
        let a = cx.input(2);
        let b = cx.input(7);
        let hidden = cx.input(4);
        cx.label(a, "branch a");
        let chosen = cx.derive(move |cx| if cx[use_a] { cx[a] } else { cx[b] });
        let total = cx.derive(move |cx| cx[chosen] + cx.untrack(|cx| cx[hidden]));
        cx.label(total, "total");
        let lazy = cx.explain(total);
        assert_eq!(lazy.nodes.len(), 1);
        assert_eq!(lazy.nodes[&lazy.target].state, DependencyState::Dirty);
        assert!(!cx.is_observed(a));

        assert_eq!(cx[total], 6);
        let (before, reads) = cx.trace(|cx| cx.explain(total));
        assert!(reads.is_empty());
        assert_eq!(
            before.path_to(cx.cell_id(a)).unwrap(),
            [cx.cell_id(total), cx.cell_id(chosen), cx.cell_id(a)]
        );
        assert_eq!(before.path_to(cx.cell_id(hidden)), None);
        assert_eq!(before.path_to(cx.cell_id(b)), None);
        assert_eq!(before.nodes.len(), 4);
        assert!(before.to_string().contains("branch a"));
        assert!(before.to_string().contains("total"));

        cx.set(use_a, false);
        let dirty = cx.explain(total);
        assert_eq!(dirty.nodes[&dirty.target].state, DependencyState::Check);
        assert_eq!(
            dirty.nodes[&cx.cell_id(chosen)].state,
            DependencyState::Dirty
        );
        assert_eq!(cx[total], 11);
        let after = cx.explain(total);
        assert!(after.path_to(cx.cell_id(a)).is_none());
        assert!(after.path_to(cx.cell_id(b)).is_some());
        assert!(before.path_to(cx.cell_id(a)).is_some(), "owned snapshot");
    });
}

#[test]
fn reports_equality_cutoffs_and_creation_sites_including_effects() {
    fresh(|cx| {
        let a_line = line!() + 1;
        let a = cx.input(4_u32);
        let parity_line = line!() + 1;
        let parity = cx.derive(move |cx| cx[a] % 2);
        let effect_line = line!() + 1;
        let paint = cx.effect(move |cx| cx[parity], |_, _| {});
        cx.label(paint, "paint");
        cx.flush();

        let start = cx.checkpoint();
        cx.set(a, 4);
        assert!(
            cx.explain_since(paint, start)
                .nodes
                .values()
                .all(|n| n.changed == Some(false))
        );
        cx.set(a, 6);
        cx.flush();
        let report = cx.explain_since(paint, start);
        for (id, line, changed) in [
            (cx.cell_id(a), a_line, true),
            (cx.cell_id(parity), parity_line, false),
            (cx.cell_id(paint), effect_line, false),
        ] {
            let node = &report.nodes[&id];
            let site = node.created_at.unwrap();
            assert_eq!((site.file(), site.line()), (file!(), line));
            assert_eq!(node.changed, Some(changed));
        }

        let later = cx.checkpoint();
        cx.set(a, 7);
        cx.flush();
        let report = cx.explain_since(paint, later);
        assert!(report.nodes.values().all(|n| n.changed == Some(true)));
        assert!(report.to_string().contains("paint Clean changed"));
    });
}

#[derive(Model)]
struct Profile {
    enabled: bool,
    quota: u32,
}

#[derive(Model)]
struct Account {
    name: String,
    #[model]
    profile: Profile,
    age: u32,
}

#[test]
fn names_nested_model_fields_and_omits_unrelated_edits() {
    root(|cx| {
        let creation = line!() + 1;
        let account = cx.model(Account {
            name: "private name".into(),
            profile: Profile {
                enabled: true,
                quota: 11,
            },
            age: 30,
        });
        let quota = account.profile.quota;
        let summary = cx.derive(move |cx| cx[quota] + cx[account.age]);
        assert_eq!(cx[summary], 41);
        let start = cx.checkpoint();
        cx[account.profile.enabled] = false;
        let report = cx.explain_since(summary, start);
        let node = &report.nodes[&cx.cell_id(quota)];
        assert_eq!(node.name.as_deref(), Some("Account.profile.quota"));
        assert_eq!(node.created_at.unwrap().line(), creation);
        assert!(report.to_string().contains("Account.age"));
        assert!(!report.to_string().contains("private name"));
        assert!(report.nodes.values().all(|n| n.changed == Some(false)));
        cx.set(quota, 12);
        let report = cx.explain_since(summary, start);
        assert_eq!(report.nodes[&cx.cell_id(quota)].changed, Some(true));
        assert_eq!(report.nodes[&report.target].state, DependencyState::Dirty);
    });
}

#[test]
fn reused_slot_does_not_inherit_a_label_or_change_record() {
    root(|cx| {
        let start = cx.checkpoint();
        let (scope, old) = cx.scope(|cx| {
            let old = cx.input(1_u32);
            cx.label(old, "removed");
            cx.set(old, 2);
            cx.cell_id(old)
        });
        cx.dispose(scope);
        let new = cx.input(9_u32);
        assert_eq!(cx.cell_id(new), old);
        let report = cx.explain_since(new, start);
        assert_eq!(report.nodes[&old].name, None);
        assert_eq!(report.nodes[&old].changed, Some(false));
    });
}

#[test]
#[should_panic(expected = "checkpoint belongs to another graph")]
fn cannot_mix_graphs() {
    let other = Cx::<craft_planes::Local>::new().checkpoint();
    root(|cx| {
        let a = cx.input(1);
        cx.explain_since(a, other);
    });
}

#[test]
#[should_panic(expected = "disposed effect")]
fn disposed_effect_cannot_be_mistaken_for_new_effect() {
    root(|cx| {
        let make = |cx: &mut Cx| cx.effect(|_| true, |_, _| {});
        let old = make(cx);
        cx.dispose(old);
        let _new = make(cx);
        cx.explain(old);
    });
}

#[test]
fn a_collection_fold_can_be_named_and_observed_across_edits() {
    root(|cx| {
        let rows = cx.keyed::<u32, u32>();
        cx.insert(rows, 0, 8);
        let total = rows.incremental_iter().sum(cx);
        cx.label(total, "invoice total");
        assert_eq!(cx[total], 8);
        let start = cx.checkpoint();
        cx.insert(rows, 0, 12);
        assert_eq!(cx[total], 12);
        let report = cx.explain_since(total, start);
        assert_eq!(report.nodes[&report.target].changed, Some(true));
        assert_eq!(
            report.nodes[&report.target].name.as_deref(),
            Some("invoice total")
        );
    });
}

#[test]
fn overlapping_paths_keep_all_edges_but_visit_each_cell_once() {
    root(|cx| {
        let original = cx.input(5);
        let first = cx.derive(move |cx| cx[original] + 1);
        let second = cx.derive(move |cx| cx[first] + 1);
        let total = cx.derive(move |cx| cx[second] + cx[original]);
        assert_eq!(cx[total], 12);
        let report = cx.explain(total);
        assert_eq!(report.nodes.len(), 4);
        assert_eq!(report.nodes[&report.target].sources.len(), 2);
        assert_eq!(
            report.path_to(cx.cell_id(original)).unwrap(),
            [report.target, cx.cell_id(original)]
        );
        assert_eq!(
            report.nodes[&cx.cell_id(first)].sources,
            [cx.cell_id(original)]
        );
    });
}

#[cfg(feature = "std")]
#[test]
fn parallel_effects_record_changes_and_preserve_cutoffs_across_blocks() {
    craft_planes::__always_on_threads();
    craft_planes::root_shared(|cx| {
        let source = cx.input(1_u32);
        let effects: Vec<_> = (0..512)
            .map(|i| cx.effect(move |cx| cx[source] * (i % 2), |_, _| {}))
            .collect();
        cx.settle_on(4);
        cx.flush();
        let before = cx.checkpoint();
        cx.set(source, 3);
        cx.settle_on(4);
        cx.flush();
        for (i, effect) in effects.into_iter().enumerate() {
            let report = cx.explain_since(effect, before);
            assert_eq!(report.nodes[&report.target].changed, Some(i % 2 == 1));
            assert_eq!(report.nodes[&cx.cell_id(source)].changed, Some(true));
        }
    });
}

#[cfg(feature = "std")]
#[test]
fn parallel_rules_can_discover_entry_models_then_share_their_fields() {
    craft_planes::root_shared(|cx| {
        let accounts = cx.keyed::<u32, Profile>();
        for i in 0..8 {
            cx.insert(
                accounts,
                i,
                Profile {
                    enabled: true,
                    quota: i,
                },
            );
        }
        let _first = cx.cells_of(accounts, &0);
        let reads: Vec<_> = (0..512)
            .map(|i| cx.derive(move |cx| cx[cx.cells_of(accounts, &(i % 8)).quota]))
            .collect();
        cx.__settle_with(4, 1);
        for (i, read) in reads.iter().copied().enumerate() {
            assert_eq!(cx[read], (i % 8) as u32);
            let report = cx.explain(read);
            assert!(
                report
                    .nodes
                    .values()
                    .any(|n| n.name.as_deref() == Some("Profile.quota"))
            );
        }
        let cell = cx.cells_of(accounts, &7).quota;
        cx.set(cell, 39);
        cx.__settle_with(4, 1);
        for &read in reads.iter().skip(7).step_by(8) {
            assert_eq!(cx[read], 39);
        }
    });
}
