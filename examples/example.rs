use craft_layout::*;

fn stack(axis: Axis, spacing: Lu, padding: Lu) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { padding: Xy::new([padding, padding], [padding, padding]), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { arrange: Arrange::Start, axis, spacing, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }
}

fn text(size: Xy<Size>) -> LayoutParams {
    LayoutParams { rules: BoxRules { size, ..LayoutParams::DEFAULT.rules }, measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure }, ..LayoutParams::DEFAULT }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree: LayoutTree<&str> = LayoutTree::new();
    let root = tree.root();

    let hstack = tree.add_node(&root, stack(Axis::X, Lu::px(15), Lu::px(15)))?;
    tree.add_node(&hstack, LayoutParams { rules: BoxRules { size: Xy::new(Size::AspectRatio(Factor::HALF), Size::Fill), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT })?;

    let vstack = tree.add_node(&hstack, stack(Axis::Y, Lu::ZERO, Lu::px(12)))?;
    tree.add_node_with_context(&vstack, text(Xy::new(Size::FitContent, Size::FitContent)), "Single line text")?;
    tree.add_node_with_context(&vstack, text(Xy::new(Size::Fill, Size::FitContent)), "Paragraph with wrapping text. The height depends on the width. Paragraph with wrapping text. The height depends on the width. Paragraph with wrapping text. The height depends on the width. ")?;

    tree.solve_layout_with_measure(Xy::new(Lu::px(600), Lu::px(450)), measure_monospace_text).unwrap();
    for warning in tree.warnings() {
        println!("Warning: {}", warning);
    }
    std::fs::write("example.svg", tree.to_svg())?;
    println!("Wrote example.svg");
    Ok(())
}
