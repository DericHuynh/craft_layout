//! [`WebApp`] runs a UI for a browser host. `web/craft-canvas.js` handles
//! input and the DOM. Interactive apps use WebGPU, with `craft_ui_gpu`
//! drawing [`WebApp::frame_passes`] directly into a retained texture.
//!
//! Headless tools and tests can request a compact command buffer from
//! [`WebApp::frame`]. `web/craft-headless.js` replays it on a Canvas 2D
//! context using the same glyph outlines that layout measured
//! ([`WebApp::glyph_outline`]).
//!
//! The encoder and driver are plain Rust. See `wasm-demo` for the
//! JavaScript bindings and headless test pages.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::app::Harness;
use crate::events::{self, Key, Modifiers, MouseButton};
use crate::input::{Input, TouchPhase};
#[cfg(feature = "std")]
use crate::graph::FullPaint;
use crate::graph::{self, Frame};
use crate::paint::{Bounds, PathCommand, PaintOp, Scene};
use crate::style::{Background, Rgba};
use alloc::rc::Rc;

/// Command codes of the frame buffer. Each command is a code followed by
/// its operands; floats are stored as their bits, colors as RGBA8.
pub mod host;

/// `wasm-bindgen`, for `export_app!`: apps don't depend on it themselves.
#[cfg(feature = "bindgen")]
#[doc(hidden)]
pub use wasm_bindgen;

#[cfg(all(target_arch = "wasm32", not(target_feature = "atomics")))]
pub use crate::local::Global;

/// The frame buffer's command codes, each with the operands that follow it.
pub mod op {
    /// `color full n`, then `n` passes `x0 y0 x1 y1 words` followed by
    /// `words` words of commands: the frame's damage, in device pixels. Each
    /// pass clips to its rectangle, clears it to `color` and replays its
    /// commands; the canvas keeps every pixel outside the rectangles. With
    /// `full` set, the one pass repaints the whole canvas, unclipped.
    pub const DAMAGE: u32 = crate::wire::DAMAGE;
    /// `x y w h r0 r1 r2 r3 opacity background border shadow` (see `encode`).
    pub const QUAD: u32 = crate::wire::QUAD;
    /// `x y w h width color r0 r1 r2 r3`.
    /// `font size color skew opacity n ids[n] x[n] y[n]`: glyph ids, then
    /// baseline x and y, each as a plane.
    pub const GLYPHS: u32 = crate::wire::GLYPHS;
    /// `x y sx sy opacity fill? [color] stroke? [color width] n commands`.
    pub const PATH: u32 = crate::wire::PATH;
    /// `x y w h color stroke_width fill opacity icon`.
    pub const ICON: u32 = crate::wire::ICON;
    /// `x y w h r0 r1 r2 r3`.
    pub const PUSH_CLIP: u32 = crate::wire::PUSH_CLIP;
    /// No operands: closes the innermost open clip, layer or transform.
    pub const POP_CLIP: u32 = crate::wire::POP_CLIP;
    /// `alpha`: a group composited at `alpha`, closed by `POP_CLIP`.
    pub const PUSH_LAYER: u32 = crate::wire::PUSH_LAYER;
    /// `a b c d e f`: what follows, up to its `POP_CLIP`, is drawn through that matrix.
    pub const PUSH_TRANSFORM: u32 = crate::wire::PUSH_TRANSFORM;
    /// `x y`: whole device pixels what follows moves by (`i32` bits).
    pub const SHIFT: u32 = crate::wire::SHIFT;
    /// `x y w h opacity image`: an image (`crate::image`) over the box.
    pub const IMAGE: u32 = crate::wire::IMAGE;
}

fn color(color: Rgba) -> u32 {
    let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    (channel(color.r) << 24) | (channel(color.g) << 16) | (channel(color.b) << 8) | channel(color.a)
}

/// The frame writer the encoder appends through (`crate::wire`,
/// verified): whatever it is handed, the frame it writes is valid.
type Writer = crate::wire::FrameWriter<crate::memory::RustVec>;

struct Encoder<'a> {
    out: &'a mut Writer,
    icons: &'a mut Vec<&'static str>,
    /// Glyph coordinates as words, reused for every run of the frame.
    words: Vec<u32>,
}

impl Encoder<'_> {
    /// Append the bits of `values` through the writer's verified `extend`.
    fn extend_bits(&mut self, values: &[f32]) {
        self.words.clear();
        self.words.extend(values.iter().map(|value| value.to_bits()));
        self.out.extend(&self.words);
    }

    fn f(&mut self, value: f32) {
        self.out.push(value.to_bits());
    }

    fn bounds(&mut self, bounds: &Bounds) {
        for v in [bounds.x, bounds.y, bounds.width, bounds.height] {
            self.f(v);
        }
    }

    fn radii(&mut self, radius: &[f32; 4]) {
        for &r in radius {
            self.f(r);
        }
    }

    fn icon(&mut self, data: &'static str) -> u32 {
        // Icons are static path strings: identify them by address.
        match self.icons.iter().position(|known| core::ptr::eq(known.as_ptr(), data.as_ptr()) && known.len() == data.len()) {
            Some(index) => index as u32,
            None => {
                self.icons.push(data);
                self.icons.len() as u32 - 1
            }
        }
    }
}

/// Write `scene` to `out` (replacing its words) as a full frame: the
/// whole canvas cleared to `background`, then every operation. New icons
/// are added to `icons`; their index is the icon id.
pub fn encode(scene: &Scene, background: Rgba, out: &mut Vec<u32>, icons: &mut Vec<&'static str>) {
    let mut writer = Writer::new(core::mem::take(out), color(background), true);
    writer.begin_pass([0; 4]);
    encode_ops(scene, &mut writer, icons);
    *out = writer.finish();
}

/// Write a frame to `out` (replacing its words): its damage, then each
/// rectangle's pass.
///
/// An incremental frame with no damage changes no pixel and encodes
/// nothing.
pub fn encode_frame(frame: &Frame, background: Rgba, out: &mut Vec<u32>, icons: &mut Vec<&'static str>) {
    out.clear();
    if !frame.full && frame.damage.is_empty() {
        return;
    }
    let mut writer = Writer::new(core::mem::take(out), color(background), frame.full);
    for (rect, pass) in frame.damage.iter().zip(&frame.passes) {
        writer.begin_pass([rect.x0, rect.y0, rect.x1, rect.y1].map(|v| v as u32));
        encode_ops(pass, &mut writer, icons);
    }
    *out = writer.finish();
}

/// Passes as a frame (see [`encode_frame`]): each rectangle cleared to
/// `clear` and its pass replayed. No rectangles, no words.
fn encode_passes(rects: &[crate::damage::IRect], passes: &[Scene], clear: Rgba, out: &mut Vec<u32>, icons: &mut Vec<&'static str>) {
    if rects.is_empty() {
        return;
    }
    let mut writer = Writer::new(Vec::new(), color(clear), false);
    for (rect, pass) in rects.iter().zip(passes) {
        writer.begin_pass([rect.x0, rect.y0, rect.x1, rect.y1].map(|v| v as u32));
        encode_ops(pass, &mut writer, icons);
    }
    out.extend(writer.finish());
}

/// Write a composited frame's layers to `out` (replacing its words), for a
/// host that keeps the root's pixels in a canvas of its own and composites
/// (`web/craft-headless.js`, `drawLayers`). Integers are `i32` bits, colors
/// RGBA8, rectangles `x0 y0 x1 y1`, frames as [`encode_frame`] writes them
/// (length first; 0 for none):
///
/// - `n`, then per layer: `id clear offset_x offset_y clip`, the composite
///   (`0 alpha 0` a blend, `0 alpha 1 a b c d origin_x origin_y` a blend
///   through a transform, `1 alpha color rect` one color, `2` settled),
///   `n_evict tiles…`, `n_tiles tiles…`, its raster frame (its damage, in
///   its space, cleared to `clear`), and when settled `n_interior rects…`
///   and its rim frame (drawn onto the canvas, not cleared);
/// - `n_retired ids…`;
/// - `n_composite rects…`: where the canvas is composited again.
pub fn encode_layers(frame: &Frame, out: &mut Vec<u32>, icons: &mut Vec<&'static str>) {
    let rect = |out: &mut Vec<u32>, r: &crate::damage::IRect| out.extend([r.x0, r.y0, r.x1, r.y1].map(|v| v as u32));
    let tiles = |out: &mut Vec<u32>, tiles: &[(i32, i32)]| {
        out.push(tiles.len() as u32);
        for &(x, y) in tiles {
            out.extend([x as u32, y as u32]);
        }
    };
    let framed = |out: &mut Vec<u32>, words: Vec<u32>| {
        out.push(words.len() as u32);
        out.extend(words);
    };
    out.clear();
    out.push(frame.layers.len() as u32);
    for layer in &frame.layers {
        out.extend([layer.id, color(layer.clear), layer.offset.0 as u32, layer.offset.1 as u32]);
        rect(out, &layer.clip);
        match &layer.composite {
            graph::Composite::Blend { alpha, transform } => {
                out.extend([0, alpha.to_bits()]);
                match transform {
                    Some(t) => {
                        out.push(1);
                        out.extend([t.matrix[0], t.matrix[1], t.matrix[2], t.matrix[3], t.origin[0], t.origin[1]].map(f32::to_bits));
                    }
                    None => out.push(0),
                }
            }
            graph::Composite::Solid { color: fill, rect: at, alpha } => {
                out.extend([1, alpha.to_bits(), color(*fill)]);
                rect(out, at);
            }
            graph::Composite::Split { .. } => out.push(2),
        }
        tiles(out, &layer.evict);
        tiles(out, &layer.tiles);
        let mut raster = Vec::new();
        encode_passes(&layer.damage, &layer.passes, layer.clear, &mut raster, icons);
        framed(out, raster);
        if let graph::Composite::Split { interior, rim, rim_passes } = &layer.composite {
            out.push(interior.len() as u32);
            for r in interior {
                rect(out, r);
            }
            let mut words = Vec::new();
            encode_passes(rim, rim_passes, Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }, &mut words, icons);
            framed(out, words);
        }
    }
    out.push(frame.retired.len() as u32);
    out.extend(frame.retired.iter().copied());
    out.push(frame.composite.len() as u32);
    for r in &frame.composite {
        rect(out, r);
    }
}

fn encode_ops(scene: &Scene, out: &mut Writer, icons: &mut Vec<&'static str>) {
    let mut e = Encoder { out, icons, words: Vec::new() };
    for paint in &scene.ops {
        match paint {
            PaintOp::Shift { x, y } => {
                e.out.push(op::SHIFT);
                e.out.push(*x as u32);
                e.out.push(*y as u32);
            }
            PaintOp::Quad { bounds, background, border, border_color, dashed, radius, corners, shadows, opacity } => {
                e.out.push(op::QUAD);
                e.bounds(bounds);
                e.radii(radius);
                // The corners' superellipse exponent: 2 round.
                e.f(*corners);
                e.f(*opacity);
                // Background: 0 none, 1 solid color, 2 linear (angle),
                // 3 radial (center), 4 conic (from, center); gradients then
                // their stops.
                let stops_of = |e: &mut Encoder<'_>, stops: &[(f32, Rgba)]| {
                    e.out.push(stops.len() as u32);
                    for (offset, stop) in stops {
                        e.f(*offset);
                        e.out.push(color(*stop));
                    }
                };
                match background {
                    None => e.out.push(0),
                    Some(Background::Solid(fill)) => e.out.extend(&[1, color(*fill)]),
                    Some(Background::Linear(angle, stops)) => {
                        e.out.push(2);
                        e.f(*angle);
                        stops_of(&mut e, stops);
                    }
                    Some(Background::Radial(center, stops)) => {
                        e.out.push(3);
                        e.f(center[0]);
                        e.f(center[1]);
                        stops_of(&mut e, stops);
                    }
                    Some(Background::Conic(from, center, stops)) => {
                        e.out.push(4);
                        e.f(*from);
                        e.f(center[0]);
                        e.f(center[1]);
                        stops_of(&mut e, stops);
                    }
                }
                // Border: widths, colors (top, right, bottom, left), dashed.
                for &width in border {
                    e.f(width);
                }
                for side in border_color {
                    e.out.push(color(*side));
                }
                e.out.push(u32::from(*dashed));
                // Shadows: their count, then x y blur spread color inset each.
                e.out.push(shadows.len() as u32);
                for shadow in shadows {
                    e.f(shadow.x);
                    e.f(shadow.y);
                    e.f(shadow.blur);
                    e.f(shadow.spread);
                    e.out.push(color(shadow.color));
                    e.out.push(u32::from(shadow.inset));
                }
            }
            PaintOp::Glyphs { font, size, color: fill, skew, opacity, start, end } => {
                e.out.extend(&[op::GLYPHS, *font]);
                e.f(*size);
                e.out.push(color(*fill));
                e.f(*skew);
                e.f(*opacity);
                // Three bulk copies: the planes are already in frame order.
                let (start, end) = (*start as usize, *end as usize);
                let glyphs = &scene.glyphs;
                e.out.push((end - start) as u32);
                e.out.extend(&glyphs.ids[start..end]);
                e.extend_bits(&glyphs.x[start..end]);
                e.extend_bits(&glyphs.y[start..end]);
            }
            PaintOp::Path { bounds, view, commands, fill, stroke, opacity } => {
                e.out.push(op::PATH);
                e.f(bounds.x);
                e.f(bounds.y);
                e.f(if view.0 > 0.0 { bounds.width / view.0 } else { 1.0 });
                e.f(if view.1 > 0.0 { bounds.height / view.1 } else { 1.0 });
                e.f(*opacity);
                match fill {
                    Some(fill) => e.out.extend(&[1, color(*fill)]),
                    None => e.out.push(0),
                }
                match stroke {
                    Some((stroke, width)) => {
                        e.out.extend(&[1, color(*stroke)]);
                        e.f(*width);
                    }
                    None => e.out.push(0),
                }
                e.out.push(commands.len() as u32);
                for command in commands {
                    match *command {
                        PathCommand::MoveTo(x, y) => {
                            e.out.push(command.wire_code());
                            e.f(x);
                            e.f(y);
                        }
                        PathCommand::LineTo(x, y) => {
                            e.out.push(command.wire_code());
                            e.f(x);
                            e.f(y);
                        }
                        PathCommand::QuadTo(cx, cy, x, y) => {
                            e.out.push(command.wire_code());
                            for v in [cx, cy, x, y] {
                                e.f(v);
                            }
                        }
                        PathCommand::CubicTo(ax, ay, bx, by, x, y) => {
                            e.out.push(command.wire_code());
                            for v in [ax, ay, bx, by, x, y] {
                                e.f(v);
                            }
                        }
                        PathCommand::ArcTo(rx, ry, large, sweep, x, y) => {
                            e.out.push(command.wire_code());
                            e.f(rx);
                            e.f(ry);
                            e.out.extend(&[u32::from(large), u32::from(sweep)]);
                            e.f(x);
                            e.f(y);
                        }
                        PathCommand::Close => e.out.push(command.wire_code()),
                    }
                }
            }
            PaintOp::Icon { bounds, data, color: stroke, stroke_width, fill, opacity } => {
                e.out.push(op::ICON);
                e.bounds(bounds);
                e.out.push(color(*stroke));
                e.f(*stroke_width);
                e.out.push(u32::from(*fill));
                e.f(*opacity);
                let id = e.icon(data);
                e.out.push(id);
            }
            PaintOp::Image { bounds, image, opacity } => {
                e.out.push(op::IMAGE);
                e.bounds(bounds);
                e.f(*opacity);
                e.out.push(*image);
            }
            PaintOp::PushClip { bounds, radius, corners } => {
                e.out.push(op::PUSH_CLIP);
                e.bounds(bounds);
                e.radii(radius);
                e.f(*corners);
            }
            PaintOp::PushLayer { opacity } => {
                e.out.push(op::PUSH_LAYER);
                e.f(*opacity);
            }
            PaintOp::PushTransform { matrix } => {
                e.out.push(op::PUSH_TRANSFORM);
                for &word in matrix {
                    e.f(word);
                }
            }
            PaintOp::PopClip => e.out.push(op::POP_CLIP),
        }
        // Keep the command if the grammar allows it here.
        e.out.commit();
    }
}

/// Whether `words` is a frame of the format `encode_frame` writes (the
/// grammar of `crate::wire`, verified).
pub fn frame_valid(words: &[u32]) -> bool {
    crate::wire::validate(words)
}

/// A valid frame's commands, pass by pass: each one's code and the word of
/// its first operand. For checking a decoder.
#[cfg(feature = "std")]
#[doc(hidden)]
pub fn frame_commands(words: &[u32]) -> Option<Vec<Vec<(u32, usize)>>> {
    crate::wire::commands(words)
}

/// A UI running in a host that draws its frames into a canvas.
pub struct WebApp {
    harness: Harness,
    /// When checking, the full paint the canvas showed after the last frame.
    #[cfg(feature = "std")]
    checked: Option<Option<FullPaint>>,
    frame: Vec<u32>,
    /// With compositing on, the frame's layers (`encode_layers`).
    layers: Vec<u32>,
    icons: Vec<&'static str>,
    time: Option<f64>,
    outline: Rc<[f32]>,
    pointer: (f32, f32),
    /// The accessibility tree as the host's mirror last received it.
    retained: crate::a11y::Retained,
}

impl WebApp {
    /// A window of `width` × `height` logical pixels running `app` (see
    /// [`Harness::rx`]).
    pub fn rx(width: f32, height: f32, app: impl for<'b> FnOnce(&mut crate::rx::Ui<'b>) -> crate::rx::View<'b>) -> Self {
        Self::with_harness(Harness::rx(width, height, app))
    }

    /// [`rx`](Self::rx) without the inspector's records (where each element
    /// was built, its style layers), as [`Harness::measured`]: what an
    /// element costs an app, for measuring.
    #[doc(hidden)]
    pub fn measured(width: f32, height: f32, app: impl for<'b> FnOnce(&mut crate::rx::Ui<'b>) -> crate::rx::View<'b>) -> Self {
        Self::with_harness(Harness::measured(width, height, app))
    }

    fn with_harness(harness: Harness) -> Self {
        Self {
            harness,
            #[cfg(feature = "std")]
            checked: None,
            frame: Vec::new(),
            layers: Vec::new(),
            icons: Vec::new(),
            time: None,
            outline: Rc::from(Vec::new()),
            pointer: (0.0, 0.0),
            retained: crate::a11y::Retained::new(),
        }
    }

    /// Snap element edges to the canvas's device pixels: `scale` is the
    /// page's `devicePixelRatio`. Edges land on whole device pixels, so
    /// borders and backgrounds stay crisp.
    pub fn set_pixel_scale(&mut self, scale: f32) {
        self.harness.enter_window();
        graph::with(|graph| graph.set_pixel_scale(Some(scale)));
    }

    /// The window was maximized or restored (a title bar shows restore or
    /// maximize).
    pub fn set_maximized(&mut self, maximized: bool) {
        self.harness.enter_window();
        crate::env::set(crate::env::Maximized, maximized);
    }

    /// The window changed size. Resizing a canvas clears it, so the next
    /// frame always redraws.
    // The browser's events, each as the one `Input` it is (`Host::send`).

    pub fn resize(&mut self, width: f32, height: f32) { self.device(Input::Resize(width, height)) }

    /// The pointer moved to `(x, y)`.
    pub fn pointer_move(&mut self, x: f32, y: f32, modifiers: Modifiers) { self.device(Input::PointerMove { x, y, modifiers }) }

    /// The pointer moved to `(x, y)` with a button `held` or not (the
    /// browser's `buttons`). A move with none held while the app still
    /// holds a press is the release it never saw, outside the window: the
    /// press is released there first (`events::pointer_move_held`).
    pub fn pointer_move_held(&mut self, x: f32, y: f32, held: bool, modifiers: Modifiers) {
        self.harness.enter_window();
        if let Some(button) = crate::events::held_button().filter(|_| !held) {
            self.device(Input::PointerUp { x, y, button, modifiers });
        }
        self.device(Input::PointerMove { x, y, modifiers })
    }

    /// A mouse button went down at `(x, y)`.
    pub fn pointer_down(&mut self, x: f32, y: f32, button: MouseButton, modifiers: Modifiers) { self.device(Input::PointerDown { x, y, button, modifiers }) }

    /// The pointer left the canvas: nothing is hovered.
    pub fn pointer_leave(&mut self) { self.device(Input::PointerLeave) }

    /// A mouse button came up at `(x, y)`.
    pub fn pointer_up(&mut self, x: f32, y: f32, button: MouseButton, modifiers: Modifiers) { self.device(Input::PointerUp { x, y, button, modifiers }) }

    /// The wheel turned at `(x, y)` by `dx`, `dy` pixels (down and right positive).
    pub fn wheel(&mut self, x: f32, y: f32, dx: f32, dy: f32, modifiers: Modifiers) { self.device(Input::Wheel { x, y, dx, dy, modifiers }) }

    /// A touch: `kind` 0 move, 1 down, 2 up, 3 cancel, at time `t`
    /// (milliseconds). A drag past the slop scrolls; a quick one flings.
    pub fn touch(&mut self, kind: u32, x: f32, y: f32, t: f64) {
        let phase = match kind { 0 => TouchPhase::Move, 1 => TouchPhase::Start, 2 => TouchPhase::End, _ => TouchPhase::Cancel };
        self.device(Input::Touch { phase, x, y, t })
    }

    /// A key went down, with modifiers held.
    pub fn key_down(&mut self, key: Key, modifiers: Modifiers) { self.device(Input::Press(key, modifiers)) }

    /// A key held down repeated, with modifiers held.
    pub fn key_repeat(&mut self, key: Key, modifiers: Modifiers) { self.device(Input::Repeat(key, modifiers)) }

    /// The browser took the press held away (`pointercancel`).
    pub fn pointer_cancel(&mut self) { self.device(Input::Cancel) }

    /// The pointer's contact area for the presses that follow (a pen's or
    /// a finger's `width` and `height`).
    pub fn pointer_contact(&mut self, width: f32, height: f32) { self.device(Input::Contact(width, height)) }

    /// A key down while the input method composes text.
    pub fn key_composing(&mut self, key: Key, modifiers: Modifiers) { self.device(Input::Composing(key, modifiers)) }

    /// Text typed into the focused element.
    pub fn type_text(&mut self, text: &str) { self.device(Input::Type(text.into())) }

    /// A device's input: it names no element, so it always lands.
    fn device(&mut self, input: Input<'_>) {
        let _ = crate::input::Host::send(self, input);
    }

    fn advance_to(&mut self, now: f64) {
        let now = self.time.map_or(now, |last| now.max(last));
        let elapsed = self.time.map_or(0.0, |last| now - last);
        self.time = Some(now);
        let _s = crate::stages::span("advance");
        self.harness.advance(elapsed);
    }

    /// Advance to `now` (milliseconds on any monotonic clock) and return
    /// headless frame commands when anything visible changed. WebGPU uses
    /// [`Self::frame_passes`] to draw directly.
    pub fn frame(&mut self, now: f64) -> Option<&[u32]> {
        self.harness.enter_window();
        self.advance_to(now);
        // Shifts travel as whole device pixels (`op::SHIFT`): the canvas
        // moves pixels exactly, as a composited layer does.
        let (frame, background) = graph::with(|graph| graph.paint_dirty.then(|| (graph.paint_frame(), graph.background))).flatten()?;
        // Copying existing pixels via `Frame::moves` is a separate operation.
        // The headless wire has no copy command, so leave pixel moves off.
        #[cfg(feature = "std")]
        self.check(&frame);
        let _s = crate::stages::span("encode");
        self.frame.clear();
        encode_frame(&frame, background, &mut self.frame, &mut self.icons);
        self.layers.clear();
        if frame.composited {
            // Composited: the root's passes (possibly none) go to its own
            // canvas, and the layers say what to show over it.
            if self.frame.is_empty() {
                self.frame = Writer::new(core::mem::take(&mut self.frame), color(background), false).finish();
            }
            encode_layers(&frame, &mut self.layers, &mut self.icons);
        }
        #[cfg(feature = "std")]
        if self.checked.is_some() && !self.frame.is_empty() {
            assert!(crate::wire::validate(&self.frame), "an encoded frame breaks the frame grammar (crate::wire)");
        }
        (!self.frame.is_empty()).then_some(&self.frame[..])
    }

    /// When to call [`frame`](Self::frame) next if no input comes (see
    /// [`Harness::next_wakeup`](crate::app::Harness::next_wakeup)).
    pub fn next_wakeup(&mut self) -> crate::app::Wakeup {
        self.harness.enter_window();
        self.harness.next_wakeup()
    }

    /// The last frame's layers when compositing is on (see
    /// [`encode_layers`]); empty otherwise.
    pub fn layers(&self) -> &[u32] {
        self.harness.enter_window();
        &self.layers
    }

    /// Advance to `now` and return the incremental frame and background for
    /// WebGPU to draw directly, or `None` when nothing changed.
    pub fn frame_passes(&mut self, now: f64) -> Option<(crate::graph::Frame, crate::style::Rgba)> {
        self.harness.enter_window();
        self.advance_to(now);
        let (frame, background) = graph::with(|graph| graph.paint_dirty.then(|| (graph.paint_frame(), graph.background))).flatten()?;
        #[cfg(feature = "std")]
        self.check(&frame);
        Some((frame, background))
    }

    /// With `check_frames` on: `frame` against a fresh full paint.
    #[cfg(feature = "std")]
    fn check(&mut self, frame: &crate::graph::Frame) {
        let Some(previous) = &mut self.checked else { return };
        let scale = graph::with(|graph| graph.scale).unwrap_or(1.0);
        let resolved = frame.clone().resolved(scale);
        let result = graph::with(|graph| {
            let mut after = graph.full_paint();
            after.tiles = resolved.layers.iter().map(|layer| (layer.id, layer.tiles.clone())).collect();
            let result = match previous.as_ref() {
                Some(before) => graph::check_frame(graph, before, &after, &resolved),
                None if resolved.full => graph::check_frame(graph, &after, &after, &resolved),
                None => Err("the first checked frame must repaint everything".into()),
            };
            // Composited: the screen shows the flat frame where it changed.
            let result = result.and_then(|()| graph::check_composite(graph, previous.as_ref(), &after, &resolved).map_err(|e| format!("composite: {e}")));
            // With update flashes on: they cover every change.
            let flashes = graph::take_last_updates();
            let result = match (result, previous.as_ref()) {
                (Ok(()), Some(before)) if graph.flash_active() => graph::check_flashes(before, &after, &resolved, &flashes, &|el, moved| graph.flashing_now(el, moved)).map_err(|e| format!("flashes: {e}")),
                (result, _) => result,
            };
            if let Some(before) = previous.as_mut() {
                after.retain_sleepers(graph, before);
            }
            *previous = Some(after);
            result
        });
        if let Some(Err(error)) = result {
            panic!("an incremental frame differs from a full repaint: {error}");
        }
    }

    /// Repaint the whole canvas at the next frame.
    pub fn repaint_all(&mut self) {
        self.harness.enter_window();
        graph::with(|graph| graph.invalidate_all());
    }

    /// Check every frame from now on against a fresh full paint: that the
    /// cached segments are current, that every changed operation lies in
    /// the damage, and that the replay keeps every operation meeting it.
    /// These are the premises of `ui/proofs/repaint.rs`. Slow: for tests,
    /// and only with the `std` feature.
    #[doc(hidden)]
    #[cfg(feature = "std")]
    pub fn check_frames(&mut self) {
        self.harness.enter_window();
        self.checked = Some(None);
        graph::with(|graph| graph.invalidate_all());
    }

    /// A glyph's outline in ems, y up: `0 x y` move, `1 x y` line,
    /// `2 cx cy x y` quadratic, `3 c1x c1y c2x c2y x y` cubic, `4` close.
    pub fn glyph_outline(&mut self, font: u32, glyph: u32) -> &[f32] {
        self.harness.enter_window();
        self.outline = graph::with(|graph| graph.glyph_outline(font, glyph)).unwrap_or_else(|| Rc::from(Vec::new()));
        &self.outline
    }

    /// An icon's SVG path data, by the id frames refer to it with.
    pub fn icon(&self, id: u32) -> &'static str {
        self.harness.enter_window();
        self.icons.get(id as usize).copied().unwrap_or("")
    }

    /// Whether the pointer is over something clickable, for the cursor.
    pub fn pointer_cursor(&self) -> bool {
        self.harness.enter_window();
        let (x, y) = self.pointer;
        graph::with(|graph| {
            let Some(hit) = graph.hit(x, y) else { return false };
            graph.path(hit).into_iter().any(|el| graph.data(el).is_some_and(|data| data.style.cursor_pointer))
        })
        .unwrap_or(false)
    }

    /// The whole accessibility tree as JSON, bounds in window coordinates,
    /// for test tools; the mirror takes updates (`accessibility_update`).
    pub fn accessibility_json(&mut self) -> String {
        self.harness.enter_window();
        crate::a11y::to_json(&self.harness.accessibility())
    }

    /// What changed in the accessibility tree since the last call, as JSON
    /// (`TreeUpdate::to_json`); empty when nothing did. The host applies it
    /// to its mirror right after the frame it follows, so the mirror never
    /// lags the canvas. `reset` sends the whole tree.
    pub fn accessibility_update(&mut self, reset: bool) -> String {
        self.harness.enter_window();
        if reset {
            self.retained.reset();
        }
        let update = self.retained.update(self.harness.accessibility());
        if update.is_empty() { String::new() } else { update.to_json() }
    }

    /// Write an accessibility update for a mirror supporting compact
    /// geometry. The optional `geometry` array holds runs of five numbers
    /// `[id, x, y, width, height, ...]` for nodes whose only change was
    /// their parent-relative bounds. A reset still sends the whole tree.
    /// Shares its baseline with [`Self::accessibility_update`].
    pub fn write_accessibility_patch(&mut self, reset: bool, out: &mut String) {
        self.harness.enter_window();
        if reset { self.retained.reset(); }
        self.retained.write_patch(self.harness.accessibility(), out);
    }

    /// Assistive technology acted on node `id`: 0 activates it (a click at
    /// its center), 1 focuses it.
    pub fn a11y_action(&mut self, id: u64, action: u32) {
        self.harness.enter_window();
        let Some(el) = graph::with(|graph| graph.from_a11y_id(id)).flatten() else { return };
        match action {
            // A click on the element itself, whatever is drawn over it.
            0 => events::a11y_click(el),
            _ => events::focus_element(el),
        }
    }

    /// A developer's description of the element at `(x, y)` and its
    /// ancestors (devtools: `craftInspect(x, y)` in the browser console).
    pub fn inspect(&mut self, x: f32, y: f32) -> String {
        self.harness.enter_window();
        crate::app::settle();
        graph::with(|graph| graph.hit(x, y).map(|el| graph.inspect(el))).flatten().unwrap_or_default()
    }

    /// The selected text, for the platform's copy (`crate::editing`).
    pub fn copy_text(&mut self) -> Option<String> {
        self.harness.enter_window();
        crate::editing::copy_text()
    }

    /// The selected text, removed from the field it was in (cut).
    pub fn cut_text(&mut self) -> Option<String> {
        self.harness.enter_window();
        crate::editing::cut_text()
    }

    /// The platform pasted `text`.
    pub fn paste(&mut self, text: &str) { self.device(Input::Paste(text.into())) }

    /// An input method is composing `text` (EditContext's text update).
    pub fn compose(&mut self, text: &str) { self.device(Input::Compose(text.into())) }

    /// An input method committed `text`.
    pub fn commit(&mut self, text: &str) { self.device(Input::Commit(text.into())) }

    /// Where the focused field's caret is, in logical pixels, for the input
    /// method's candidate window.
    pub fn ime_rect(&mut self) -> Option<crate::paint::Bounds> {
        self.harness.enter_window();
        crate::app::settle();
        crate::editing::ime_rect()
    }

    /// A lightweight IME purpose query. Desktop hosts can switch to a
    /// secure keyboard without copying the field's text on each frame.
    pub fn password_kind(&mut self) -> Option<crate::editing::PasswordKind> {
        self.harness.enter_window();
        graph::with(|g| g.data(g.focus.focused?)?.extra()?.semantics.as_deref()?.declared.password).flatten()
    }

    /// What the platform's text input sees of the focused field, for the
    /// page to mirror into its EditContext: see
    /// [`crate::editing::TextInputState`].
    pub fn text_input_state(&mut self) -> Option<crate::editing::TextInputState> { self.harness.text_input_state() }

    /// The boxes of the focused field's characters from UTF-16 position
    /// `start` to `end`, in logical pixels: see [`crate::editing::char_rects`].
    pub fn char_rects(&mut self, start: usize, end: usize) -> Vec<crate::paint::Bounds> { self.harness.char_rects(start, end) }

    /// The platform replaced UTF-16 positions `start..end` of the focused
    /// field's text with `text` (an input method's edit, an
    /// autocorrection, dictation): `Input::ReplaceText`. Whether the field
    /// took it.
    pub fn replace_text(&mut self, start: usize, end: usize, text: &str, selection: Option<(usize, usize)>) -> bool {
        crate::input::Host::send(self, Input::ReplaceText { start, end, text: text.into(), selection }).is_ok()
    }

    /// The platform selected UTF-16 positions `anchor` to `caret` of the
    /// focused field (a selection handle dragged): `Input::SelectText`.
    /// Whether a field took it.
    pub fn select_text(&mut self, anchor: usize, caret: usize) -> bool {
        crate::input::Host::send(self, Input::SelectText { anchor, caret }).is_ok()
    }

    /// The underlying harness, for queries such as element bounds.
    /// The user asks to close this window: its close hooks answer
    /// (`Ui::on_close_request`). Whether it may close.
    pub fn request_close(&mut self) -> bool {
        self.harness.enter_window();
        crate::window::request_close()
    }

    /// Files dropped on this window at `(x, y)`, from the desktop: they go
    /// to the drop target under the point. Whether one took them.
    pub fn drop_files(&mut self, x: f32, y: f32, paths: Vec<String>) -> bool {
        crate::input::Host::send(self, Input::DropFiles { x, y, paths }).is_ok()
    }

    /// Trusted host files with read access. Keep original paths for legacy
    /// drop handlers, and grant no filesystem access to scripted drop inputs.
    pub fn drop_file_handles(&mut self, x: f32, y: f32, files: Vec<(String, crate::rx::components::FileHandle)>) -> bool {
        self.harness.enter_window();
        let (paths, handles) = files.into_iter().unzip();
        crate::events::drop_with_handles(x, y, crate::events::DragData::Files(paths), handles)
    }

    /// The harness driving this app, for tests and scripts.
    pub fn harness(&mut self) -> &mut Harness {
        self.harness.enter_window();
        &mut self.harness
    }
}

#[cfg(test)]
mod tests {

    /// The ids this file names.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    #[allow(dead_code)]
    enum Ids {
        Count,
    }

    impl crate::name::Names<crate::name::kind::Id> for Ids {}

    use super::{WebApp, op};
    use crate::prelude::*;

    #[test]
    fn frames_encode_only_when_something_changes() {
        let count = HostCell::new(0i32);
        let c = count.clone();
        let mut app = WebApp::rx(200.0, 100.0, move |_| column().id(Ids::Count).p_2().child(text(move |cx| crate::rx::Text::data(alloc::format!("{}", c.get(cx))))).into());
        let first = app.frame(0.0).expect("the first frame").to_vec();
        // The first frame repaints the whole canvas in one pass.
        assert_eq!(&first[..4], &[op::DAMAGE, first[1], 1, 1]);
        assert!(first.contains(&op::GLYPHS));
        assert!(app.frame(16.0).is_none(), "an idle frame");
        count.set(1);
        let next = app.frame(32.0).expect("a frame after the change").to_vec();
        // Only the changed glyph is repainted: a small rectangle.
        assert_eq!(&next[..3], &[op::DAMAGE, next[1], 0]);
        assert!(next[3] >= 1, "{next:?}");
        let rect = &next[4..8];
        let (width, height) = (rect[2] as i32 - rect[0] as i32, rect[3] as i32 - rect[1] as i32);
        assert!(width < 16 && height < 20, "damage {width} x {height}");
    }

    /// Glyph placement runs vector kernels on wasm with `simd128` and scalar
    /// loops elsewhere; both must place every glyph at the same bits.
    #[test]
    fn glyph_placement_is_identical_on_every_target() {
        let mut app = WebApp::rx(320.0, 600.0, |_| {
            column()
                .p_3()
                .gap_2()
                .children((0..6).map(|i| {
                    column()
                        .text_sm()
                        .when(i % 2 == 1, |div| div.text_center().font_semibold())
                        .child(crate::rx::Text::untranslated("Kerning: AVA Wave. Ligatures: office, fluffy. Wrapped at break opportunities, placed in runs."))
                }))
                .into()
        });
        let _ = app.frame(0.0);
        let scene = app.harness().paint();
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let glyphs = &scene.glyphs;
        for word in glyphs.ids.iter().copied().chain(glyphs.x.iter().map(|x| x.to_bits())).chain(glyphs.y.iter().map(|y| y.to_bits())) {
            hash = (hash ^ u64::from(word)).wrapping_mul(0x0100_0000_01b3);
        }
        assert!(glyphs.len() > 400, "{}", glyphs.len());
        assert_eq!((glyphs.len(), hash), (546, 4105834998650156661));
    }

    #[test]
    fn glyph_outlines_are_available_for_encoded_glyphs() {
        let mut app = WebApp::rx(200.0, 100.0, |_| column().child(crate::rx::Text::untranslated("Hi")).into());
        let frame = app.frame(0.0).unwrap().to_vec();
        let at = frame.iter().position(|&word| word == op::GLYPHS).unwrap();
        let (font, count, glyph) = (frame[at + 1], frame[at + 6], frame[at + 7]);
        assert_eq!(count, 2);
        assert!(!app.glyph_outline(font, glyph).is_empty());
    }
}

impl crate::input::Host for WebApp {
    /// The harness's, and what the browser host keeps besides: where the
    /// pointer is, and a repaint after a resize or while a fling runs.
    fn send(&mut self, input: Input<'_>) -> Result<(), String> {
        self.harness.enter_window();
        match &input {
            Input::PointerMove { x, y, .. } | Input::Touch { x, y, .. } => self.pointer = (*x, *y),
            _ => {}
        }
        // The next frame counts momentum from lift-off, using only the
        // portion of the frame's interval after the gesture ended.
        if let Input::Touch { phase: TouchPhase::End | TouchPhase::Cancel, t, .. } = &input
            && t.is_finite() && self.time.is_some_and(|last| *t > last)
        {
            self.advance_to(*t);
        }
        let resized = matches!(input, Input::Resize(..));
        crate::input::Host::send(&mut self.harness, input)?;
        if resized || events::flinging() { graph::with(|graph| graph.paint_dirty = true); }
        Ok(())
    }

    fn semantics(&self) -> Vec<crate::a11y::A11yNode> { crate::input::Host::semantics(&self.harness) }
}
