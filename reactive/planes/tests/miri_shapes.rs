//! Small runs for Miri: models' split borrows, chains, rows, panics.
#![allow(clippy::all)]
use craft_planes::*;
use std::panic::{AssertUnwindSafe, catch_unwind};
#[derive(PartialEq, Clone, Debug, Default, Model)]
pub struct Inner { pub x: String, pub flag: bool }
#[derive(PartialEq, Clone, Debug, Default, Model)]
pub struct Rec { pub a: Vec<i64>, #[model] pub inner: Inner, pub name: String }

#[test]
fn fields_of_a_model_entry_and_writable() {
    root(|cx| {
        let rows = cx.keyed::<u32, Rec>();
        for k in 0..3 { cx.insert(rows, k, Rec { a: vec![k as i64], name: k.to_string(), ..Default::default() }); }
        let sum = rows.incremental_iter().map(|_, _, v| v.a.iter().sum::<i64>()).sum(cx);
        let names = rows.incremental_iter().sort_by(|a: &Rec, b: &Rec| b.name.cmp(&a.name)).map(|_, _, v| v.name.clone()).collect(cx);
        let same = rows.incremental_iter().filter(|_, _, v| !v.inner.flag).collect(cx);
        let c = cx.cells_of(rows, &1);
        let d = cx.derive(move |cx| format!("{}{}", cx[c.name], cx[c.inner.x]));
        for step in 0..4 {
            let _ = (cx[sum], cx[names].len(), cx.iter(same).count(), cx[d].len());
            let mut f = cx.fields(c);
            f.a.push(step);
            f.name.push('!');
            let a: &mut Vec<i64> = &mut *f.a; let n: &mut String = &mut *f.name; n.push('?'); a.push(7);
            cx[c.inner.x].push('x');
            cx[c.inner.flag] = step % 2 == 0;
            cx.get_mut(rows, &2).unwrap().a.push(1);
            cx.update_keys(rows, &[0, 1, 1, 7], |_, v| v.a.push(2));
            assert_eq!(cx[sum], (0..3).map(|k| cx.get(rows, &k).unwrap().a.iter().sum::<i64>()).sum());
            assert_eq!(cx[d], format!("{}{}", cx.get(rows, &1).unwrap().name, cx.get(rows, &1).unwrap().inner.x));
        }
        cx.remove(rows, &0); cx.insert(rows, 9, Rec::default()); cx.insert(rows, 1, Rec::default());
        assert_eq!(cx[d], "");
        let _ = (cx[sum], cx[names].len(), cx.iter(same).count());
        let m = cx.model(Rec::default());
        let e = cx.derive(move |cx| cx[m.name].len() + cx[m.inner.x].len());
        assert_eq!(cx[e], 0);
        { let mut f = cx.fields(m); let a = &mut *f.a; f.name.push('a'); a.push(1); }
        assert_eq!(cx[e], 1);
    });
}

#[test]
fn rows_and_bindings() {
    root(|cx| {
        let rows = cx.keyed::<u32, String>();
        for k in 0..4 { cx.insert(rows, k, k.to_string()); }
        let table = cx.row_table();
        let site = cx.site::<String, Vec<String>>(table, false, move |cx, row, _| cx.get(rows, &(row % 4)).cloned().unwrap_or_default(), |_, d, v| d.push(v.clone()));
        let kept = cx.site::<String, Vec<String>>(table, true, move |cx, row, _| cx.get(rows, &(row % 4)).cloned().unwrap_or_default(), |_, d, v| d.push(v.clone()));
        let made: Vec<u32> = (0..6).map(|k| { let r = cx.add_row(table, |cx| { let _ = cx.get(rows, &(k % 4)); }); cx.put_member(site, r, vec![]); cx.put_member(kept, r, vec![]); r }).collect();
        cx.insert(rows, 1, "z".into()); cx.flush();
        cx.rekey_row(table, made[2], |cx| { let _ = cx.get(rows, &3); });
        cx.end_row(table, made[1]);
        cx.insert(rows, 3, "y".into()); cx.remove(rows, &2); cx.flush();
        let bf = cx.bindings::<String, Vec<String>>(|_, d, v| d.push(v.clone()));
        let sh = cx.share::<String, Vec<String>>(bf, move |cx, d| format!("{}{}", d.len(), cx.get(rows, &1).cloned().unwrap_or_default()));
        let a = cx.bind_shared(sh, vec![]); let _b = cx.bind(bf, vec![], move |cx| cx.get(rows, &1).cloned().unwrap_or_default());
        cx.unshare(sh); cx.insert(rows, 1, "q".into()); cx.flush(); cx.dispose(a); cx.flush();
    });
}

#[test]
fn collections_maps_and_choices() {
    root(|cx| {
        let rows = cx.keyed::<String, Box<u32>>();
        let pick = cx.input(1u32);
        let kept = rows.incremental_iter().filter(move |cx, _, v| **v >= cx[pick]).collect(cx);
        let m = cx.map(kept, |_, _, v| Box::new(**v * 2));
        let total = m.incremental_iter().fold(cx, Box::new(0), |a, b| Box::new(**a + **b));
        let best = m.incremental_iter().max(cx);
        let mem = cx.members(move |cx| cx.iter(kept).map(|e| e.0.clone()).collect::<std::collections::BTreeSet<_>>());
        let w = cx.which(move |cx| cx.iter(kept).map(|e| e.0.clone()).max().unwrap_or_default());
        let asks: Vec<_> = (0..4).map(|k| { let k = format!("k{k}"); cx.derive(move |cx| (mem.is(cx, &k), w.is(cx, &k), cx.get(kept, &k).cloned())) }).collect();
        let mut since = 0;
        for i in 0..24u32 {
            let k = format!("k{}", i * 7 % 11);
            if i % 3 == 2 { cx.remove(rows, &k); } else { cx.insert(rows, k, Box::new(i % 5)); }
            if i % 4 == 0 { cx[pick] = i % 3; }
            let want: u32 = cx.iter(rows).filter(|e| **e.1 >= cx[pick]).map(|e| **e.1 * 2).sum();
            assert_eq!(*cx[total], want);
            let _ = cx[best].is_some();
            for a in &asks { let _ = &cx[*a]; }
            since = cx.changed_since(rows, since).1;
        }
    });
}

thread_local!(static ARMED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
#[derive(PartialEq, Clone, Debug, PartialOrd, Eq, Ord, Default)]
struct P(Box<u32>);
impl Drop for P { fn drop(&mut self) { if !std::thread::panicking() && ARMED.replace(false) { panic!("drop") } } }
#[test]
fn panicking_drops() {
    root(|cx| {
        let rows = cx.keyed::<P, P>();
        let f = cx.family(|_: &Cx, k: &P| k.clone());
        let c = rows.incremental_iter().collect(cx);
        let s = cx.state::<P>();
        for i in 0..20u32 {
            let p = |n: u32| P(Box::new(n));
            let (k, v) = (p(i % 5), p(i));
            ARMED.set(i % 2 == 0);
            let _ = catch_unwind(AssertUnwindSafe(|| match i % 6 { 0 | 1 => cx.insert(rows, k, v), 2 => { cx.remove(rows, &k); } 3 => { let _ = cx.at(f, &k); } 4 => cx.set(s, k), _ => { cx.forget(f, &k); } }));
            let _ = catch_unwind(AssertUnwindSafe(|| cx.iter(c).count()));
            ARMED.set(false);
            assert_eq!(cx.iter(c).count(), cx.iter(rows).count());
            for n in 0..5 { assert_eq!(*cx.at(f, &p(n)).0, n); }
        }
    });
}
