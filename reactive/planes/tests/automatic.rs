//! Source saves, including multi-file failures, against actual graph slots.
#![cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]

use craft_planes::{
    hot::{AutoWatcher, Edit, StaticNode},
    root,
};
use std::{fs, time::Duration};

const SOURCE: &str = r#"
#[view]
fn view(cx: &mut rx::Ui) {
    let amount = cx.derive(move |cx| cx[units].checked_mul(5u64)?.checked_add(cx[fee]));
    let done = cx.derive(move |cx| cx[rows].iter().filter(|row| row.done).count());
    rx::row().gap_2().child(content)
}
"#;
const OTHER: &str = "fn helper()->u32 { 42 }";
fn original() -> Edit {
    Edit::Affine {
        factor: 5,
        swap: true,
        add: true,
    }
}

#[test]
fn updates_are_complete_per_graph_and_bound_to_live_instances() {
    let dir = std::env::temp_dir().join(format!("craft-auto-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let root_dir = dir.to_str().unwrap();
    let view = dir.join("view.rs");
    let helper = dir.join("helper.rs");
    fs::write(&view, SOURCE).unwrap();
    fs::write(&helper, OTHER).unwrap();
    let files = [("view.rs", SOURCE), ("helper.rs", OTHER)];
    let watcher = AutoWatcher::start(root_dir, &files).unwrap();
    assert!(AutoWatcher::start(root_dir, &files).is_err());
    let edited = SOURCE
        .replace(
            "cx[units].checked_mul(5u64)?.checked_add(cx[fee])",
            "cx[fee].checked_mul(4u64)?.checked_sub(cx[units])",
        )
        .replace("row.done", "!row.done")
        .replace("row().gap_2()", "column().gap_4()")
        .replace(".child(content)", r#".child(content).child(rx::label(Text::data("a"))).child(rx::label(Text::untranslated("b")))"#);
    root(|cx| {
        let receive = || watcher.recv_timeout(Duration::from_secs(5)).unwrap();
        let (scope, retired) = cx.scope(|cx| cx.__auto(root_dir, "view.rs", "view", 0, original));
        let a = cx.__auto(root_dir, "view.rs", "view", 0, original);
        let b = cx.__auto(root_dir, "view.rs", "view", 0, original);
        let unrelated = cx.__auto(root_dir, "different.rs", "view", 0, original);
        let done = cx.__auto(root_dir, "view.rs", "view", 1, || Edit::Predicate(false));
        let axes = cx.__auto(root_dir, "view.rs", "view", 2, || Edit::Layout {
            row: true,
            gap: Some(2),
            children: vec![],
        });
        let sum = cx.derive(move |cx| cx[a].calculate(|| 10, || 3));
        assert_eq!(cx[sum], Some(25));
        assert_eq!(cx[retired], cx[b]);
        assert!(matches!(cx[axes], Edit::Layout { row: true, .. }));
        cx.dispose(scope);
        cx.transaction(|cx| {
            let tmp = dir.join("next");
            fs::write(&tmp, &edited).unwrap();
            fs::rename(tmp, &view).unwrap();
            receive().unwrap();
            cx.flush();
            assert_eq!(cx[sum], Some(25));
            assert!(!cx[done].test(false));
        });
        assert_eq!(cx[sum], Some(37));
        assert_eq!(cx[a], cx[b]);
        assert_eq!(cx[unrelated], original());
        assert!(cx[done].test(false));
        assert_eq!(
            cx[axes],
            Edit::Layout {
                row: false,
                gap: Some(4),
                children: vec![
                    StaticNode::Text("a".into()),
                    StaticNode::Untranslated("b".into())
                ]
            }
        );
        let late = cx.__auto(root_dir, "view.rs", "view", 0, original);
        assert_eq!(cx[late], cx[b]);
        fs::write(&helper, "fn helper()->u32 { 7 }").unwrap();
        assert!(receive().is_err());
        fs::write(&view, SOURCE).unwrap();
        assert!(receive().is_err());
        cx.flush();
        assert_eq!(
            cx[sum],
            Some(37),
            "partial undo leaked through another file's error"
        );
        fs::write(&helper, OTHER).unwrap();
        receive().unwrap();
        cx.flush();
        assert_eq!(cx[sum], Some(25));
        fs::write(&view, "#[view] fn broken(").unwrap();
        assert!(receive().is_err());
        fs::write(&view, edited).unwrap();
        receive().unwrap();
        cx.flush();
        assert_eq!(cx[sum], Some(37));
        drop(watcher);
        cx.flush();
        assert_eq!(cx[sum], Some(25));
    });
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_overflowing_product_skips_the_second_read_in_either_order() {
    let edit = |swap| Edit::Affine {
        factor: 2,
        swap,
        add: true,
    };
    assert_eq!(
        edit(false).calculate(|| u64::MAX, || panic!("extra dependency")),
        None
    );
    assert_eq!(
        edit(true).calculate(|| panic!("extra dependency"), || u64::MAX),
        None
    );
}
