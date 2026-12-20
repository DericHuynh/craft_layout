//! The shader's Scanline Sweeper against its CPU reference
//! (`craft_ui::render::outline::cover`, itself checked against exact
//! coverage on every glyph of the bundled font and against the reference
//! implementation): the same records, every pixel, within a level of what
//! the reference's coverage blends to.

use craft_ui::view::Bounds;
use craft_ui::render::{PaintOp, PathCommand, Scene};
use craft_ui::style::{Rgba, rgb};
use craft_ui::render::outline::{self, Element};
use craft_ui_gpu::{Gpu, Target, save_png};

const W: u32 = 160;
const H: u32 = 160;

/// A path drawn into `bounds` from a `view` box, filled with `ink`.
fn path(commands: Vec<PathCommand>, bounds: Bounds, view: (f32, f32), ink: Rgba) -> PaintOp {
    PaintOp::Path { bounds, view, commands, fill: Some(ink), stroke: None, opacity: 1.0 }
}

fn elements(commands: &[PathCommand]) -> Vec<Element> {
    commands.iter().map(|c| match *c {
        PathCommand::MoveTo(x, y) => Element::Move([x, y]),
        PathCommand::LineTo(x, y) => Element::Line([x, y]),
        PathCommand::QuadTo(a, b, x, y) => Element::Quad([a, b], [x, y]),
        PathCommand::CubicTo(a, b, c, d, x, y) => Element::Cubic([a, b], [c, d], [x, y]),
        _ => Element::Close,
    }).collect()
}

fn disc() -> Vec<PathCommand> {
    let k = 0.5523 * 10.0;
    vec![
        PathCommand::MoveTo(20.0, 10.0),
        PathCommand::CubicTo(20.0, 10.0 + k, 10.0 + k, 20.0, 10.0, 20.0),
        PathCommand::CubicTo(10.0 - k, 20.0, 0.0, 10.0 + k, 0.0, 10.0),
        PathCommand::CubicTo(0.0, 10.0 - k, 10.0 - k, 0.0, 10.0, 0.0),
        PathCommand::CubicTo(10.0 + k, 0.0, 20.0, 10.0 - k, 20.0, 10.0),
        PathCommand::Close,
    ]
}

/// A five-pointed star drawn in one stroke: it crosses itself, and its
/// middle winds twice.
fn star() -> Vec<PathCommand> {
    let point = |i: u32| {
        let a = std::f32::consts::PI * (0.5 + 0.8 * i as f32);
        (10.0 + 9.5 * a.cos(), 10.0 - 9.5 * a.sin())
    };
    let mut out = vec![PathCommand::MoveTo(point(0).0, point(0).1)];
    for i in 1..5 {
        out.push(PathCommand::LineTo(point(i).0, point(i).1));
    }
    out.push(PathCommand::Close);
    out
}

#[test]
fn the_shader_sweeps_as_the_reference_does() {
    let Some(mut gpu) = Gpu::headless() else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let background = rgb(0xffffff);
    let ink = rgb(0x1f2937);
    let mut worst = 0u8;
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    for (name, commands, bounds) in [
        ("disc", disc(), Bounds { x: 7.3, y: 11.6, width: 141.0, height: 137.0 }),
        ("star", star(), Bounds { x: 3.0, y: 2.5, width: 150.0, height: 150.0 }),
        ("small-disc", disc(), Bounds { x: 40.25, y: 50.75, width: 9.0, height: 9.0 }),
    ] {
        let scene = Scene { ops: vec![path(commands.clone(), bounds, (20.0, 20.0), ink)], ..Default::default() };
        let target = Target::new(&gpu.device, W, H);
        gpu.draw_scene(&scene, background, &target, 1.0);
        let pixels = gpu.read(&target);
        save_png(&dir.join(format!("sweeper-{name}.png")), W, H, &pixels).unwrap();
        // The reference: the same record, each pixel's window mapped back
        // into the view box.
        let els = elements(&commands);
        let units = outline::units_for(outline::extent(&els));
        let record = outline::fill_record(&outline::fill_pieces(&els, units), units).unwrap();
        let (sx, sy) = (bounds.width / 20.0, bounds.height / 20.0);
        for y in 0..H {
            for x in 0..W {
                let local = [(x as f32 + 0.5 - bounds.x) / sx, (y as f32 + 0.5 - bounds.y) / sy];
                let c = outline::cover(&record.words, local, [0.5 / sx, 0.5 / sy]);
                let at = ((y * W + x) * 4) as usize;
                let channels = [(ink.r, background.r), (ink.g, background.g), (ink.b, background.b)];
                for (k, (i, b)) in channels.iter().enumerate() {
                    let expected = ((i * c + b * (1.0 - c)) * 255.0).round() as i32;
                    let diff = (expected - pixels[at + k] as i32).unsigned_abs() as u8;
                    worst = worst.max(diff);
                    assert!(diff <= 1, "{name} at ({x}, {y}): GPU {} against the reference's {expected} (coverage {c})", pixels[at + k]);
                }
            }
        }
    }
    eprintln!("the shader agrees with the CPU reference within {worst} levels at every pixel");
}
