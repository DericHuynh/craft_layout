//! The glue between a wasm app and `web/craft-canvas.js`: the functions the
//! page calls, over one [`WebApp`] kept for the UI thread. An app crate
//! exports them with `export_app!` (feature `bindgen`); nothing here needs `unsafe`
//! or a `static mut`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::WebApp;
use crate::events::{Key, Modifiers, MouseButton};
use core::cell::RefCell;

/// The app and the buffers the page reads from or writes into. Pointers
/// handed to the page stay valid until the next call that refills them.
#[derive(Default)]
struct Host {
    app: Option<WebApp>,
    language: Option<crate::intl::Language>,
    frame: (usize, usize),
    glyph: usize,
    a11y: String,
    text: Vec<u8>,
    ime: [f32; 4],
    /// Numbers for the platform's text input: [`text_input`]'s, or
    /// [`char_bounds`]' boxes.
    numbers: Vec<f64>,
    updates: Vec<i32>,
}

crate::local::ui_local! {
    static HOST: RefCell<Host> = RefCell::new(Host::default());
}

fn with_host<R>(f: impl FnOnce(&mut Host) -> R) -> R {
    HOST.with(|host| f(&mut host.borrow_mut()))
}

/// Run `f` on the app; nothing before [`start`].
fn with_app<R: Default>(f: impl FnOnce(&mut WebApp) -> R) -> R {
    app(f).unwrap_or_default()
}

/// Run `f` on the running app, if [`start`] has made one: for renderers and
/// other host code beside the exported functions.
pub fn app<R>(f: impl FnOnce(&mut WebApp) -> R) -> Option<R> {
    with_host(|host| host.app.as_mut().map(f))
}

fn modifiers(bits: u32) -> Modifiers {
    Modifiers { shift: bits & 1 != 0, control: bits & 2 != 0, alt: bits & 4 != 0, platform: bits & 8 != 0 }
}

fn button(code: u32) -> MouseButton {
    match code {
        1 => MouseButton::Right,
        2 => MouseButton::Middle,
        _ => MouseButton::Left,
    }
}

fn key(code: u32) -> Option<Key> {
    Key::from_wire(code)
}

/// Mount `app` in a window of `width` × `height`, replacing any app.
pub fn start(width: f32, height: f32, app: impl for<'b> FnOnce(&mut crate::rx::Ui<'b>) -> crate::rx::View<'b>) {
    // The old app is dropped outside the host's borrow: its cleanups are
    // user code.
    let (old, language) = with_host(|host| (host.app.take(), host.language.clone()));
    drop(old);
    let app = WebApp::rx(width, height, move |cx| {
        if let Some(language) = language { crate::env::set_system_language(language); }
        app(cx)
    });
    with_host(|host| host.app = Some(app));
}

/// The window's new size, in logical pixels.
pub fn resize(width: f32, height: f32) {
    with_app(|app| app.resize(width, height));
}

/// The device pixels per logical pixel (`devicePixelRatio`).
pub fn pixel_scale(scale: f32) {
    with_app(|app| app.set_pixel_scale(scale));
}

/// `kind`: 0 move, 1 down, 2 up, 3 leave, 4 move with no button held
/// (which releases a press the window never saw end), 5 cancel (the
/// browser took the press away).
pub fn pointer(kind: u32, x: f32, y: f32, button_code: u32, modifier_bits: u32) {
    let (button, modifiers) = (button(button_code), modifiers(modifier_bits));
    with_app(|app| match kind {
        0 => app.pointer_move(x, y, modifiers),
        1 => app.pointer_down(x, y, button, modifiers),
        3 => app.pointer_leave(),
        4 => app.pointer_move_held(x, y, false, modifiers),
        5 => app.pointer_cancel(),
        // The contact area (`x` wide, `y` high) of the presses that follow.
        6 => app.pointer_contact(x, y),
        _ => app.pointer_up(x, y, button, modifiers),
    });
}

/// A touch: `kind` 0 move, 1 down, 2 up, 3 cancel, at time `t` (milliseconds).
pub fn touch(kind: u32, x: f32, y: f32, t: f64) {
    with_app(|app| app.touch(kind, x, y, t));
}

/// A native assistive touch drag: 0 is its tentative touch down; 1 is
/// confirmation by the browser's dragstart.
pub fn assistive_touch(kind: u32, x: f32, y: f32, t: f64) {
    with_app(|app| {
        app.harness();
        match kind {
            0 => crate::events::assistive_touch_down(x, y, t),
            1 => crate::events::assistive_touch_drag(),
            _ => {}
        }
    });
}

/// The wheel turned at `(x, y)` by `dx`, `dy` pixels (down and right positive).
pub fn wheel(x: f32, y: f32, dx: f32, dy: f32, modifier_bits: u32) {
    with_app(|app| app.wheel(x, y, dx, dy, modifiers(modifier_bits)));
}

/// A key went down: `code` is its wire code; unknown codes are ignored.
/// Modifier bit 16 marks a held key's auto-repeat.
pub fn key_down(code: u32, modifier_bits: u32) {
    if let Some(key) = key(code) {
        let (repeat, composing) = (modifier_bits & 16 != 0, modifier_bits & 32 != 0);
        with_app(|app| if composing { app.key_composing(key, modifiers(modifier_bits)) } else if repeat { app.key_repeat(key, modifiers(modifier_bits)) } else { app.key_down(key, modifiers(modifier_bits)) });
    }
}

/// Advance to `now` and encode a frame for headless Canvas 2D. Returns its
/// length in words at [`frame_ptr`] (0 for no change).
pub fn frame(now: f64) -> usize {
    with_host(|host| {
        let frame = host.app.as_mut().and_then(|app| app.frame(now)).map_or((0, 0), |words| (words.as_ptr() as usize, words.len()));
        host.frame = frame;
        frame.1
    })
}

/// Where the last [`frame`]'s commands start.
pub fn frame_ptr() -> *const u32 {
    with_host(|host| host.frame.0 as *const u32)
}

/// The last frame's layers' length in words (0 when not compositing), at
/// [`layers_ptr`] (see [`super::encode_layers`]).
pub fn layers_len() -> usize {
    with_host(|host| host.app.as_ref().map_or(0, |app| app.layers().len()))
}

/// Where the last frame's layers start (see [`layers_len`]).
pub fn layers_ptr() -> *const u32 {
    with_host(|host| host.app.as_ref().map_or(core::ptr::null(), |app| app.layers().as_ptr()))
}

/// Toggle compositing for headless Canvas 2D (`web/craft-headless.js`,
/// `drawLayers`). Adjust damage for clips that cut shapes inexactly
/// (`crate::debug::set_clips_cut`) and repaint everything next frame.
pub fn compositing(on: bool) {
    // The canvas host's 2D context antialiases a shape its clip cuts.
    crate::debug::set_clips_cut(on);
    crate::debug::set_compositing(on);
    with_app(|app| app.repaint_all());
}

/// A glyph's outline, its length in floats, at [`glyph_ptr`].
pub fn glyph(font: u32, glyph: u32) -> usize {
    with_host(|host| {
        let Some(app) = host.app.as_mut() else { return 0 };
        let outline = app.glyph_outline(font, glyph);
        let (ptr, len) = (outline.as_ptr() as usize, outline.len());
        host.glyph = ptr;
        len
    })
}

/// Where the last [`glyph`]'s outline starts.
pub fn glyph_ptr() -> *const f32 {
    with_host(|host| host.glyph as *const f32)
}

fn icon_data(id: u32) -> &'static str {
    with_host(|host| host.app.as_ref().map_or("", |app| app.icon(id)))
}

/// An icon's SVG path data, its length in bytes, at [`icon_ptr`].
pub fn icon(id: u32) -> usize {
    icon_data(id).len()
}

/// Where an icon's SVG path data starts (see [`icon`]).
pub fn icon_ptr(id: u32) -> *const u8 {
    icon_data(id).as_ptr()
}

/// An image's size as `width << 16 | height` (0 when there is none), for
/// the headless Canvas 2D renderer.
pub fn image_size(id: u32) -> u32 {
    crate::image::size(crate::image::ImageId(id)).map_or(0, |(w, h)| (w.min(0xffff) << 16) | h.min(0xffff))
}

/// A new frame of an external image (the page's video advanced).
pub fn image_changed(id: u32) {
    crate::image::update(crate::image::ImageId(id), alloc::vec::Vec::new());
}

/// An image's version: the host uploads it again when it changes.
pub fn image_version(id: u32) -> u32 {
    crate::image::version(crate::image::ImageId(id))
}

/// Where an image's RGBA pixels are (null for an external surface, which
/// the host draws from its own source).
pub fn image_ptr(id: u32) -> *const u8 {
    // The pixels stay alive in the registry until the image updates or
    // goes, after the host's copy.
    crate::image::pixels(crate::image::ImageId(id)).map_or(core::ptr::null(), |p| p.as_ptr())
}

/// Whether the pointer is over something clickable.
pub fn cursor() -> u32 {
    with_app(|app| u32::from(app.pointer_cursor()))
}

/// The accessibility tree as JSON, its length, at [`a11y_ptr`].
pub fn a11y() -> usize {
    with_host(|host| {
        host.a11y = host.app.as_mut().map(WebApp::accessibility_json).unwrap_or_default();
        host.a11y.len()
    })
}

/// What changed in the accessibility tree since the last call, as JSON
/// at [`a11y_ptr`], its length (0: nothing); `reset` (1) sends it all.
pub fn a11y_update(reset: u32) -> usize {
    with_host(|host| {
        host.a11y = host.app.as_mut().map(|app| app.accessibility_update(reset != 0)).unwrap_or_default();
        host.a11y.len()
    })
}

/// A mirror opting into [`WebApp::write_accessibility_patch`] can update
/// the bounds of an existing node without re-reading all its semantics.
pub fn a11y_patch(reset: u32) -> usize {
    with_host(|host| {
        let Some(app) = &mut host.app else { return 0 };
        app.write_accessibility_patch(reset != 0, &mut host.a11y);
        host.a11y.len()
    })
}

/// Where the last [`a11y`], [`a11y_update`] or [`a11y_patch`]'s JSON starts.
pub fn a11y_ptr() -> *const u8 {
    with_host(|host| host.a11y.as_ptr())
}

/// Assistive technology acted on node `id`: 0 activates, 1 focuses.
pub fn a11y_action(id: u32, action: u32) {
    with_app(|app| app.a11y_action(u64::from(id), action));
}

/// A buffer of `len` bytes for the page to write UTF-8 text into, for
/// [`paste`], [`compose`] and [`commit`].
pub fn text_buffer(len: usize) -> *mut u8 {
    with_host(|host| {
        host.text.clear();
        host.text.resize(len, 0);
        host.text.as_mut_ptr()
    })
}

/// Where text the page reads ([`copy`], [`cut`], [`inspect`]) starts.
pub fn text_ptr() -> *const u8 {
    with_host(|host| host.text.as_ptr())
}

fn text_in() -> String {
    with_host(|host| String::from_utf8_lossy(&host.text).into_owned())
}

fn text_out(value: Option<String>) -> usize {
    with_host(|host| {
        host.text.clear();
        host.text.extend_from_slice(value.unwrap_or_default().as_bytes());
        host.text.len()
    })
}

/// The URLs the app asked to open, one per line, in the text buffer (0
/// bytes when none). The page calls it after each input event it hands
/// over, so windows open inside the user's gesture.
pub fn open_url() -> usize {
    let urls = crate::platform::take_open_requests();
    text_out((!urls.is_empty()).then(|| urls.join("\n")))
}

/// The texts the app asked to put on the clipboard since the last call
/// (`platform::copy`: a touch bar's Copy), the latest in the text buffer
/// (0 bytes for none). The page calls it after each input event, so the
/// clipboard is written inside the user's gesture.
pub fn clipboard_out() -> usize {
    let texts = crate::platform::take_clipboard_requests();
    text_out(texts.into_iter().last())
}

/// 1 when the app asked to paste the clipboard (a touch bar's Paste) since
/// the last call: the page reads the clipboard and sends it ([`paste`]).
pub fn paste_requested() -> u32 {
    u32::from(crate::platform::take_paste_request())
}

/// Whether a touch long press was recognized since the previous poll.
pub fn long_press_feedback() -> u32 {
    u32::from(crate::platform::take_long_press_feedback())
}

/// The selection, for the platform's copy (0 bytes for none).
pub fn copy() -> usize {
    let text = with_app(WebApp::copy_text);
    text_out(text)
}

/// As [`copy`], removing the selection from its field.
pub fn cut() -> usize {
    let text = with_app(WebApp::cut_text);
    text_out(text)
}

/// Paste the text in the text buffer into the focused field.
pub fn paste() {
    let text = text_in();
    with_app(|app| app.paste(&text));
}

/// The input method's composition, from the text buffer (shown, not yet committed).
pub fn compose() {
    let text = text_in();
    with_app(|app| app.compose(&text));
}

/// Commit the input method's text, from the text buffer.
pub fn commit() {
    let text = text_in();
    with_app(|app| app.commit(&text));
}

/// A developer's description of the element at `(x, y)` (devtools).
pub fn inspect(x: f32, y: f32) -> usize {
    let report = with_app(|app| Some(app.inspect(x, y)));
    text_out(report)
}

/// The focused field's caret `[x, y, width, height]` at [`ime_ptr`]; 0
/// when no field has focus.
pub fn ime() -> u32 {
    with_host(|host| match host.app.as_mut().and_then(WebApp::ime_rect) {
        Some(b) => {
            host.ime = [b.x, b.y, b.width, b.height];
            1
        }
        None => 0,
    })
}

/// Where the caret rectangle from [`ime`] is.
pub fn ime_ptr() -> *const f32 {
    with_host(|host| host.ime.as_ptr())
}

/// The focused field's [`TextInputState`](crate::editing::TextInputState):
/// its text in the text buffer, the rest at [`numbers_ptr`]: `[anchor,
/// caret, composition start, composition end (-1 for none), control x, y,
/// width, height, selection x, y, width, height, editable, multiline,
/// version, input kind, enter action, autocapitalize (-1 for the
/// platform's), autocorrect, spellcheck, password purpose (0, current 1, new 2)]` (positions in UTF-16 code units,
/// boxes in logical pixels; the codes are the enums' order in
/// `crate::editing`).
/// The text's length in bytes, or -1 when no field has focus.
pub fn text_input() -> i32 {
    let Some(s) = with_app(WebApp::text_input_state) else { return -1 };
    with_host(|host| {
        host.numbers.clear();
        let (from, to) = s.composition.map_or((-1.0, -1.0), |(from, to)| (from as f64, to as f64));
        host.numbers.extend([s.selection.0 as f64, s.selection.1 as f64, from, to]);
        for b in [s.control_rect, s.selection_rect] { host.numbers.extend([f64::from(b.x), f64::from(b.y), f64::from(b.width), f64::from(b.height)]); }
        host.numbers.extend([f64::from(u8::from(s.editable)), f64::from(u8::from(s.multiline)), f64::from(s.version)]);
        let code = |n: Option<usize>| n.map_or(-1.0, |n| n as f64);
        host.numbers.extend([s.input_kind as usize as f64, code(s.enter_action.map(|a| a as usize)), code(s.autocapitalize.map(|a| a as usize)), f64::from(u8::from(s.autocorrect)), f64::from(u8::from(s.spellcheck)), s.password.map_or(0.0, |p| p as u8 as f64)]);
    });
    text_out(Some(s.text)) as i32
}

/// The boxes of the focused field's characters from UTF-16 position
/// `start` to `end`, `[x, y, width, height]` each at [`numbers_ptr`], one
/// per code unit: how many.
pub fn char_bounds(start: u32, end: u32) -> usize {
    let rects = with_app(|app| app.char_rects(start as usize, end as usize));
    with_host(|host| {
        host.numbers.clear();
        for b in &rects { host.numbers.extend([f64::from(b.x), f64::from(b.y), f64::from(b.width), f64::from(b.height)]); }
    });
    rects.len()
}

/// Where the numbers from [`text_input`] and [`char_bounds`] start.
pub fn numbers_ptr() -> *const f64 {
    with_host(|host| host.numbers.as_ptr())
}

/// Replace UTF-16 positions `start..end` of the focused field's text with
/// the text in the text buffer; the selection then goes to `anchor` and
/// `caret` of the new text (or after the inserted text when either is
/// negative). Whether the field took it.
pub fn replace(start: u32, end: u32, anchor: i32, caret: i32) -> bool {
    let text = text_in();
    let selection = (anchor >= 0 && caret >= 0).then_some((anchor as usize, caret as usize));
    with_app(|app| app.replace_text(start as usize, end as usize, &text, selection))
}

/// Underline what an input method composes in the focused field, as the
/// text buffer says (`START,END,STYLE[,thick]` each, `;` between; empty
/// for none: `Input::MarkComposition`'s text form). Whether a field took
/// it.
pub fn mark() -> bool {
    let marks = alloc::format!("marks:{}", text_in());
    let Ok(input) = crate::input::Input::parse(&marks) else { return false };
    with_app(|app| crate::input::Host::send(app, input).is_ok())
}

/// Select UTF-16 positions `anchor` to `caret` of the focused field.
pub fn select(anchor: u32, caret: u32) -> bool {
    with_app(|app| app.select_text(anchor as usize, caret as usize))
}

/// The updates since the last call, while update flashes are on: how
/// many, as `[x0, y0, x1, y1, kind, el_low, el_high]` each at
/// [`updates_ptr`] (device pixels; kind 0 repainted, 1 layout moved or
/// resized it, 2 the frame repainted the whole canvas, 3 an element
/// flashed lately is now at the rectangle, empty when it shows nowhere;
/// the element's number in two halves, 0 for none).
pub fn updates() -> usize {
    use crate::debug::UpdateKind;
    with_host(|host| {
        host.updates.clear();
        for u in crate::debug::take_updates() {
            let kind = match u.kind { UpdateKind::Paint => 0, UpdateKind::Layout => 1, UpdateKind::Full => 2, UpdateKind::Track => 3 };
            host.updates.extend([u.rect.x0, u.rect.y0, u.rect.x1, u.rect.y1, kind, u.el as u32 as i32, (u.el >> 32) as u32 as i32]);
        }
        host.updates.len() / 7
    })
}

/// Where the updates from [`updates`] start.
pub fn updates_ptr() -> *const i32 {
    with_host(|host| host.updates.as_ptr())
}

/// Turn the update flashes on or off (`debug::set_flash_updates`).
pub fn flash_updates(on: bool) {
    crate::debug::set_flash_updates(on);
}

/// Whether update flashes are on, as the app or the page last set them.
pub fn flashing() -> u32 {
    crate::debug::flash_updates() as u32
}

/// Repaint everything at the next frame.
pub fn repaint_all() {
    with_app(WebApp::repaint_all);
}

/// Click the element `target` ("#id" or text), for automated checks.
pub fn click(target: &str) {
    with_app(|app| {
        app.harness().click(target);
    });
}

/// Do an input in its text form (`craft_ui::input`: `click:#Page::Tasks`,
/// `key:shift-Tab`, `type:Hello`), for scripts driving the page. Whether it
/// parsed.
/// Answer the script protocol request (`crate::remote`) the page wrote with
/// [`text_buffer`], at [`text_ptr`]; its length.
pub fn script() -> usize {
    let line = text_in();
    let response = with_app(|app| Some(crate::remote::respond(app.harness(), &line)));
    text_out(response)
}

/// A browser-backed chooser for hosts using the file request queue.
pub fn pick_files(options: crate::rx::components::FileOptions) -> crate::rx::components::FileDialog {
    crate::rx::components::browser_pick(options)
}

/// Next file-picker, read or release request, in the text buffer.
pub fn file_request() -> usize {
    crate::rx::components::next_file_request().map_or(0, |json| text_out(Some(json)))
}

/// Complete one request. Kind 0 cancels, 1 selects, 2 reads, 3 fails.
pub fn file_result(id: u32, kind: u32) {
    let bytes = with_host(|host| core::mem::take(&mut host.text));
    crate::rx::components::finish_file_request(id, kind, bytes);
}

/// A browser file drag: 0 previews, 1 drops, 2 leaves. The text buffer
/// carries MIME types and, on drop, names. Returns the selected operation
/// (0 none, 1 move, 2 copy, 4 link).
pub fn file_drag(kind: u32, x: f32, y: f32, allowed: u32, modifier_bits: u32) -> u32 {
    use crate::json::Value;
    use crate::rx::collection::dnd::Operations;
    use crate::rx::drag::{self, ExternalFiles};

    let offer = if matches!(kind, 0 | 1) {
        let Ok(data) = crate::json::parse(&text_in()) else { return 0; };
        let strings = |name| match data.get(name) {
            Some(Value::Array(values)) => values.iter().map(|value| value.as_str().map(String::from)).collect::<Option<Vec<_>>>(),
            _ => None,
        };
        let Some(types) = strings("types") else { return 0; };
        let names = if kind == 1 {
            let Some(names) = strings("names").filter(|names| !names.is_empty()) else { return 0; };
            Some(names)
        } else { None };
        let handles = match data.get("handles") {
            Some(files) if kind == 1 => match crate::rx::components::browser_files(files) {
                Ok(handles) if names.as_ref().is_some_and(|names| names.len() == handles.len()) => handles,
                _ => return 0,
            },
            _ => Vec::new(),
        };
        Some(ExternalFiles { point: (x, y), types, names, handles, operations: Operations::from_bits(allowed), modifiers: modifiers(modifier_bits) })
    } else { None };
    with_app(move |app| {
        app.harness();
        u32::from(Operations::bit(drag::external_files(offer)))
    })
}

/// The platform's preferences (`crate::condition::Pref`), from media
/// queries: 0 dark, 1 reduced motion, 2 high contrast, 3 coarse pointer,
/// 4 print; 5, the browser runs on an Apple OS; 6, the page is shown and
/// focused.
pub fn pref(code: u32, on: bool) {
    match code {
        0 => crate::env::set(crate::env::Pref(crate::condition::Pref::Dark), on),
        1 => crate::env::set(crate::env::ReducedMotion, on),
        2 => crate::env::set(crate::env::Pref(crate::condition::Pref::HighContrast), on),
        3 => crate::env::set(crate::env::Pref(crate::condition::Pref::CoarsePointer), on),
        4 => crate::env::set(crate::env::Pref(crate::condition::Pref::Print), on),
        // The browser's OS is Apple's: the primary modifier is Command,
        // and shortcuts show as key caps (`env::PrimaryIsCommand`).
        5 => crate::env::set(crate::env::PrimaryIsCommand, Some(on)),
        // The page is shown and focused (`env::WindowActive`).
        6 => crate::env::set(crate::env::WindowActive, on),
        // The platform draws its own selection handles over text fields
        // (`env::SystemTextHandles`).
        7 => crate::env::set(crate::env::SystemTextHandles, on),
        8 => crate::env::set(crate::env::AssistiveTouchDrag, on),
        _ => {}
    }
}

/// Read the browser's wall clock independently of the animation clock.
pub fn wall_time(millis: f64) {
    if millis.is_finite() { crate::platform::set_browser_time(millis as i64); }
}

/// Update the host's local IANA time zone.
pub fn time_zone(zone: &str) { crate::platform::set_browser_zone(zone); }

/// Update from the browser's language, before startup or on `languagechange`.
pub fn language(tag: &str) {
    let Ok(language) = crate::intl::Language::parse(tag) else { return; };
    with_host(|host| {
        if let Some(app) = &mut host.app {
            app.harness();
            crate::env::set_system_language(language.clone());
        }
        host.language = Some(language);
    });
}

/// The browser's language, received through the host text buffer.
pub fn browser_language() { language(&text_in()); }

/// The browser's time zone, received through the host text buffer.
pub fn browser_time_zone() { time_zone(&text_in()); }

/// Switch the tool locale before the app starts: 0 translated, 1 identity,
/// 2 pseudo.
pub fn locale(code: u32) {
    use crate::strings::Locale;
    crate::env::set(crate::env::Locale, match code {
        1 => Locale::Identity,
        2 => Locale::Pseudo,
        _ => Locale::Translated,
    });
}

/// Do an input in its text form (`click:#Page::Tasks`, `key:shift-Tab`), for scripts driving the page. Whether it parsed and landed.
pub fn input(text: &str) -> bool {
    let Ok(input) = crate::input::Input::parse(text) else { return false };
    with_app(|app| crate::input::Host::send(app, input).is_ok())
}

/// Export an app to `web/craft-canvas.js` from a `cdylib` crate:
/// `craft_ui::export_app!(app);` with `#[view] fn app(cx: &mut Ui)`.
///
/// Interactive apps also export the WebGPU bindings with
/// `pub use craft_ui_gpu::web::{craft_gpu_attach, craft_gpu_frame};`
/// on Wasm. Build with the `bindgen` feature and `wasm-bindgen --target web`.
/// Import the generated module as a namespace (`import * as bindings`)
/// and pass it to `await runWebGPU(canvas, bindings)` from `web/craft-canvas.js`.
///
/// The macro's functions take and return only numbers. Pointers are offsets
/// into the module's memory, which the page reads.
#[cfg(feature = "bindgen")]
#[macro_export]
macro_rules! export_app {
    ($app:path) => {
        #[doc(hidden)]
        pub mod __craft_ui_exports {
            // The app's path is written where the macro is used.
            #[allow(unused_imports)]
            use super::*;
            use $crate::web::host as h;
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_start(width: f32, height: f32) {
                h::start(width, height, $app)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_resize(width: f32, height: f32) {
                h::resize(width, height)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_pixel_scale(scale: f32) {
                h::pixel_scale(scale)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_pointer(kind: u32, x: f32, y: f32, button: u32, modifiers: u32) {
                h::pointer(kind, x, y, button, modifiers)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_touch(kind: u32, x: f32, y: f32, t: f64) {
                h::touch(kind, x, y, t)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_assistive_touch(kind: u32, x: f32, y: f32, t: f64) {
                h::assistive_touch(kind, x, y, t);
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_wheel(x: f32, y: f32, dx: f32, dy: f32, modifiers: u32) {
                h::wheel(x, y, dx, dy, modifiers)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_key(code: u32, modifiers: u32) {
                h::key_down(code, modifiers)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_frame(now: f64) -> usize {
                h::frame(now)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_frame_ptr() -> *const u32 {
                h::frame_ptr()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_layers_len() -> usize {
                h::layers_len()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_layers_ptr() -> *const u32 {
                h::layers_ptr()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_compositing(on: bool) {
                h::compositing(on)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_glyph(font: u32, glyph: u32) -> usize {
                h::glyph(font, glyph)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_glyph_ptr() -> *const f32 {
                h::glyph_ptr()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_icon(id: u32) -> usize {
                h::icon(id)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_icon_ptr(id: u32) -> *const u8 {
                h::icon_ptr(id)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_image_size(id: u32) -> u32 {
                h::image_size(id)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_image_changed(id: u32) {
                h::image_changed(id)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_image_version(id: u32) -> u32 {
                h::image_version(id)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_image_ptr(id: u32) -> *const u8 {
                h::image_ptr(id)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_input(text: &str) -> bool {
                h::input(text)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_script() -> usize {
                h::script()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_locale(code: u32) {
                h::locale(code)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_language(tag: &str) {
                h::language(tag)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_browser_language() {
                h::browser_language()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_wall_time(millis: f64) {
                h::wall_time(millis)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_time_zone(zone: &str) {
                h::time_zone(zone)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_browser_time_zone() {
                h::browser_time_zone()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_pref(code: u32, on: u32) {
                h::pref(code, on != 0)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_open_url() -> usize {
                h::open_url()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_cursor() -> u32 {
                h::cursor()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_a11y() -> usize {
                h::a11y()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_a11y_update(reset: u32) -> usize {
                h::a11y_update(reset)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_a11y_patch(reset: u32) -> usize {
                h::a11y_patch(reset)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_a11y_ptr() -> *const u8 {
                h::a11y_ptr()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_a11y_action(id: u32, action: u32) {
                h::a11y_action(id, action)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_file_request() -> usize { h::file_request() }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_file_result(id: u32, kind: u32) { h::file_result(id, kind) }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_file_drag(kind: u32, x: f32, y: f32, allowed: u32, modifiers: u32) -> u32 {
                h::file_drag(kind, x, y, allowed, modifiers)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_text_buffer(len: usize) -> *mut u8 {
                h::text_buffer(len)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_text_ptr() -> *const u8 {
                h::text_ptr()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_mark() -> bool {
                h::mark()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_clipboard_out() -> usize {
                h::clipboard_out()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_paste_requested() -> u32 {
                h::paste_requested()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_long_press_feedback() -> u32 {
                h::long_press_feedback()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_copy() -> usize {
                h::copy()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_cut() -> usize {
                h::cut()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_paste() {
                h::paste()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_compose() {
                h::compose()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_commit() {
                h::commit()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_inspect(x: f32, y: f32) -> usize {
                h::inspect(x, y)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_ime() -> u32 {
                h::ime()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_ime_ptr() -> *const f32 {
                h::ime_ptr()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_text_input() -> i32 {
                h::text_input()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_char_bounds(start: u32, end: u32) -> usize {
                h::char_bounds(start, end)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_numbers_ptr() -> *const f64 {
                h::numbers_ptr()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_replace(start: u32, end: u32, anchor: i32, caret: i32) -> bool {
                h::replace(start, end, anchor, caret)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_select(anchor: u32, caret: u32) -> bool {
                h::select(anchor, caret)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_updates() -> usize {
                h::updates()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_updates_ptr() -> *const i32 {
                h::updates_ptr()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_flash_updates(on: bool) {
                h::flash_updates(on)
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_flashing() -> u32 {
                h::flashing()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_repaint_all() {
                h::repaint_all()
            }
            #[$crate::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = $crate::web::wasm_bindgen)]
            pub fn craft_set_reduced_motion(reduced: bool) {
                $crate::env::set($crate::env::ReducedMotion, reduced)
            }
        }
    };
}
