// Canvas 2D reference renderer for automated tests, wire checks and benchmarks.
// Load this module only in the headless harness. It is deliberately absent
// from browser distributions, including the single-page gallery artifact.
// Pass { headless: createCanvasRenderer } to run() to use the DOM test host.

const DAMAGE = 1, QUAD = 2, GLYPHS = 4, PATH = 5, ICON = 6, PUSH_CLIP = 7, POP_CLIP = 8, PUSH_LAYER = 9, PUSH_TRANSFORM = 10, SHIFT = 11, IMAGE = 12;

const EMPTY_GLYPH = Symbol('empty glyph');

function rgba(u, scale = 1) {
  return `rgba(${u >>> 24},${(u >>> 16) & 255},${(u >>> 8) & 255},${Math.min(1, ((u & 255) / 255) * scale)})`;
}

function surface(width, height) {
  const canvas = typeof OffscreenCanvas === 'function'
    ? new OffscreenCanvas(width, height)
    : Object.assign(document.createElement('canvas'), { width, height });
  return canvas.getContext('2d');
}

// Offscreen canvases for layers (group opacity), one per nesting depth,
// kept between frames.
const layerPool = [];
function layerContext(depth, width, height) {
  let layer = layerPool[depth];
  if (!layer || layer.canvas.width !== width || layer.canvas.height !== height) {
    layer = surface(width, height);
    layerPool[depth] = layer;
  }
  return layer;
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

// Canvas-only part of the host. An HTMLCanvasElement and a transferred
// OffscreenCanvas use the same decoder, resource caches and retained tiles.
// The caller owns sizing, input and the accessibility mirror. Keep a single
// renderer for each surface and draw every frame in order. Context hints
// apply only to the view, since intermediate layers need transparency.
export function createCanvasRenderer(canvas, k, { composite = false, attributes } = {}) {
  const ctx = canvas.getContext('2d', attributes);
  if (!ctx) throw Error('craft-canvas: 2D context unavailable');
  const glyphs = new Map();
  const icons = new Map();

  // A glyph's outline, in ems with y up, as a Path2D. Fetched once.
  function glyphPath(font, id) {
    const key = font * 65536 + id;
    let path = glyphs.get(key);
    if (path) return path;
    const len = k.craft_glyph(font, id);
    if (len === 0) {
      glyphs.set(key, EMPTY_GLYPH);
      return EMPTY_GLYPH;
    }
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

  // Images (crate::image): the app's pixels, uploaded once per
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
    if (held && held.version === version) return held.source;
    const ptr = k.craft_image_ptr(id);
    if (!ptr) return null;
    const w = size >>> 16, h = size & 0xffff;
    // Only upload when the image changes. A worker has no HTML canvas.
    // Snapshot the upload surface, never the retained tiles or the view.
    const pixels = new Uint8ClampedArray(k.memory.buffer, ptr, w * h * 4).slice();
    const data = new ImageData(pixels, w, h);
    let source;
    if (typeof document === 'undefined') {
      const upload = new OffscreenCanvas(w, h);
      upload.getContext('2d').putImageData(data, 0, 0);
      source = upload.transferToImageBitmap();
      held?.source.close();
    } else {
      source = held?.source ?? document.createElement('canvas');
      source.width = w;
      source.height = h;
      source.getContext('2d').putImageData(data, 0, 0);
    }
    images.set(id, { version, source });
    return source;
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
  // every incremental frame equals (`gallery/headless/composite-check.html`).
  // Off by default: on a phone (Pixel 9 Pro XL, 2026-12-01) the tile
  // canvases cost more in the browser's GPU raster than they save
  // (`ui/COMPOSITOR.md` §9).
  let root = null;
  let rootOnCanvas = true;
  const tiles = new Map();
  if (composite && k.craft_compositing) {
    root = surface(1, 1);
    k.craft_compositing(true);
  }
  function draw(ptr, len, dpr = 1) {
    const u = new Uint32Array(k.memory.buffer, ptr, len).slice();
    const env = { width: canvas.width, height: canvas.height, dpr, glyphPath, iconPath, imageSource };
    const layersLen = root ? k.craft_layers_len() : 0;
    if (layersLen === 0) {
      // Disabling compositing repaints the whole canvas.
      rootOnCanvas = true;
      tiles.clear();
      return drawFrame(u, ctx, env);
    }
    const layers = new Uint32Array(k.memory.buffer, k.craft_layers_ptr(), layersLen).slice();
    if (layers[0] === 0 && rootOnCanvas) {
      // The root is already visible. Retired tile IDs still have to be
      // retired even if this frame has no layers to draw.
      for (let i = 0; i < layers[1]; i++) tiles.delete(layers[2 + i]);
      return drawFrame(u, ctx, env);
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
    const area = drawFrame(u, root, env);
    drawLayers(layers, ctx, root.canvas, tiles, env);
    // A retiring layer's former pixels have now been copied from the root.
    rootOnCanvas = layers[0] === 0;
    return area;
  }

  // Match the WebGPU frame contract for headless tests of the DOM host.
  // The worker benchmark also drives draw() directly to time the decoder.
  let drawnArea = 0;
  function frame(now, width, height, dpr, force) {
    if (force) k.craft_repaint_all();
    const len = k.craft_frame(now);
    drawnArea = len ? draw(k.craft_frame_ptr(), len, dpr) : 0;
    return len > 0;
  }
  const setImageSource = (id, source) => external.set(id, source);
  return { draw, frame, setImageSource, get drawnArea() { return drawnArea; } };
}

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
  return drawPasses(u, c, env, 4, u[3], u.length);
}

// Layer passes share their frame's header. Decode a range in place, so
// translating each damage rectangle to scratch needs no command copies.
function drawPasses(u, c, env, at, passes, limit) {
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
  // The device pixels the passes cleared and redrew, overlaps counted
  // again (the frame's cost), returned.
  let drawn = 0;
  for (let p = 0; p < passes; p++) {
    if (at + 5 > limit) bad('a pass past the end', at);
    const [x0, y0, x1, y1] = [u[at] | 0, u[at + 1] | 0, u[at + 2] | 0, u[at + 3] | 0];
    const words = u[at + 4];
    const start = at + 5;
    at = start + words;
    if (at > limit) bad('a pass past the end', start);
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
  if (at !== limit) bad('words after the last pass', at);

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
    const base = () => { if (layerAlpha !== 0) put(dpr, 0, 0, dpr, 0, 0); };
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
          if (layerAlpha === 0) { i += 6 * shadowCount; break; }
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
          const color = u[i++];
          const skew = f[i++];
          const alpha = f[i++];
          const n = u[i++];
          if (i + 3 * n > end) bad('glyphs past the pass', i);
          if (layerAlpha === 0) { i += 3 * n; break; }
          c.fillStyle = rgba(color);
          c.globalAlpha = own(alpha);
          const s = size * dpr, slant = skew * s;
          const plain = identity();
          // Planes: ids, then baseline x, then baseline y.
          for (let g = 0; g < n; g++) {
            const path = glyphPath(font, u[i + g]);
            if (path === EMPTY_GLYPH) continue;
            // Ems with y up to device pixels with y down.
            const x = f[i + n + g] * dpr, y = f[i + 2 * n + g] * dpr;
            if (plain) c.setTransform(s, 0, slant, -s, x + sx - ox, y + sy - oy);
            else put(s, 0, slant, -s, x, y);
            c.fill(path);
          }
          i += 3 * n;
          base();
          break;
        }
        case PATH: {
          const x = f[i++], y = f[i++], sx = f[i++], sy = f[i++];
          const alpha = f[i++];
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
          if (layerAlpha === 0) break;
          c.globalAlpha = own(alpha);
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
          const alpha = f[i++], id = u[i++];
          if (layerAlpha === 0) break;
          c.globalAlpha = own(alpha);
          const path = iconPath(id);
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
          const alpha = f[i++], id = u[i++];
          if (layerAlpha === 0) break;
          c.globalAlpha = own(alpha);
          const source = imageSource(id);
          base();
          if (source) c.drawImage(source, x, y, w, h);
          break;
        }
        case PUSH_CLIP: {
          const [x, y, w, h] = box();
          const r = radii();
          const n = f[i++];
          if (layerAlpha !== 0) {
            c.save();
            c.beginPath();
            roundedRect(c, x, y, w, h, r, n);
            c.clip();
          }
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
          // Invisible groups still consume and validate their commands.
          // SHIFT outlives a group, so the decoder must keep walking.
          if (alpha === 0 || layerAlpha === 0) {
            groups.push({ hidden: true, outer: layerAlpha });
            layerAlpha = 0;
            depth += 1;
            break;
          }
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
          } else if (group && group.hidden) {
            layerAlpha = group.outer;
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
          } else if (layerAlpha !== 0) {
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
// A canvas used as a drawImage source can require a snapshot of its
// entire backing store, even for a tiny source rectangle. Keep a small
// bounded set of sizes. Never grow a label repaint to viewport size.
const smallScratch = new Map();
let largeScratch;
function scratchContext(w, h) {
  const bucket = n => n <= TILE ? 2 ** Math.ceil(Math.log2(n)) : Math.ceil(n / 64) * 64;
  const width = bucket(w), height = bucket(h);
  // One large pass plus up to four small buffers (at most 4 MiB total
  // for the small RGBA surfaces). Discard the least recently used size.
  if (width * height > 4 * TILE * TILE) {
    if (largeScratch?.canvas.width !== width || largeScratch.canvas.height !== height) {
      largeScratch = surface(width, height);
    }
    return largeScratch;
  }
  const key = width + ',' + height;
  let ctx = smallScratch.get(key);
  if (ctx) smallScratch.delete(key);
  else ctx = surface(width, height);
  if (smallScratch.size >= 4) smallScratch.delete(smallScratch.keys().next().value);
  smallScratch.set(key, ctx);
  return ctx;
}

// A compact, contiguous layer can share one backing store. Keep sparse
// layers tiled for holes, transformed ones for identical edge filtering,
// and cap new surfaces at 4096 per side and 32 MiB of RGBA pixels.
function layerGrid(layer) {
  if (layer.kind !== 0 || layer.m || !layer.tiles.length || layer.tiles.length > 128) return null;
  let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity;
  for (const [x, y] of layer.tiles) {
    left = Math.min(left, x);
    top = Math.min(top, y);
    right = Math.max(right, x + 1);
    bottom = Math.max(bottom, y + 1);
  }
  const w = right - left, h = bottom - top;
  // Held coordinates are unique. A sparse grid must preserve its holes.
  if (w > 16 || h > 16 || w * h !== layer.tiles.length) return null;
  return { x: left * TILE, y: top * TILE, width: w * TILE, height: h * TILE };
}

// Changing the storage layout must retain every unchanged tile. The
// engine supplies fresh damage for newly acquired coordinates.
function prepareTiles(layer) {
  const held = layer.cache.tiles;
  const previous = layer.cache.grid;
  const grid = layerGrid(layer);
  if (grid) {
    if (previous && previous.x === grid.x && previous.y === grid.y &&
        previous.width === grid.width && previous.height === grid.height) {
      grid.ctx = previous.ctx;
    } else {
      grid.ctx = surface(grid.width, grid.height);
      if (previous) {
        grid.ctx.drawImage(previous.ctx.canvas, previous.x - grid.x, previous.y - grid.y);
      } else if (held.size) {
        for (const [tx, ty] of layer.tiles) {
          const tile = held.get(`${tx},${ty}`);
          if (tile) grid.ctx.drawImage(tile.canvas, tx * TILE - grid.x, ty * TILE - grid.y);
        }
        held.clear();
      }
    }
  } else {
    for (const [tx, ty] of layer.tiles) {
      const key = `${tx},${ty}`;
      if (!held.has(key)) {
        const tile = surface(TILE, TILE);
        if (previous) tile.drawImage(previous.ctx.canvas, previous.x - tx * TILE, previous.y - ty * TILE);
        held.set(key, tile);
      }
    }
  }
  layer.cache.grid = grid;
  return grid;
}

// A composited frame's layers (craft_ui's `web::encode_layers`): raster
// each layer's damage into its tiles (TILE device pixels per side, kept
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
    let cache = tiles.get(layer.id);
    if (!cache) {
      cache = { tiles: new Map(), grid: null };
      tiles.set(layer.id, cache);
    }
    for (let e = u[i++]; e > 0; e--) { cache.tiles.delete(`${int(i)},${int(i + 1)}`); i += 2; }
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
    layer.cache = cache;
    layers.push(layer);
  }
  for (let r = u[i++]; r > 0; r--) tiles.delete(u[i++]);
  const composite = [];
  for (let r = u[i++]; r > 0; r--) { composite.push(rect(i)); i += 4; }
  if (i !== u.length) bad('words after the composite', i);

  // Raster: each tile follows Rust's lifetime and prefetch decisions.
  // Paint contiguous grids in place. Otherwise draw each pass once
  // before dividing it among the tiles. Clipping the operations at
  // tile boundaries would change how Chromium antialiases their edges.
  for (const layer of layers) {
    const grid = prepareTiles(layer);
    const r = layer.raster;
    if (r.length === 0) continue;
    if (r.length < 4 || r[0] !== DAMAGE || r[2] !== 0) bad('a layer raster is not an incremental frame', 0);
    if (grid) {
      drawFrame(r, grid.ctx, { ...env, width: grid.width, height: grid.height, origin: [grid.x, grid.y] });
      continue;
    }
    let at = 4;
    for (let p = 0; p < r[3]; p++) {
      if (at + 5 > r.length) bad('a raster pass header past the end', at);
      const start = at;
      const x0 = r[at] | 0, y0 = r[at + 1] | 0, x1 = r[at + 2] | 0, y1 = r[at + 3] | 0;
      at += 5 + r[at + 4];
      if (at > r.length) bad('a raster pass past the end', start);
      const w = x1 - x0, h = y1 - y0;
      if (w <= 0 || h <= 0) continue;
      const target = scratchContext(w, h);
      drawPasses(r, target, { ...env, width: target.canvas.width, height: target.canvas.height, origin: [x0, y0] }, start, 1, at);

      // A cropped 1:1 blit overwrites opaque pixels. For translucent
      // backgrounds, erase exactly the destination first so old pixels
      // cannot bleed through. These private contexts stay at identity.
      const transparent = (r[1] & 255) !== 255;
      for (const [tx, ty] of layer.tiles) {
        const ax = Math.max(x0, tx * TILE), ay = Math.max(y0, ty * TILE);
        const bx = Math.min(x1, (tx + 1) * TILE), by = Math.min(y1, (ty + 1) * TILE);
        if (bx <= ax || by <= ay) continue;
        const tile = layer.cache.tiles.get(`${tx},${ty}`);
        const dx = ax - tx * TILE, dy = ay - ty * TILE, dw = bx - ax, dh = by - ay;
        if (transparent) tile.clearRect(dx, dy, dw, dh);
        tile.drawImage(target.canvas, ax - x0, ay - y0, dw, dh, dx, dy, dw, dh);
      }
    }
    if (at !== r.length) bad('words after the last raster pass', at);
  }

  // Composite in paint order.
  const [vw, vh] = [view.canvas.width, view.canvas.height];
  const rects = composite.map(([x0, y0, x1, y1]) => [Math.max(0, x0), Math.max(0, y0), Math.min(vw, x1), Math.min(vh, y1)]).filter(([x0, y0, x1, y1]) => x1 > x0 && y1 > y0);
  // Composite rectangles are disjoint device pixels. Use their union
  // once per layer. The individual raster clips above must stay separate
  // to preserve the antialiasing of the operations inside each pass.
  const within = (visible, paint) => {
    if (!visible.length) return;
    view.save();
    view.setTransform(1, 0, 0, 1, 0, 0);
    view.beginPath();
    for (const [x0, y0, x1, y1] of visible) view.rect(x0, y0, x1 - x0, y1 - y0);
    view.clip();
    paint();
    view.restore();
  };
  within(rects, () => {
    view.globalAlpha = 1;
    view.globalCompositeOperation = 'copy';
    view.drawImage(root, 0, 0);
  });
  for (const layer of layers) {
    if (layer.alpha > 0 && (layer.kind !== 2 || layer.interior.length)) {
      const visible = [];
      for (const r of rects) {
        const x0 = Math.max(r[0], layer.clip[0]), y0 = Math.max(r[1], layer.clip[1]);
        const x1 = Math.min(r[2], layer.clip[2]), y1 = Math.min(r[3], layer.clip[3]);
        if (x1 > x0 && y1 > y0) visible.push([x0, y0, x1, y1]);
      }
      within(visible, () => {
        view.globalAlpha = Math.min(1, layer.alpha);
        if (layer.kind === 1) {
          view.fillStyle = layer.color;
          view.fillRect(layer.rect[0], layer.rect[1], layer.rect[2] - layer.rect[0], layer.rect[3] - layer.rect[1]);
          return;
        }
        if (layer.kind === 2) {
          // Settled: its tiles only where its root paints opaquely, where
          // a texel is the final color whatever lies below.
          view.beginPath();
          for (const [x0, y0, x1, y1] of layer.interior) view.rect(x0, y0, x1 - x0, y1 - y0);
          view.clip();
        }
        const grid = layer.cache.grid;
        if (grid) {
          view.drawImage(grid.ctx.canvas, grid.x + layer.ox, grid.y + layer.oy);
        } else if (layer.m) {
          // Through its transform about its origin: filtered, as a
          // moving layer is composited.
          const [a, b, c, d] = layer.m;
          const [px, py] = layer.o;
          view.setTransform(a, b, c, d, px + layer.ox - (a * px + c * py), py + layer.oy - (b * px + d * py));
          view.imageSmoothingEnabled = true;
          for (const [tx, ty] of layer.tiles) {
            const tile = layer.cache.tiles.get(`${tx},${ty}`);
            if (tile) view.drawImage(tile.canvas, tx * TILE, ty * TILE);
          }
        } else {
          for (const [tx, ty] of layer.tiles) {
            const x = tx * TILE + layer.ox, y = ty * TILE + layer.oy;
            if (!visible.some(([x0, y0, x1, y1]) => x < x1 && y < y1 && x + TILE > x0 && y + TILE > y0)) continue;
            const tile = layer.cache.tiles.get(`${tx},${ty}`);
            if (tile) view.drawImage(tile.canvas, x, y);
          }
        }
      });
    }
    // A settled layer's rim: its operations over the canvas, as they paint
    // flat, before the layers above it.
    if (layer.kind === 2 && layer.rim.length > 0) drawFrame(layer.rim, view, { ...env, width: vw, height: vh, keep: true });
  }
}
