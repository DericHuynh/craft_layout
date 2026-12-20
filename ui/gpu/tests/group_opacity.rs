//! Group opacity on the GPU: a translucent subtree is faded as one layer,
//! so where its children overlap only the top one shows (the same check
//! as `craft_ui`'s `tests/group_opacity.rs` for the software renderer and
//! the SVG writer).

use craft_ui::prelude::*;
use craft_ui::web::WebApp;
use craft_ui_gpu::Gpu;

#[test]
fn the_gpu_fades_a_group_as_one_layer() {
    let mut app = WebApp::rx(40.0, 20.0, |_| {
        column()
            .w(px(40.0))
            .h(px(20.0))
            .opacity(0.5)
            .child(column().w(px(20.0)).h(px(20.0)).bg(rgb(0xff0000)))
            .child(column().w(px(20.0)).h(px(20.0)).bg(rgb(0x0000ff)).place(At::overlay(|at| at.top(px(0.0)).left(px(10.0)))))
            .into()
    });
    app.frame(0.0);
    let Some(mut gpu) = Gpu::headless() else { eprintln!("skipping: no GPU adapter"); return };
    let pixels = gpu.capture(&mut app, 40, 20, 1.0);
    let at = |x: u32| { let i = ((10 * 40 + x) * 4) as usize; [pixels[i], pixels[i + 1], pixels[i + 2]] };
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(x, y)| (*x as i32 - y as i32).abs() <= 4);
    assert!(near(at(5), [255, 128, 128]), "red at half: {:?}", at(5));
    assert!(near(at(25), [128, 128, 255]), "blue at half: {:?}", at(25));
    assert!(near(at(15), at(25)), "the overlap shows only the top child: {:?} vs {:?}", at(15), at(25));
}
