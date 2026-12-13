//! Renderer parity (`docs/history/STYLING.md` §4.4): one scene, using every paint
//! feature of phase F (gradients of each kind, per-side border colors,
//! outer and inset shadows, outlines with offsets, transforms, clips and a
//! translucent group), drawn by the GPU renderer and by the 2D canvas
//! renderer (`web/craft-canvas.js` in headless Chromium, driven over CDP).
//! The two must agree, within antialiasing and blur differences.
//!
//! Needs a GPU adapter and `chromium` on the path; it says so and passes
//! when either is missing.

use craft_ui::prelude::*;
use craft_ui::prelude::linear_gradient;
use craft_ui::style::Shadow;
use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, save_png};
use std::io::{Read, Write};

const W: u32 = 360;
const H: u32 = 300;

fn scene<'a>() -> View<'a> {
    let tile = || column().w(px(70.0)).h(px(50.0)).rounded_lg();
    column()
        .size_full()
        .bg(rgb(0xf4f4f5))
        .p(px(12.0))
        .gap(Axes::BOTH, px(14.0))
        .child(
            row().items_center()
                .gap(Axes::BOTH, px(14.0))
                .child(tile().bg(linear_gradient(90.0, rgb(0x6366f1), rgb(0xec4899))))
                .child(tile().bg(radial_gradient(rgb(0xfde047), rgb(0x16a34a))))
                .child(tile().bg(conic_gradient([(0.0, rgb(0xef4444).into()), (0.5, rgb(0x3b82f6).into()), (1.0, rgb(0xef4444).into())])))
                .child(tile().bg(rgb(0xffffff)).border_1().border_t_color(rgb(0xef4444)).border_r_color(rgb(0x22c55e)).border_b_color(rgb(0x3b82f6)).border_l_color(rgb(0xf59e0b)).border_4()),
        )
        .child(
            row().items_center()
                .gap(Axes::BOTH, px(18.0))
                .child(tile().bg(rgb(0xffffff)).shadows([Shadow::drop(6.0, 10.0, 0.35), Shadow { x: -4.0, y: 0.0, blur: 4.0, spread: 2.0, color: rgb(0xff0000).with_alpha(153.0 / 255.0), inset: false }]))
                .child(tile().bg(rgb(0xffffff)).shadows([Shadow { x: 0.0, y: 3.0, blur: 6.0, spread: 1.0, color: rgb(0x000000).with_alpha(128.0 / 255.0), inset: true }]))
                .child(tile().bg(rgb(0x0ea5e9)).outline(2.0, rgb(0x111827)).outline_offset(3.0).outline_t(4.0))
                .child(tile().bg(rgb(0xa855f7)).squircle().border_1().border_color(Sides::ALL, rgb(0x111827)))
                .child(tile().bg(rgb(0x8b5cf6)).translate(6.0, 4.0).visual_scale(0.8)),
        )
        .child(
            row().items_center()
                .gap(Axes::BOTH, px(14.0))
                .child(column().w(px(100.0)).h(px(50.0)).rounded_xl().overflow_hidden().bg(rgb(0xfef3c7)).child(column().w(px(160.0)).h(px(20.0)).bg(rgb(0xb45309))))
                .child(column().w(px(100.0)).h(px(50.0)).opacity(0.5).bg(rgb(0x14b8a6)).child(column().w(px(50.0)).h(px(30.0)).bg(rgb(0x111827))))
                .child(column().w(px(50.0)).h(px(30.0)).rounded_md().bg(rgb(0xdb2777)).border_2().border_color(Sides::ALL, rgb(0x1e3a8a)).visual_rotate(25.0))
                // A pill: radii past half its height, a spread shadow and a
                // border, each corner's radius from `paint::corner_radii`.
                .child(column().w(px(44.0)).h(px(18.0)).rounded_full().bg(rgb(0xfde68a)).border_2().border_color(Sides::ALL, rgb(0x92400e)).shadows([Shadow { x: 0.0, y: 2.0, blur: 4.0, spread: 3.0, color: rgb(0x000000).with_alpha(102.0 / 255.0), inset: false }]))
                .child(column().w(px(40.0)).h(px(40.0)).rounded_lg().overflow_hidden().bg(rgb(0xfef9c3)).visual_rotate(-35.0).child(column().w(px(80.0)).h(px(12.0)).bg(linear_gradient(90.0, rgb(0x7c3aed), rgb(0x0ea5e9))))),
        )
        .child(
            // Concave corners (`corner_shape` below 0): a scoop with a
            // border, a notch, and a scooped clip.
            row().items_center()
                .gap(Axes::BOTH, px(14.0))
                .child(tile().rounded(px(16.0)).scoop().bg(rgb(0x22c55e)).border_2().border_color(Sides::ALL, rgb(0x14532d)))
                .child(tile().rounded(px(14.0)).notch().bg(rgb(0xf97316)))
                .child(tile().rounded(px(18.0)).scoop().overflow_hidden().bg(rgb(0xe0e7ff)).child(column().w(px(90.0)).h(px(20.0)).bg(rgb(0x4338ca)))),
        )
        .into()
}

/// The frame drawn by `craft-canvas.js` in Chromium: RGBA rows.
fn canvas_pixels(words: &[u32]) -> Option<Vec<u8>> {
    // A tiny server for the page, the renderer and the frame.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    let renderer = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../web/craft-canvas.js")).ok()?;
    let frame: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    let page = format!(
        "<!doctype html><canvas id=c width={W} height={H}></canvas><script type=module>\
         import {{ drawFrame }} from './craft-canvas.js';\
         const words = new Uint32Array(await (await fetch('/frame.bin')).arrayBuffer());\
         const c = document.getElementById('c').getContext('2d');\
         drawFrame(words, c, {{ width: {W}, height: {H}, dpr: 1, glyphPath: () => new Path2D(), iconPath: () => new Path2D() }});\
         window.pixels = Array.from(c.getImageData(0, 0, {W}, {H}).data);</script>"
    );
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut request = [0u8; 2048];
            let n = stream.read(&mut request).unwrap_or(0);
            let path = String::from_utf8_lossy(&request[..n]).split_whitespace().nth(1).unwrap_or("/").to_string();
            let (kind, body): (&str, &[u8]) = match path.as_str() {
                "/craft-canvas.js" => ("text/javascript", &renderer),
                "/frame.bin" => ("application/octet-stream", &frame),
                _ => ("text/html", page.as_bytes()),
            };
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(body);
        }
    });
    let devtools = std::net::TcpListener::bind("127.0.0.1:0").ok()?.local_addr().ok()?.port();
    let profile = std::env::temp_dir().join(format!("craft-parity-{}", std::process::id()));
    let mut chromium = std::process::Command::new("chromium")
        .args(["--headless=new", "--no-sandbox", "--disable-gpu", "--force-color-profile=srgb", &format!("--remote-debugging-port={devtools}"), &format!("--user-data-dir={}", profile.display())])
        .arg(format!("http://127.0.0.1:{port}/"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut result = None;
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let Ok(mut page) = craft_ui_script::Cdp::first_page("127.0.0.1", devtools) else { continue };
        if let Ok(serde_json::Value::Array(values)) = page.evaluate("window.pixels ?? null") {
            result = Some(values.iter().map(|v| v.as_u64().unwrap_or(0) as u8).collect());
            break;
        }
    }
    let _ = chromium.kill();
    let _ = chromium.wait();
    let _ = std::fs::remove_dir_all(&profile);
    result
}

#[test]
fn the_canvas_and_the_gpu_draw_the_same() {
    let Some(mut gpu) = Gpu::headless() else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    if std::process::Command::new("chromium").arg("--version").output().is_err() {
        eprintln!("skipping: no chromium");
        return;
    }
    let mut app = WebApp::rx(W as f32, H as f32, |_| scene());
    let words = app.frame(0.0).expect("a first frame").to_vec();
    let on_gpu = gpu.capture(&mut app, W, H, 1.0);
    let Some(on_canvas) = canvas_pixels(&words) else { panic!("chromium did not draw the frame") };
    assert_eq!(on_canvas.len(), on_gpu.len());
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    save_png(&dir.join("parity-gpu.png"), W, H, &on_gpu).unwrap();
    save_png(&dir.join("parity-canvas.png"), W, H, &on_canvas).unwrap();
    // Per pixel, the largest channel difference.
    let diffs: Vec<u8> = on_gpu.chunks(4).zip(on_canvas.chunks(4)).map(|(a, b)| (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)).collect();
    let close = diffs.iter().filter(|&&d| d <= 12).count() as f64 / diffs.len() as f64;
    let mean = diffs.iter().map(|&d| f64::from(d)).sum::<f64>() / diffs.len() as f64;
    let mut heat = vec![0u8; on_gpu.len()];
    for (i, &d) in diffs.iter().enumerate() {
        heat[4 * i] = d.saturating_mul(4);
        heat[4 * i + 3] = 255;
    }
    save_png(&dir.join("parity-diff.png"), W, H, &heat).unwrap();
    eprintln!("parity: {:.2}% of pixels within 12 levels, mean difference {mean:.2}; images in {}", close * 100.0, dir.display());
    // Away from edges (no neighbor within a pixel differs by more than 8
    // levels, in either image) the two agree to 2 levels: fills, gradients
    // of every kind, shadows' blur, borders and transforms. What remains is
    // antialiasing on curved edges, where Chromium's software rasterizer
    // gives a sliver of a rounded corner more coverage than its area (Vello
    // computes the area exactly).
    let flat = |img: &[u8], x: i32, y: i32| {
        let at = |x: i32, y: i32| ((y * W as i32 + x) * 4) as usize;
        (-1..=1).all(|dy| (-1..=1).all(|dx| {
            let (nx, ny) = (x + dx, y + dy);
            nx < 0 || ny < 0 || nx >= W as i32 || ny >= H as i32 || (0..3).all(|i| img[at(x, y) + i].abs_diff(img[at(nx, ny) + i]) <= 8)
        }))
    };
    let mut worst_flat = 0u8;
    for y in 0..H as i32 {
        for x in 0..W as i32 {
            if flat(&on_gpu, x, y) && flat(&on_canvas, x, y) {
                worst_flat = worst_flat.max(diffs[(y * W as i32 + x) as usize]);
            }
        }
    }
    eprintln!("parity: away from edges, at most {worst_flat} levels apart");
    assert!(worst_flat <= 2, "the renderers disagree away from edges by {worst_flat} levels (see parity-*.png in {})", dir.display());
    assert!(close >= 0.995 && mean <= 0.4, "the renderers disagree: {:.2}% close, mean {mean:.2} (see parity-*.png in {})", close * 100.0, dir.display());
}
