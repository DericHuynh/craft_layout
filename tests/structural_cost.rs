//! Probe (ignored): what each structural edit on a long column costs the
//! layout engine. `P4_EDIT` picks the edit, `P4_N` how many, `P4_ROWS` the
//! column's length. Prints each solve's stats.
use craft_layout::*;

fn row() -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(20))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }
}

#[test]
#[ignore]
fn probe() {
    let rows: usize = std::env::var("P4_ROWS").ok().and_then(|v| v.parse().ok()).unwrap_or(10_000);
    let n: usize = std::env::var("P4_N").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    let edit = std::env::var("P4_EDIT").unwrap_or_else(|_| "append".into());
    let window = Xy::new(Lu::px(800), Lu::px(600));
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Fill), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let column = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let column = NodeId::from(column);
    let mut kids: Vec<ChildId> = (0..rows).map(|_| {
        let r = tree.add_node(&column, row()).unwrap();
        // A row holds a leaf, as a UI row holds its text.
        tree.add_node(&NodeId::from(r.clone()), LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(50)), Size::Pixels(Lu::px(14))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
        r
    }).collect();
    let anchor = tree.add_node(&column, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::ZERO), Size::Pixels(Lu::ZERO)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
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
            "resize" => { tree.update_node_params(&kids[rows / 2], LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(21) + Lu::px(i as i32))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap(); }
            other => panic!("unknown edit {other}"),
        }
        println!("{edit} {:?}", tree.solve_layout(window).unwrap());
    }
}
