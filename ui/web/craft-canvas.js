// craft-canvas: runs a craft_ui wasm module and draws its frames into one
// <canvas>. The page has no other UI elements: layout, text and widgets all
// render here, from the command buffer craft_ui::web::encode writes.
//
// The module exports (see wasm-demo/src/lib.rs):
//   memory
//   craft_start(width, height)            craft_resize(width, height)
//   craft_pixel_scale(devicePixelRatio)   (optional: snap edges to device pixels)
//   craft_pointer(kind, x, y, button, modifiers)   kind 0 move, 1 down, 2 up
//   craft_wheel(x, y, dx, dy, modifiers)  craft_key(code, modifiers)
//   craft_frame(now) -> words (0 when nothing changed), craft_frame_ptr()
//   craft_glyph(font, glyph) -> floats, craft_glyph_ptr()
//   craft_icon(id) -> bytes, craft_icon_ptr(id)
//   craft_cursor() -> 1 over something clickable
//   craft_open_url() -> bytes            (optional: URLs the app asked to
//                                         open, one per line, in the text
//                                         buffer; read after each input)
//   craft_set_reduced_motion(on)          (optional: the user's reduced-motion
//                                          setting, from matchMedia)
//   craft_repaint_all()                   (optional: repaint everything next
//                                         frame, for comparing with frames
//                                         that repaint only what changed)
//   craft_a11y() -> bytes, craft_a11y_ptr()  (optional: the accessibility
//                                         tree as JSON, see craft_ui::a11y)
//   craft_a11y_action(id, action)         0 activate, 1 focus
//   craft_text_buffer(len) -> ptr, craft_text_ptr()   (optional: text editing)
//   craft_copy() / craft_cut() -> bytes   craft_paste() craft_compose() craft_commit()
//   craft_ime() -> 1 when a field has focus, craft_ime_ptr() -> [x, y, w, h]
//   craft_script() -> bytes (the line in craft_text_buffer), craft_locale(code)
//                                         the page gets window.craftScript)
//   craft_pref(code, on)                  (optional: platform preferences)
//   craft_inspect(x, y) -> bytes          (optional: devtools; the page gets
//                                         `craftInspect(x, y)`, and Alt+Shift
//                                         click logs the element under it)
//
// Text editing: Ctrl/Cmd shortcuts reach the app as keys; the page's copy,
// cut and paste events go through the app's selection; an input method
// composes through EditContext where the browser has it (else a hidden
// textarea at the caret), with the candidate window placed at the caret.
//
// Screen readers cannot read a canvas, so `run` mirrors the accessibility
// tree into an invisible DOM over it (`syncAccessibility`): real buttons,
// links, headings and text at the elements' places, whose focus and
// activation go back to the app. Keyboard focus follows the app's.
//
// Each frame repaints device-pixel rectangles, each with the operations
// meeting it; pixels outside them keep the previous frame (see `draw`).

const DAMAGE = 1, QUAD = 2, GLYPHS = 4, PATH = 5, ICON = 6, PUSH_CLIP = 7, POP_CLIP = 8, PUSH_LAYER = 9, PUSH_TRANSFORM = 10;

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
function roundedRect(ctx, x, y, w, h, r) {
  const max = Math.max(0, Math.min(w, h) / 2);
  ctx.roundRect(x, y, Math.max(0, w), Math.max(0, h), r.map((v) => Math.min(max, Math.max(0, v))));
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
  function draw(ptr, len) {
    const u = new Uint32Array(k.memory.buffer, ptr, len).slice();
    drawFrame(u, ctx, { width: canvas.width, height: canvas.height, dpr, glyphPath, iconPath });
  }

  // Input.
  const point = (e) => {
    const rect = canvas.getBoundingClientRect();
    return [e.clientX - rect.left, e.clientY - rect.top];
  };
  const button = (e) => (e.button === 2 ? 1 : e.button === 1 ? 2 : 0);
  canvas.addEventListener('pointermove', (e) => k.craft_pointer(0, ...point(e), button(e), modifiers(e)));
  canvas.addEventListener('pointerdown', (e) => {
    try { canvas.setPointerCapture(e.pointerId); } catch { /* a synthetic pointer */ }
    canvas.focus();
    k.craft_pointer(1, ...point(e), button(e), modifiers(e));
  });
  canvas.addEventListener('pointerup', (e) => {
    k.craft_pointer(2, ...point(e), button(e), modifiers(e));
    openRequested();
    syncEditing();
  });
  canvas.addEventListener('contextmenu', (e) => e.preventDefault());
  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    const scale = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? canvas.clientHeight : 1;
    k.craft_wheel(...point(e), e.deltaX * scale, e.deltaY * scale, modifiers(e));
  }, { passive: false });
  canvas.addEventListener('keydown', (e) => {
    const named = NAMED_KEYS[e.key];
    if (named) {
      k.craft_key(named, modifiers(e));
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
  let a11yJson = '';
  if (k.craft_a11y) {
    a11y = document.createElement('div');
    a11y.setAttribute('aria-label', options.label || 'Application');
    a11y.setAttribute('role', 'application');
    Object.assign(a11y.style, { position: 'absolute', left: '0', top: '0', width: '0', height: '0', overflow: 'visible' });
    const host = canvas.parentElement || document.body;
    if (getComputedStyle(host).position === 'static') host.style.position = 'relative';
    host.appendChild(a11y);
    // Keys pressed while a mirror element has DOM focus go to the app. When
    // the app takes one (Tab moving its focus), the browser must not act on
    // it too, or the two would move focus to different places.
    a11y.addEventListener('keydown', (e) => {
      const forwarded = new KeyboardEvent('keydown', { key: e.key, code: e.code, shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, altKey: e.altKey, metaKey: e.metaKey, repeat: e.repeat, cancelable: true });
      canvas.dispatchEvent(forwarded);
      if (forwarded.defaultPrevented) e.preventDefault();
    });
  }
  // The mirror follows the app at most every A11Y_INTERVAL ms while frames
  // keep coming (an animation moves bounds every frame, and serializing and
  // rewriting the whole mirror each frame costs more than drawing on a
  // phone), and once more when they stop.
  const A11Y_INTERVAL = 200;
  let a11yAt = -Infinity;
  let a11yLater = 0;
  const syncA11y = (now = performance.now()) => {
    if (!a11y) return;
    if (now - a11yAt < A11Y_INTERVAL) {
      if (!a11yLater) a11yLater = setTimeout(() => { a11yLater = 0; syncA11y(); }, A11Y_INTERVAL);
      return;
    }
    a11yAt = now;
    const len = k.craft_a11y();
    const json = new TextDecoder().decode(new Uint8Array(k.memory.buffer, k.craft_a11y_ptr(), len));
    if (json === a11yJson) return;
    a11yJson = json;
    const r = canvas.getBoundingClientRect();
    const host = a11y.parentElement.getBoundingClientRect();
    a11y.style.left = `${r.left - host.left}px`;
    a11y.style.top = `${r.top - host.top}px`;
    syncAccessibility(a11y, JSON.parse(json), (id, action) => { k.craft_a11y_action(id, action); openRequested(); }, canvas);
  };

  // Links: the app asks the platform to open URLs; the page opens them
  // here, inside the input event, where browsers allow new windows.
  function openRequested() {
    if (!k.craft_open_url || !k.craft_text_ptr) return;
    const len = k.craft_open_url();
    if (len === 0) return;
    const urls = new TextDecoder().decode(new Uint8Array(k.memory.buffer, k.craft_text_ptr(), len));
    for (const url of urls.split('\n')) window.open(url, '_blank', 'noopener');
  }

  // Text editing: clipboard and input methods.
  let composing = false;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  const sendText = (text, call) => {
    if (!k.craft_text_buffer) return;
    const bytes = encoder.encode(text);
    new Uint8Array(k.memory.buffer, k.craft_text_buffer(bytes.length), bytes.length).set(bytes);
    call();
  };
  const readText = (len) => decoder.decode(new Uint8Array(k.memory.buffer, k.craft_text_ptr(), len));
  const ours = () => document.activeElement === canvas || (a11y && a11y.contains(document.activeElement)) || (ime && document.activeElement === ime.el);
  if (k.craft_copy) {
    document.addEventListener('copy', (e) => {
      if (!ours()) return;
      const len = k.craft_copy();
      if (len > 0) { e.clipboardData.setData('text/plain', readText(len)); e.preventDefault(); }
    });
    document.addEventListener('cut', (e) => {
      if (!ours()) return;
      const len = k.craft_cut();
      if (len > 0) { e.clipboardData.setData('text/plain', readText(len)); e.preventDefault(); }
    });
    document.addEventListener('paste', (e) => {
      if (!ours()) return;
      sendText(e.clipboardData.getData('text/plain'), k.craft_paste);
      e.preventDefault();
    });
  }
  // Scripts (craft_ui_script over CDP): one protocol line in, one out.
  if (k.craft_script) {
    window.craftScript = (line) => {
      let len = 0;
      sendText(line, () => { len = k.craft_script(); });
      return readText(len);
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
  let editing = false;
  // Follow whether the app edits text now. Called inside input events too,
  // so a tap that puts the caret in a field opens the keyboard within the
  // user's gesture, as browsers require.
  const syncEditing = () => {
    const now = !!(k.craft_ime && k.craft_ime());
    if (now === editing) return;
    editing = now;
    if (!editContext) return;
    canvas.editContext = now ? editContext : null;
    if (now) {
      canvas.blur();
      canvas.focus({ preventScroll: true });
    }
  };
  if (k.craft_compose && 'EditContext' in window) {
    const context = new EditContext();
    // Attached only while the app has a caret (`syncEditing`): an element
    // with an edit context is editable, and on a phone focusing it opens the
    // virtual keyboard, which every tap on a button would do.
    editContext = context;
    context.addEventListener('textupdate', (e) => {
      const text = context.text.slice(0, e.selectionEnd);
      composing = true;
      sendText(text, k.craft_compose);
    });
    context.addEventListener('compositionend', () => {
      composing = false;
      sendText(context.text, k.craft_commit);
      context.updateText(0, context.text.length, '');
    });
    context.addEventListener('textformatupdate', () => {});
    context.addEventListener('characterboundsupdate', () => {
      const rect = caretRect();
      if (rect) context.updateCharacterBounds(context.text.length, [rect]);
    });
    ime = { place() { const rect = caretRect(); if (rect) { context.updateControlBounds(rect); context.updateSelectionBounds(rect); } } };
  } else if (k.craft_compose) {
    // A hidden textarea at the caret takes the input method's composition.
    const area = document.createElement('textarea');
    Object.assign(area.style, { position: 'fixed', opacity: '0', width: '1px', height: '1em', padding: '0', border: '0', resize: 'none', pointerEvents: 'none' });
    area.setAttribute('aria-hidden', 'true');
    document.body.appendChild(area);
    area.addEventListener('compositionstart', () => { composing = true; });
    area.addEventListener('compositionupdate', (e) => sendText(e.data || '', k.craft_compose));
    area.addEventListener('compositionend', (e) => { composing = false; sendText(e.data || '', k.craft_commit); area.value = ''; canvas.focus(); });
    area.addEventListener('keydown', (e) => { if (!composing) canvas.dispatchEvent(new KeyboardEvent('keydown', e)); });
    ime = {
      place() {
        const rect = caretRect();
        if (!rect) return;
        area.style.left = `${rect.left}px`;
        area.style.top = `${rect.top}px`;
        if (document.activeElement === canvas) area.focus({ preventScroll: true });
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
  }
  // A tool locale for scripts and layout checks: `?locale=identity|pseudo`.
  const locale = { identity: 1, pseudo: 2 }[new URLSearchParams(location.search).get('locale')];
  if (locale && k.craft_locale) k.craft_locale(locale);
  k.craft_start(width, height);
  snap();
  // The user's reduced-motion setting, now and when it changes.
  if (k.craft_set_reduced_motion && typeof matchMedia === 'function') {
    const query = matchMedia('(prefers-reduced-motion: reduce)');
    k.craft_set_reduced_motion(query.matches);
    query.addEventListener?.('change', (e) => k.craft_set_reduced_motion(e.matches));
  }

  // Draw the frame for `now` if anything changed, or a whole one with
  // `force`. Returns whether a frame was drawn.
  let frames = 0;
  const render = (now, force) => {
    let drew;
    if (gpu) {
      drew = gpu.frame(now, canvas.width, canvas.height, dpr, force);
    } else {
      if (force) k.craft_repaint_all();
      const len = k.craft_frame(now);
      if (len > 0) draw(k.craft_frame_ptr(), len);
      drew = len > 0;
    }
    if (drew) frames += 1;
    canvas.style.cursor = k.craft_cursor() ? 'pointer' : 'default';
    if (drew) {
      syncEditing();
      syncA11y(now);
      if (ime) ime.place();
    }
    return drew;
  };
  // Pixel capture, for checking the renderers against each other: the next
  // frame redraws everything and reads the canvas in the same callback,
  // after the GPU frame is submitted and before it is presented (a WebGPU
  // canvas's texture is readable until then; a screenshot of the page or a
  // later `drawImage` sees a blank one). Resolves to a PNG data URL.
  const captures = [];
  const capture = () => new Promise((resolve) => captures.push(resolve));
  const tick = (now) => {
    if (captures.length) {
      render(now, true);
      const url = canvas.toDataURL('image/png');
      captures.splice(0).forEach((resolve) => resolve(url));
      return 1;
    }
    return render(now, false) ? 1 : 0;
  };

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
  return { exports: k, frames: () => frames, tick, capture, renderer: gpu ? 'webgpu' : '2d' };
}

const A11Y_TAGS = { button: 'button', link: 'a', heading: 'h', text: 'span', textbox: 'input', checkbox: 'input' };

// Mirror `nodes` (craft_ui::a11y's JSON) into `layer`: one invisible DOM
// element per node, at its bounds, keyed by id so focus survives updates.
// Focus and activation of a mirror element call `act(id, 0 | 1)`; the
// app's focused node takes DOM focus, so screen readers announce it.
export function syncAccessibility(layer, nodes, act, canvas = null) {
  // DOM focus is the app's to move when it is on the app (the canvas or
  // the mirror) or nowhere in particular, never when the page has it.
  const active = document.activeElement;
  const appHasFocus = !active || active === document.body || active === canvas || layer.contains(active);
  const byId = layer._craft || (layer._craft = new Map());
  const seen = new Set();
  for (const node of nodes) {
    seen.add(node.id);
    let tag = A11Y_TAGS[node.role] || 'div';
    if (tag === 'h') tag = `h${Math.min(Math.max(node.level || 2, 1), 6)}`;
    let el = byId.get(node.id);
    if (!el || el.tagName.toLowerCase() !== tag) {
      if (el) el.remove();
      el = document.createElement(tag);
      el.addEventListener('click', (e) => { e.preventDefault(); act(node.id, 0); });
      el.addEventListener('focus', () => { if (!el._craftFocusing) act(node.id, 1); });
      byId.set(node.id, el);
    }
    if (tag === 'div' || tag === 'span') el.setAttribute('role', node.role === 'text' ? 'text' : node.role);
    if (tag === 'input') el.type = node.role === 'checkbox' ? 'checkbox' : 'text';
    if (node.checked !== undefined) el.setAttribute('aria-checked', String(node.checked));
    if (node.selected !== undefined) el.setAttribute('aria-selected', String(node.selected));
    if (node.expanded !== undefined) el.setAttribute('aria-expanded', String(node.expanded));
    if (node.disabled) el.setAttribute('aria-disabled', 'true'); else el.removeAttribute('aria-disabled');
    if (node.valueText !== undefined) el.setAttribute('aria-valuetext', node.valueText); else el.removeAttribute('aria-valuetext');
    if (node.value) ['aria-valuenow', 'aria-valuemin', 'aria-valuemax'].forEach((name, i) => el.setAttribute(name, String(node.value[i])));
    else ['aria-valuenow', 'aria-valuemin', 'aria-valuemax'].forEach((name) => el.removeAttribute(name));
    if (tag === 'a' && node.href) el.href = node.href;
    if (node.role === 'text' || tag.startsWith('h') || tag === 'a' || tag === 'button') el.textContent = node.name;
    else if (node.name) el.setAttribute('aria-label', node.name);
    if (node.description) el.setAttribute('aria-description', node.description);
    // A roving tab stop (`skipTab`) is focusable but out of the Tab order.
    el.tabIndex = node.focusable && !node.skipTab ? 0 : -1;
    if (!el._craftStyled) {
      el._craftStyled = true;
      Object.assign(el.style, { position: 'absolute', opacity: '0', margin: '0', padding: '0', border: '0', overflow: 'hidden', pointerEvents: 'none', fontSize: '1px' });
    }
    // Only a box that moved is written: an animation moves a few.
    const box = `${node.x},${node.y},${node.w},${node.h}`;
    if (el._craftBox !== box) {
      el._craftBox = box;
      Object.assign(el.style, { left: `${node.x}px`, top: `${node.y}px`, width: `${node.w}px`, height: `${node.h}px` });
    }
    const parent = node.parent != null && byId.get(node.parent) && !['button', 'a', 'span', 'input'].includes(byId.get(node.parent).tagName.toLowerCase())
      ? byId.get(node.parent) : layer;
    if (el.parentElement !== parent) parent.appendChild(el);
    else parent.appendChild(el); // keep tree order
    // A focused text box keeps DOM focus on the canvas, where typing and
    // input methods arrive (a hidden <input> would take the phone's
    // keyboard and lose the text); the canvas points screen readers at it.
    if (node.focused && node.role === 'textbox' && canvas) {
      if (!el.id) el.id = `craft-a11y-${node.id}`;
      canvas.setAttribute('aria-activedescendant', el.id);
      if (appHasFocus && document.activeElement !== canvas) canvas.focus({ preventScroll: true });
    } else if (node.focused && canvas) {
      canvas.removeAttribute('aria-activedescendant');
    }
    if (node.focused && node.role !== 'textbox' && appHasFocus && document.activeElement !== el) {
      el._craftFocusing = true;
      el.focus({ preventScroll: true });
      el._craftFocusing = false;
    }
  }
  for (const [id, el] of byId) {
    if (!seen.has(id)) { el.remove(); byId.delete(id); }
  }
}

// Every command sets all the canvas state it draws with, so an operation
// paints the same pixels whatever was drawn before it in the frame: the
// premise that lets an incremental frame replay only part of the scene.
//
// `env` supplies `width` and `height` (the canvas, in device pixels),
// `dpr`, `glyphPath(font, id)` and `iconPath(id)`, and optionally
// `path2d(d)` (a Path2D of SVG path data) and `trace(code, operand)`,
// called for each command with the word of its first operand.
//
// The frame must follow the grammar of craft_ui's `wire` module (verified
// with Verus): anything else throws, rather than drawing something the
// frame never said. In particular each pass's commands end exactly at its
// word count and close every clip they open, so one pass's canvas state
// never leaks into the next.
export function drawFrame(u, c, env) {
  const { width, height, dpr, glyphPath, iconPath } = env;
  const path2d = env.path2d ?? ((d) => new Path2D(d));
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
  for (let p = 0; p < passes; p++) {
    if (at + 5 > u.length) bad('a pass past the end', at);
    const [x0, y0, x1, y1] = [u[at] | 0, u[at + 1] | 0, u[at + 2] | 0, u[at + 3] | 0];
    const words = u[at + 4];
    const start = at + 5;
    at = start + words;
    if (at > u.length) bad('a pass past the end', start);
    const [x, y] = full ? [0, 0] : [Math.max(0, x0), Math.max(0, y0)];
    // A pass off the canvas still replays (nothing shows), so every frame
    // is checked whole.
    const w = Math.max(0, full ? width : Math.min(width, x1) - x);
    const h = Math.max(0, full ? height : Math.min(height, y1) - y);
    c.save();
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.globalAlpha = 1;
    if (!full) {
      c.beginPath();
      c.rect(x, y, w, h);
      c.clip();
    }
    if (w > 0 && h > 0) {
      c.clearRect(x, y, w, h);
      c.fillStyle = background;
      c.fillRect(x, y, w, h);
    }
    replay(start, at);
    c.restore();
  }
  if (at !== u.length) bad('words after the last pass', at);

  // Replay the operations in words `i` to `end`.
  function replay(i, end) {
    // The open transforms (PUSH_TRANSFORM), composed, in logical pixels:
    // every transform the replay sets goes through it (`put`).
    let m = [1, 0, 0, 1, 0, 0];
    const compose = (p, q) => [p[0] * q[0] + p[2] * q[1], p[1] * q[0] + p[3] * q[1], p[0] * q[2] + p[2] * q[3], p[1] * q[2] + p[3] * q[3], p[0] * q[4] + p[2] * q[5] + p[4], p[1] * q[4] + p[3] * q[5] + p[5]];
    // A device-pixel transform `t`, under the open transforms.
    const put = (...t) => c.setTransform(...compose([m[0], m[1], m[2], m[3], m[4] * dpr, m[5] * dpr], t));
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
              roundedRect(c, x - away - shadow.spread, y - shadow.spread, w + 2 * shadow.spread, h + 2 * shadow.spread, r.map((v) => (v > 0 ? Math.max(0, v + shadow.spread) : 0)));
              c.fill();
              c.restore();
            }
          }
          if (fill) {
            c.fillStyle = fill;
            c.beginPath();
            roundedRect(c, x, y, w, h, r);
            c.fill();
          }
          if (w > 0 && h > 0) {
            for (const shadow of shadows.slice().reverse().filter((s) => s.inset)) {
              // Inside the shape: a frame around it, far off, whose shadow
              // falls inward through the hole.
              c.save();
              c.beginPath();
              roundedRect(c, x, y, w, h, r);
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
              roundedRect(c, x - away + s, y + s, Math.max(0, w - 2 * s), Math.max(0, h - 2 * s), r.map((v) => Math.max(0, v - s)));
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
              roundedRect(c, x + half, y + half, w - border[0], h - border[0], r.map((v) => v - half));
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
        case PUSH_CLIP: {
          const [x, y, w, h] = box();
          const r = radii();
          c.save();
          c.beginPath();
          roundedRect(c, x, y, w, h, r);
          c.clip();
          groups.push(null);
          depth += 1;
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
}
