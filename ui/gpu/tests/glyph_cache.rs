//! The same Scanline Sweeper with and without the coverage texture.
use craft_ui::render::{PaintOp, Scene, damage::IRect};
use craft_ui::style::{Rgba, rgb};
use craft_ui::view::Bounds;
use craft_ui_gpu::{Gpu, Renderer, Target};

fn glyph(scene: &mut Scene, id: u32, x: f32, y: f32, size: f32) {
    let start = scene.glyphs.len() as u32;
    scene.glyphs.ids.push(id);
    scene.glyphs.x.push(x);
    scene.glyphs.y.push(y);
    scene.ops.push(PaintOp::Glyphs {
        font: 1,
        size,
        color: rgb(0x26408a),
        skew: 0.125,
        opacity: 0.85,
        start,
        end: start + 1,
    });
}

fn outline(font: u32, id: u32) -> Vec<f32> {
    let apex = ((id + font) % 17) as f32 / 20.0;
    vec![0., 0., 0., 2., apex, 1.4, 0.8, 0.7, 1., 0.9, 0., 4.]
}

fn compare(
    gpu: &Gpu,
    cached: &mut Renderer,
    direct: &mut Renderer,
    scene: &Scene,
    scale: f32,
    size: u32,
) {
    let rect = IRect {
        x0: 0,
        y0: 0,
        x1: size as i32,
        y1: size as i32,
    };
    let draw = |renderer: &mut Renderer| {
        let target = Target::new(&gpu.device, size, size);
        renderer.render(
            &gpu.device,
            &gpu.queue,
            &target.texture,
            &[(rect, scene)],
            Rgba::WHITE,
            scale,
            &mut outline,
        );
        gpu.read(&target)
    };
    let (a, b) = (draw(cached), draw(direct));
    assert!(b.iter().any(|&p| p < 200), "empty reference");
    assert_eq!(
        a.iter().zip(&b).position(|(x, y)| x != y),
        None,
        "first differing channel"
    );
}

#[test]
fn reuse_coverage_across_positions_colors_clips_and_frames() {
    let Some(gpu) = Gpu::headless() else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut cached = Renderer::new(&gpu.device);
    let mut direct = Renderer::new(&gpu.device);
    direct.set_glyph_cache(false);
    let mut s = Scene::default();
    s.ops.push(PaintOp::PushClip {
        bounds: Bounds::new(13., 6., 8., 14.),
        radius: [3.; 4],
        corners: 2.,
    });
    glyph(&mut s, 1, 10.25, 20., 16.);
    s.ops.push(PaintOp::PopClip);
    compare(&gpu, &mut cached, &mut direct, &s, 1., 128);
    assert_eq!(cached.glyph_cache_stats().misses, 1);
    assert_eq!(cached.stats.render_passes, direct.stats.render_passes + 1);
    assert!(cached.stats.fragments > direct.stats.fragments);

    let mut s = Scene::default();
    glyph(&mut s, 1, 23.25, 24., 16.);
    s.ops.push(PaintOp::Shift { x: 5, y: 1 });
    glyph(&mut s, 1, 64.25, 34., 16.);
    if let PaintOp::Glyphs { color, opacity, .. } = &mut s.ops[2] {
        *color = rgb(0x80c020);
        *opacity = 0.46;
    }
    compare(&gpu, &mut cached, &mut direct, &s, 1., 128);
    assert_eq!(cached.glyph_cache_stats().hits, 2);
    assert_eq!(cached.stats.render_passes, direct.stats.render_passes);
    assert_eq!(cached.stats.fragments, direct.stats.fragments);
    assert_eq!(cached.glyph_cache_stats().misses, 0);
    glyph(&mut s, 1, 32.5, 58., 16.);
    glyph(&mut s, 1, 12.25, 88., 18.);
    glyph(&mut s, 1, 53.25, 100., 52.);
    glyph(&mut s, 1, 16.25, 44., 16.);
    if let PaintOp::Glyphs { font, .. } = s.ops.last_mut().unwrap() {
        *font = 2;
    }
    compare(&gpu, &mut cached, &mut direct, &s, 1., 128);
    let stats = cached.glyph_cache_stats();
    assert_eq!((stats.misses, stats.hits, stats.bypassed), (3, 2, 1));
    compare(&gpu, &mut cached, &mut direct, &s, 1.25, 160);
    assert!(cached.glyph_cache_stats().misses > 0);
    cached.set_glyph_cache(false);
    cached.set_glyph_cache(true);
    compare(&gpu, &mut cached, &mut direct, &s, 1., 128);
    assert_eq!(cached.glyph_cache_stats().hits, 1);

    let mut rotated = Scene::default();
    rotated.ops.push(PaintOp::PushLayer { opacity: 0.7 });
    rotated.ops.push(PaintOp::PushTransform {
        matrix: [0., 1., -1., 0., 50., 10.],
    });
    glyph(&mut rotated, 1, 23.25, 24., 16.);
    rotated.ops.push(PaintOp::PopClip);
    rotated.ops.push(PaintOp::PopClip);
    compare(&gpu, &mut cached, &mut direct, &rotated, 1., 128);
    assert_eq!(cached.glyph_cache_stats().misses, 1);
    compare(&gpu, &mut cached, &mut direct, &rotated, 1., 128);
    assert_eq!(cached.glyph_cache_stats().hits, 1);
}

#[test]
fn pressure_keeps_live_slots_and_falls_back_without_losing_pixels() {
    let Some(gpu) = Gpu::headless() else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut cached = Renderer::new(&gpu.device);
    let mut direct = Renderer::new(&gpu.device);
    direct.set_glyph_cache(false);
    for base in [0, 1024, 0] {
        let mut s = Scene::default();
        for i in 0..1026 {
            let id = if i == 1025 { base } else { base + i };
            glyph(
                &mut s,
                id,
                (i % 34 * 14) as f32,
                (i / 34 * 14 + 12) as f32,
                10.,
            );
        }
        compare(&gpu, &mut cached, &mut direct, &s, 1., 480);
        let stats = cached.glyph_cache_stats();
        assert_eq!(stats.resident, 1024);
        assert_eq!(stats.hits, 1);
        assert_eq!(stats.bypassed, 1);
        if base > 0 {
            assert_eq!(stats.evictions, 1024);
        }
    }
}

/// Compare actual glyphs, including anti-aliased fractional positions. Wait
/// for GPU completion on each trial, alternating which renderer runs first.
#[test]
#[ignore = "standalone release timing probe with a GPU adapter"]
fn text_batch() {
    let gpu = Gpu::headless().expect("benchmark requires a GPU");
    measure_text(&gpu, 32, false);
    measure_text(&gpu, 1, false);
    measure_text(&gpu, 1, true);
}

fn measure_text(gpu: &Gpu, lines: usize, moving: bool) {
    use craft_ui::{prelude::*, web::WebApp};
    use std::time::Instant;
    let mut app = WebApp::rx(1160., 760., move |_| {
        let body: String = (0..lines)
            .map(|n| format!("pub fn value_{n}() -> usize {{ {n} }}\n"))
            .collect();
        column()
            .w_full()
            .h_full()
            .child(Text::data(body).element().font_mono())
            .into()
    });
    let mut scene = app.harness().paint_shifted();
    assert!(scene.glyphs.len() >= lines * 20);
    eprintln!("{lines} lines, changing subpixel position = {moving}");
    let mut renderers = [Renderer::new(&gpu.device), Renderer::new(&gpu.device)];
    renderers[0].set_glyph_cache(false);
    let targets = [
        craft_ui_gpu::Target::new(&gpu.device, 1160, 760),
        craft_ui_gpu::Target::new(&gpu.device, 1160, 760),
    ];
    let whole = IRect {
        x0: 0,
        y0: 0,
        x1: 1160,
        y1: 760,
    };
    let mut samples = [vec![], vec![]];
    for i in 0..45 {
        if moving {
            // Each trial has a new subpixel phase, so each needs fresh masks.
            for x in &mut scene.glyphs.x {
                *x += 1.0 / 64.0;
            }
        }
        for j in [i % 2, 1 - i % 2] {
            let start = Instant::now();
            let renderer = &mut renderers[j];
            renderer.render(
                &gpu.device,
                &gpu.queue,
                &targets[j].texture,
                &[(whole, &scene)],
                Rgba::WHITE,
                1.,
                &mut |f, g| app.glyph_outline(f, g).to_vec(),
            );
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
            let dt = start.elapsed().as_secs_f64() * 1000.;
            if i >= 5 {
                samples[j].push(dt);
            }
            if j == 1 && (i <= 1 || (moving && i == 3)) {
                eprintln!("frame {i}: {:?}", renderer.glyph_cache_stats());
            }
        }
    }
    if moving {
        let stats = renderers[1].glyph_cache_stats();
        assert!(stats.bypassed > 0);
        assert_eq!(stats.misses, 0);
    }
    let a = gpu.read(&targets[0]);
    let b = gpu.read(&targets[1]);
    assert_eq!(a.iter().zip(&b).position(|(x, y)| x != y), None);
    for (kind, sample) in ["direct", "cached"].iter().zip(samples.iter_mut()) {
        sample.sort_by(f64::total_cmp);
        eprintln!(
            "{kind} {} glyphs: median {:.3} ms p95 {:.3} ms",
            scene.glyphs.len(),
            (sample[19] + sample[20]) / 2.,
            sample[37]
        );
    }
}
