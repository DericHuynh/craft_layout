// craft-canvas: runs a craft_ui wasm module and draws its frames into one
// <canvas>. The page has no other UI elements: layout, text and widgets all
// render here, from the command buffer craft_ui::web::encode writes.
//
// The module exports (see wasm-demo/src/lib.rs):
//   memory
//   craft_start(width, height)            craft_resize(width, height)
//   craft_pixel_scale(devicePixelRatio)   (optional: snap edges to device pixels)
//   craft_pointer(kind, x, y, button, modifiers)   kind 0 move, 1 down, 2 up, 3 leave, 4 move with no button, 5 cancel, 6 contact area (x wide, y high)
//   craft_wheel(x, y, dx, dy, modifiers)  craft_key(code, modifiers)
//   craft_touch(kind, x, y, time_ms)      kind 0 move, 1 down, 2 up, 3 cancel
//   craft_assistive_touch(kind, x, y, time_ms) kind 0 tentative down, 1 native dragstart
//   craft_frame(now) -> words (0 when nothing changed), craft_frame_ptr()
//   craft_glyph(font, glyph) -> floats, craft_glyph_ptr()
//   craft_icon(id) -> bytes, craft_icon_ptr(id)
//   craft_image_size(id) -> w << 16 | h, craft_image_version(id),
//   craft_image_ptr(id) -> RGBA (null for an external surface: the page
//                                 gives its source with craft.setImageSource)
//   craft_cursor() -> 1 over something clickable
//   craft_open_url() -> bytes            (optional: URLs the app asked to
//                                         open, one per line, in the text
//                                         buffer; read after each input)
//   craft_set_reduced_motion(on)          (optional: the user's reduced-motion
//                                          setting, from matchMedia)
//   craft_repaint_all()                   (optional: repaint everything next
//                                         frame, for comparing with frames
//                                         that repaint only what changed)
//   craft_a11y_update(reset) -> bytes, craft_a11y_ptr()  (optional: what
//                                         changed in the accessibility tree
//                                         since the last call, as JSON, see
//                                         craft_ui::a11y::TreeUpdate; reset 1
//                                         sends all of it)
//   craft_a11y() -> bytes                 (optional: the whole tree, bounds
//                                         in window coordinates, for tools)
//   craft_a11y_action(id, action)         0 activate, 1 focus
//   craft_text_buffer(len) -> ptr, craft_text_ptr()   (optional: text editing)
//   craft_browser_language(), craft_browser_time_zone()  (UTF-8 in the text buffer)
//   craft_file_drag(kind, x, y, allowed, modifiers) -> operation (optional:
//   native file drag metadata in the text buffer: 0 preview, 1 drop, 2 leave)
//   craft_copy() / craft_cut() -> bytes   craft_paste() craft_compose() craft_commit()
//   craft_ime() -> 1 when a field has focus, craft_ime_ptr() -> [x, y, w, h]
//   craft_text_input() -> bytes or -1, craft_char_bounds(start, end) -> count,
//   craft_numbers_ptr() -> f64s, craft_replace(start, end, anchor, caret),
//   craft_select(anchor, caret)          (optional: the focused field's text,
//                                         selection and boxes for the
//                                         platform's text input, and its edits
//                                         back; positions in UTF-16 units)
//   craft_script() -> bytes (the line in craft_text_buffer), craft_locale(code)
//                                         the page gets window.craftScript
//                                         and window.craftCall)
//   craft_pref(code, on)                  (optional: platform preferences)
//   craft_updates() -> count, craft_updates_ptr() -> [x0, y0, x1, y1,
//                                         kind, el_low, el_high] i32s
//                                         (optional: devtools; what changed
//                                         since the last call while flashing
//                                         is on: kind 0 repainted, 1 layout
//                                         moved or resized, 2 the whole
//                                         canvas repainted, 3 an element
//                                         flashed lately moved (a scroll):
//                                         its flash follows; drawn as fading
//                                         outlines over the canvas)
//   craft_flash_updates(on), craft_flashing() -> 1 when on
//   craft_inspect(x, y) -> bytes          (optional: devtools; the page gets
//                                         `craftInspect(x, y)`, and Alt+Shift
//                                         click logs the element under it)
//
// Text editing: Ctrl/Cmd shortcuts reach the app as keys; the page's copy,
// cut and paste events go through the app's selection; an input method
// composes through EditContext where the browser has it (else a hidden
// textarea at the caret), with the candidate window placed at the caret.
// The EditContext mirrors the focused field's whole text, selection and
// character boxes, so the platform's selection handles, toolbar and
// suggestions work on it as on a native field.
//
// Screen readers cannot read a canvas, so `run` mirrors the accessibility
// tree into an invisible DOM over it (`applyAccessibility`): real buttons,
// links, headings and text at the elements' places, whose focus and
// activation go back to the app. Keyboard focus follows the app's. The
// mirror is retained: after each frame it applies only what changed, so
// it is current at every frame, not some time after.
//
// For test tools, each mirrored element carries its id (`.id(Ids::Save)`)
// in `data-testid` (or `options.testIdAttribute`), so Playwright's
// `getByTestId('Ids::Save')` finds it beside `getByRole`; and
// `window.craftSettled()` (also returned as `settled`) resolves once frames
// stop and the mirror is current: `await page.evaluate(() => craftSettled())`
// after an action, before a query. The canvas, not the mirror, takes real
// pointer input, so Playwright clicks a mirrored element with
// `click({ force: true })`: the click lands on the canvas at the element's
// place and reaches the app as a person's would.
//
// Each frame repaints device-pixel rectangles, each with the operations
// meeting it; pixels outside them keep the previous frame (see `draw`).

const DAMAGE = 1, QUAD = 2, GLYPHS = 4, PATH = 5, ICON = 6, PUSH_CLIP = 7, POP_CLIP = 8, PUSH_LAYER = 9, PUSH_TRANSFORM = 10, SHIFT = 11, IMAGE = 12;

const NAMED_KEYS = {
  Enter: 1, Escape: 2, Tab: 3, Backspace: 4, Delete: 5, ' ': 6, ArrowLeft: 7, ArrowRight: 8,
  ArrowUp: 9, ArrowDown: 10, Home: 11, End: 12, PageUp: 13, PageDown: 14, ContextMenu: 15,
};
// F1 to F24.
for (let n = 1; n <= 24; n++) NAMED_KEYS[`F${n}`] = 100 + n;
const CHAR_KEY = 0x8000_0000;

function rgba(u, scale = 1) {
  return `rgba(${u >>> 24},${(u >>> 16) & 255},${(u >>> 8) & 255},${Math.min(1, ((u & 255) / 255) * scale)})`;
}

// Offscreen canvases for layers (group opacity), one per nesting depth,
// kept between frames.
const layerPool = [];
function layerContext(depth, width, height) {
  let layer = layerPool[depth];
  if (!layer || layer.canvas.width !== width || layer.canvas.height !== height) {
    const canvas = typeof OffscreenCanvas === 'function' ? new OffscreenCanvas(width, height) : Object.assign(document.createElement('canvas'), { width, height });
    layer = canvas.getContext('2d');
    layerPool[depth] = layer;
  }
  return layer;
}

function modifiers(e) {
  return (e.shiftKey ? 1 : 0) | (e.ctrlKey ? 2 : 0) | (e.altKey ? 4 : 0) | (e.metaKey ? 8 : 0);
}

// A box's path with corner radii `r` (top-left, top-right, bottom-right,
// bottom-left). Operations carry radii from `paint::corner_radii` (Rust),
// the one definition of a box's shape, which hit testing also tests; this
// applies the same rule to the radii derived here (a shadow's spread, an
// inset shadow, a border's center line), so keep the two in lockstep
// (`gpu/tests/parity.rs` draws them both ways).
function roundedRect(ctx, x, y, w, h, r, n = 2) {
  const max = Math.max(0, Math.min(w, h) / 2);
  const radii = r.map((v) => Math.min(max, Math.max(0, v)));
  // As `shape::exponent` reads it: round when not a number, a notch from
  // 1e-4 down.
  n = Number.isNaN(n) ? 2 : n >= 1 ? Math.min(n, 1e4) : n > 1e-4 ? n : 0;
  if (n === 2) {
    ctx.roundRect(x, y, Math.max(0, w), Math.max(0, h), radii);
    return;
  }
  // Superellipse corners (`Style::corners`), sampled as
  // `paint::superellipse_points` samples them, clockwise from the top
  // side's right end: |x/r|^n + |y/r|^n = 1 about each corner's centre when
  // convex; below 1 the convex curve of exponent 1/n mirrored about the
  // box's corner, (1 - b, 1 - a) for its point (a, b); a notch through the
  // corner's centre.
  const steps = 24;
  const curve = [];
  if (n > 0) {
    const concave = n < 1, power = concave ? 2 * n : 2 / n;
    for (let i = 0; i <= steps; i++) {
      const t = (Math.PI / 2) * (i / steps);
      const a = Math.pow(Math.abs(Math.cos(t)), power), b = Math.pow(Math.abs(Math.sin(t)), power);
      curve.push(concave ? [1 - b, 1 - a] : [a, b]);
    }
  } else {
    curve.push([1, 0], [0, 0], [0, 1]);
  }
  const [tl, tr, br, bl] = radii;
  const corners = [[x + w - tr, y + tr, tr, 1, -1, true], [x + w - br, y + h - br, br, 1, 1, false],
    [x + bl, y + h - bl, bl, -1, 1, true], [x + tl, y + tl, tl, -1, -1, false]];
  let first = true;
  for (const [cx, cy, rad, sx, sy, fromTop] of corners) {
    for (const [u, v] of curve) {
      const [px, py] = fromTop ? [v, u] : [u, v];
      const qx = cx + sx * rad * px, qy = cy + sy * rad * py;
      if (first) { ctx.moveTo(qx, qy); first = false; } else { ctx.lineTo(qx, qy); }
    }
  }
  ctx.closePath();
}

// Allocate first. Growing WASM memory can detach the preceding buffer.
function writeBytes(k, bytes) {
  const ptr = k.craft_text_buffer(bytes.length);
  new Uint8Array(k.memory.buffer, ptr, bytes.length).set(bytes);
}

// JavaScript owns File objects, WASM only receives opaque ids and metadata.
// A release follows the last Rust handle. No bytes cross this boundary until
// an app reads a slice, and the same ids work for a picker and a drop.
export function fileBridge(k) {
  const files = new Map();
  const active = new Set();
  let nextId = 1;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  const retain = (list) => Array.from(list, (file) => {
    const id = nextId++;
    files.set(id, file);
    return { id, name: file.name, type: file.type, size: file.size };
  });
  const finish = (id, kind, bytes = new Uint8Array()) => {
    writeBytes(k, bytes);
    k.craft_file_result(id, kind);
  };
  function pick({ id, pick, multiple }) {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = pick;
    input.multiple = multiple;
    active.add(input);
    const complete = (kind) => {
      if (!active.delete(input)) return;
      if (kind === 1 && input.files.length) {
        finish(id, 1, encoder.encode(JSON.stringify(retain(input.files))));
      } else {
        finish(id, kind === 1 ? 0 : kind);
      }
    };
    input.addEventListener('change', () => complete(1), { once: true });
    input.addEventListener('cancel', () => complete(0), { once: true });
    try {
      if (input.showPicker) input.showPicker();
      else input.click();
    } catch {
      complete(3);
    }
  }
  async function read({ id, read, offset, length }) {
    let bytes;
    try {
      const file = files.get(read);
      bytes = new Uint8Array(await file.slice(offset, offset + length).arrayBuffer());
    } catch {
      finish(id, 3);
      return;
    }
    finish(id, 2, bytes);
  }
  function drain() {
    let len;
    while ((len = k.craft_file_request())) {
      const msg = JSON.parse(decoder.decode(new Uint8Array(k.memory.buffer, k.craft_text_ptr(), len)));
      if ('release' in msg) files.delete(msg.release);
      else if ('read' in msg) read(msg);
      else pick(msg);
    }
  }
  return { retain, drain };
}

// Start a compiled module built by `export_app!` (through wasm-bindgen) or
// with no imports at all. wasm-bindgen's glue caches one instance; this makes
// a fresh one each call (the benchmarks need that). The only import a
// craft_ui module has is wasm-bindgen's reference-table setup, done here as
// its glue does it.
export function instantiateModule(module) {
  let instance;
  const imports = {};
  for (const { module: from, name } of WebAssembly.Module.imports(module)) {
    imports[from] ??= {};
    imports[from][name] = name === '__wbindgen_init_externref_table'
      ? () => {
        const table = instance.exports.__wbindgen_externrefs;
        const offset = table.grow(4);
        table.set(0, undefined);
        table.set(offset + 0, undefined);
        table.set(offset + 1, null);
        table.set(offset + 2, true);
        table.set(offset + 3, false);
      }
      : () => { throw new Error(`craft-canvas: unexpected import ${from}.${name}`); };
  }
  instance = new WebAssembly.Instance(module, imports);
  instance.exports.__wbindgen_start?.();
  return instance.exports;
}

// Compile while downloading when the server labels the module
// `application/wasm`; otherwise compile from the downloaded bytes.
async function instantiate(wasmUrl) {
  let module;
  try {
    module = await WebAssembly.compileStreaming(fetch(wasmUrl));
  } catch (streaming) {
    const response = await fetch(wasmUrl);
    if (!response.ok) throw new Error(`could not load ${wasmUrl}: HTTP ${response.status}`);
    module = await WebAssembly.compile(await response.arrayBuffer());
  }
  return instantiateModule(module);
}

// Start the module on `canvas` and draw a frame whenever something changed.
// `source` is the module's URL, or the exports of a module already started
// (a wasm-bindgen build starts itself). Returns { exports, frames(), tick(now),
// renderer }. With `options.manual`, no animation loop runs: the caller draws
// with `tick`, as the test pages do.
//
// With `options.gpu` ({ attach(canvas), frame(now, width, height, dpr, force) },
// from craft_ui_gpu), frames are drawn with WebGPU when the browser has it;
// otherwise, and if attaching fails, with the 2D canvas.
export async function run(canvas, source, options = {}) {
  const k = typeof source === 'string' ? await instantiate(source) : source;
  let dpr = window.devicePixelRatio || 1;
  // The app draws its own pressed states and selection: no browser tap
  // highlight over the whole canvas, no long-press selection or callout.
  canvas.style.webkitTapHighlightColor = 'transparent';
  canvas.style.userSelect = 'none';
  canvas.style.webkitUserSelect = 'none';
  canvas.style.webkitTouchCallout = 'none';
  // The renderer: WebGPU when offered and available, else the 2D canvas. A
  // canvas has one kind of context for good, so this is decided first.
  let gpu = null;
  if (options.gpu) {
    try {
      await options.gpu.attach(canvas);
      gpu = options.gpu;
    } catch (error) {
      console.info('craft-canvas: drawing with the 2D canvas:', error);
      // A failed attach may have given the canvas a WebGPU context, after
      // which it can never give a 2D one: draw on a fresh canvas.
      const fresh = canvas.cloneNode(false);
      canvas.replaceWith(fresh);
      canvas = fresh;
    }
  }
  const ctx = gpu ? null : canvas.getContext('2d');
  const glyphs = new Map();
  const icons = new Map();

  const cssSize = () => {
    const rect = canvas.getBoundingClientRect();
    return [rect.width, rect.height];
  };
  // Size the canvas to its box in device pixels. Only a change is written:
  // writing a canvas's size clears it, even to the same size.
  const fit = () => {
    dpr = window.devicePixelRatio || 1;
    const [w, h] = cssSize();
    const [pw, ph] = [Math.round(w * dpr), Math.round(h * dpr)];
    if (canvas.width !== pw) canvas.width = pw;
    if (canvas.height !== ph) canvas.height = ph;
    return [w, h];
  };

  // A glyph's outline, in ems with y up, as a Path2D. Fetched once.
  function glyphPath(font, id) {
    const key = font * 65536 + id;
    let path = glyphs.get(key);
    if (path) return path;
    const len = k.craft_glyph(font, id);
    const v = new Float32Array(k.memory.buffer, k.craft_glyph_ptr(), len);
    path = new Path2D();
    for (let i = 0; i < len;) {
      switch (v[i]) {
        case 0: path.moveTo(v[i + 1], v[i + 2]); i += 3; break;
        case 1: path.lineTo(v[i + 1], v[i + 2]); i += 3; break;
        case 2: path.quadraticCurveTo(v[i + 1], v[i + 2], v[i + 3], v[i + 4]); i += 5; break;
        case 3: path.bezierCurveTo(v[i + 1], v[i + 2], v[i + 3], v[i + 4], v[i + 5], v[i + 6]); i += 7; break;
        default: path.closePath(); i += 1;
      }
    }
    glyphs.set(key, path);
    return path;
  }

  // Images (crate::image): the app's pixels, copied into a canvas once per
  // version; an external surface draws from the source the page gave
  // (`setImageSource`: a <video>, an ImageBitmap, a canvas).
  const images = new Map();
  const external = new Map();
  function imageSource(id) {
    if (external.has(id)) return external.get(id);
    if (!k.craft_image_size) return null;
    const size = k.craft_image_size(id);
    if (size === 0) return null;
    const version = k.craft_image_version(id);
    const held = images.get(id);
    if (held && held.version === version) return held.canvas;
    const ptr = k.craft_image_ptr(id);
    if (!ptr) return null;
    const w = size >>> 16, h = size & 0xffff;
    const canvas = held ? held.canvas : document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    const pixels = new Uint8ClampedArray(k.memory.buffer, ptr, w * h * 4).slice();
    canvas.getContext('2d').putImageData(new ImageData(pixels, w, h), 0, 0);
    images.set(id, { version, canvas });
    return canvas;
  }

  // An icon's SVG path data (24 × 24 box) as a Path2D. Fetched once.
  function iconPath(id) {
    let path = icons.get(id);
    if (path) return path;
    const len = k.craft_icon(id);
    const bytes = new Uint8Array(k.memory.buffer, k.craft_icon_ptr(id), len);
    path = new Path2D(new TextDecoder().decode(bytes));
    icons.set(id, path);
    return path;
  }

  // Copy the frame out first: fetching outlines can grow wasm memory,
  // which detaches views of it.
  // `composite`: the 2D canvas composites layers as craft_ui chooses them
  // (scroll containers, fading or moving elements): the root paints into a
  // canvas of its own, layers into tiles, and each frame copies them onto
  // the page's canvas. Its reference is a composited full repaint, which
  // every incremental frame equals (`gallery/www/composite-check.html`).
  // Off by default: on a phone (Pixel 9 Pro XL, 2026-12-01) the tile
  // canvases cost more in the browser's GPU raster than they save
  // (`ui/COMPOSITOR.md` §9).
  let root = null;
  let rootOnCanvas = true;
  const tiles = new Map();
  if (!gpu && options.composite === true && k.craft_compositing) {
    root = (typeof OffscreenCanvas === 'function' ? new OffscreenCanvas(1, 1) : document.createElement('canvas')).getContext('2d');
    k.craft_compositing(true);
  }
  function draw(ptr, len) {
    const u = new Uint32Array(k.memory.buffer, ptr, len).slice();
    const env = { width: canvas.width, height: canvas.height, dpr, glyphPath, iconPath, imageSource };
    const layersLen = root ? k.craft_layers_len() : 0;
    if (layersLen === 0) {
      // Disabling compositing repaints the whole canvas.
      rootOnCanvas = true;
      tiles.clear();
      stats.drawnArea += drawFrame(u, ctx, env);
      return;
    }
    const layers = new Uint32Array(k.memory.buffer, k.craft_layers_ptr(), layersLen).slice();
    if (layers[0] === 0 && rootOnCanvas) {
      // The root is already visible. Retired tile IDs still have to be
      // retired even if this frame has no layers to draw.
      for (let i = 0; i < layers[1]; i++) tiles.delete(layers[2 + i]);
      stats.drawnArea += drawFrame(u, ctx, env);
      return;
    }
    if (root.canvas.width !== canvas.width || root.canvas.height !== canvas.height) {
      root.canvas.width = canvas.width;
      root.canvas.height = canvas.height;
    }
    if (rootOnCanvas && u[2] !== 1) {
      // When the first layer enters, keep the existing root pixels under
      // it. A full frame already supplies all of those pixels.
      root.save();
      root.setTransform(1, 0, 0, 1, 0, 0);
      root.globalAlpha = 1;
      root.globalCompositeOperation = 'copy';
      root.drawImage(canvas, 0, 0);
      root.restore();
    }
    stats.drawnArea += drawFrame(u, root, env);
    drawLayers(layers, ctx, root.canvas, tiles, env);
    // A retiring layer's former pixels have now been copied from the root.
    rootOnCanvas = layers[0] === 0;
  }

  // Input.
  const point = (e) => {
    const rect = canvas.getBoundingClientRect();
    return [e.clientX - rect.left, e.clientY - rect.top];
  };
  const button = (e) => (e.button === 2 ? 1 : e.button === 1 ? 2 : 0);
  // A finger goes to the engine's touch handling: a press until it moves
  // past the slop, then a pan that scrolls, and a fling when it lifts
  // (`craft_touch`, kind 0 move, 1 down, 2 up, 3 cancel). Only the primary
  // finger counts.
  const touch = (e) => e.pointerType === 'touch' && k.craft_touch;
  let primaryTouchDown = false;
  // WebKit's VoiceOver drag passthrough reports a subpixel touch
  // contact, followed by native dragstart on the same element.
  const appleTouch = /iPhone|iPad|iPod/.test(navigator.platform)
    || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
  const assistiveTouchDrag = k.craft_assistive_touch && appleTouch && /AppleWebKit/.test(navigator.userAgent);
  let assistiveTouch = false;
  const normallyDraggable = canvas.draggable;
  const resetAssistiveTouch = () => {
    if (assistiveTouch) canvas.draggable = normallyDraggable;
    assistiveTouch = false;
  };
  // Every touch gesture is the app's: the browser neither pans, zooms nor
  // takes the touch away (a pointercancel mid-pan, which would stop it
  // without its fling).
  canvas.style.touchAction = 'none';
  // Cancel the browser's touch-and-hold gesture before its own deadline.
  // Preserve the native gesture that confirms an assistive drag.
  canvas.addEventListener('touchstart', (e) => {
    if (!assistiveTouch) e.preventDefault();
  }, { passive: false });
  // A native drag started during a touch would cancel the app's press or
  // long-press selection. Mouse and assistive-technology events retain
  // their normal browser behavior.
  canvas.addEventListener('dragstart', (e) => {
    if (!primaryTouchDown) return;
    e.preventDefault();
    if (assistiveTouch) {
      resetAssistiveTouch();
      k.craft_assistive_touch(1, ...point(e), e.timeStamp);
    }
  });
  canvas.addEventListener('pointermove', (e) => {
    if (touch(e)) { if (e.isPrimary) k.craft_touch(0, ...point(e), e.timeStamp); return; }
    // No button held (kind 4) ends a press whose release fell outside.
    k.craft_pointer(e.buttons ? 0 : 4, ...point(e), button(e), modifiers(e));
  });
  // The pointer left the canvas (to the page, or to the accessibility
  // mirror's elements over it): nothing in the app stays hovered.
  canvas.addEventListener('pointerleave', (e) => {
    if (!touch(e)) k.craft_pointer(3, 0, 0, 0, modifiers(e));
  });
  canvas.addEventListener('pointerdown', (e) => {
    try { canvas.setPointerCapture(e.pointerId); } catch { /* a synthetic pointer */ }
    if (document.activeElement !== ime?.el && !a11y?.contains(document.activeElement)) canvas.focus({ preventScroll: true });
    a11yPending = true;
    if (touch(e)) {
      if (e.isPrimary) {
        primaryTouchDown = true;
        if (assistiveTouchDrag && e.width < 1 && e.height < 1) {
          assistiveTouch = true;
          canvas.draggable = true;
          k.craft_assistive_touch(0, ...point(e), e.timeStamp);
        } else {
          k.craft_touch(1, ...point(e), e.timeStamp);
        }
      }
      return;
    }
    // A pen's contact area (a mouse's is zero): a release whose area still
    // covers what it pressed presses it.
    k.craft_pointer(6, e.pointerType === 'mouse' ? 0 : e.width || 0, e.pointerType === 'mouse' ? 0 : e.height || 0, 0, 0);
    k.craft_pointer(1, ...point(e), button(e), modifiers(e));
  });
  canvas.addEventListener('pointerup', (e) => {
    a11yPending = true;
    if (touch(e)) {
      if (e.isPrimary) {
        primaryTouchDown = false;
        resetAssistiveTouch();
        k.craft_touch(2, ...point(e), e.timeStamp);
      }
    } else {
      k.craft_pointer(2, ...point(e), button(e), modifiers(e));
    }
    openRequested();
    syncEditing(true);
  });
  canvas.addEventListener('pointercancel', (e) => {
    if (touch(e)) {
      if (e.isPrimary) {
        primaryTouchDown = false;
        resetAssistiveTouch();
        k.craft_touch(3, ...point(e), e.timeStamp);
      }
    } else {
      k.craft_pointer(5, ...point(e), button(e), modifiers(e));
    }
  });
  canvas.addEventListener('contextmenu', (e) => e.preventDefault());
  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    const scale = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? canvas.clientHeight : 1;
    k.craft_wheel(...point(e), e.deltaX * scale, e.deltaY * scale, modifiers(e));
  }, { passive: false });
  canvas.addEventListener('keydown', (e) => {
    a11yPending = true;
    // A key the input method is handling (confirming a word with Enter,
    // moving within its candidates) is the input method's.
    if (e.isComposing || e.keyCode === 229) {
      // The app hears it as composing (bit 32): only the shortcuts that ask
      // run; the input method keeps the key.
      const key = NAMED_KEYS[e.key] || ([...e.key].length === 1 ? CHAR_KEY | e.key.codePointAt(0) : 0);
      if (key) k.craft_key(key, modifiers(e) | 32);
      return;
    }
    const named = NAMED_KEYS[e.key];
    if (named) {
      // A composition the input method left open (a phone keyboard
      // mid-word) is committed before the key acts, as in a native field.
      if (composing && finishComposition) finishComposition();
      k.craft_key(named, modifiers(e) | (e.repeat ? 16 : 0));
      openRequested();
      e.preventDefault();
    } else if ([...e.key].length === 1) {
      // Copy, cut and paste shortcuts stay with the browser, which fires
      // the clipboard events handled below.
      const clip = (e.ctrlKey || e.metaKey) && ['c', 'x', 'v'].includes(e.key.toLowerCase());
      if (composing || clip) return;
      k.craft_key(CHAR_KEY | e.key.codePointAt(0), modifiers(e));
      openRequested();
      e.preventDefault();
    }
  });

  // The accessibility mirror: an invisible layer over the canvas.
  let a11y = null;
  let a11yPending = false;
  if (k.craft_a11y_update) {
    a11y = document.createElement('div');
    a11y.setAttribute('aria-label', options.label || 'Application');
    a11y.setAttribute('role', 'application');
    // Not selectable: a long press on a phone would otherwise select the
    // mirror's invisible text (drawn at its boxes' corners) and put the
    // platform's selection handles there. Screen readers still read it.
    Object.assign(a11y.style, { position: 'absolute', left: '0', top: '0', width: '0', height: '0', overflow: 'visible', userSelect: 'none', webkitUserSelect: 'none', webkitTouchCallout: 'none' });
    const host = canvas.parentElement || document.body;
    if (getComputedStyle(host).position === 'static') host.style.position = 'relative';
    host.appendChild(a11y);
    // Keys pressed while a mirror element has DOM focus go to the app. When
    // the app takes one (Tab moving its focus), the browser must not act on
    // it too, or the two would move focus to different places.
    a11y.addEventListener('keydown', (e) => {
      if (e.isComposing || e.keyCode === 229) return;
      const forwarded = new KeyboardEvent('keydown', { key: e.key, code: e.code, shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, altKey: e.altKey, metaKey: e.metaKey, repeat: e.repeat, cancelable: true });
      canvas.dispatchEvent(forwarded);
      if (forwarded.defaultPrevented) e.preventDefault();
    });
  }
  // The mirror follows the app frame by frame: after each frame that drew,
  // the app sends what changed in its accessibility tree since the last
  // (craft_ui::a11y::TreeUpdate: the nodes that changed, with bounds
  // relative to their parents, and the ones removed), and the mirror
  // applies it at once. A frame that changes a label writes one element;
  // a scroll writes one transform. The whole tree is sent only at start.
  let a11yReset = 1;
  const syncA11y = () => {
    if (!a11y) return;
    const t = performance.now();
    const len = k.craft_a11y_update(a11yReset);
    const app = performance.now() - t;
    if (len === 0) { work({ t, a11y: app, app, nodes: 0 }); return; }
    const update = JSON.parse(new TextDecoder().decode(new Uint8Array(k.memory.buffer, k.craft_a11y_ptr(), len)));
    if (a11yReset) {
      a11yReset = 0;
      const r = canvas.getBoundingClientRect();
      const host = a11y.parentElement.getBoundingClientRect();
      a11y.style.left = `${r.left - host.left}px`;
      a11y.style.top = `${r.top - host.top}px`;
    }
    applyAccessibility(a11y, update, (id, action) => {
      k.craft_a11y_action(id, action);
      a11yPending = true;
      openRequested();
    }, canvas, options.testIdAttribute ?? 'data-testid', editing && ime ? ime.el || canvas : null);
    work({ t, a11y: performance.now() - t, app, nodes: update.nodes.length });
  };
  // What the host did besides drawing, for benchmarks: when, how long the
  // accessibility mirror took (`app` of it in the app's diff), and how many
  // nodes it rewrote. The last HOST_WORK records are kept.
  const hostWork = [];
  const HOST_WORK = 1000;
  const work = (record) => { if (hostWork.length >= HOST_WORK) hostWork.shift(); hostWork.push(record); };

  // Links: the app asks the platform to open URLs; the page opens them
  // here, inside the input event, where browsers allow new windows.
  function openRequested() {
    clipboardRequested();
    fileIO?.drain();
    if (!k.craft_open_url || !k.craft_text_ptr) return;
    const len = k.craft_open_url();
    if (len === 0) return;
    const urls = new TextDecoder().decode(new Uint8Array(k.memory.buffer, k.craft_text_ptr(), len));
    for (const url of urls.split('\n')) window.open(url, '_blank', 'noopener');
  }
  // The clipboard: what the app copied outside the clipboard events (a
  // touch bar's Copy), written inside the gesture; and a paste it asked
  // for (a touch bar's Paste), read from the clipboard and handed back.
  function clipboardRequested() {
    if (k.craft_clipboard_out) {
      const len = k.craft_clipboard_out();
      if (len > 0) navigator.clipboard?.writeText(readText(len)).catch(() => {});
    }
    if (k.craft_paste_requested && k.craft_paste_requested()) {
      navigator.clipboard?.readText?.().then((text) => { if (text) sendText(text, k.craft_paste); }).catch(() => {});
    }
  }

  // Text editing: clipboard and input methods.
  let composing = false;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  const sendText = (text, call) => {
    if (!k.craft_text_buffer) return;
    writeBytes(k, encoder.encode(text));
    call();
  };
  const readText = (len) => decoder.decode(new Uint8Array(k.memory.buffer, k.craft_text_ptr(), len));
  const ours = () => document.activeElement === canvas || (passwordInput && document.activeElement === passwordInput) || (a11y && a11y.contains(document.activeElement)) || (ime && document.activeElement === ime.el);
  if (k.craft_copy) {
    document.addEventListener('copy', (e) => {
      if (!ours()) return;
      if (passwordInput) { e.preventDefault(); return; }
      const len = k.craft_copy();
      if (len > 0) { e.clipboardData.setData('text/plain', readText(len)); e.preventDefault(); }
    });
    document.addEventListener('cut', (e) => {
      if (!ours()) return;
      if (passwordInput) { e.preventDefault(); return; }
      const len = k.craft_cut();
      if (len > 0) { e.clipboardData.setData('text/plain', readText(len)); e.preventDefault(); }
    });
    document.addEventListener('paste', (e) => {
      if (!ours()) return;
      sendText(e.clipboardData.getData('text/plain'), k.craft_paste);
      e.preventDefault();
    });
  }
  const fileIO = k.craft_file_request && k.craft_file_result ? fileBridge(k) : null;
  if (k.craft_file_drag && k.craft_text_buffer) {
    const allowed = { none: 0, move: 1, copy: 2, copyMove: 3, link: 4, linkMove: 5, copyLink: 6, all: 7, uninitialized: 7 };
    const effects = { 1: 'move', 2: 'copy', 4: 'link' };
    const sendFileDrag = (kind, e) => {
      const transfer = e.dataTransfer;
      if (!transfer) return;
      const items = Array.from(transfer.items || []).filter((item) => item.kind === 'file');
      if (!items.length && !Array.from(transfer.types).includes('Files')) return;

      // Protected drag data exposes types during negotiation. Read the
      // file list only on drop, and send names without reading any bytes.
      const types = [...new Set(items.map((item) => item.type).filter(Boolean))];
      const data = { types };
      if (kind === 1) {
        const files = Array.from(transfer.files);
        data.names = files.map((file) => file.name);
        if (fileIO) data.handles = fileIO.retain(files);
        data.types = [...new Set([...types, ...files.map((file) => file.type).filter(Boolean)])];
      }
      let operation = 0;
      sendText(JSON.stringify(data), () => {
        operation = k.craft_file_drag(kind, ...point(e), allowed[transfer.effectAllowed] ?? 7, modifiers(e));
      });
      transfer.dropEffect = effects[operation] || 'none';
      // An unhandled native file drop may navigate away from the app.
      e.preventDefault();
    };
    canvas.addEventListener('dragenter', (e) => sendFileDrag(0, e));
    canvas.addEventListener('dragover', (e) => sendFileDrag(0, e));
    canvas.addEventListener('dragleave', () => k.craft_file_drag(2, 0, 0, 0, 0));
    canvas.addEventListener('drop', (e) => sendFileDrag(1, e));
  }
  // Scripts (craft_ui_script over CDP or BiDi): one JSON-RPC 2.0 message
  // in, one out (craft_ui::remote). `craftCall(method, params)` is the
  // same for a page script: the result, or a thrown error.
  if (k.craft_script) {
    window.craftScript = (message) => {
      let len = 0;
      sendText(message, () => { len = k.craft_script(); });
      return readText(len);
    };
    let calls = 0;
    window.craftCall = (method, params = {}) => {
      const reply = JSON.parse(window.craftScript(JSON.stringify({ jsonrpc: '2.0', id: ++calls, method, params })));
      if (reply.error) throw new Error(reply.error.message);
      return reply.result;
    };
  }

  // Devtools: describe the element under a point.
  if (k.craft_inspect) {
    const inspect = (x, y) => readText(k.craft_inspect(x, y));
    window.craftInspect = inspect;
    canvas.addEventListener('pointerdown', (e) => {
      if (e.altKey && e.shiftKey) console.log(inspect(...point(e)));
    }, true);
  }

  // The caret, for placing the input method's window.
  const caretRect = () => {
    if (!k.craft_ime || !k.craft_ime()) return null;
    const [x, y, w, h] = new Float32Array(k.memory.buffer, k.craft_ime_ptr(), 4);
    const r = canvas.getBoundingClientRect();
    return new DOMRect(r.left + x, r.top + y, Math.max(w, 1), h);
  };
  let ime = null;
  let editContext = null;
  let contextMode = null;
  let finishComposition = null;
  let dropComposition = null;
  let editing = false;
  let passwordInput = null;
  let fallbackPassword = null;
  // Follow whether the app edits text now. Called inside input events too,
  // so a tap that puts the caret in a field opens the keyboard within the
  // user's gesture, as browsers require.
  const syncEditing = (gesture = false) => {
    const now = !!(k.craft_ime && k.craft_ime());
    let changed = now !== editing;
    if (!changed && !gesture && (!now || (a11y && a11y._craftPassword === passwordInput))) return;
    if (now && !editing && primaryTouchDown && !gesture) return;
    editing = now;
    const field = now && fieldText ? fieldText.read() : null;
    if (field?.password) {
      // The browser must see type=password before the user gesture
      // ends. Never attach a credential field to EditContext.
      if (gesture && a11y) syncA11y();
      const target = a11y?._craftPassword || passwordFallback(field);
      if (target !== passwordInput) {
        if (dropComposition) dropComposition();
        if (editContext) canvas.editContext = null;
        passwordInput = target;
      }
      applyKeyboard(target, field.keyboard);
      if (gesture || document.activeElement === canvas || document.activeElement === ime?.el) {
        target.focus({ preventScroll: true });
      }
      return;
    }
    if (passwordInput) {
      if (document.activeElement === passwordInput) canvas.focus({ preventScroll: true });
      passwordInput.value = '';
      if (passwordInput === fallbackPassword) passwordInput.hidden = true;
      passwordInput = null;
      changed = true;
    }
    if (!changed && !gesture) return;
    if (!now) {
      if (changed && dropComposition) dropComposition();
      if (editContext) canvas.editContext = null;
      if (ime?.el && document.activeElement === ime.el) canvas.focus({ preventScroll: true });
      return;
    }
    // Set keyboard attributes before attaching or focusing an editable
    // element. On mobile the focus call runs in the tap's user gesture.
    if (editContext) {
      ime.attach();
      const mode = canvas.getAttribute('inputmode');
      if (!changed && contextMode === mode) return;
      contextMode = mode;
      canvas.editContext = editContext;
      canvas.blur();
      canvas.focus({ preventScroll: true });
    } else if (ime) {
      ime.place(gesture);
    }
  };
  // A delete the keyboard sends as an edit rather than as a key (a phone
  // keyboard's backspace arrives as keyCode 229, so the key handler leaves
  // it): the app's caret has the text, so it deletes, as the key would. A
  // delete key the app took (preventDefault on keydown) fires no
  // beforeinput, so nothing is deleted twice.
  const DELETES = {
    deleteContentBackward: NAMED_KEYS.Backspace, deleteContentForward: NAMED_KEYS.Delete,
    deleteWordBackward: NAMED_KEYS.Backspace, deleteWordForward: NAMED_KEYS.Delete,
  };
  const deleteInput = (e) => {
    const key = DELETES[e.inputType];
    if (!key || composing || e.isComposing) return false;
    e.preventDefault();
    k.craft_key(key, 0);
    openRequested();
    return true;
  };
  // The focused field as the platform's text input sees it (the app's
  // TextInputState): its text, selection and boxes, and the platform's
  // edits and selection changes back.
  const fieldText = k.craft_text_input && k.craft_char_bounds && k.craft_numbers_ptr && k.craft_replace && k.craft_select && k.craft_text_buffer ? {
    read() {
      const len = k.craft_text_input();
      if (len < 0) return null;
      const text = readText(len);
      const n = new Float64Array(k.memory.buffer, k.craft_numbers_ptr(), 21);
      const r = canvas.getBoundingClientRect();
      const rect = (i) => new DOMRect(r.left + n[i], r.top + n[i + 1], n[i + 2], n[i + 3]);
      return {
        text, anchor: n[0], caret: n[1], composition: n[2] < 0 ? null : [n[2], n[3]],
        control: rect(4), selection: rect(8), editable: n[12] === 1, multiline: n[13] === 1,
        password: [null, 'current-password', 'new-password'][n[20]],
        // What the keyboard is told (`craft_ui::editing`'s enums, in order).
        keyboard: {
          inputmode: ['text', 'decimal', 'email', 'url', 'search', 'numeric', 'tel'][n[15]] ?? 'text',
          enterkeyhint: ['enter', 'done', 'go', 'next', 'previous', 'search', 'send'][n[16]],
          autocapitalize: ['none', 'sentences', 'words', 'characters'][n[17]],
          autocorrect: n[18] === 1 ? 'on' : 'off',
          spellcheck: n[19] === 1 ? 'true' : 'false',
        },
        // The canvas moving on the page moves every box too.
        version: `${n[14]}@${r.left},${r.top}`,
      };
    },
    // A box per UTF-16 code unit from `start` (at most 1024 of them).
    rects(start, end) {
      const count = k.craft_char_bounds(start, end);
      const n = new Float64Array(k.memory.buffer, k.craft_numbers_ptr(), count * 4);
      const r = canvas.getBoundingClientRect();
      const out = [];
      for (let i = 0; i < count; i++) out.push(new DOMRect(r.left + n[4 * i], r.top + n[4 * i + 1], n[4 * i + 2], n[4 * i + 3]));
      return out;
    },
    replace(start, end, text, anchor, caret) {
      let took = false;
      sendText(text, () => { took = k.craft_replace(start, end, anchor, caret); });
      return took;
    },
    select(anchor, caret) { return k.craft_select(anchor, caret); },
  } : null;
  const MAX_BOUNDS = 1024;
  // The field's keyboard on the element the platform edits (the canvas
  // with its edit context, or the hidden textarea): a phone shows digits
  // for a number, `@` for an email address, its Enter key's label.
  const KEYBOARD_ATTRS = ['inputmode', 'enterkeyhint', 'autocapitalize', 'autocorrect', 'spellcheck'];
  const applyKeyboard = (el, keyboard) => {
    for (const name of KEYBOARD_ATTRS) {
      const value = keyboard?.[name];
      if (value == null) { if (el.hasAttribute(name)) el.removeAttribute(name); } else if (el.getAttribute(name) !== value) el.setAttribute(name, value);
    }
  };
  // A password control receives native autofill and IME events. Keep
  // the credential in the application, clearing the temporary DOM input
  // immediately. Keyboard edits use the same selection as every field.
  const bindPassword = (host) => {
    const secure = (e) => e.target?.type === 'password';
    host.addEventListener('beforeinput', (e) => { if (secure(e)) deleteInput(e); });
    host.addEventListener('compositionstart', (e) => { if (secure(e)) composing = true; });
    host.addEventListener('compositionupdate', (e) => { if (secure(e)) sendText(e.data || '', k.craft_compose); });
    host.addEventListener('compositionend', (e) => {
      if (!secure(e)) return;
      if (composing) sendText(e.data || '', k.craft_commit);
      composing = false;
      e.target.value = '';
    });
    host.addEventListener('input', (e) => {
      if (!secure(e) || composing || e.isComposing) return;
      const text = e.target.value;
      e.target.value = '';
      if (!text) return;
      // Password managers may fill a field without first focusing it.
      if (document.activeElement !== e.target) e.target.focus({ preventScroll: true });
      const field = fieldText?.read();
      if (!field?.password || !field.editable) return;
      if (e.inputType === 'insertText' && e.data != null) {
        sendText(text, k.craft_commit);
      } else {
        fieldText.replace(0, field.text.length, text, text.length, text.length);
      }
    });
  };
  if (a11y) bindPassword(a11y);
  const passwordFallback = (field) => {
    // A host without an accessibility mirror still gets a native input.
    if (!fallbackPassword) {
      const input = document.createElement('input');
      input.type = 'password';
      input.tabIndex = -1;
      Object.assign(input.style, { position: 'fixed', opacity: '0', pointerEvents: 'none' });
      input.addEventListener('keydown', (e) => {
        if (e.isComposing || e.keyCode === 229) return;
        const key = new KeyboardEvent('keydown', { key: e.key, code: e.code, shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, altKey: e.altKey, metaKey: e.metaKey, repeat: e.repeat, cancelable: true });
        canvas.dispatchEvent(key);
        if (key.defaultPrevented) e.preventDefault();
      });
      bindPassword(input);
      document.body.appendChild(input);
      fallbackPassword = input;
    }
    fallbackPassword.hidden = false;
    fallbackPassword.setAttribute('autocomplete', field.password);
    Object.assign(fallbackPassword.style, { left: field.control.left + 'px', top: field.control.top + 'px' });
    return fallbackPassword;
  };
  // The composition's underlines (EditContext's text formats) to the app.
  const UNDERLINES = { None: 'none', Solid: 'solid', Dotted: 'dotted', Dashed: 'dashed', Wavy: 'wavy' };
  const sendMarks = (formats) => {
    if (!k.craft_mark) return;
    const marks = formats.map((f) => `${f.rangeStart},${f.rangeEnd},${UNDERLINES[f.underlineStyle] ?? 'solid'}${f.underlineThickness === 'Thick' ? ',thick' : ''}`).join(';');
    sendText(marks, k.craft_mark);
  };
  if (k.craft_compose && 'EditContext' in window && fieldText) {
    const context = new EditContext();
    // Attached only while the app has a caret (`syncEditing`): an element
    // with an edit context is editable, and on a phone focusing it opens the
    // virtual keyboard, which every tap on a button would do.
    editContext = context;
    // The context mirrors the focused field: its whole text and selection,
    // its box, and its characters' boxes, so the platform's input method
    // reads around the caret (suggestions, autocorrection) and the
    // platform puts its selection handles and toolbar on the field's
    // selection. The platform's edits (typing, a composition rewritten in
    // place, a correction, dictation, its deletes) come as text updates and
    // go to the app as replacements; a selection the platform makes (a
    // handle dragged, select all) goes to the app as a selection.
    //
    // What the app and the context last agreed on: the app's state version
    // and selection, and the context's selection as last set or seen. A
    // change on one side since then is that side's, so nothing echoes.
    const agreed = { version: null, anchor: -1, caret: -1, start: 0, end: 0 };
    const seen = () => { agreed.start = context.selectionStart; agreed.end = context.selectionEnd; };
    // The boxes of the characters around the selection's ends (the
    // platform places its handles from them before it asks), and the
    // field's and the selection's boxes.
    const placeBounds = (field) => {
      context.updateControlBounds(field.control);
      context.updateSelectionBounds(field.selection);
      const lo = Math.min(field.anchor, field.caret), hi = Math.max(field.anchor, field.caret);
      let from = Math.max(0, lo - 1), to = Math.min(field.text.length, hi + 1);
      // A long selection: the characters around its moving end.
      if (to - from > MAX_BOUNDS) { from = Math.max(0, field.caret - MAX_BOUNDS / 2); to = Math.min(field.text.length, from + MAX_BOUNDS); }
      const rects = fieldText.rects(from, to);
      if (rects.length) context.updateCharacterBounds(from, rects);
    };
    // The app's state into the context, when it changed (`force`: read it
    // whatever its version).
    const pull = (force) => {
      const field = fieldText.read();
      if (!field || (!force && field.version === agreed.version)) return;
      agreed.version = field.version;
      // The text: only what differs, so a composition the input method has
      // open elsewhere in it stays where it is.
      const was = context.text, now = field.text;
      if (was !== now) {
        let head = 0;
        const most = Math.min(was.length, now.length);
        while (head < most && was.charCodeAt(head) === now.charCodeAt(head)) head++;
        let tail = 0;
        while (tail < most - head && was.charCodeAt(was.length - 1 - tail) === now.charCodeAt(now.length - 1 - tail)) tail++;
        context.updateText(head, was.length - tail, now.slice(head, now.length - tail));
      }
      // The selection: the app's, when it moved (or the text changed under
      // the context's).
      const moved = field.anchor !== agreed.anchor || field.caret !== agreed.caret;
      const lo = Math.min(field.anchor, field.caret), hi = Math.max(field.anchor, field.caret);
      if (moved || Math.min(context.selectionStart, context.selectionEnd) !== lo || Math.max(context.selectionStart, context.selectionEnd) !== hi) {
        context.updateSelection(field.anchor, field.caret);
        seen();
      }
      agreed.anchor = field.anchor;
      agreed.caret = field.caret;
      applyKeyboard(canvas, field.keyboard);
      placeBounds(field);
    };
    // A selection the platform made since: the app's now.
    const push = () => {
      if (context.selectionStart === agreed.start && context.selectionEnd === agreed.end) return;
      seen();
      fieldText.select(context.selectionStart, context.selectionEnd);
      openRequested();
    };
    context.addEventListener('compositionstart', () => { composing = true; });
    context.addEventListener('compositionend', () => { composing = false; sendMarks([]); });
    context.addEventListener('textupdate', (e) => {
      // The context's text already has the edit; the app takes it as a
      // replacement (refusing it, read-only, puts its own text back).
      fieldText.replace(e.updateRangeStart, e.updateRangeEnd, e.text, e.selectionStart, e.selectionEnd);
      seen();
      agreed.anchor = e.selectionStart;
      agreed.caret = e.selectionEnd;
      pull(true);
      openRequested();
    });
    // How the input method underlines what it composes: the app draws it.
    context.addEventListener('textformatupdate', (e) => sendMarks(e.getTextFormats()));
    context.addEventListener('characterboundsupdate', (e) => {
      const start = e.rangeStart, end = Math.min(e.rangeEnd, start + MAX_BOUNDS);
      const rects = fieldText.rects(start, end);
      if (rects.length) context.updateCharacterBounds(start, rects);
    });
    // A key reaching the app mid-composition: the composed text is the
    // app's already.
    finishComposition = () => { composing = false; };
    // The field left: the context starts empty for the next.
    dropComposition = () => {
      composing = false;
      context.updateText(0, context.text.length, '');
      context.updateSelection(0, 0);
      Object.assign(agreed, { version: null, anchor: -1, caret: -1, start: 0, end: 0 });
    };
    // The keyboard's deletes are text updates on the context's text: no
    // beforeinput handling here, or a delete would act twice.
    ime = {
      // Before the context is attached, and after each frame that drew.
      place() { if (editing) pull(false); },
      attach() { pull(true); },
      // Every tick while a field has focus: the platform's selection.
      poll() { if (editing) push(); },
    };
  } else if (k.craft_compose) {
    // A hidden textarea at the caret takes the input method's composition.
    const area = document.createElement('textarea');
    Object.assign(area.style, { position: 'fixed', opacity: '0', width: '1px', height: '1em', padding: '0', border: '0', resize: 'none', pointerEvents: 'none' });
    area.setAttribute('aria-hidden', 'true');
    document.body.appendChild(area);
    area.addEventListener('compositionstart', () => { composing = true; });
    area.addEventListener('compositionupdate', (e) => sendText(e.data || '', k.craft_compose));
    // Not after a drop: the field already committed that word.
    area.addEventListener('compositionend', (e) => { if (!composing) return; composing = false; sendText(e.data || '', k.craft_commit); area.value = ''; });
    finishComposition = () => { composing = false; if (area.value) sendText(area.value, k.craft_commit); area.value = ''; };
    dropComposition = () => { composing = false; area.value = ''; };
    area.addEventListener('beforeinput', deleteInput);
    // Text typed outside a composition (a phone keyboard's insert, an
    // autocorrection, dictation): committed as it comes.
    area.addEventListener('input', (e) => {
      if (composing || e.isComposing) return;
      if (area.value) sendText(area.value, k.craft_commit);
      area.value = '';
    });
    area.addEventListener('keydown', (e) => {
      if (e.isComposing || e.keyCode === 229) return;
      // The canvas handler commits a composition left open before the key.
      const forwarded = new KeyboardEvent('keydown', { key: e.key, code: e.code, keyCode: e.keyCode, shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, altKey: e.altKey, metaKey: e.metaKey, repeat: e.repeat, cancelable: true });
      canvas.dispatchEvent(forwarded);
      // Handled by the app: the area must not take the key as text too.
      if (forwarded.defaultPrevented) e.preventDefault();
    });
    let focusedMode = null;
    ime = {
      place(gesture = false) {
        if (!editing) return;
        const rect = caretRect();
        if (!rect) return;
        area.style.left = `${rect.left}px`;
        area.style.top = `${rect.top}px`;
        if (fieldText) applyKeyboard(area, fieldText.read()?.keyboard);
        const mode = area.getAttribute('inputmode');
        if (document.activeElement === area && gesture && focusedMode !== mode) area.blur();
        if (gesture || document.activeElement === canvas) {
          area.focus({ preventScroll: true });
          focusedMode = mode;
        }
      },
    };
    ime.el = area;
  }

  // Snap edges to device pixels, so borders and fills stay crisp at any
  // devicePixelRatio, including after the window moves between screens.
  const snap = () => k.craft_pixel_scale && k.craft_pixel_scale(dpr);
  const [width, height] = fit();
  // The platform's preferences, followed as they change (`Pref`).
  if (k.craft_pref) {
    const queries = ['(prefers-color-scheme: dark)', '(prefers-reduced-motion: reduce)', '(prefers-contrast: more)', '(pointer: coarse)', 'print'];
    queries.forEach((query, code) => {
      const list = window.matchMedia(query);
      k.craft_pref(code, list.matches ? 1 : 0);
      list.addEventListener('change', (e) => k.craft_pref(code, e.matches ? 1 : 0));
    });
    // The OS, for shortcuts: Command is primary on Apple's (⌘S), Control
    // elsewhere (Ctrl+S).
    const os = navigator.userAgentData?.platform || navigator.platform || navigator.userAgent || '';
    k.craft_pref(5, /mac|iphone|ipad|ipod/i.test(os) ? 1 : 0);
    // Shown and focused: endless loops (a skeleton's pulse) hold still
    // otherwise, and an idle background page draws nothing. (A page in a
    // frame starts unfocused: it counts as active until it loses focus.)
    let blurred = false;
    const active = () => k.craft_pref(6, document.visibilityState === 'visible' && !blurred ? 1 : 0);
    document.addEventListener('visibilitychange', active);
    window.addEventListener('focus', () => { blurred = false; active(); });
    window.addEventListener('blur', () => { blurred = true; active(); });
    active();
  }
  // A tool locale for scripts and layout checks: `?locale=identity|pseudo`.
  const locale = { identity: 1, pseudo: 2 }[new URLSearchParams(location.search).get('locale')];
  if (locale && k.craft_locale) k.craft_locale(locale);
  if (k.craft_browser_language) {
    const updateLanguage = () => sendText(navigator.language, k.craft_browser_language);
    updateLanguage();
    window.addEventListener('languagechange', updateLanguage);
  }
  // `?flash`: update flashes on from the start (before the app starts, so
  // a toggle for them starts on too).
  if (new URLSearchParams(location.search).has('flash') && k.craft_flash_updates) k.craft_flash_updates(true);
  const updateWallTime = () => k.craft_wall_time?.(Date.now());
  const updateTimeZone = () => {
    const zone = new Intl.DateTimeFormat().resolvedOptions().timeZone;
    if (zone) sendText(zone, k.craft_browser_time_zone);
  };
  if (k.craft_browser_time_zone) {
    updateTimeZone();
    window.addEventListener('focus', updateTimeZone);
  }
  updateWallTime();
  k.craft_start(width, height);
  // The browser draws its own selection handles and menu over an edit
  // context: the app then draws none of its own for a finger's selection.
  if (editContext && k.craft_pref) k.craft_pref(7, 1);
  if (assistiveTouchDrag && k.craft_pref) k.craft_pref(8, 1);
  snap();
  // The user's reduced-motion setting, now and when it changes.
  if (k.craft_set_reduced_motion && typeof matchMedia === 'function') {
    const query = matchMedia('(prefers-reduced-motion: reduce)');
    k.craft_set_reduced_motion(query.matches);
    query.addEventListener?.('change', (e) => k.craft_set_reduced_motion(e.matches));
  }

  // Update flashes (`craft_updates`): as browser devtools highlight the
  // components that rendered, what changed gets an outline over the canvas
  // that fades out. Three kinds, each drawn its own way:
  //   repaint  an element repainted: a tinted box around what it redrew,
  //            colored by how often it repainted lately (teal for once,
  //            through green and yellow, to orange for every frame);
  //   layout   layout moved or resized an element: a dashed violet box
  //            where it is now;
  //   full     the frame repainted the whole canvas: a red frame round it.
  // Drawn on a canvas of its own over the app's, so the app's frames,
  // which repaint only what changed, are untouched.
  const flashes = new Map();
  let overlay = null;
  const FLASH_MS = 700;
  const HEAT = ['#37afa9', '#63b19e', '#80b393', '#97b488', '#abb67d', '#beb771', '#cfb965', '#dfba57', '#efbb49', '#febc38'];
  const LAYOUT = '#a855f7';
  const FULL = '#ef4444';
  // Totals since the last `flashStats()`, for tools that audit what each
  // interaction repaints and lays out. The flashes say what changed:
  // `paintArea` what elements repainted, `layoutArea` where elements moved
  // or resized (the GPU renderer moves moved content as it is). `drawnArea`
  // is what the 2D renderer cleared and redrew, its passes' device pixels,
  // moved content included (null with the GPU renderer).
  const blankStats = () => ({ frames: 0, paint: 0, paintArea: 0, layout: 0, layoutArea: 0, full: 0, drawnArea: gpu ? null : 0 });
  let stats = blankStats();
  const flashStats = () => { const s = stats; stats = blankStats(); return s; };
  const collectFlashes = (now) => {
    if (!k.craft_updates) return;
    const n = k.craft_updates();
    if (n === 0) return;
    const r = new Int32Array(k.memory.buffer, k.craft_updates_ptr(), n * 7);
    for (let i = 0; i < n; i++) {
      const [x0, y0, x1, y1, kind, lo, hi] = r.subarray(7 * i, 7 * i + 7);
      const el = lo !== 0 || hi !== 0 ? `${hi >>> 0}.${lo >>> 0}` : null;
      // An element flashed lately moved (a scroll, its container moved):
      // its flashes follow it, fading on as they were.
      if (kind === 3) {
        for (const kind of [0, 1]) {
          const f = flashes.get(`${kind}:${el}`);
          if (f) Object.assign(f, { x0, y0, x1, y1 });
        }
        continue;
      }
      const area = (x1 - x0) * (y1 - y0);
      if (kind === 0) { stats.paint += 1; stats.paintArea += area; } else if (kind === 1) { stats.layout += 1; stats.layoutArea += area; } else { stats.full += 1; }
      // One flash per element and kind (it follows the element), else per
      // rectangle.
      const key = el ? `${kind}:${el}` : `${kind}:${x0},${y0},${x1},${y1}`;
      const was = flashes.get(key);
      // Again while still shown counts up (repaints change color).
      const count = was ? Math.min(was.count + 1, HEAT.length) : 1;
      flashes.set(key, { x0, y0, x1, y1, kind, at: now, count });
    }
  };
  const legend = (o, alpha) => {
    const s = dpr;
    const items = [['repaint', HEAT[0], 'fill'], ['layout', LAYOUT, 'dash'], ['full repaint', FULL, 'frame']];
    o.font = `${11 * s}px system-ui, sans-serif`;
    const w = 112 * s, h = (items.length * 16 + 10) * s;
    const x = overlay.width - w - 8 * s, y = overlay.height - h - 8 * s;
    o.globalAlpha = 0.85 * alpha;
    o.fillStyle = '#18181b';
    o.fillRect(x, y, w, h);
    items.forEach(([name, color, how], i) => {
      const ly = y + (8 + i * 16) * s;
      o.globalAlpha = alpha;
      o.setLineDash(how === 'dash' ? [3 * s, 2 * s] : []);
      o.strokeStyle = color;
      o.lineWidth = (how === 'frame' ? 2 : 1.5) * s;
      if (how === 'fill') { o.globalAlpha = 0.35 * alpha; o.fillStyle = color; o.fillRect(x + 8 * s, ly, 16 * s, 10 * s); o.globalAlpha = alpha; }
      o.strokeRect(x + 8 * s, ly, 16 * s, 10 * s);
      o.setLineDash([]);
      o.fillStyle = '#f4f4f5';
      o.fillText(name, x + 32 * s, ly + 9 * s);
    });
  };
  const drawFlashes = (now) => {
    if (flashes.size === 0 && !overlay) return;
    if (!overlay) {
      overlay = document.createElement('canvas');
      overlay.setAttribute('aria-hidden', 'true');
      Object.assign(overlay.style, { position: 'fixed', pointerEvents: 'none', zIndex: 2147483647 });
      document.body.appendChild(overlay);
    }
    const box = canvas.getBoundingClientRect();
    Object.assign(overlay.style, { left: `${box.left}px`, top: `${box.top}px`, width: `${box.width}px`, height: `${box.height}px` });
    if (overlay.width !== canvas.width) overlay.width = canvas.width;
    if (overlay.height !== canvas.height) overlay.height = canvas.height;
    const o = overlay.getContext('2d');
    o.clearRect(0, 0, overlay.width, overlay.height);
    const line = Math.max(1, Math.round(2 * dpr));
    let newest = 0;
    // Full frames under layout under repaints: the finest on top.
    const order = [...flashes].sort((a, b) => b[1].kind - a[1].kind);
    for (const [key, f] of order) {
      const age = now - f.at;
      if (age >= FLASH_MS) { flashes.delete(key); continue; }
      const alpha = 1 - age / FLASH_MS;
      newest = Math.max(newest, alpha);
      const [w, h] = [f.x1 - f.x0, f.y1 - f.y0];
      // Following an element that shows nowhere now (scrolled out).
      if (w <= 0 || h <= 0) continue;
      const inset = (lw) => [f.x0 + lw / 2, f.y0 + lw / 2, Math.max(0, w - lw), Math.max(0, h - lw)];
      if (f.kind === 2) {
        const lw = 4 * line;
        o.globalAlpha = alpha;
        o.strokeStyle = FULL;
        o.lineWidth = lw;
        o.setLineDash([]);
        o.strokeRect(...inset(lw));
        o.font = `600 ${12 * dpr}px system-ui, sans-serif`;
        const label = 'full repaint';
        const tw = o.measureText(label).width + 12 * dpr;
        o.fillStyle = FULL;
        o.fillRect(f.x0 + lw, f.y0 + lw, tw, 18 * dpr);
        o.fillStyle = '#ffffff';
        o.fillText(label, f.x0 + lw + 6 * dpr, f.y0 + lw + 13 * dpr);
      } else if (f.kind === 1) {
        o.globalAlpha = alpha;
        o.strokeStyle = LAYOUT;
        o.lineWidth = line;
        o.setLineDash([5 * dpr, 3 * dpr]);
        o.strokeRect(...inset(line));
        o.setLineDash([]);
      } else {
        const color = HEAT[f.count - 1];
        o.globalAlpha = 0.18 * alpha;
        o.fillStyle = color;
        o.fillRect(f.x0, f.y0, w, h);
        o.globalAlpha = alpha;
        o.strokeStyle = color;
        o.lineWidth = line;
        o.setLineDash([]);
        o.strokeRect(...inset(line));
      }
    }
    if (newest > 0) legend(o, newest);
    o.globalAlpha = 1;
    if (flashes.size === 0) { overlay.remove(); overlay = null; }
  };
  const flashUpdates = (on) => { if (k.craft_flash_updates) k.craft_flash_updates(on); };

  // Draw the frame for `now` if anything changed, or a whole one with
  // `force`. Returns whether a frame was drawn.
  let frames = 0;
  const render = (now, force) => {
    updateWallTime();
    let drew;
    if (gpu) {
      drew = gpu.frame(now, canvas.width, canvas.height, dpr, force);
    } else {
      const t = performance.now();
      if (force) k.craft_repaint_all();
      const len = k.craft_frame(now);
      if (len > 0) draw(k.craft_frame_ptr(), len);
      drew = len > 0;
      // `onFrame`: each frame's time (the engine's and the drawing's), for
      // benchmarks.
      options.onFrame?.(performance.now() - t, drew);
    }
    fileIO?.drain();
    if (drew) { frames += 1; stats.frames += 1; }
    // A selection the platform made (a handle dragged) reaches the app
    // whether or not anything drew.
    if (!passwordInput && ime && ime.poll) ime.poll();
    canvas.style.cursor = k.craft_cursor() ? 'pointer' : 'default';
    collectFlashes(now);
    drawFlashes(now);
    if (k.craft_long_press_feedback?.()) navigator.vibrate?.(10);
    if (drew || a11yPending) {
      a11yPending = false;
      syncA11y();
    }
    if (drew) syncEditing();
    if (drew && !passwordInput && ime) ime.place();
    return drew;
  };
  // Pixel capture, for checking the renderers against each other: the next
  // frame redraws everything and reads the canvas in the same callback,
  // after the GPU frame is submitted and before it is presented (a WebGPU
  // canvas's texture is readable until then; a screenshot of the page or a
  // later `drawImage` sees a blank one). Resolves to a PNG data URL.
  const captures = [];
  const capture = () => new Promise((resolve) => captures.push(resolve));
  // Settling, for test tools (Playwright, craft_ui_script over CDP):
  // `settled()` resolves once SETTLE_FRAMES ticks in a row drew nothing.
  // The accessibility mirror is current after every frame, so a query made
  // then sees what the app shows.
  const SETTLE_FRAMES = 2;
  let idleTicks = 0;
  const settling = [];
  const settled = () => new Promise((resolve) => settling.push(resolve));
  const tick = (now) => {
    let drew;
    if (captures.length) {
      render(now, true);
      const url = canvas.toDataURL('image/png');
      captures.splice(0).forEach((resolve) => resolve(url));
      drew = true;
    } else {
      drew = render(now, false);
    }
    idleTicks = drew ? 0 : idleTicks + 1;
    if (settling.length && idleTicks >= SETTLE_FRAMES) {
      // A change no frame showed (a label alone): sent now.
      syncA11y();
      settling.splice(0).forEach((resolve) => resolve());
    }
    return drew ? 1 : 0;
  };
  window.craftSettled = settled;

  // A resize lays out and draws the new frame in the same task, before the
  // browser shows the resized canvas: it never shows one cleared or
  // stretched.
  new ResizeObserver(() => {
    const [w, h] = fit();
    k.craft_resize(w, h);
    snap();
    render(performance.now(), true);
  }).observe(canvas);
  // `manual`: the caller steps frames with `tick`, as tests do.
  if (!options.manual) {
    const loop = (now) => {
      tick(now);
      requestAnimationFrame(loop);
    };
    requestAnimationFrame(loop);
  }
  // An external image's source, and a new frame of it (a video's
  // requestVideoFrameCallback): the elements showing it repaint.
  const setImageSource = (id, source) => { external.set(id, source); if (k.craft_image_changed) k.craft_image_changed(id); };
  const imageChanged = (id) => { if (k.craft_image_changed) k.craft_image_changed(id); };
  return { exports: k, frames: () => frames, tick, capture, settled, setImageSource, imageChanged, flashUpdates, flashStats, renderer: gpu ? 'webgpu' : '2d', hostWork: () => hostWork.splice(0) };
}

const A11Y_TAGS = { button: 'button', link: 'a', heading: 'h', text: 'span', textbox: 'input', searchbox: 'input', checkbox: 'input' };

// Apply `update` (craft_ui::a11y's TreeUpdate as JSON) to the mirror in
// `layer`: create or rewrite the nodes it carries, drop the ones it removes,
// and reorder the children of each node it carries. A node's box is relative
// to its parent's content; a scroll container's children sit in a content
// element moved by its scroll offset, so a scroll rewrites one transform.
// Elements that cannot hold others (a button, a link, text, an input) put
// their children right after themselves in their own container, placed by
// their own box. A click on an element activates its node (`act(id, 0)`),
// DOM focus focuses it (`act(id, 1)`), and the app's focus takes DOM focus
// (a focused text box points the canvas at it instead, where typing
// arrives). Each element carries its element id in `testId`.
let a11yMirrorSerial = 0;
export function applyAccessibility(layer, update, act, canvas = null, testId = 'data-testid', inputTarget = null) {
  const active = document.activeElement;
  const appHasFocus = !active || active === document.body || active === canvas || active === inputTarget || layer.contains(active);
  const byId = layer._craft || (layer._craft = new Map());
  const prefix = layer._craftIdPrefix || (layer._craftIdPrefix = `craft-a11y-${++a11yMirrorSerial}-`);
  if (!byId.has(0)) { byId.set(0, layer); layer._craftKids = []; layer._craftRel = [0, 0]; }
  const attr = (el, name, value) => {
    if (value === undefined || value === null) { if (el.hasAttribute(name)) el.removeAttribute(name); }
    else if (el.getAttribute(name) !== value) el.setAttribute(name, value);
  };
  for (const id of update.removed) {
    const el = byId.get(id);
    if (el) { el.remove(); byId.delete(id); }
  }
  const touched = [];
  for (const node of update.nodes) {
    if (node.id === 0) { layer._craftKids = node.children; touched.push(layer); continue; }
    const editableCombo = node.role === 'combobox' && node.autocomplete != null;
    const rowHref = node.role === 'row' ? node.href : undefined;
    let tag = editableCombo || node.editableText ? 'input' : node.href && !rowHref ? 'a' : A11Y_TAGS[node.role] || 'div';
    if (tag === 'h') tag = `h${Math.min(Math.max(node.level || 2, 1), 6)}`;
    let el = byId.get(node.id);
    if (!el || el.tagName.toLowerCase() !== tag) {
      // A new element for a node that was there: its parent puts it back.
      if (el) { el.remove(); const parent = byId.get(node.parent ?? 0); if (parent) touched.push(parent); }
      el = document.createElement(tag);
      const id = node.id;
      el.addEventListener('click', (e) => { e.preventDefault(); e.stopPropagation(); act(id, 0); });
      el.addEventListener('focus', () => { if (!el._craftFocusing) act(id, 1); });
      Object.assign(el.style, { position: 'absolute', opacity: '0', margin: '0', padding: '0', border: '0', overflow: 'hidden', pointerEvents: 'none', fontSize: '1px' });
      // Clipped but never scrolled: the browser scrolls a hidden overflow
      // to bring a focused or clicked descendant into view, which would
      // move the mirror away from the canvas. Where `clip` is unknown the
      // assignment is ignored and `hidden` stays.
      el.style.overflow = 'clip';
      byId.set(node.id, el);
    }
    if (tag === 'div' || tag === 'span') attr(el, 'role', node.role === 'text' ? 'text' : node.role);
    if (tag === 'input') attr(el, 'role', editableCombo ? 'combobox' : node.editableText ? node.role : undefined);
    if ((editableCombo || node.editableText) && el.value !== (node.valueText || '')) el.value = node.valueText || '';
    if (tag === 'input') {
      const type = node.password ? 'password' : node.role === 'checkbox' ? 'checkbox' : node.role === 'searchbox' ? 'search' : 'text';
      if (el.type !== type) el.type = type;
      attr(el, 'autocomplete', node.password);
      if (node.password) {
        el.readOnly = !!node.readOnly;
        el.disabled = !!node.disabled;
      }
    }
    // A native checkbox reads its `checked` property, not `aria-checked`.
    // Mixed is neither: the native box shows it as indeterminate.
    const mixed = node.checked === 'mixed';
    if (el.type === 'checkbox' && el.checked !== (node.checked === true)) el.checked = node.checked === true;
    if (el.type === 'checkbox' && el.indeterminate !== mixed) el.indeterminate = mixed;
    if (testId) attr(el, testId, node.key);
    // A button checked or not is a toggle button: pressed or not.
    const toggle = node.role === 'button';
    attr(el, 'aria-checked', node.checked === undefined || toggle ? undefined : String(node.checked));
    attr(el, 'aria-pressed', node.checked === undefined || !toggle ? undefined : String(node.checked));
    attr(el, 'aria-selected', node.selected === undefined ? undefined : String(node.selected));
    attr(el, 'aria-expanded', node.expanded === undefined ? undefined : String(node.expanded));
    attr(el, 'aria-haspopup', node.hasPopup);
    attr(el, 'aria-autocomplete', node.autocomplete);
    attr(el, 'aria-disabled', node.disabled ? 'true' : undefined);
    attr(el, 'aria-invalid', node.invalid ? 'true' : undefined);
    attr(el, 'aria-readonly', node.readOnly ? 'true' : undefined);
    attr(el, 'aria-required', node.required ? 'true' : undefined);
    attr(el, 'aria-live', node.live);
    attr(el, 'aria-relevant', node.role === 'log' && node.live ? 'additions' : undefined);
    attr(el, 'aria-valuetext', editableCombo ? undefined : node.valueText);
    ['aria-valuenow', 'aria-valuemin', 'aria-valuemax'].forEach((name, i) => attr(el, name, node.value ? String(node.value[i]) : undefined));
    attr(el, 'aria-orientation', node.orientation);
    attr(el, 'aria-multiline', node.multiline ? 'true' : undefined);
    attr(el, 'aria-multiselectable', node.multiselectable ? 'true' : undefined);
    attr(el, 'aria-posinset', node.posInSet === undefined ? undefined : String(node.posInSet));
    attr(el, 'aria-setsize', node.setSize === undefined ? undefined : String(node.setSize));
    // A heading's level is its tag; other roles (rows, list items) say it.
    attr(el, 'aria-level', node.level !== undefined && !/^h[1-6]$/.test(tag) ? String(node.level) : undefined);
    // Where it stands in a grid or a tree (a windowed one shows a few rows
    // of many): its row and column among all, their counts, its sort.
    attr(el, 'aria-rowindex', node.rowIndex === undefined ? undefined : String(node.rowIndex));
    attr(el, 'aria-rowcount', node.rowCount === undefined ? undefined : String(node.rowCount));
    attr(el, 'aria-colindex', node.colIndex === undefined ? undefined : String(node.colIndex));
    attr(el, 'aria-colcount', node.colCount === undefined ? undefined : String(node.colCount));
    attr(el, 'aria-colspan', node.colSpan === undefined ? undefined : String(node.colSpan));
    attr(el, 'aria-sort', node.sort);
    // Loading its next page; a drop indicator says what it is.
    attr(el, 'aria-busy', node.busy ? 'true' : undefined);
    attr(el, 'aria-current', node.current ? node.currentKind || 'page' : undefined);
    attr(el, 'aria-roledescription', node.roleDescription);
    el._craftActive = node.activeDescendant;
    el._craftControls = node.controls;
    el._craftLabelledBy = node.labelledBy;
    el._craftAlsoLabelledBy = node.alsoLabelledBy;
    el._craftOwnLabel = node.ownLabel == null ? null : node.id;
    el._craftDescribedBy = node.describedBy;
    el._craftAlsoDescribedBy = node.alsoDescribedBy;
    el._craftDetails = node.details;
    if (tag === 'a' && node.href && el.getAttribute('href') !== node.href) el.href = node.href;
    if (node.role === 'row') attr(el, 'data-href', rowHref);
    // An anchor without a target is no link to the browser: say it is one.
    if (tag === 'a') attr(el, 'role', node.role === 'link' && node.href ? undefined : node.role);
    const named = node.role === 'text' || tag.startsWith('h') || tag === 'a' || tag === 'button';
    const label = node.ownLabel ?? node.name;
    if (named) { if (el.textContent !== label) el.textContent = label; }
    else attr(el, 'aria-label', label || undefined);
    attr(el, 'aria-description', node.describedBy == null ? node.description : undefined);
    const tabIndex = node.focusable && !node.skipTab ? 0 : -1;
    // A div's tabIndex property defaults to -1 even when it cannot take
    // programmatic focus. A landmark reached by a command needs the attribute.
    attr(el, 'tabindex', node.focusable || node.focused || ['A', 'BUTTON', 'INPUT'].includes(el.tagName) ? String(tabIndex) : undefined);
    el._craftEditsText = node.role === 'textbox' || node.role === 'searchbox' || editableCombo || node.editableText;
    if (el.style.width !== `${node.w}px`) el.style.width = `${node.w}px`;
    if (el.style.height !== `${node.h}px`) el.style.height = `${node.h}px`;
    el._craftRel = [node.x, node.y];
    el._craftKids = node.children;
    // A scroll container's children go in a content element that moves
    // with its offset: a scroll is one write.
    if (node.scroll && HOLDS(el)) {
      let content = el._craftContent;
      if (!content) {
        content = el._craftContent = document.createElement('div');
        attr(content, 'role', 'none');
        Object.assign(content.style, { position: 'absolute', left: '0', top: '0', width: '0', height: '0', overflow: 'visible' });
        el.insertBefore(content, el.firstChild);
      }
    }
    if (el._craftContent) {
      const [sx, sy] = node.scroll || [0, 0];
      const transform = `translate(${-sx}px,${-sy}px)`;
      if (el._craftContent.style.transform !== transform) el._craftContent.style.transform = transform;
    }
    el._craftScroll = node.scroll || [0, 0];
    if (el._craftAt) place(el, el._craftAt);
    touched.push(el);
  }
  // Children into their containers, in order: parents before children, as
  // the update lists them.
  for (const el of touched) arrange(el);
  // An active descendant names an element by id, once every node of the
  // update has its element.
  for (const el of touched) {
    const idOf = (id) => {
      const target = id == null ? null : byId.get(id);
      if (target && !target.id) target.id = prefix + id;
      return target?.id;
    };
    attr(el, 'aria-activedescendant', idOf(el._craftActive));
    attr(el, 'aria-controls', idOf(el._craftControls));
    const description = idOf(el._craftDescribedBy);
    const extraDescription = idOf(el._craftAlsoDescribedBy);
    attr(el, 'aria-describedby', description && extraDescription ? `${description} ${extraDescription}` : description || extraDescription);
    attr(el, 'aria-details', idOf(el._craftDetails));
    const labels = [el._craftOwnLabel, el._craftLabelledBy, el._craftAlsoLabelledBy].map(idOf).filter(Boolean);
    attr(el, 'aria-labelledby', labels.join(' ') || undefined);
  }
  const focused = update.focus == null ? null : byId.get(update.focus);
  layer._craftPassword = focused?.type === 'password' ? focused : null;
  if (update.focus != null) {
    const el = focused;
    if (el && canvas && (inputTarget || el._craftEditsText)) {
      if (!el.id) el.id = prefix + update.focus;
      canvas.setAttribute('aria-activedescendant', el.id);
      // Keep the live input method focused. A segmented editor may be
      // represented by a spin button, and the fallback uses a textarea.
      const target = layer._craftPassword || inputTarget || canvas;
      if (appHasFocus && document.activeElement !== target) target.focus({ preventScroll: true });
    } else if (el) {
      if (canvas) canvas.removeAttribute('aria-activedescendant');
      if (appHasFocus && document.activeElement !== el) {
        el._craftFocusing = true;
        el.focus({ preventScroll: true });
        el._craftFocusing = false;
      }
    }
  }

  // Where `el`'s children go, and their origin there.
  function container(el) {
    if (el === layer) return [layer, 0, 0, null];
    if (HOLDS(el)) return [el._craftContent || el, 0, 0, null];
    const [host, ox, oy] = el._craftAt;
    return [host, ox + el._craftRel[0] - el._craftScroll[0], oy + el._craftRel[1] - el._craftScroll[1], el];
  }
  // `el` in `host` at `at` = [host, ox, oy]: its box from its own.
  function place(el, at) {
    el._craftAt = at;
    const left = `${at[1] + el._craftRel[0]}px`, top = `${at[2] + el._craftRel[1]}px`;
    if (el.style.left !== left) el.style.left = left;
    if (el.style.top !== top) el.style.top = top;
  }
  // `el`'s children in its container, in order after `anchor` (an element
  // that cannot hold them) or first; returns the last DOM element its
  // subtree put there.
  function arrange(el) {
    const [host, ox, oy, anchor] = container(el);
    let last = anchor;
    for (const id of el._craftKids || []) {
      const child = byId.get(id);
      if (!child) continue;
      const want = last ? last.nextSibling : host.firstChild;
      if (want !== child) host.insertBefore(child, want);
      const at = child._craftAt;
      if (!at || at[0] !== host || at[1] !== ox || at[2] !== oy) place(child, [host, ox, oy]);
      last = HOLDS(child) || !(child._craftKids || []).length ? child : arrange(child);
    }
    return last;
  }
}
const HOLDS = (el) => !['BUTTON', 'A', 'SPAN', 'INPUT'].includes(el.tagName);

// Every command sets all the canvas state it draws with, so an operation
// paints the same pixels whatever was drawn before it in the frame: the
// premise that lets an incremental frame replay only part of the scene.
//
// Returns the device pixels its passes redrew.
// `env` supplies `width` and `height` (the canvas, in device pixels),
// `dpr`, `glyphPath(font, id)` and `iconPath(id)`, and optionally
// `path2d(d)` (a Path2D of SVG path data), `imageSource(id)` (what to
// draw for an image: a canvas, a video, a bitmap) and `trace(code,
// operand)`, called for each command with the word of its first operand.
//
// The frame must follow the grammar of craft_ui's `wire` module (verified
// with Verus): anything else throws, rather than drawing something the
// frame never said. In particular each pass's commands end exactly at its
// word count and close every clip they open, so one pass's canvas state
// never leaks into the next.
export function drawFrame(u, c, env) {
  const { width, height, dpr, glyphPath, iconPath } = env;
  // `origin`: where `c`'s pixel (0, 0) is in the frame's space (a layer's
  // tile); passes that miss `c` are skipped. `keep`: passes draw over what
  // is there instead of clearing their rectangle (a settled layer's rim).
  const [ox, oy] = env.origin ?? [0, 0];
  const path2d = env.path2d ?? ((d) => new Path2D(d));
  const imageSource = env.imageSource ?? (() => null);
  const trace = env.trace;
  const f = new Float32Array(u.buffer, u.byteOffset, u.length);
  const bad = (what, at) => { throw new Error(`craft-canvas: ${what} at word ${at}`); };
  // The frame starts with DAMAGE: the background, whether it repaints the
  // whole canvas, and its passes. Each pass names a device-pixel
  // rectangle and the operations meeting it; it clears the rectangle to
  // the background and replays them clipped to exactly it. Every other
  // pixel keeps the previous frame, as ui/proofs/repaint.rs models it.
  // Overlapping rectangles are fine: each pass repaints its whole
  // rectangle as a full repaint would. The clip is one axis-aligned pixel
  // rectangle per pass, never a union, and never cuts an antialiased edge
  // (craft_ui widens the rectangles): Chromium antialiases a shape its clip
  // cuts differently.
  if (u.length < 4 || u[0] !== DAMAGE) bad('a frame starts with DAMAGE', 0);
  if (u[2] > 1 || (u[2] === 1 && u[3] !== 1)) bad('a full frame has one pass', 2);
  const background = rgba(u[1]);
  const full = u[2] === 1;
  const passes = u[3];
  let at = 4;
  // The device pixels the passes cleared and redrew, overlaps counted
  // again (the frame's cost), returned.
  let drawn = 0;
  for (let p = 0; p < passes; p++) {
    if (at + 5 > u.length) bad('a pass past the end', at);
    const [x0, y0, x1, y1] = [u[at] | 0, u[at + 1] | 0, u[at + 2] | 0, u[at + 3] | 0];
    const words = u[at + 4];
    const start = at + 5;
    at = start + words;
    if (at > u.length) bad('a pass past the end', start);
    const [x, y] = full ? [0, 0] : [Math.max(0, x0 - ox), Math.max(0, y0 - oy)];
    // A pass off the canvas still replays (nothing shows), so every frame
    // is checked whole; a tile skips the passes that miss it.
    const w = Math.max(0, full ? width : Math.min(width, x1 - ox) - x);
    const h = Math.max(0, full ? height : Math.min(height, y1 - oy) - y);
    if (env.origin && (w === 0 || h === 0)) continue;
    c.save();
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.globalAlpha = 1;
    if (!full) {
      c.beginPath();
      c.rect(x, y, w, h);
      c.clip();
    }
    if (w > 0 && h > 0 && !env.keep) {
      c.clearRect(x, y, w, h);
      c.fillStyle = background;
      c.fillRect(x, y, w, h);
    }
    replay(start, at);
    c.restore();
    drawn += w * h;
  }
  if (at !== u.length) bad('words after the last pass', at);

  // Replay the operations in words `i` to `end`.
  function replay(i, end) {
    // The open transforms (PUSH_TRANSFORM), composed, in logical pixels:
    // every transform the replay sets goes through it (`put`).
    let m = [1, 0, 0, 1, 0, 0];
    // The scene's shift (SHIFT), in whole device pixels.
    let sx = 0, sy = 0;
    const compose = (p, q) => [p[0] * q[0] + p[2] * q[1], p[1] * q[0] + p[3] * q[1], p[0] * q[2] + p[2] * q[3], p[1] * q[2] + p[3] * q[3], p[0] * q[4] + p[2] * q[5] + p[4], p[1] * q[4] + p[3] * q[5] + p[5]];
    const identity = () => m[0] === 1 && m[1] === 0 && m[2] === 0 && m[3] === 1 && m[4] === 0 && m[5] === 0;
    // A device-pixel transform `t`, moved by the shift, under the open
    // transforms. With none open, the shift is added to `t`'s translation
    // as whole pixels, so content moves exactly (as a composited layer
    // does); under a transform it moves inside it.
    const put = (...t) => {
      if (identity()) {
        c.setTransform(t[0], t[1], t[2], t[3], t[4] + sx - ox, t[5] + sy - oy);
      } else {
        c.setTransform(...compose(compose([m[0], m[1], m[2], m[3], m[4] * dpr - ox, m[5] * dpr - oy], [1, 0, 0, 1, sx, sy]), t));
      }
    };
    const base = () => put(dpr, 0, 0, dpr, 0, 0);
    const box = () => { const b = [f[i], f[i + 1], f[i + 2], f[i + 3]]; i += 4; return b; };
    const radii = () => { const r = [f[i], f[i + 1], f[i + 2], f[i + 3]]; i += 4; return r; };
    // A flag word: 0 or 1.
    const bit = () => { const v = u[i++]; if (v > 1) bad('a flag not 0 or 1', i - 1); return v === 1; };
    let depth = 0;
    // Open groups: a clip saves `c`'s state; a layer draws into an
    // offscreen context until its POP_CLIP composites it at its alpha. An
    // operation's opacity includes the open layers' (`layerAlpha`), which
    // compositing applies, so it is drawn at its own (`own`).
    const groups = [];
    let layerAlpha = 1;
    let layers = 0;
    const own = (a) => (layerAlpha > 0 ? Math.min(1, a / layerAlpha) : 0);
    base();
    while (i < end) {
      const code = u[i++];
      trace?.(code, i);
      switch (code) {
        case QUAD: {
          const [x, y, w, h] = box();
          const r = radii();
          const n = f[i++];
          const opacity = f[i++];
          const kind = u[i++];
          let fill = null;
          const stopsInto = (gradient) => {
            const stops = u[i++];
            if (i + 2 * stops > end) bad('gradient stops past the pass', i);
            for (let s = 0; s < stops; s++) { gradient.addColorStop(Math.min(1, Math.max(0, f[i])), rgba(u[i + 1])); i += 2; }
            return gradient;
          };
          if (kind === 1) {
            fill = rgba(u[i++]);
          } else if (kind === 2) {
            const angle = (f[i++] * Math.PI) / 180;
            const dx = Math.sin(angle), dy = -Math.cos(angle);
            const half = (Math.abs(w * dx) + Math.abs(h * dy)) / 2;
            const cx = x + w / 2, cy = y + h / 2;
            fill = stopsInto(c.createLinearGradient(cx - dx * half, cy - dy * half, cx + dx * half, cy + dy * half));
          } else if (kind === 3) {
            // A circle from the center to the farthest corner.
            const cx = x + w * f[i], cy = y + h * f[i + 1]; i += 2;
            const reach = Math.max(...[[x, y], [x + w, y], [x, y + h], [x + w, y + h]].map(([px, py]) => Math.hypot(px - cx, py - cy)));
            fill = stopsInto(c.createRadialGradient(cx, cy, 0, cx, cy, reach));
          } else if (kind === 4) {
            // CSS sweeps from the top; the canvas from three o'clock.
            const from = ((f[i] - 90) * Math.PI) / 180;
            const cx = x + w * f[i + 1], cy = y + h * f[i + 2]; i += 3;
            fill = stopsInto(c.createConicGradient(from, cx, cy));
          } else if (kind !== 0) {
            bad('an unknown background', i - 1);
          }
          const border = [f[i], f[i + 1], f[i + 2], f[i + 3]]; i += 4;
          const borderColors = [rgba(u[i]), rgba(u[i + 1]), rgba(u[i + 2]), rgba(u[i + 3])]; i += 4;
          const dashed = bit();
          const shadowCount = u[i++];
          if (i + 6 * shadowCount > end) bad('shadows past the pass', i);
          const shadows = [];
          for (let s = 0; s < shadowCount; s++) {
            shadows.push({ x: f[i], y: f[i + 1], blur: f[i + 2], spread: f[i + 3], color: rgba(u[i + 4]), inset: u[i + 5] !== 0 });
            i += 6;
          }
          c.globalAlpha = own(opacity);
          // Draw only a shadow: its shape far off-canvas, its shadow offset
          // back into place. CSS lists the top shadow first.
          const away = 100000;
          if (w > 0 && h > 0) {
            for (const shadow of shadows.slice().reverse().filter((s) => !s.inset)) {
              c.save();
              c.shadowColor = shadow.color;
              c.shadowBlur = shadow.blur * dpr;
              c.shadowOffsetX = (away + shadow.x) * dpr;
              c.shadowOffsetY = shadow.y * dpr;
              c.fillStyle = '#000';
              c.beginPath();
              roundedRect(c, x - away - shadow.spread, y - shadow.spread, w + 2 * shadow.spread, h + 2 * shadow.spread, r.map((v) => (v > 0 ? Math.max(0, v + shadow.spread) : 0)), n);
              c.fill();
              c.restore();
            }
          }
          if (fill) {
            c.fillStyle = fill;
            c.beginPath();
            roundedRect(c, x, y, w, h, r, n);
            c.fill();
          }
          if (w > 0 && h > 0) {
            for (const shadow of shadows.slice().reverse().filter((s) => s.inset)) {
              // Inside the shape: a frame around it, far off, whose shadow
              // falls inward through the hole.
              c.save();
              c.beginPath();
              roundedRect(c, x, y, w, h, r, n);
              c.clip();
              c.shadowColor = shadow.color;
              c.shadowBlur = shadow.blur * dpr;
              c.shadowOffsetX = (away + shadow.x) * dpr;
              c.shadowOffsetY = shadow.y * dpr;
              c.fillStyle = '#000';
              c.beginPath();
              const reach = shadow.blur * 2 + Math.abs(shadow.x) + Math.abs(shadow.y) + 10;
              c.rect(x - away - reach, y - reach, w + 2 * reach, h + 2 * reach);
              const s = shadow.spread;
              roundedRect(c, x - away + s, y + s, Math.max(0, w - 2 * s), Math.max(0, h - 2 * s), r.map((v) => Math.max(0, v - s)), n);
              c.fill('evenodd');
              c.restore();
            }
          }
          if (border.some((b) => b > 0)) {
            if (border.every((b) => b === border[0]) && borderColors.every((color) => color === borderColors[0])) {
              const half = border[0] / 2;
              c.strokeStyle = borderColors[0];
              c.lineWidth = border[0];
              c.lineJoin = 'miter';
              c.lineCap = 'butt';
              c.setLineDash(dashed ? [4, 3] : []);
              c.beginPath();
              roundedRect(c, x + half, y + half, w - border[0], h - border[0], r.map((v) => v - half), n);
              c.stroke();
              c.setLineDash([]);
            } else {
              const [t, rt, b, l] = border;
              const side = (color, ...rect) => { c.fillStyle = color; c.fillRect(...rect); };
              if (t > 0) side(borderColors[0], x, y, w, t);
              if (b > 0) side(borderColors[2], x, y + h - b, w, b);
              if (l > 0) side(borderColors[3], x, y, l, h);
              if (rt > 0) side(borderColors[1], x + w - rt, y, rt, h);
            }
          }
          break;
        }
        case GLYPHS: {
          const font = u[i++];
          const size = f[i++];
          c.fillStyle = rgba(u[i++]);
          const skew = f[i++];
          c.globalAlpha = own(f[i++]);
          const n = u[i++];
          if (i + 3 * n > end) bad('glyphs past the pass', i);
          const s = size * dpr;
          // Planes: ids, then baseline x, then baseline y.
          for (let g = 0; g < n; g++) {
            // Ems with y up to device pixels with y down.
            put(s, 0, skew * s, -s, f[i + n + g] * dpr, f[i + 2 * n + g] * dpr);
            c.fill(glyphPath(font, u[i + g]));
          }
          i += 3 * n;
          base();
          break;
        }
        case PATH: {
          const x = f[i++], y = f[i++], sx = f[i++], sy = f[i++];
          c.globalAlpha = own(f[i++]);
          const fill = bit() ? rgba(u[i++]) : null;
          let stroke = null;
          if (bit()) { stroke = [rgba(u[i]), f[i + 1]]; i += 2; }
          const n = u[i++];
          if (i + n > end) bad('path commands past the pass', i);
          let d = '';
          for (let c = 0; c < n; c++) {
            switch (u[i++]) {
              case 0: d += `M${f[i]} ${f[i + 1]}`; i += 2; break;
              case 1: d += `L${f[i]} ${f[i + 1]}`; i += 2; break;
              case 2: d += `Q${f[i]} ${f[i + 1]} ${f[i + 2]} ${f[i + 3]}`; i += 4; break;
              case 3: d += `C${f[i]} ${f[i + 1]} ${f[i + 2]} ${f[i + 3]} ${f[i + 4]} ${f[i + 5]}`; i += 6; break;
              case 5:
                if (u[i + 2] > 1 || u[i + 3] > 1) bad('an arc flag not 0 or 1', i + 2);
                d += `A${f[i]} ${f[i + 1]} 0 ${u[i + 2]} ${u[i + 3]} ${f[i + 4]} ${f[i + 5]}`; i += 6; break;
              case 4: d += 'Z'; break;
              default: bad('an unknown path command', i - 1);
            }
            if (i > end) bad('a path command past the pass', i);
          }
          const path = path2d(d);
          put(dpr * sx, 0, 0, dpr * sy, dpr * x, dpr * y);
          if (fill) { c.fillStyle = fill; c.fill(path); }
          if (stroke) {
            c.strokeStyle = stroke[0];
            c.lineWidth = stroke[1] / sx;
            c.lineCap = 'round';
            c.lineJoin = 'round';
            c.setLineDash([]);
            c.stroke(path);
          }
          base();
          break;
        }
        case ICON: {
          const [x, y, w, h] = box();
          const color = rgba(u[i++]);
          const strokeWidth = f[i++];
          const filled = bit();
          c.globalAlpha = own(f[i++]);
          const path = iconPath(u[i++]);
          const scale = Math.min(w, h) / 24;
          put(dpr * scale, 0, 0, dpr * scale, dpr * x, dpr * y);
          if (filled) {
            c.fillStyle = color;
            c.fill(path);
          } else {
            c.strokeStyle = color;
            c.lineWidth = strokeWidth;
            c.lineCap = 'round';
            c.lineJoin = 'round';
            c.setLineDash([]);
            c.stroke(path);
          }
          base();
          break;
        }
        case IMAGE: {
          const [x, y, w, h] = box();
          c.globalAlpha = own(f[i++]);
          const source = imageSource(u[i++]);
          base();
          if (source) c.drawImage(source, dpr * x, dpr * y, dpr * w, dpr * h);
          break;
        }
        case PUSH_CLIP: {
          const [x, y, w, h] = box();
          const r = radii();
          const n = f[i++];
          c.save();
          c.beginPath();
          roundedRect(c, x, y, w, h, r, n);
          c.clip();
          groups.push(null);
          depth += 1;
          break;
        }
        case SHIFT: {
          if (i + 2 > end) bad('a shift past its pass', i);
          sx = u[i] | 0;
          sy = u[i + 1] | 0;
          i += 2;
          base();
          break;
        }
        case PUSH_TRANSFORM: {
          if (i + 6 > end) bad('a transform past its pass', i);
          groups.push({ transform: m });
          m = compose(m, [f[i], f[i + 1], f[i + 2], f[i + 3], f[i + 4], f[i + 5]]);
          i += 6;
          depth += 1;
          base();
          break;
        }
        case PUSH_LAYER: {
          if (i + 1 > end) bad('a layer past its pass', i);
          const alpha = Math.min(1, Math.max(0, f[i++]));
          const target = env.layer ? env.layer(layers) : layerContext(layers, width, height);
          target.setTransform(1, 0, 0, 1, 0, 0);
          target.globalAlpha = 1;
          target.clearRect(0, 0, width, height);
          groups.push({ parent: c, alpha, outer: layerAlpha });
          c = target;
          layerAlpha *= alpha;
          layers += 1;
          depth += 1;
          base();
          break;
        }
        case POP_CLIP: {
          if (depth === 0) bad('a clip closed but never opened', i - 1);
          depth -= 1;
          const group = groups.pop();
          if (group && group.transform) {
            m = group.transform;
          } else if (group) {
            // Composite the layer through the clips open outside it.
            const drawn = c.canvas;
            c = group.parent;
            layerAlpha = group.outer;
            layers -= 1;
            c.save();
            c.setTransform(1, 0, 0, 1, 0, 0);
            c.globalAlpha = group.alpha;
            c.drawImage(drawn, 0, 0);
            c.restore();
          } else {
            c.restore();
          }
          base();
          break;
        }
        default:
          bad('an unknown command', i - 1);
      }
      if (i > end) bad('a command past its pass', i);
    }
    if (depth !== 0) bad('a clip left open', end);
  }
  return drawn;
}

const TILE = 256;
// The scratch canvas a layer's passes are drawn in (`layerContext(-1)`),
// grown to the largest pass so far.
const scratchSize = [1, 1];

// A composited frame's layers (craft_ui's `web::encode_layers`): raster
// each layer's damage into its tiles (canvases of TILE device pixels kept
// in `tiles`, by layer id, between frames), then composite onto `view`
// where the frame says: the root canvas, then each layer in order (its
// tiles at its offset and opacity, through its transform when it has one;
// one color; or, settled, its tiles only inside its opaque interior and
// its rim's operations drawn straight onto `view`).
export function drawLayers(u, view, root, tiles, env) {
  const f = new Float32Array(u.buffer, u.byteOffset, u.length);
  const int = (at) => u[at] | 0;
  const bad = (what, at) => { throw new Error(`craft-canvas: ${what} at word ${at} of the layers`); };
  const rect = (at) => [int(at), int(at + 1), int(at + 2), int(at + 3)];
  let i = 0;
  const layers = [];
  const n = u[i++];
  for (let l = 0; l < n; l++) {
    const layer = { id: u[i], clear: u[i + 1], ox: int(i + 2), oy: int(i + 3), clip: rect(i + 4) };
    i += 8;
    layer.kind = u[i++];
    if (layer.kind === 0) {
      layer.alpha = f[i++];
      if (u[i++] === 1) { layer.m = [f[i], f[i + 1], f[i + 2], f[i + 3]]; layer.o = [f[i + 4], f[i + 5]]; i += 6; }
    } else if (layer.kind === 1) {
      layer.alpha = f[i++];
      layer.color = rgba(u[i++]);
      layer.rect = rect(i); i += 4;
    } else if (layer.kind === 2) {
      layer.alpha = 1;
    } else {
      bad('an unknown composite', i - 1);
    }
    let held = tiles.get(layer.id);
    if (!held) { held = new Map(); tiles.set(layer.id, held); }
    for (let e = u[i++]; e > 0; e--) { held.delete(`${int(i)},${int(i + 1)}`); i += 2; }
    layer.tiles = [];
    for (let t = u[i++]; t > 0; t--) { layer.tiles.push([int(i), int(i + 1)]); i += 2; }
    const raster = u[i++];
    layer.raster = u.subarray(i, i + raster); i += raster;
    if (layer.kind === 2) {
      layer.interior = [];
      for (let r = u[i++]; r > 0; r--) { layer.interior.push(rect(i)); i += 4; }
      const rim = u[i++];
      layer.rim = u.subarray(i, i + rim); i += rim;
    }
    layer.held = held;
    layers.push(layer);
  }
  for (let r = u[i++]; r > 0; r--) tiles.delete(u[i++]);
  const composite = [];
  for (let r = u[i++]; r > 0; r--) { composite.push(rect(i)); i += 4; }
  if (i !== u.length) bad('words after the composite', i);

  // Raster: each tile a layer holds, made when new; then each damage pass
  // drawn once into a scratch canvas covering exactly its rectangle (as
  // the flat frame draws it: a tile's edge would cut the shapes crossing
  // it, which Chromium antialiases differently) and copied into the tiles
  // it meets, pixel for pixel.
  for (const layer of layers) {
    for (const [tx, ty] of layer.tiles) {
      const key = `${tx},${ty}`;
      if (!layer.held.has(key)) {
        const canvas = typeof OffscreenCanvas === 'function' ? new OffscreenCanvas(TILE, TILE) : Object.assign(document.createElement('canvas'), { width: TILE, height: TILE });
        layer.held.set(key, canvas.getContext('2d'));
      }
    }
    const r = layer.raster;
    if (r.length === 0) continue;
    if (r[0] !== DAMAGE || r[2] !== 0) bad('a layer raster is not an incremental frame', 0);
    let at = 4;
    for (let p = 0; p < r[3]; p++) {
      const [x0, y0, x1, y1] = [r[at] | 0, r[at + 1] | 0, r[at + 2] | 0, r[at + 3] | 0];
      const words = r[at + 4];
      // (craft_ui widens a layer's damage for this host, so no rectangle
      // cuts a shape: `set_clips_cut`.)
      const pass = new Uint32Array(5 + 4 + words);
      pass.set([DAMAGE, r[1], 0, 1]);
      pass.set(r.subarray(at, at + 5 + words), 4);
      at += 5 + words;
      const [gx0, gy0] = [x0, y0];
      const [w, h] = [x1 - x0, y1 - y0];
      if (w <= 0 || h <= 0) continue;
      const scratch = layerContext(-1, Math.max(w, scratchSize[0]), Math.max(h, scratchSize[1]));
      scratchSize[0] = scratch.canvas.width;
      scratchSize[1] = scratch.canvas.height;
      drawFrame(pass, scratch, { ...env, width: scratch.canvas.width, height: scratch.canvas.height, origin: [gx0, gy0] });
      for (const [tx, ty] of layer.tiles) {
        const [ax, ay] = [Math.max(x0, tx * TILE), Math.max(y0, ty * TILE)];
        const [bx, by] = [Math.min(x1, (tx + 1) * TILE), Math.min(y1, (ty + 1) * TILE)];
        if (bx <= ax || by <= ay) continue;
        const tile = layer.held.get(`${tx},${ty}`);
        tile.save();
        tile.setTransform(1, 0, 0, 1, 0, 0);
        tile.globalAlpha = 1;
        tile.globalCompositeOperation = 'copy';
        tile.beginPath();
        tile.rect(ax - tx * TILE, ay - ty * TILE, bx - ax, by - ay);
        tile.clip();
        tile.drawImage(scratch.canvas, gx0 - tx * TILE, gy0 - ty * TILE);
        tile.restore();
      }
    }
  }

  // Composite, a layer at a time over every rectangle.
  const [vw, vh] = [view.canvas.width, view.canvas.height];
  const rects = composite.map(([x0, y0, x1, y1]) => [Math.max(0, x0), Math.max(0, y0), Math.min(vw, x1), Math.min(vh, y1)]).filter(([x0, y0, x1, y1]) => x1 > x0 && y1 > y0);
  const within = (r, paint) => {
    view.save();
    view.setTransform(1, 0, 0, 1, 0, 0);
    view.beginPath();
    view.rect(r[0], r[1], r[2] - r[0], r[3] - r[1]);
    view.clip();
    paint();
    view.restore();
  };
  for (const r of rects) {
    within(r, () => {
      view.globalAlpha = 1;
      view.globalCompositeOperation = 'copy';
      view.drawImage(root, 0, 0);
      view.globalCompositeOperation = 'source-over';
    });
  }
  for (const layer of layers) {
    if (layer.alpha > 0) {
      for (const r of rects) {
        within(r, () => {
          view.beginPath();
          view.rect(layer.clip[0], layer.clip[1], layer.clip[2] - layer.clip[0], layer.clip[3] - layer.clip[1]);
          view.clip();
          view.globalAlpha = Math.min(1, layer.alpha);
          if (layer.kind === 1) {
            view.fillStyle = layer.color;
            view.fillRect(layer.rect[0], layer.rect[1], layer.rect[2] - layer.rect[0], layer.rect[3] - layer.rect[1]);
            return;
          }
          if (layer.kind === 2) {
            // Settled: its tiles only where its root paints opaquely, where
            // a texel is the final color whatever lies below.
            if (layer.interior.length === 0) return;
            view.beginPath();
            for (const [x0, y0, x1, y1] of layer.interior) view.rect(x0, y0, x1 - x0, y1 - y0);
            view.clip();
          }
          if (layer.m) {
            // Through its transform about its origin: filtered, as a
            // moving layer is composited.
            const [a, b, c, d] = layer.m;
            const [px, py] = layer.o;
            view.setTransform(a, b, c, d, px + layer.ox - (a * px + c * py), py + layer.oy - (b * px + d * py));
            view.imageSmoothingEnabled = true;
            for (const [tx, ty] of layer.tiles) {
              const tile = layer.held.get(`${tx},${ty}`);
              if (tile) view.drawImage(tile.canvas, tx * TILE, ty * TILE);
            }
          } else {
            for (const [tx, ty] of layer.tiles) {
              const tile = layer.held.get(`${tx},${ty}`);
              if (tile) view.drawImage(tile.canvas, tx * TILE + layer.ox, ty * TILE + layer.oy);
            }
          }
        });
      }
    }
    // A settled layer's rim: its operations over the canvas, as they paint
    // flat, before the layers above it.
    if (layer.kind === 2 && layer.rim.length > 0) drawFrame(layer.rim, view, { ...env, width: vw, height: vh, keep: true });
  }
}
