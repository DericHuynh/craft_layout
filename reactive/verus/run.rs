//! Compiles the verified examples against the engine and runs them.
#[path = "spec.rs"]
pub mod spec;
pub mod todo;
pub mod tree;

fn main() {
    let label = craft_reactive::root(|raw| {
        let mut cx = spec::Cx { cx: raw };
        let t = todo::build(&mut cx, vec![false, true, false]);
        assert_eq!(*cx.read(t.remaining), 2);
        assert_eq!(*cx.read(t.label), 2);
        cx.set(t.show_done, true);
        let all = *cx.read(t.label);
        cx.cx[t.done.h].push(false);
        assert_eq!(*cx.read(t.remaining), 3);
        (all, *cx.read(t.label))
    });
    assert_eq!(label, (3, 4));
    let depths = craft_reactive::root(|raw| {
        let mut cx = spec::Cx { cx: raw };
        let parent = cx.keyed();
        for (n, p) in [(2u32, 1u32), (3, 2), (4, 2), (5, 9)] { cx.insert(parent, n, p); }
        let depth = tree::depths(&mut cx, parent);
        let first = [2, 3, 4, 5].map(|n| *cx.at(depth, &n));
        cx.insert(parent, 4, 3);
        (first, [2, 3, 4, 5].map(|n| *cx.at(depth, &n)))
    });
    assert_eq!(depths, ([1, 2, 2, 0], [1, 2, 3, 0]), "5's parent 9 has a higher key: treated as a root");
    let open = craft_reactive::root(|raw| {
        let mut cx = spec::Cx { cx: raw };
        let tasks = cx.keyed();
        for (id, done) in [(1u32, false), (2, true), (3, false)] { cx.insert(tasks, id, done); }
        let open = todo::open_count(&mut cx, tasks);
        let grouped = todo::first_open(&mut cx, tasks);
        let mapped = todo::open_tasks(&mut cx, tasks);
        let before = *cx.read(mapped);
        cx.remove(tasks, &1);
        (*cx.read(open), *cx.read(grouped), before, *cx.read(mapped))
    });
    assert_eq!(open, (1, false, true, false), "task 1 was removed");
    println!("examples ok");
}
