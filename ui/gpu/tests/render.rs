//! The gallery drawn on the GPU, against the same frames drawn by the 2D
//! canvas renderer's model: pixels that must match do.

use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, save_png};
use craft_ui_gallery::Page;


#[test]
fn the_gallery_renders_on_the_gpu() {
    let Some(mut gpu) = Gpu::headless() else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let (width, height, scale) = (1280u32, 820u32, 1.0f32);
    let mut app = WebApp::rx(width as f32, height as f32, craft_ui_gallery::app);
    app.frame(0.0);
    // The gallery starts dark. Exercise the light palette sampled below.
    app.harness().click("#Ids::Theme");
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let pixel = |rgba: &[u8], x: u32, y: u32| -> [u8; 4] { let at = ((y * width + x) * 4) as usize; [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]] };
    for (nav, name) in [(Page::Dashboard, "dashboard"), (Page::Tasks, "tasks"), (Page::Overlays, "overlays")] {
        app.harness().click(nav);
        if name == "overlays" {
            app.harness().click("#Ids::MenuTrigger");
        }
        app.harness().advance(900.0);
        let rgba = gpu.capture(&mut app, width, height, scale);
        save_png(&dir.join(format!("gpu-{name}.png")), width, height, &rgba).unwrap();
        // The content area's muted ground, as the 2D canvas draws it in
        // Chromium (245, 245, 245).
        assert_eq!(pixel(&rgba, 1270, 810), [245, 245, 245, 255], "{name}: the content's ground");
        // The sidebar is white.
        assert_eq!(pixel(&rgba, 4, 600), [0xff, 0xff, 0xff, 0xff], "{name}: the sidebar");
    }
    eprintln!("frames in {}", dir.display());
}

/// Frames that redraw only their damage (the browser's WebGPU path) leave
/// the same pixels as a full repaint, through a page change and an opening
/// menu's animation, frame by frame.
#[test]
fn damage_frames_match_full_repaints() {
    let Some(mut gpu) = Gpu::headless() else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let (width, height, scale) = (960u32, 640u32, 1.5f32);
    let mut app = WebApp::rx(width as f32 / scale, height as f32 / scale, craft_ui_gallery::app);
    let target = craft_ui_gpu::Target::new(&gpu.device, width, height);
    app.set_pixel_scale(scale);
    assert!(gpu.draw_frame(&mut app, 0.0, &target, scale), "the first frame draws");
    let mut now = 0.0;
    let mut partial = 0;
    let mut worst = 0u8;
    let mut edge_pixels = 0usize;
    // A popover's fade composites without repainting, so each step after
    // it repaints something: the focus ring moving through its actions,
    // then the popover going.
    let tab = || -> Box<dyn Fn(&mut WebApp)> { Box::new(|app: &mut WebApp| { app.harness().press(craft_ui::prelude::Key::Tab); }) };
    let steps: [(&str, Box<dyn Fn(&mut WebApp)>); 6] = [
        ("overlays page", Box::new(|app: &mut WebApp| { app.harness().click(Page::Overlays); })),
        ("menu", Box::new(|app: &mut WebApp| { app.harness().click("#Ids::MenuTrigger"); })),
        ("tab 1", tab()),
        ("tab 2", tab()),
        ("tab 3", tab()),
        ("escape", Box::new(|app: &mut WebApp| { app.harness().press(craft_ui::prelude::Key::Escape); })),
    ];
    for (name, act) in steps {
        act(&mut app);
        for _ in 0..30 {
            now += 16.0;
            if !gpu.draw_frame(&mut app, now, &target, scale) {
                continue;
            }
            partial += 1;
            let incremental = gpu.read(&target);
            let full = gpu.capture(&mut app, width, height, scale);
            let diff = incremental.iter().zip(&full).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
            worst = worst.max(diff);
            // Drawn in place under a scissor, a pixel is computed from its
            // own position whichever frame paints it: exactly a full repaint.
            let off = incremental.chunks(4).zip(full.chunks(4)).filter(|(a, b)| a != b).count();
            edge_pixels = edge_pixels.max(off);
            if diff > 0 {
                let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
                save_png(&dir.join("damage-incremental.png"), width, height, &incremental).unwrap();
                save_png(&dir.join("damage-full.png"), width, height, &full).unwrap();
                panic!("{name} at {now} ms: a damage frame differs from a full repaint by {diff} levels at {off} pixels (frames in {})", dir.display());
            }
        }
    }
    assert!(partial > 5, "the steps drew frames");
    eprintln!("{partial} damage frames, at most {worst} levels from a full repaint ({edge_pixels} pixels differ)");
}


/// A translucent group is drawn into a layer and composited; its members,
/// which do not overlap, must come out as they do drawn translucent one by
/// one with no layer. Against a reference that does not go through layers,
/// so a layer drawn at the wrong place or scale shows (incremental and full
/// frames share the layer path, so `damage_frames_match_full_repaints`
/// cannot see that). The group sits at an odd place with an odd size, so its
/// layer texture is larger than the layer.
#[test]
fn a_layer_matches_its_members_drawn_translucent() {
    use craft_ui::prelude::*;
    let Some(mut gpu) = Gpu::headless() else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let (width, height, scale) = (420u32, 220u32, 1.5f32);
    #[view]
    fn group(layered: bool) {
        let (box_bg, ink) = if layered { (rgb(0x0ea5e9), rgb(0x111827)) } else { (rgb(0x0ea5e9).with_alpha(128.0 / 255.0), rgb(0x111827).with_alpha(128.0 / 255.0)) };
        let row = row().items_center().gap(Axes::BOTH, px(9.0)).items_center()
            .child(column().w(px(37.0)).h(px(21.0)).rounded_full().bg(box_bg))
            .child(column().text_color(ink).child(label(craft_ui::rx::Text::untranslated("Managed by your organization"))));
        let row = if layered { row.opacity(128.0 / 255.0) } else { row };
        column().size_full().bg(rgb(0xffffff)).pt(px(13.0)).pl(px(17.0)).child(row)
    }
    let mut pixels = Vec::new();
    for layered in [true, false] {
        let mut app = WebApp::rx(width as f32 / scale, height as f32 / scale, move |_| group(layered));
        app.set_pixel_scale(scale);
        app.frame(0.0);
        pixels.push(gpu.capture(&mut app, width, height, scale));
    }
    let (layer, direct) = (&pixels[0], &pixels[1]);
    let inked = direct.chunks(4).filter(|p| p[0] < 250).count();
    assert!(inked > 500, "the reference draws the group ({inked} pixels)");
    let off: Vec<u8> = layer.chunks(4).zip(direct.chunks(4)).map(|(a, b)| a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0)).collect();
    let far = off.iter().filter(|d| **d > 3).count();
    let worst = off.iter().copied().max().unwrap_or(0);
    if far > 8 || worst > 40 {
        let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
        save_png(&dir.join("layer-layered.png"), width, height, layer).unwrap();
        save_png(&dir.join("layer-direct.png"), width, height, direct).unwrap();
        panic!("the layer differs from its members drawn translucent: {far} pixels by more than 3 levels, worst {worst} (frames in {})", dir.display());
    }
}
