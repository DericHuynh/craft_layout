// craft-canvas: runs a craft_ui wasm module and draws its frames into one
// <canvas> through WebGPU. Only the headless test harness supplies a
// separate renderer. No browser capability check enables that renderer.
//
// The module exports (see wasm-demo/src/lib.rs):
//   memory
//   craft_start(width, height)            craft_resize(width, height)
//   craft_pixel_scale(devicePixelRatio)   (optional: snap edges to device pixels)
//   craft_pointer(kind, x, y, button, modifiers)   kind 0 move, 1 down, 2 up, 3 leave, 4 move with no button, 5 cancel, 6 contact area (x wide, y high)
//   craft_wheel(x, y, dx, dy, modifiers)  craft_key(code, modifiers)
//   craft_touch(kind, x, y, time_ms)      kind 0 move, 1 down, 2 up, 3 cancel
//   craft_assistive_touch(kind, x, y, time_ms) kind 0 tentative down, 1 native dragstart
//   craft_gpu_attach(canvas)             (async wasm-bindgen wrapper)
//   craft_gpu_frame(now, width, height, dpr, force) -> drew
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
//   craft_a11y_patch(reset) -> bytes      (optional: same protocol with a
//                                         compact geometry array for nodes
//                                         whose only change is their box)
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
// The GPU retains the frame texture between updates.

const NAMED_KEYS = {
  Enter: 1, Escape: 2, Tab: 3, Backspace: 4, Delete: 5, ' ': 6, ArrowLeft: 7, ArrowRight: 8,
  ArrowUp: 9, ArrowDown: 10, Home: 11, End: 12, PageUp: 13, PageDown: 14, ContextMenu: 15,
};
// F1 to F24.
for (let n = 1; n <= 24; n++) NAMED_KEYS[`F${n}`] = 100 + n;
const CHAR_KEY = 0x8000_0000;

function modifiers(e) {
  return (e.shiftKey ? 1 : 0) | (e.ctrlKey ? 2 : 0) | (e.altKey ? 4 : 0) | (e.metaKey ? 8 : 0);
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
// a fresh one each call for headless benchmarks. These builds need only
// the reference-table import. WebGPU builds use their generated JS glue.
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

function showRendererError(canvas, status, text) {
  const message = status ?? document.createElement('p');
  if (!status) canvas.after(message);
  message.setAttribute('role', 'alert');
  message.hidden = false;
  message.textContent = text;
  canvas.style.display = 'none';
}

// Start an interactive app with its wasm-bindgen module namespace. Keep
// errors visible even on a page whose only interactive element is the canvas.
export async function runWebGPU(canvas, bindings, options = {}) {
  const { status } = options;
  try {
    if (!navigator.gpu) {
      throw new Error(window.isSecureContext
        ? 'WebGPU is unavailable. Use a WebGPU-enabled browser with hardware acceleration.'
        : 'WebGPU requires a secure connection. Open this app over HTTPS or on localhost.');
    }
    const gpu = { attach: bindings.craft_gpu_attach, frame: bindings.craft_gpu_frame };
    return await run(canvas, await bindings.default(), { ...options, gpu });
  } catch (error) {
    const detail = error?.message || String(error);
    showRendererError(canvas, status, /^no WebGPU (adapter|device|surface)\b/i.test(detail)
      ? 'This browser could not start WebGPU. Check that hardware acceleration is enabled or try another WebGPU-capable browser.'
      : `Could not start the WebGPU app. ${detail}`);
    throw error;
  }
}

// Low-level host for initialized apps. Interactive callers provide the
// WebGPU bindings. Headless tools explicitly import their renderer factory
// from craft-headless.js and may also pass a no-std module URL. Manual
// mode controls scheduling only and never selects a renderer.
export async function run(canvas, source, options = {}) {
  const { gpu, headless } = options;
  if (headless != null && (gpu != null || typeof headless !== 'function')) {
    throw new TypeError('Headless tests require a renderer factory and no WebGPU bindings.');
  }
  if (headless == null && (typeof gpu?.attach !== 'function' || typeof gpu?.frame !== 'function')) {
    throw new TypeError('WebGPU bindings are missing. Build the app with the gpu feature.');
  }
  const k = typeof source === 'string' ? await instantiate(source) : source;
  // An attach failure is terminal. Keep the original canvas and propagate
  // the error before installing any input handlers or starting the app.
  if (gpu) await gpu.attach(canvas);
  const renderer = gpu ?? headless(canvas, k, { composite: options.composite === true });
  let dpr = window.devicePixelRatio || 1;
  // The app draws its own pressed states and selection: no browser tap
  // highlight over the whole canvas, no long-press selection or callout.
  canvas.style.webkitTapHighlightColor = 'transparent';
  canvas.style.userSelect = 'none';
  canvas.style.webkitUserSelect = 'none';
  canvas.style.webkitTouchCallout = 'none';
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
  const readA11y = k.craft_a11y_patch ?? k.craft_a11y_update;
  if (readA11y) {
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
  const a11yAction = (id, action) => {
    k.craft_a11y_action(id, action);
    a11yPending = true;
    openRequested();
  };
  const syncA11y = () => {
    if (!a11y) return;
    const t = performance.now();
    const len = readA11y.call(k, a11yReset);
    const app = performance.now() - t;
    if (len === 0) { work({ t, a11y: app, app, nodes: 0, geometry: 0 }); return; }
    const update = JSON.parse(decoder.decode(new Uint8Array(k.memory.buffer, k.craft_a11y_ptr(), len)));
    if (a11yReset) {
      a11yReset = 0;
      const r = canvas.getBoundingClientRect();
      const host = a11y.parentElement.getBoundingClientRect();
      a11y.style.left = `${r.left - host.left}px`;
      a11y.style.top = `${r.top - host.top}px`;
    }
    applyAccessibility(a11y, update, a11yAction, canvas, options.testIdAttribute ?? 'data-testid', editing && ime ? ime.el || canvas : null);
    const geometry = (update.geometry?.length ?? 0) / A11Y_BOX_WORDS;
    work({ t, a11y: performance.now() - t, app, nodes: update.nodes.length + geometry, geometry });
  };
  // What the host did besides drawing, for benchmarks: when, how long the
  // accessibility mirror took (`app` of it in the app's diff), and how many
  // nodes changed (including the geometry-only subset). The last
  // HOST_WORK records are kept.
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
      // A reused input may already hold its new, non-password value.
      if (passwordInput.type === 'password' && passwordInput.value) passwordInput.value = '';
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
      flashes.set(key, { x0, y0, x1, y1, kind, at: now, count, box: was?.box });
    }
  };
  // These independent DOM boxes preserve the GPU surface and never take input.
  const makeBox = (parent, css) => {
    const el = document.createElement('div');
    el.style.cssText = css;
    parent.appendChild(el);
    return el;
  };
  let legend;
  const drawFlashes = (now) => {
    if (!flashes.size) return;
    if (!overlay) {
      overlay = makeBox(document.body, 'position:fixed;contain:strict;pointer-events:none;z-index:2147483647');
      overlay.setAttribute('aria-hidden', 'true');
      legend = makeBox(overlay, 'position:absolute;bottom:8px;right:8px;z-index:3;background:#18181bd9;color:#f4f4f5;font:11px/16px system-ui,sans-serif;padding:5px 8px');
      for (const [name, color] of [['repaint', HEAT[0]], ['layout', LAYOUT], ['full repaint', FULL]]) {
        const row = makeBox(legend, 'display:flex;align-items:center;gap:8px');
        const style = color === LAYOUT ? 'dashed' : 'solid';
        makeBox(row, `box-sizing:border-box;width:16px;height:10px;border:2px ${style} ${color}`);
        row.append(name);
      }
    }
    const box = canvas.getBoundingClientRect();
    Object.assign(overlay.style, { left: `${box.left}px`, top: `${box.top}px`, width: `${box.width}px`, height: `${box.height}px` });
    const line = Math.max(1, Math.round(2 * dpr)) / dpr;
    let newest = 0;
    for (const [key, f] of flashes) {
      const alpha = 1 - (now - f.at) / FLASH_MS;
      if (alpha <= 0) {
        f.box?.remove();
        flashes.delete(key);
        continue;
      }
      newest = Math.max(newest, alpha);
      // Full frames underneath layout underneath repaints.
      if (!f.box) {
        f.box = makeBox(overlay, `position:absolute;box-sizing:border-box;z-index:${2 - f.kind}`);
        if (f.kind === 2) {
          makeBox(f.box, `width:max-content;padding:0 6px;background:${FULL};color:white;font:600 12px/18px system-ui,sans-serif`).textContent = 'full repaint';
        }
      }
      const width = (f.x1 - f.x0) / dpr, height = (f.y1 - f.y0) / dpr;
      const color = f.kind === 2 ? FULL : f.kind === 1 ? LAYOUT : HEAT[f.count - 1];
      Object.assign(f.box.style, {
        display: width <= 0 || height <= 0 ? 'none' : 'block',
        left: `${f.x0 / dpr}px`, top: `${f.y0 / dpr}px`, width: `${width}px`, height: `${height}px`,
        border: `${f.kind === 2 ? line * 4 : line}px ${f.kind === 1 ? 'dashed' : 'solid'} ${color}`,
        background: f.kind === 0 ? color + '2e' : 'transparent',
        opacity: alpha,
      });
    }
    legend.style.opacity = newest;
    if (!flashes.size) {
      overlay.remove();
      overlay = legend = null;
    }
  };
  const flashUpdates = (on) => { if (k.craft_flash_updates) k.craft_flash_updates(on); };

  // Draw the frame for `now` if anything changed, or a whole one with
  // `force`. Returns whether a frame was drawn.
  let frames = 0;
  const draw = (now, force) => {
    updateWallTime();
    const start = options.onFrame ? performance.now() : 0;
    const drew = renderer.frame(now, canvas.width, canvas.height, dpr, force);
    if (!gpu) stats.drawnArea += renderer.drawnArea;
    options.onFrame?.(performance.now() - start, drew);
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
  // Surface acquisition after attach can fail even after the app has
  // consumed its first damage. Keep the status visible and request a full
  // repaint on retry. Resize and RAF share this gate, then both call draw
  // directly for the rest of the app's lifetime.
  let render = draw;
  if (gpu || options.status) {
    const maxAttempts = 10;
    let misses = 0;
    let retryAt = 0;
    render = (now, force) => {
      if (gpu && (!canvas.width || !canvas.height || now < retryAt)) return false;
      const drew = draw(now, force || misses > 0);
      if (drew) {
        if (options.status) options.status.hidden = true;
        render = draw;
      } else if (gpu) {
        // Back off while the surface is unavailable. Use the existing
        // frame loop, with no timers to cancel on device loss.
        if (++misses >= maxAttempts) throw new Error('No frame could be presented. Reload the page to reconnect.');
        if (!options.manual) retryAt = now + Math.min(512, 16 * 2 ** (misses - 1));
      }
      return drew;
    };
  }

  // Pixel capture, for checking the renderers against each other: the next
  // frame redraws everything and reads the canvas in the same callback,
  // after the GPU frame is submitted and before it is presented (a WebGPU
  // canvas's texture is readable until then; a screenshot of the page or a
  // later `drawImage` sees a blank one). Resolves to a PNG data URL.
  let deviceError = null;
  const waitForFrame = queue => deviceError ? Promise.reject(deviceError)
    : new Promise((resolve, reject) => queue.push({ resolve, reject }));
  const captures = [];
  const capture = () => waitForFrame(captures);
  // Settling, for test tools (Playwright, craft_ui_script over CDP):
  // `settled()` resolves once SETTLE_FRAMES ticks in a row drew nothing.
  // The accessibility mirror is current after every frame, so a query made
  // then sees what the app shows.
  const SETTLE_FRAMES = 2;
  let idleTicks = 0;
  const settling = [];
  const settled = () => waitForFrame(settling);
  const tick = (now) => {
    if (deviceError) return 0;
    try {
      const capturing = captures.length > 0;
      const drew = render(now, capturing);
      if (capturing && drew) {
        const url = canvas.toDataURL('image/png');
        captures.splice(0).forEach(({ resolve }) => resolve(url));
      }
      idleTicks = drew ? 0 : idleTicks + 1;
      // Never settle an unpresented WebGPU surface.
      if (settling.length && idleTicks >= SETTLE_FRAMES && (!gpu || frames)) {
        // A change no frame showed (a label alone): sent now.
        syncA11y();
        settling.splice(0).forEach(({ resolve }) => resolve());
      }
      return drew ? 1 : 0;
    } catch (error) {
      frameFailed(error);
      return 0;
    }
  };
  window.craftSettled = settled;

  // A resize lays out and draws the new frame in the same task, before the
  // browser shows the resized canvas: it never shows one cleared or
  // stretched.
  const resize = new ResizeObserver(() => {
    if (deviceError) return;
    try {
      const [w, h] = fit();
      k.craft_resize(w, h);
      snap();
      if (render(performance.now(), true)) idleTicks = 0;
    } catch (error) {
      frameFailed(error);
    }
  });

  // Errors in RAF and resize callbacks arrive after runWebGPU resolves.
  // Use the same terminal path as a lost device. Preserve the first error.
  function stop(message) {
    if (deviceError) return;
    deviceError = new Error(message);
    resize.disconnect();
    overlay?.remove();
    a11y?.remove();
    ime?.el?.remove();
    fallbackPassword?.remove();
    for (const pending of [...captures.splice(0), ...settling.splice(0)]) pending.reject(deviceError);
    showRendererError(canvas, options.status, message);
  }
  function frameFailed(error) {
    if (!gpu) throw error;
    stop(`Could not render a WebGPU frame. ${error?.message || String(error)}`);
  }
  // Observe the configured device without acquiring another adapter.
  if (gpu) {
    const context = canvas.getContext('webgpu');
    context?.getConfiguration?.()?.device.lost.then(() => {
      stop('The WebGPU device was lost. Reload the page to reconnect.');
    });
  }
  resize.observe(canvas);
  // `manual`: the caller steps frames with `tick`, as tests do.
  if (!options.manual) {
    const loop = (now) => {
      if (deviceError) return;
      tick(now);
      requestAnimationFrame(loop);
    };
    requestAnimationFrame(loop);
  }
  // An external image's source, and a new frame of it (a video's
  // requestVideoFrameCallback): the elements showing it repaint.
  const setImageSource = (id, source) => { renderer.setImageSource?.(id, source); if (k.craft_image_changed) k.craft_image_changed(id); };
  const imageChanged = (id) => { if (k.craft_image_changed) k.craft_image_changed(id); };
  return { exports: k, frames: () => frames, tick, capture, settled, setImageSource, imageChanged, flashUpdates, flashStats, renderer: gpu ? 'webgpu' : '2d', hostWork: () => hostWork.splice(0) };
}

const A11Y_TAGS = { button: 'button', link: 'a', heading: 'h', text: 'span', textbox: 'input', searchbox: 'input', checkbox: 'input' };
const A11Y_BOX_WORDS = 5; // id, x, y, width, height
const KEYBOARD_ATTRS = ['inputmode', 'enterkeyhint', 'autocapitalize', 'autocorrect', 'spellcheck'];

// Apply `update` (craft_ui::a11y's TreeUpdate as JSON) to the mirror in
// `layer`: create or rewrite the nodes it carries, drop the ones it removes,
// and reorder children whose order changed. A node's box is relative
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
  const touched = [], reorder = [], moved = [];
  for (const node of update.nodes) {
    if (node.id === 0) { layer._craftKids = node.children; reorder.push(layer); continue; }
    const editableCombo = node.role === 'combobox' && node.autocomplete != null;
    const rowHref = node.role === 'row' ? node.href : undefined;
    let tag = editableCombo || node.editableText ? 'input' : node.href && !rowHref ? 'a' : A11Y_TAGS[node.role] || 'div';
    if (tag === 'h') tag = `h${Math.min(Math.max(node.level || 2, 1), 6)}`;
    let el = byId.get(node.id);
    if (!el || el.tagName.toLowerCase() !== tag) {
      // A new element for a node that was there: its parent puts it back.
      const previous = el;
      if (el) { el.remove(); const parent = byId.get(node.parent ?? 0); if (parent) reorder.push(parent); }
      el = document.createElement(tag);
      // An unchanged controller can still reference a replaced element.
      if (previous?.id) el.id = previous.id;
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
    if (tag === 'input') {
      attr(el, 'role', editableCombo ? 'combobox' : node.editableText ? node.role : undefined);
      const type = node.password ? 'password' : node.role === 'checkbox' ? 'checkbox' : node.role === 'searchbox' ? 'search' : 'text';
      if (el.type !== type) {
        // Clear the previous value before changing type. A checkbox can
        // otherwise copy a text input's value into its HTML attribute.
        if (el.type !== 'checkbox' && el.value) el.value = '';
        if (el.type === 'password') {
          for (const key of KEYBOARD_ATTRS) attr(el, key, undefined);
        }
        attr(el, 'value', undefined);
        el.type = type;
      }
      attr(el, 'autocomplete', node.password);
      const readOnly = !!node.password && !!node.readOnly;
      const disabled = !!node.password && !!node.disabled;
      if (el.readOnly !== readOnly) el.readOnly = readOnly;
      if (el.disabled !== disabled) el.disabled = disabled;
      if (type !== 'password' && type !== 'checkbox') {
        const value = editableCombo || node.editableText ? node.valueText || '' : '';
        if (el.value !== value) el.value = value;
      }
      // Reset native checkbox state when the same element changes roles.
      const checked = type === 'checkbox' && node.checked === true;
      const mixed = type === 'checkbox' && node.checked === 'mixed';
      if (el.checked !== checked) el.checked = checked;
      if (el.indeterminate !== mixed) el.indeterminate = mixed;
    }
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
    if (tag === 'div') attr(el, 'data-href', rowHref);
    if (tag === 'a') {
      if (!node.href) attr(el, 'href', undefined);
      else if (el.getAttribute('href') !== node.href) el.href = node.href;
      // An anchor without a target is no link to the browser: say it is one.
      attr(el, 'role', node.role === 'link' && node.href ? undefined : node.role);
    }
    const named = node.role === 'text' || tag.startsWith('h') || tag === 'a' || tag === 'button';
    const label = node.ownLabel ?? node.name;
    if (named && el._craftLabel !== label) {
      // Headings may contain nested elements before their own label.
      // Replacing textContent would detach them and the scroll wrapper.
      if (tag.startsWith('h') && el.lastChild) {
        if (el.lastChild.nodeType === Node.TEXT_NODE) el.lastChild.data = label;
        else el.append(label);
      } else el.textContent = label;
      el._craftLabel = label;
    }
    if (!named) attr(el, 'aria-label', label || undefined);
    attr(el, 'aria-description', node.describedBy == null ? node.description : undefined);
    const tabIndex = node.focusable && !node.skipTab ? 0 : -1;
    // A div's tabIndex property defaults to -1 even when it cannot take
    // programmatic focus. A landmark reached by a command needs the attribute.
    attr(el, 'tabindex', node.focusable || node.focused || ['A', 'BUTTON', 'INPUT'].includes(el.tagName) ? String(tabIndex) : undefined);
    el._craftEditsText = node.role === 'textbox' || node.role === 'searchbox' || editableCombo || node.editableText;
    bounds(el, node.x, node.y, node.w, node.h);
    const kids = el._craftKids, next = node.children || [];
    let arrangeKids = next.length !== 0 && (!kids || kids.length !== next.length || kids.some((id, i) => id !== next[i]));
    el._craftKids = next;
    // A scroll container's children go in a content element that moves
    // with its offset: a scroll is one write.
    const [sx, sy] = node.scroll || [0, 0];
    const scrolled = el._craftScroll && (el._craftScroll[0] !== sx || el._craftScroll[1] !== sy);
    const wrap = node.scroll && !el._craftContent && HOLDS(el);
    if (wrap) {
      const content = el._craftContent = document.createElement('div');
      attr(content, 'role', 'none');
      Object.assign(content.style, { position: 'absolute', left: '0', top: '0', width: '0', height: '0', overflow: 'visible' });
      el.insertBefore(content, el.firstChild);
      arrangeKids = true;
    } else if (!node.scroll && el._craftContent) {
      el._craftContent.remove();
      el._craftContent = null;
      arrangeKids = true;
    }
    if ((wrap || scrolled) && el._craftContent) {
      el._craftContent.style.transform = `translate(${-sx}px,${-sy}px)`;
    }
    el._craftScroll = node.scroll || [0, 0];
    if (arrangeKids || (scrolled && !HOLDS(el))) reorder.push(el);
    touched.push(el);
  }
  // Geometry-only updates have no attributes, labels, references or
  // child lists to reconcile.
  const geometry = update.geometry;
  if (geometry) {
    if (geometry.length % A11Y_BOX_WORDS) throw Error('craft-canvas: incomplete accessibility bounds');
    for (let i = 0; i < geometry.length; i += A11Y_BOX_WORDS) {
      const el = byId.get(geometry[i]);
      if (!el || el === layer) throw Error(`craft-canvas: unknown accessibility node ${geometry[i]}`);
      bounds(el, geometry[i + 1], geometry[i + 2], geometry[i + 3], geometry[i + 4]);
    }
  }
  // Children into their containers, in order: parents before children, as
  // the update lists them.
  for (const el of reorder) arrange(el);
  for (const el of moved) {
    // Descendants normally move with their parent. Only a flattened
    // branch (e.g. a button's children) shares the parent's container.
    if (el._craftKids.length && !HOLDS(el)) arrange(el);
  }
  for (const el of moved) place(el, el._craftAt);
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
      attr(canvas, 'aria-activedescendant', el.id);
      // Keep the live input method focused. A segmented editor may be
      // represented by a spin button, and the fallback uses a textarea.
      const target = layer._craftPassword || inputTarget || canvas;
      if (appHasFocus && document.activeElement !== target) target.focus({ preventScroll: true });
    } else if (el) {
      if (canvas) attr(canvas, 'aria-activedescendant', null);
      if (appHasFocus && document.activeElement !== el) {
        el._craftFocusing = true;
        el.focus({ preventScroll: true });
        el._craftFocusing = false;
      }
    }
  } else if (canvas) attr(canvas, 'aria-activedescendant', null);

  // Retain numeric bounds. The CSSOM normalizes fractional values and
  // transforms, so reading strings back can report false differences.
  function bounds(el, x, y, w, h) {
    const box = el._craftRel || (el._craftRel = []);
    if (box[2] !== w) { el.style.width = `${w}px`; box[2] = w; }
    if (box[3] !== h) { el.style.height = `${h}px`; box[3] = h; }
    if (box[0] !== x || box[1] !== y) {
      box[0] = x;
      box[1] = y;
      if (el._craftAt) moved.push(el);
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
    const left = at[1] + el._craftRel[0], top = at[2] + el._craftRel[1];
    if (el._craftLeft !== left) { el.style.left = `${left}px`; el._craftLeft = left; }
    if (el._craftTop !== top) { el.style.top = `${top}px`; el._craftTop = top; }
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
