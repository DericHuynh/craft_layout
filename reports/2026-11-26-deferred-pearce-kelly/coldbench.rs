#[path = "/home/deric/git/craft_layout/benches/real_workloads/browser.rs"]
mod browser;
#[path = "/home/deric/git/craft_layout/benches/real_workloads/cad.rs"]
mod cad;
#[path = "/home/deric/git/craft_layout/benches/real_workloads/compositor.rs"]
mod compositor;

use keru_layout::*;
use std::time::Instant;

type Edit = dyn FnMut(&mut LayoutTree<String>, usize) -> Xy<f32>;

#[allow(dead_code)]
struct Case {
    name: &'static str,
    period: usize,
    tree: LayoutTree<String>,
    viewport: Xy<f32>,
    edit: Box<Edit>,
}

fn stack(axis: Axis) -> LayoutParams {
    LayoutParams { children_layout: ChildrenLayout::Stack { axis, arrange: Arrange::Start, spacing: 1.0 }, ..LayoutParams::DEFAULT }
}

fn grid_case() -> Case {
    let mut tree = LayoutTree::<String>::new();
    let root = tree.root();
    tree.update_node_params(&root, stack(Axis::Y)).unwrap();
    for _ in 0..200 {
        let row = tree.add_node(&root, LayoutParams { size: Xy::new(Size::Fill, Size::FitContent), ..stack(Axis::X) }).unwrap();
        for _ in 0..20 {
            tree.add_node(&row, LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(10.0)), ..LayoutParams::DEFAULT }).unwrap();
        }
    }
    Case { name: "synthetic/flat_4000", period: 1, tree, viewport: Xy::new(1200.0, 800.0), edit: Box::new(|_, _| Xy::new(1200.0, 800.0)) }
}

fn deep_case() -> Case {
    let mut tree = LayoutTree::<String>::new();
    let root = tree.root();
    tree.update_node_params(&root, stack(Axis::Y)).unwrap();
    fn grow(tree: &mut LayoutTree<String>, parent: &NodeId, depth: usize) {
        if depth == 0 {
            tree.add_node(parent, LayoutParams { size: Xy::new(Size::Pixels(20.0), Size::Pixels(10.0)), ..LayoutParams::DEFAULT }).unwrap();
            return;
        }
        for i in 0..3 {
            let axis = if depth % 2 == 0 { Axis::X } else { Axis::Y };
            let size = if i == 0 { Xy::new(Size::FitContent, Size::FitContent) } else { Xy::new(Size::Fill, Size::FitContent) };
            let child = tree.add_node(parent, LayoutParams { size, padding: Xy::new([2.0; 2], [1.0; 2]), ..stack(axis) }).unwrap();
            grow(tree, &child, depth - 1);
        }
    }
    grow(&mut tree, &root, 6);
    Case { name: "synthetic/nested_3x6", period: 1, tree, viewport: Xy::new(1200.0, 800.0), edit: Box::new(|_, _| Xy::new(1200.0, 800.0)) }
}

fn wide_case() -> Case {
    let mut tree = LayoutTree::<String>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams { size: Xy::new(Size::FitContent, Size::FitContent), ..stack(Axis::X) }).unwrap();
    for i in 0..3000 {
        tree.add_node_with_context(&root, LayoutParams { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT }, format!("w{i}")).unwrap();
    }
    Case { name: "synthetic/fit_3000", period: 1, tree, viewport: Xy::new(1200.0, 800.0), edit: Box::new(|_, _| Xy::new(1200.0, 800.0)) }
}

fn builders() -> Vec<(&'static str, Box<dyn Fn() -> Case>)> {
    let mut out: Vec<(&'static str, Box<dyn Fn() -> Case>)> = Vec::new();
    for (index, case) in browser::cases().into_iter().chain(compositor::cases()).chain(cad::cases()).enumerate() {
        let name = case.name;
        out.push((name, Box::new(move || {
            browser::cases().into_iter().chain(compositor::cases()).chain(cad::cases()).nth(index).unwrap()
        })));
    }
    out.push(("synthetic/flat_4000", Box::new(grid_case)));
    out.push(("synthetic/nested_3x6", Box::new(deep_case)));
    out.push(("synthetic/fit_3000", Box::new(wide_case)));
    out
}

fn median(mut v: Vec<f64>) -> f64 { v.sort_by(f64::total_cmp); v[v.len() / 2] }

const PHASES: [&str; 8] = ["collect", "capture", "pack", "prepare", "repair", "install", "evaluate", "place"];

fn main() {
    let handover = std::env::args().any(|a| a == "--handover");
    let reps = 41;
    let filter = std::env::args().skip_while(|a| a != "--filter").nth(1);
    println!("fixture\tnodes\tslots\tedges\tbackward\tfirst_us\t{}", PHASES.join("\t"));
    for (name, build) in builders() {
        if filter.as_deref().is_some_and(|f| !name.contains(f)) { continue; }
        let mut times = Vec::new();
        let _ = cold_probe_take();
        let mut phases = [0u64; 20];
        let mut nodes = 0;
        for _ in 0..reps {
            let mut case = build();
            nodes = 0;
            if handover {
                case.tree.solve_layout_with_measure(case.viewport, measure_monospace_text).unwrap();
                case.apply_frame(1);
                let _ = cold_probe_take();
            }
            let start = Instant::now();
            case.tree.solve_layout_with_measure(case.viewport, measure_monospace_text).unwrap();
            times.push(start.elapsed().as_secs_f64() * 1e6);
            let p = cold_probe_take();
            for i in 0..20 { phases[i] += p[i]; }
        }
        let n = phases[11].max(1) as f64;
        let per = |i: usize| phases[i] as f64 / reps as f64 / 1000.0;
        print!("{name}\t{nodes}\t{:.0}\t{:.0}\t{:.0}\t{:.1}", phases[10] as f64 / n, phases[8] as f64 / n, phases[9] as f64 / n, median(times));
        for i in 0..8 { print!("\t{:.1}", per(i)); }
        if std::env::var_os("KERU_DEFERPHASES").is_some() {
            print!("\tsort={:.1} state={:.1} discover={:.1} merge={:.1} moved={:.0} calls_per_frame={:.2}", per(12), per(13), per(14), per(15), phases[18] as f64 / n, phases[19] as f64 / reps as f64);
        }
        if std::env::var_os("KERU_SEEDSTATS").is_some() {
            print!("\tseed={:.1} pack={:.1} repair={:.1} back={:.0} regions={:.0} interval={:.0} discovered={:.0}", phases[17] as f64 / reps as f64 / 1000.0, per(2), per(4), phases[9] as f64 / n, phases[13] as f64 / n, phases[14] as f64 / n, phases[15] as f64 / n);
        }
        if std::env::var_os("KERU_POOLPHASES").is_some() {
            print!("\tfill={:.1} preds={:.1} seeds={:.1} marks={:.1} steps={:.1}", per(12), per(13), per(14), per(15), per(16));
        }
        if std::env::var_os("KERU_STATS").is_some() {
            print!("\ttasks={:.0} regions={:.0} interval={:.0} discovered={:.0} examined={:.0} pool_steps={:.0} pool_moved={:.0} install_order_us={:.1}", phases[12] as f64 / n, phases[13] as f64 / n, phases[14] as f64 / n, phases[15] as f64 / n, phases[16] as f64 / n, phases[17] as f64 / n, phases[18] as f64 / n, phases[19] as f64 / reps as f64 / 1000.0);
        }
        println!();
    }
    if std::env::var_os("KERU_SAME").is_some() { eprintln!("orders identical to PK2: {}", cold_probe_same()); }
}

impl Case {
    fn apply_frame(&mut self, frame: usize) {
        self.viewport = (self.edit)(&mut self.tree, frame);
    }
}
