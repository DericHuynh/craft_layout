//! `trace` gives the cells read, each once, however many and however often.
use craft_planes::root;

#[test]
fn a_cell_read_twice_is_one_cell() {
    root(|cx| {
        let cells: Vec<_> = (0..100u64).map(|i| cx.input(i)).collect();
        for n in [1usize, 3, 10, 100] {
            let read = cells.clone();
            let twice = move |cx: &craft_planes::Cx| (0..2).map(|_| read[..n].iter().map(|&c| cx[c]).sum::<u64>()).sum::<u64>();
            let (_, trace) = cx.trace(&twice);
            assert_eq!(trace.len(), n);
            // The dependencies a rule with the same code has.
            let rule = cx.derive(twice);
            let _ = cx[rule];
            assert_eq!(cx.dependencies(rule), trace);
        }
    });
}
