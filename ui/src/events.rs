//! Input events: pointer, wheel and keyboard, dispatched to the elements
//! under the pointer or in focus and bubbling up through their ancestors,
//! as DOM events do. Handlers run untracked, and the runtime flushes after
//! each event, so the writes a handler makes are applied together.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::graph::{self, ACTIVE, El, FOCUS, FOCUS_VISIBLE, HOVER};
use crate::paint::Bounds;
use core::cell::Cell;
use alloc::boxed::Box;

/// Keyboard modifiers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    /// Command on macOS, the Windows key elsewhere.
    pub platform: bool,
}

crate::open_enum! {
/// A mouse button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseButton in mouse_button_views {
    #[default]
    Left,
    Right,
    Middle,
}
}

crate::open_enum! {
/// A key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key in key_views {
    Char(char),
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Space,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    /// The Menu (context menu) key.
    ContextMenu,
    /// A function key, F1 to F24.
    F(u8),
}
}

impl Key {
    /// The key's code on the web host's wire (`web/craft-canvas.js` sends
    /// it): the one table both sides use (`tests/wire_codes.rs` checks the
    /// JavaScript against it).
    pub fn wire_code(&self) -> u32 {
        match self {
            Key::Enter => 1,
            Key::Escape => 2,
            Key::Tab => 3,
            Key::Backspace => 4,
            Key::Delete => 5,
            Key::Space => 6,
            Key::Left => 7,
            Key::Right => 8,
            Key::Up => 9,
            Key::Down => 10,
            Key::Home => 11,
            Key::End => 12,
            Key::PageUp => 13,
            Key::PageDown => 14,
            Key::ContextMenu => 15,
            Key::F(n) => 100 + *n as u32,
            Key::Char(c) => CHAR_KEY | *c as u32,
        }
    }

    /// The key with this wire code.
    pub fn from_wire(code: u32) -> Option<Key> {
        Some(match code {
            1 => Key::Enter,
            2 => Key::Escape,
            3 => Key::Tab,
            4 => Key::Backspace,
            5 => Key::Delete,
            6 => Key::Space,
            7 => Key::Left,
            8 => Key::Right,
            9 => Key::Up,
            10 => Key::Down,
            11 => Key::Home,
            12 => Key::End,
            13 => Key::PageUp,
            14 => Key::PageDown,
            15 => Key::ContextMenu,
            code @ 101..=124 => Key::F((code - 100) as u8),
            code if code & CHAR_KEY != 0 => Key::Char(char::from_u32(code & !CHAR_KEY)?),
            _ => return None,
        })
    }
}

/// The wire code bit that marks a character key (its scalar value below).
pub const CHAR_KEY: u32 = 0x8000_0000;

/// A pointer event delivered to one element.
#[derive(Clone, Debug)]
pub struct PointerEvent {
    /// The pointer in window coordinates.
    pub position: (f32, f32),
    /// The pointer relative to the receiving element's top-left corner.
    pub local: (f32, f32),
    /// The receiving element's bounds.
    pub bounds: Bounds,
    pub button: MouseButton,
    pub modifiers: Modifiers,
    /// Whether a button is held, so a move is a drag.
    pub pressed: bool,
    stopped: Cell<bool>,
}

impl PointerEvent {
    /// A click with no pointer, as keyboard activation produces.
    pub fn synthetic(bounds: Bounds) -> Self {
        let center = bounds.center();
        PointerEvent {
            position: center,
            local: (bounds.width / 2.0, bounds.height / 2.0),
            bounds,
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
            pressed: false,
            stopped: Cell::new(false),
        }
    }

    /// Stop the event from reaching the receiver's ancestors.
    pub fn stop_propagation(&self) {
        self.stopped.set(true);
    }
}

/// A click.
pub type ClickEvent = PointerEvent;

/// A scroll wheel event.
#[derive(Clone, Debug)]
pub struct WheelEvent {
    pub position: (f32, f32),
    /// The scroll distance in pixels; positive scrolls down and right.
    pub delta: (f32, f32),
    pub modifiers: Modifiers,
    stopped: Cell<bool>,
}

impl WheelEvent {
    pub fn stop_propagation(&self) {
        self.stopped.set(true);
    }
}

/// A key press delivered to the focused element and its ancestors.
#[derive(Clone, Debug)]
pub struct KeyEvent {
    pub key: Key,
    pub modifiers: Modifiers,
    stopped: Cell<bool>,
}

impl KeyEvent {
    pub fn stop_propagation(&self) {
        self.stopped.set(true);
    }

    /// Whether this is `key` with no modifiers other than shift.
    pub fn is(&self, key: Key) -> bool {
        self.key == key && !self.modifiers.control && !self.modifiers.alt && !self.modifiers.platform
    }
}

type Handler<'a, E> = Box<dyn Fn(&E) + 'a>;

/// An element's event handlers. They live in the arena of the scope that
/// mounted the element, which removes the element before freeing them.
#[derive(Default)]
pub struct Handlers<'a> {
    pub(crate) click: Vec<Handler<'a, ClickEvent>>,
    pub(crate) mouse_down: Vec<(MouseButton, Handler<'a, PointerEvent>)>,
    pub(crate) mouse_up: Vec<(MouseButton, Handler<'a, PointerEvent>)>,
    pub(crate) mouse_move: Vec<Handler<'a, PointerEvent>>,
    pub(crate) hover: Vec<Box<dyn Fn(bool) + 'a>>,
    pub(crate) wheel: Vec<Handler<'a, WheelEvent>>,
    pub(crate) key_down: Vec<Handler<'a, KeyEvent>>,
    /// Text typed while the element has focus.
    pub(crate) text: Vec<Box<dyn Fn(&str) + 'a>>,
    pub(crate) focus: Vec<Box<dyn Fn(bool) + 'a>>,
    /// Actions it runs (`on_action`), by interned name.
    pub(crate) actions: Vec<(crate::name::NameId, Box<dyn Fn() + 'a>)>,
}

impl Handlers<'_> {
    pub(crate) fn is_empty(&self) -> bool {
        self.click.is_empty()
            && self.mouse_down.is_empty()
            && self.mouse_up.is_empty()
            && self.mouse_move.is_empty()
            && self.hover.is_empty()
            && self.wheel.is_empty()
            && self.key_down.is_empty()
            && self.text.is_empty()
            && self.focus.is_empty()
            && self.actions.is_empty()
    }
}

/// An element's handlers for the length of a dispatch: holding it keeps
/// their memory alive even if a handler disposes their scope.
struct HandlersRef {
    handlers: graph::Attached<Handlers<'static>>,
    _hold: crate::reactive::Hold,
}

impl core::ops::Deref for HandlersRef {
    type Target = Handlers<'static>;
    fn deref(&self) -> &Handlers<'static> {
        // Read from the element after `_hold` was made.
        self.handlers.get(&self._hold)
    }
}

fn handlers(el: El) -> Option<(HandlersRef, Bounds)> {
    let hold = crate::reactive::Hold::new();
    let (handlers, bounds) = graph::with(|graph| Some((graph.data(el)?.handlers()?, graph.bounds(el)?))).flatten()?;
    Some((HandlersRef { handlers, _hold: hold }, bounds))
}

/// Call the overlay dismiss handler `find` takes from the graph, if any,
/// keeping its memory alive meanwhile. Whether one was called.
fn call_dismiss(find: impl FnOnce() -> Option<graph::Attached<Box<dyn Fn()>>>) -> bool {
    let hold = crate::reactive::Hold::new();
    let Some(dismiss) = find() else { return false };
    let dismiss = dismiss.get(&hold);
    dismiss();
    true
}

fn pointer_event(position: (f32, f32), bounds: Bounds, button: MouseButton, modifiers: Modifiers, pressed: bool) -> PointerEvent {
    PointerEvent {
        position,
        local: (position.0 - bounds.x, position.1 - bounds.y),
        bounds,
        button,
        modifiers,
        pressed,
        stopped: Cell::new(false),
    }
}

/// Give `event` to `handler`; whether it stopped propagation is noted in
/// `stopped`.
fn deliver<E: Stop>(handler: &dyn Fn(&E), event: E, stopped: &Cell<bool>) {
    handler(&event);
    if event.stopped() {
        stopped.set(true);
    }
}

trait Stop {
    fn stopped(&self) -> bool;
}

impl Stop for PointerEvent {
    fn stopped(&self) -> bool {
        self.stopped.get()
    }
}

impl Stop for WheelEvent {
    fn stopped(&self) -> bool {
        self.stopped.get()
    }
}

impl Stop for KeyEvent {
    fn stopped(&self) -> bool {
        self.stopped.get()
    }
}

fn settle() {
    crate::app::settle();
}

/// An element's handlers for one dispatch; returns whether propagation
/// stopped.
struct Each<F>(F);

impl<F: FnMut(El) -> bool> crate::routing::Deliver for Each<F> {
    type Id = El;
    fn deliver(&mut self, el: El) -> bool {
        (self.0)(el)
    }
}

/// Deliver along `path` in order until a handler stops propagation
/// (`routing::propagate`, verified).
fn dispatch(path: &[El], f: impl FnMut(El) -> bool) {
    crate::routing::propagate(&mut Each(f), path);
}

crate::local::ui_local! {
    static PRESS: Cell<u64> = Cell::new(0);
    // Whether a pointer press is held: between its down and its up.
    static HELD: Cell<bool> = Cell::new(false);
}

/// The pointer press being held, by number; `None` between presses, and
/// for keyboard and assistive-technology input. An overlay that closes on
/// an outside press records it, so the click that ends the same press on
/// its trigger does not open it again.
pub fn current_press() -> Option<u64> {
    HELD.with(Cell::get).then(|| PRESS.with(Cell::get))
}

/// The pointer moved to `(x, y)`.
pub fn pointer_move(x: f32, y: f32, modifiers: Modifiers) {
    settle();
    let Some((hit, pressed)) = graph::with(|graph| {
        graph.pointer = Some((x, y));
        (graph.hit(x, y), graph.pressed.clone())
    }) else {
        return;
    };
    // Hover: the hit element and its ancestors.
    let path = hit.and_then(|hit| graph::with(|graph| graph.path(hit))).unwrap_or_default();
    let Some((entered, left)) = graph::with(|graph| {
        // `routing::hover_notes_alternate`: each element hears enter and
        // leave in turn, and was last told it is hovered exactly when it
        // is on the path.
        let (entered, left) = crate::routing::hover_change::<crate::memory::Heap, El>(&graph.hovered, &path);
        for &el in &left {
            graph.set_state_bit(el, HOVER, false);
        }
        for &el in &entered {
            graph.set_state_bit(el, HOVER, true);
        }
        graph.hovered = path.clone();
        (entered, left)
    }) else {
        return;
    };
    for (el, on) in left.into_iter().map(|el| (el, false)).chain(entered.into_iter().map(|el| (el, true))) {
        if let Some((handlers, _)) = handlers(el) {
            for handler in &handlers.hover {
                handler(on);
            }
        }
    }
    // Moves go to the pressed elements while a button is held (captured),
    // then bubble (`routing::moves_follow_the_press`).
    let targets = crate::routing::move_targets(&pressed, &path);
    let stopped = Cell::new(false);
    let is_pressed = graph::with(|graph| !graph.pressed.is_empty()).unwrap_or(false);
    dispatch(targets, |el| {
        if let Some((handlers, bounds)) = handlers(el) {
            for handler in &handlers.mouse_move {
                deliver(&**handler, pointer_event((x, y), bounds, MouseButton::Left, modifiers, is_pressed), &stopped);
            }
        }
        stopped.get()
    });
    settle();
}

/// A button went down at `(x, y)`.
pub fn pointer_down(x: f32, y: f32, button: MouseButton, modifiers: Modifiers) {
    PRESS.with(|press| press.set(press.get().wrapping_add(1)));
    HELD.with(|held| held.set(true));
    settle();
    let Some(hit) = graph::with(|graph| graph.hit(x, y)) else { return };
    // An overlay with a dismiss handler closes when the press is outside it.
    dismiss_outside(hit);
    let Some(hit) = graph::with(|graph| graph.hit(x, y)).flatten() else { return };
    let path = graph::with(|graph| graph.path(hit)).unwrap_or_default();
    // Focus the nearest focusable element.
    let focus_target = graph::with(|graph| {
        let focusable: Vec<bool> = path.iter().map(|&el| graph.data(el).is_some_and(|data| data.focusable)).collect();
        crate::routing::first_flagged(&focusable).and_then(|i| path.get(i).copied())
    })
    .flatten();
    // A press on nothing focusable inside an open modal, menu or list
    // keeps focus where it is: it must not leave them.
    let keep = focus_target.is_none() && graph::with(|graph| graph.top_modal().is_some() || graph.in_focus_scope(&path)).unwrap_or(false);
    if button == MouseButton::Left && !keep {
        focus_with(focus_target, false);
    }
    graph::with(|graph| {
        for &el in &path {
            graph.set_state_bit(el, ACTIVE, true);
        }
        graph.pressed = path.clone();
    });
    let stopped = Cell::new(false);
    dispatch(&path, |el| {
        if let Some((handlers, bounds)) = handlers(el) {
            for (wanted, handler) in &handlers.mouse_down {
                if *wanted == button {
                    deliver(&**handler, pointer_event((x, y), bounds, button, modifiers, true), &stopped);
                }
            }
        }
        stopped.get()
    });
    settle();
}

/// A button went up at `(x, y)`. A press and release on the same element is
/// a click on it.
pub fn pointer_up(x: f32, y: f32, button: MouseButton, modifiers: Modifiers) {
    // The press ends with this release, after its click is delivered.
    struct Release;
    impl Drop for Release {
        fn drop(&mut self) {
            HELD.with(|held| held.set(false));
        }
    }
    let _release = Release;
    settle();
    let Some(pressed) = graph::with(|graph| {
        let pressed = core::mem::take(&mut graph.pressed);
        for &el in &pressed {
            graph.set_state_bit(el, ACTIVE, false);
        }
        pressed
    }) else {
        return;
    };
    let hit = graph::with(|graph| graph.hit(x, y)).flatten();
    let path = hit.and_then(|hit| graph::with(|graph| graph.path(hit))).unwrap_or_default();
    let stopped = Cell::new(false);
    dispatch(&pressed, |el| {
        if let Some((handlers, bounds)) = handlers(el) {
            for (wanted, handler) in &handlers.mouse_up {
                if *wanted == button {
                    deliver(&**handler, pointer_event((x, y), bounds, button, modifiers, false), &stopped);
                }
            }
        }
        stopped.get()
    });
    settle();
    if button != MouseButton::Left {
        return;
    }
    // The clicked elements: those pressed and still under the pointer,
    // deepest first (`routing::clicks_are_pressed_and_released`).
    let stopped = Cell::new(false);
    let clicked = crate::routing::click_targets::<crate::memory::Heap, El>(&pressed, &path);
    dispatch(&clicked, |el| {
        if let Some((handlers, bounds)) = handlers(el) {
            for handler in &handlers.click {
                deliver(&**handler, pointer_event((x, y), bounds, button, modifiers, false), &stopped);
            }
        }
        stopped.get()
    });
    settle();
}

/// A click without a pointer, from `target` up through its ancestors:
/// keyboard and assistive-technology activation.
pub(crate) fn click_from(target: El, modifiers: Modifiers) {
    let path = graph::with(|graph| graph.path(target)).unwrap_or_default();
    let stopped = Cell::new(false);
    dispatch(&path, |el| {
        if let Some((handlers, bounds)) = handlers(el) {
            for handler in &handlers.click {
                let mut event = PointerEvent::synthetic(bounds);
                event.modifiers = modifiers;
                deliver(&**handler, event, &stopped);
            }
        }
        stopped.get()
    });
    settle();
}

/// The wheel scrolled by `delta` at `(x, y)`. Scroll containers under the
/// pointer scroll, innermost first, until one can move.
pub fn wheel(x: f32, y: f32, delta: (f32, f32), modifiers: Modifiers) {
    settle();
    let Some(hit) = graph::with(|graph| graph.hit(x, y)).flatten() else { return };
    let path = graph::with(|graph| graph.path(hit)).unwrap_or_default();
    let stopped = Cell::new(false);
    dispatch(&path, |el| {
        if let Some((handlers, _)) = handlers(el) {
            for handler in &handlers.wheel {
                deliver(&**handler, WheelEvent { position: (x, y), delta, modifiers, stopped: Cell::new(false) }, &stopped);
            }
        }
        stopped.get()
    });
    // The innermost scroll container on the path that can move takes it.
    if !stopped.get() {
        graph::with(|graph| {
            let next: Vec<Option<(f32, f32)>> = path.iter().map(|&el| scroll_next(graph, el, delta)).collect();
            let movable: Vec<bool> = next.iter().map(Option::is_some).collect();
            if let Some(i) = crate::routing::first_flagged(&movable)
                && let (Some(Some(offset)), Some(&el)) = (next.get(i), path.get(i))
            {
                graph.scroll_to(el, *offset);
                graph.geometry_changed();
            }
        });
    }
    settle();
}

/// Scroll `el` by `delta` if it is a scroll container that can move.
pub(crate) fn scroll_by(graph: &mut graph::Graph, el: El, delta: (f32, f32)) -> bool {
    let Some(next) = scroll_next(graph, el, delta) else { return false };
    // Everything inside the container moved: its content space shifts, and
    // what it shows repaints. Nothing inside needs a new segment.
    graph.scroll_to(el, next);
    graph.geometry_changed();
    true
}

/// Where scrolling `el` by `delta` takes its offset, if it is a scroll
/// container that moves.
fn scroll_next(graph: &graph::Graph, el: El, delta: (f32, f32)) -> Option<(f32, f32)> {
    let scroll = graph.data(el).and_then(|data| data.scroll())?;
    let max = graph.scroll_max(el);
    // A NaN delta (from a host) scrolls nothing; the offsets stay within
    // `[0, max]` (`graph::clamp_offset`) whatever the delta.
    let step = |offset: f32, delta: f32, max: f32| graph::clamp_offset(if delta.is_nan() { offset } else { offset + delta }, max);
    let next = (step(scroll.offset.0, delta.0, max.0), step(scroll.offset.1, delta.1, max.1));
    (next != scroll.offset).then_some(next)
}

/// Focus `el` from assistive technology or the host (keyboard-like: it
/// shows a ring).
pub(crate) fn focus_element(el: El) {
    focus_with(Some(el), true);
}

/// Move focus to `target`, showing a focus ring (focus-visible) when the
/// keyboard moved it.
pub(crate) fn focus(target: Option<El>) {
    focus_with(target, true);
}

/// Whether something has focus, and if so whether it shows a ring.
pub(crate) fn focus_visibility() -> Option<bool> {
    graph::with(|graph| graph.focused.map(|el| graph.data(el).is_some_and(|data| data.state & FOCUS_VISIBLE != 0))).flatten()
}

/// Move focus to `target`; `visible` when the keyboard moved it, so it
/// shows a ring, and not when a pointer press did.
pub(crate) fn focus_with(target: Option<El>, visible: bool) {
    let previous = graph::with(|graph| {
        let previous = graph.focused;
        if let Some(target) = target {
            graph.set_state_bit(target, FOCUS_VISIBLE, visible);
        }
        if previous == target {
            return None;
        }
        if let Some(previous) = previous {
            graph.set_state_bit(previous, FOCUS, false);
            graph.set_state_bit(previous, FOCUS_VISIBLE, false);
            graph.set_focus_within(previous, false);
        }
        if let Some(target) = target {
            graph.set_state_bit(target, FOCUS, true);
            graph.set_focus_within(target, true);
        }
        graph.focused = target;
        Some(previous)
    })
    .flatten();
    let Some(previous) = previous else { return };
    for (el, on) in previous.into_iter().map(|el| (el, false)).chain(target.into_iter().map(|el| (el, true))) {
        if let Some((handlers, _)) = handlers(el) {
            for handler in &handlers.focus {
                handler(on);
            }
        }
    }
}

fn dismiss_outside(hit: Option<El>) {
    let called = call_dismiss(|| {
        graph::with(|graph| {
            // The topmost overlay is the most recently opened one that shows;
            // only it closes, and only for a press outside it
            // (`routing::dismisses`).
            let mut layers = graph.dismissable();
            let count = layers.len();
            let (el, dismiss) = layers.pop()?;
            let inside = hit.is_some_and(|hit| graph.contains(el, hit));
            crate::routing::dismisses(count, inside).then_some(dismiss)
        })
        .flatten()
    });
    if called {
        settle();
    }
}

/// A key went down. It goes to the focused element and its ancestors; an
/// unhandled Tab moves focus, and an unhandled Escape dismisses the topmost
/// overlay.
pub fn key_down(key: Key, modifiers: Modifiers) {
    settle();
    let path = graph::with(|graph| graph.focused.map(|el| graph.path(el)).unwrap_or_else(|| vec![graph.body])).unwrap_or_default();
    let stopped = Cell::new(false);
    dispatch(&path, |el| {
        if let Some((handlers, _)) = handlers(el) {
            for handler in &handlers.key_down {
                deliver(&**handler, KeyEvent { key: key.clone(), modifiers, stopped: Cell::new(false) }, &stopped);
            }
        }
        stopped.get()
    });
    settle();
    if stopped.get() {
        return;
    }
    // The actions bound to the key, from the focused element up (with
    // nothing focused, from the window's content).
    let bound = crate::keymap::actions_for(&key, modifiers);
    if !bound.is_empty() && run_actions(&bound) {
        settle();
        return;
    }
    // Enter and Space on a focused button click it, as in the DOM: the
    // click starts at the button and bubbles.
    let space = key == Key::Space || key == Key::Char(' ');
    if (key == Key::Enter || space) && !modifiers.control && !modifiers.alt && !modifiers.platform {
        let target = graph::with(|graph| graph.focused.filter(|&el| graph.activates(el, space))).flatten();
        if let Some(target) = target {
            click_from(target, modifiers);
            return;
        }
    }
    let kit = |action: crate::keymap::KitAction| bound.contains(&crate::name::intern(&action));
    let (next, previous) = (kit(crate::keymap::KitAction::FocusNext), kit(crate::keymap::KitAction::FocusPrevious));
    if next || previous {
        let next = graph::with(|graph| {
            let order = graph.focus_order();
            if order.is_empty() {
                return None;
            }
            let index = graph.focused.and_then(|el| order.iter().position(|&o| o == el));
            // `routing::tab_visits_all`, `routing::tab_back_undoes`.
            order.get(crate::routing::tab_next(index, order.len(), previous && !next)).copied()
        })
        .flatten();
        focus(next);
        settle();
    } else if kit(crate::keymap::KitAction::Dismiss) && call_dismiss(|| graph::with(|graph| graph.dismissable().pop().map(|(_, dismiss)| dismiss)).flatten()) {
        settle();
    }
}

/// Run `action` as if its keys were pressed: from the focused element up.
pub(crate) fn run_action(action: crate::name::NameId) {
    settle();
    if run_actions(&[action]) {
        settle();
    }
}

/// Run the first handler for one of `bound` (newest binding first) on the
/// focused element or an ancestor, or, with nothing focused, on the
/// window's content and its ancestors. Whether one ran.
fn run_actions(bound: &[crate::name::NameId]) -> bool {
    let path = graph::with(|graph| match graph.focused {
        Some(el) => graph.path(el),
        None => graph.children(graph.body).first().map(|&el| graph.path(el)).unwrap_or_else(|| vec![graph.body]),
    })
    .unwrap_or_default();
    for el in path {
        let Some((handlers, _)) = handlers(el) else { continue };
        for action in bound {
            if let Some((_, handler)) = handlers.actions.iter().find(|(name, _)| name == action) {
                handler();
                return true;
            }
        }
    }
    false
}

/// Text typed on the keyboard, delivered to the focused element.
pub fn type_text(text: &str) {
    settle();
    let path = graph::with(|graph| graph.focused.map(|el| graph.path(el)).unwrap_or_default()).unwrap_or_default();
    // The nearest element with text handlers takes it.
    dispatch(&path, |el| {
        let Some((handlers, _)) = handlers(el) else { return false };
        for handler in &handlers.text {
            handler(text);
        }
        !handlers.text.is_empty()
    });
    settle();
}
