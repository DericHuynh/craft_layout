//! Probe (ignored): what each structural edit on a long column costs the
//! layout engine. `P4_EDIT` picks the edit, `P4_N` how many, `P4_ROWS` the
//! column's length. Prints each solve's stats.
use craft_layout::*;

fn row() -> LayoutParams {
    LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(20.0)), ..LayoutParams::DEFAULT }
}

#[test]
#[ignore]
fn probe() {
    let rows: usize = std::env::var("P4_ROWS").ok().and_then(|v| v.parse().ok()).unwrap_or(10_000);
    let n: usize = std::env::var("P4_N").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    let edit = std::env::var("P4_EDIT").unwrap_or_else(|_| "append".into());
    let window = Xy::new(800.0, 600.0);
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        size: Xy::new(Size::Fill, Size::Fill),
        children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 0.0, lines: None },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let column = tree.add_node(&root, LayoutParams {
        size: Xy::new(Size::Fill, Size::FitContent),
        children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 0.0, lines: None },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let column = NodeId::from(column);
    let mut kids: Vec<ChildId> = (0..rows).map(|_| {
        let r = tree.add_node(&column, row()).unwrap();
        // A row holds a leaf, as a UI row holds its text.
        tree.add_node(&NodeId::from(r.clone()), LayoutParams { size: Xy::new(Size::Pixels(50.0), Size::Pixels(14.0)), ..LayoutParams::DEFAULT }).unwrap();
        r
    }).collect();
    let anchor = tree.add_node(&column, LayoutParams { size: Xy::new(Size::Pixels(0.0), Size::Pixels(0.0)), ..LayoutParams::DEFAULT }).unwrap();
    println!("first {:?}", tree.solve_layout(window).unwrap());
    if n > 0 { println!("idle {:?}", tree.solve_layout(window).unwrap()); }
    for i in 0..n {
        match edit.as_str() {
            "append" => { kids.push(tree.add_node(&column, row()).unwrap()); }
            "append_subtree" => { let r = tree.add_node(&column, row()).unwrap(); tree.add_node(&NodeId::from(r.clone()), row()).unwrap(); kids.push(r); }
            "insert_before_anchor" => { let r = tree.add_node(&column, row()).unwrap(); tree.add_node(&NodeId::from(r.clone()), row()).unwrap(); tree.move_node(&r, Destination::Before(&anchor)).unwrap(); kids.push(r); }
            "insert_middle" => { let r = tree.add_node(&column, row()).unwrap(); let at = kids[rows / 2 + i].clone(); tree.move_node(&r, Destination::Before(&at)).unwrap(); kids.push(r); }
            "remove_middle" => { let r = kids.remove(rows / 2); tree.remove(&r).unwrap(); }
            "remove_last" => { let r = kids.pop().unwrap(); tree.remove(&r).unwrap(); }
            "move_front" => { let r = kids[rows - 1 - i].clone(); let to = kids[1].clone(); tree.move_node(&r, Destination::Before(&to)).unwrap(); }
            "resize" => { tree.update_node_params(&kids[rows / 2], LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(21.0 + i as f32)), ..LayoutParams::DEFAULT }).unwrap(); }
            other => panic!("unknown edit {other}"),
        }
        println!("{edit} {:?}", tree.solve_layout(window).unwrap());
    }
}
