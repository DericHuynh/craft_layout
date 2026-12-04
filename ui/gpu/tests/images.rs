//! Images on the GPU: sheet row 95 ("Let platform integrations use the
//! existing Rust ecosystem": an image decoded with the `png` crate, shown
//! as it is) and row 72 ("Let controls coexist with GPU or media surfaces":
//! a video under a menu, as frames the app uploads and as a texture another
//! renderer fills, which is drawn with no copy).
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::image;
use craft_ui::rx::components::{Button, DropdownMenu};
use craft_ui::prelude::*;
use craft_ui::web::WebApp;
use craft_ui_gpu::Gpu;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Picture, Video, Menu }
impl Names<kind::Id> for Ids {}

fn pixel(rgba: &[u8], width: u32, x: f32, y: f32) -> [u8; 4] {
    let at = ((y as u32 * width + x as u32) * 4) as usize;
    [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
}

/// A 2 × 2 PNG, encoded and then decoded with the `png` crate.
fn decoded_png() -> (u32, u32, Vec<u8>) {
    let quads: [[u8; 4]; 4] = [[220, 38, 38, 255], [22, 163, 74, 255], [37, 99, 235, 255], [250, 204, 21, 255]];
    let mut file = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut file, 2, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&quads.concat()).unwrap();
    }
    let decoder = png::Decoder::new(std::io::Cursor::new(file));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

/// Sheet row 95: decoded with an ecosystem crate, handed over as plain
/// RGBA, drawn with no conversion: each quarter is its pixel's color.
#[test]
fn row95_a_png_decoded_with_the_png_crate_is_shown_as_is() {
    let (w, h, rgba) = decoded_png();
    let picture = image::add(w, h, rgba);
    let mut app = WebApp::rx(200.0, 200.0, move |_| column().p(px(20.0)).child(div().id(Ids::Picture).image(picture).w(px(160.0)).h(px(160.0))).into());
    app.frame(0.0);
    let node = app.harness().accessibility().into_iter().find(|n| n.role == craft_ui::a11y::Role::Image);
    assert!(node.is_some(), "an image is exposed as one");
    assert!(app.harness().svg().contains("craft-image:"), "the drawing names it");
    let Some(mut gpu) = Gpu::headless() else { eprintln!("skipping the pixels: no GPU adapter"); return };
    let pixels = gpu.capture(&mut app, 200, 200, 1.0);
    // The quarters' centers: their pixel's color (within the rounding of
    // filtering, which takes a hair of the neighbor there).
    let near = |got: [u8; 4], want: [u8; 4]| got.iter().zip(want).all(|(g, w)| (*g as i32 - w as i32).abs() <= 2);
    for (x, y, want, name) in [(60.0, 60.0, [220, 38, 38, 255], "top left"), (140.0, 60.0, [22, 163, 74, 255], "top right"), (60.0, 140.0, [37, 99, 235, 255], "bottom left"), (140.0, 140.0, [250, 204, 21, 255], "bottom right")] {
        let got = pixel(&pixels, 200, x, y);
        assert!(near(got, want), "{name}: {got:?} vs {want:?}");
    }
}

/// A frame of solid color.
fn frame(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    (0..w * h).flat_map(|_| [rgb[0], rgb[1], rgb[2], 255]).collect()
}

/// Sheet row 72: a video under an open menu. Each new frame repaints the
/// video's element alone (a cost of one upload, and no layout), the menu
/// stays on top of it, and a surface another renderer fills is sampled
/// in place.
#[test]
fn row72_a_video_under_a_menu_updates_alone_and_stays_under_it() {
    craft_ui::env::set(craft_ui::env::ReducedMotion, true);
    let (vw, vh) = (64u32, 36u32);
    let video = image::add(vw, vh, frame(vw, vh, [200, 0, 0]));
    let mut app = WebApp::rx(400.0, 300.0, move |_| column().size_full()
        .child(DropdownMenu::new().id(Ids::Menu).trigger(Button::new(craft_ui::rx::Text::fixed("Playback"))).menu(|m| m.item(craft_ui::rx::Text::fixed("Speed"), |_| {}).item(craft_ui::rx::Text::fixed("Quality"), |_| {}).item(craft_ui::rx::Text::fixed("Subtitles"), |_| {})))
        .child(div().id(Ids::Video).image(video).w(px(400.0)).h(px(225.0)))
        .into());
    app.frame(0.0);
    app.harness().click("Playback");
    app.frame(16.0);
    let menu = app.harness().bounds(craft_ui::a11y::Role::Menu.labeled(""));
    let video_box = app.harness().bounds(Ids::Video);
    assert!(menu.y < video_box.bottom() && menu.bottom() > video_box.y, "the menu overlaps the video: {menu:?} {video_box:?}");
    let _ = app.harness().work();
    image::update(video, frame(vw, vh, [0, 0, 200]));
    app.frame(32.0);
    let work = app.harness().work();
    assert_eq!(work.layout, 0, "a video frame lays nothing out");
    assert!(work.painted <= 2, "and repaints the video's element alone: {work:?}");
    // The scene: the video first, the menu after (above it).
    let scene = app.harness().paint();
    let video_at = scene.ops.iter().position(|op| matches!(op, craft_ui::render::PaintOp::Image { .. })).expect("the video is drawn");
    let menu_at = scene.ops.iter().rposition(|op| matches!(op, craft_ui::render::PaintOp::Quad { bounds, .. } if *bounds == menu)).expect("the menu is drawn");
    assert!(video_at < menu_at, "the menu is painted over the video");
    let Some(mut gpu) = Gpu::headless() else { eprintln!("skipping the pixels: no GPU adapter"); return };
    let pixels = gpu.capture(&mut app, 400, 300, 1.0);
    let uploaded = gpu.stats().upload_bytes;
    assert_eq!(pixel(&pixels, 400, video_box.right() - 10.0, video_box.bottom() - 10.0), [0, 0, 200, 255], "the new frame shows");
    let inside_menu = (menu.x + menu.width / 2.0, (menu.y.max(video_box.y) + menu.bottom().min(video_box.bottom())) / 2.0);
    assert_ne!(pixel(&pixels, 400, inside_menu.0, inside_menu.1)[2], 200, "the menu covers the video where they overlap");
    assert!(uploaded >= (vw * vh * 4) as u64, "one frame was uploaded: {uploaded}");
    // A surface another renderer fills: registered once, sampled in place.
    let surface = image::external(vw, vh);
    let texture = craft_ui_gpu::frame_texture(&gpu.device, vw, vh, "player");
    gpu.queue.write_texture(texture.as_image_copy(), &frame(vw, vh, [0, 160, 0]), wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(vw * 4), rows_per_image: Some(vh) }, wgpu::Extent3d { width: vw, height: vh, depth_or_array_layers: 1 });
    gpu.set_external_image(surface, &texture.create_view(&Default::default()));
    let mut player = WebApp::rx(400.0, 300.0, move |_| column().child(div().id(Ids::Video).image(surface).w(px(400.0)).h(px(225.0))).into());
    player.frame(0.0);
    let pixels = gpu.capture(&mut player, 400, 300, 1.0);
    assert_eq!(pixel(&pixels, 400, 200.0, 100.0), [0, 160, 0, 255], "the external surface is drawn where the element is");
}
