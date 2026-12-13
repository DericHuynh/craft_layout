//! The depth-first full solve (`TreeAdapter::solve_layout`, keru's search)
//! and `LayoutTree`'s scheduler agree on grids by column width with fill
//! items: the evaluator residue islands would use (`docs/history/FRAMEWORK.md` §4.4.1).
use craft_layout::*;
use rand::{Rng, SeedableRng, rngs::StdRng};

struct Vecs {
    parent: Vec<Option<usize>>,
    first: Vec<Option<usize>>,
    next: Vec<Option<usize>>,
    params: Vec<LayoutParams>,
    data: Vec<NodeLayoutData>,
    layout: LayoutData<usize>,
    output: Vec<Option<XyRect>>,
}

impl Vecs {
    fn new() -> Self {
        Vecs { parent: vec![None], first: vec![None], next: vec![None], params: vec![LayoutParams::DEFAULT], data: vec![NodeLayoutData::new()], layout: LayoutData::new(), output: vec![None] }
    }
    fn add(&mut self, parent: usize, params: LayoutParams) -> usize {
        let id = self.parent.len();
        self.parent.push(Some(parent));
        self.first.push(None);
        self.next.push(None);
        self.params.push(params);
        self.data.push(NodeLayoutData::new());
        self.output.push(None);
        match self.first[parent] {
            None => self.first[parent] = Some(id),
            Some(mut at) => {
                while let Some(n) = self.next[at] { at = n; }
                self.next[at] = Some(id);
            }
        }
        id
    }
}

impl TreeAdapter for Vecs {
    type NodeId = usize;
    fn root(&self) -> usize { 0 }
    fn parent(&self, node: usize) -> Option<usize> { self.parent[node] }
    fn first_child(&self, node: usize) -> Option<usize> { self.first[node] }
    fn next_sibling(&self, node: usize) -> Option<usize> { self.next[node] }
    fn node_layout_params(&self, node: usize) -> &LayoutParams { &self.params[node] }
    fn node_layout_data(&self, node: usize) -> &NodeLayoutData { &self.data[node] }
    fn node_layout_data_mut(&mut self, node: usize) -> &mut NodeLayoutData { &mut self.data[node] }
    fn layout_data(&mut self) -> &mut LayoutData<usize> { &mut self.layout }
    fn measure_content(&mut self, _: usize, _: ContentMeasureInput) -> Xy<Lu> { Xy::new(Lu::ZERO, Lu::ZERO) }
    fn write_output_rect(&mut self, node: usize, absolute: XyRect, _: XyRect) { self.output[node] = Some(absolute); }
}

fn item(rng: &mut StdRng) -> LayoutParams {
    let size = |rng: &mut StdRng| match rng.random_range(0..4) {
        0 => Size::Fill,
        1 => Size::FitContent,
        _ => Size::Pixels(Lu::px(rng.random_range(8..60) as i32) + Lu::from_px(0.25)),
    };
    LayoutParams { rules: BoxRules { size: Xy::new(size(rng), size(rng)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }
}

#[test]
fn depth_first_and_scheduled_agree_on_width_grids() {
    let window = Xy::new(Lu::px(320), Lu::px(500));
    for seed in 0..40u64 {
        let mut rng = StdRng::seed_from_u64(seed);
        let grid = LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Grid { columns: MainAxisCellSize::Width(Lu::px(rng.random_range(5..12) as i32) * Lu::px(10)), spacing_x: Lu::px(4), spacing_y: Lu::from_px(2.5), main_axis: if rng.random_bool(0.5) { Axis::X } else { Axis::Y }, backfill: false, lanes: false }, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        };
        let items: Vec<LayoutParams> = (0..rng.random_range(3..20)).map(|_| item(&mut rng)).collect();
        let mut dfs = Vecs::new();
        let g = dfs.add(0, grid);
        for p in &items { dfs.add(g, *p); }
        dfs.solve_layout(window);
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let tg = NodeId::from(tree.add_node(&root, grid).unwrap());
        let ids: Vec<NodeId> = items.iter().map(|p| NodeId::from(tree.add_node(&tg, *p).unwrap())).collect();
        tree.solve_layout(window).unwrap();
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(tree.layout(id).ok(), dfs.output[g + 1 + i], "seed {seed} item {i} {:?}", items[i].rules.size);
        }
    }
}
