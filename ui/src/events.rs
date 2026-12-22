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
use crate::open_enum;

/// Where a drag that started on an element is (`.on(Drag, ..)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragEvent {
    /// Whether the drag is starting, moving or ending.
    pub phase: DragPhase,
    /// How far the pointer has gone since the press, in pixels.
    pub delta: (f32, f32),
    /// The pointer in window coordinates.
    pub position: (f32, f32),
    /// The modifier keys held.
    pub modifiers: Modifiers,
}

/// A drag's start (the press), a move while the button is held, and its
/// end (the release).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragPhase {
    /// The press that starts the drag.
    Start,
    /// A move while the button is held.
    Move,
    /// The release that ends the drag.
    End,
}

/// Keyboard modifiers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    /// The Shift key.
    pub shift: bool,
    /// The Control key.
    pub control: bool,
    /// The Alt key (Option on macOS).
    pub alt: bool,
    /// Command on macOS, the Windows key elsewhere.
    pub platform: bool,
}

impl Modifiers {
    /// The primary shortcut modifier alone: Command on macOS, Control
    /// elsewhere (what `Shortcut::primary` means here).
    pub fn primary() -> Self {
        if crate::platform::primary_is_command() { Modifiers { platform: true, ..Modifiers::default() } } else { Modifiers { control: true, ..Modifiers::default() } }
    }
}

/// A mouse button.
#[open_enum]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseButton {
    /// The left (primary) button.
    #[default]
    Left,
    /// The right (secondary) button.
    Right,
    /// The middle button or wheel.
    Middle,
}

/// A key.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// A character key: the character it types.
    Char(char),
    /// Enter (Return).
    Enter,
    /// Escape.
    Escape,
    /// Tab.
    Tab,
    /// Backspace.
    Backspace,
    /// Delete (forward delete).
    Delete,
    /// The space bar.
    Space,
    /// The left arrow.
    Left,
    /// The right arrow.
    Right,
    /// The up arrow.
    Up,
    /// The down arrow.
    Down,
    /// Home.
    Home,
    /// End.
    End,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// The Menu (context menu) key.
    ContextMenu,
    /// A function key, F1 to F24.
    F(u8),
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
    /// The button pressed or released.
    pub button: MouseButton,
    /// The modifier keys held.
    pub modifiers: Modifiers,
    /// Whether a button is held, so a move is a drag.
    pub pressed: bool,
    /// Whether a finger made it (a touch), not a mouse or a pen: a text
    /// field shows its touch handles for a finger's selection.
    pub touch: bool,
    pub(crate) accessibility_target: Option<El>,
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
            touch: false,
            accessibility_target: None,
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
    /// The pointer in window coordinates.
    pub position: (f32, f32),
    /// The scroll distance in pixels; positive scrolls down and right.
    pub delta: (f32, f32),
    /// The modifier keys held.
    pub modifiers: Modifiers,
    stopped: Cell<bool>,
}

impl WheelEvent {
    /// Stop the event from reaching the receiver's ancestors.
    pub fn stop_propagation(&self) {
        self.stopped.set(true);
    }
}

/// A key press delivered to the focused element and its ancestors.
#[derive(Clone, Debug)]
pub struct KeyEvent {
    /// The key pressed.
    pub key: Key,
    /// The modifier keys held.
    pub modifiers: Modifiers,
    /// The key is held down and this is its auto-repeat: moves go on (an
    /// arrow through a list), presses and app shortcuts do not happen
    /// again ([`Shortcut::repeating`](crate::keymap::Shortcut::repeating)).
    pub repeat: bool,
    stopped: Cell<bool>,
}

impl KeyEvent {
    /// Stop the event from reaching the receiver's ancestors.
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
    pub(crate) clipboard: Option<Handler<'a, ClipboardRequest>>,
    pub(crate) focus: Vec<Box<dyn Fn(bool) + 'a>>,
    /// Focus came inside it, or left it (it or a descendant has focus).
    pub(crate) focus_within: Vec<Box<dyn Fn(bool) + 'a>>,
    pub(crate) sheet_swipe: Option<Box<SheetSwipe<'a>>>,
    /// A captured press was cancelled before mouse-up.
    pub(crate) drag_cancel: Vec<Box<dyn Fn() + 'a>>,
    /// What it hands a drag that starts on it (`Element::drag_data`).
    pub(crate) drag: Option<Handler<'a, SourceDrag>>,
    /// What it does with data dropped on it (`.on(Dropped, ..)`).
    pub(crate) drop: Vec<Box<dyn Fn(&DropEvent) + 'a>>,
    /// Its default action, for an Enter nothing inside it used
    /// (`.on(Submit, ..)`).
    pub(crate) submit: Vec<Box<dyn Fn() + 'a>>,
    /// Actions it runs (`.on(action, ..)`), by interned name.
    pub(crate) actions: Vec<(crate::name::NameId, Box<dyn Fn() + 'a>)>,
    /// Keys bound while focus is inside it (`.shortcut(..)`), ahead of
    /// the app's keymap.
    pub(crate) shortcuts: Vec<(crate::keymap::Shortcut, crate::name::NameId)>,
    /// App events it listens for (`.on(listen::<E>(), ..)`), by type.
    pub(crate) app: Vec<(core::any::TypeId, Box<dyn Fn(&dyn core::any::Any) + 'a>)>,
    /// Its moves do not hold a finger's press: a touch on it still pans
    /// what scrolls, until a long press keeps it ([`keep_touch`]): a
    /// collection's row that a long press starts dragging.
    pub(crate) pans: bool,
    /// A drag that claims touch only along this axis after the slop.
    pub(crate) touch_drag_axis: Option<crate::a11y::Orientation>,
    /// A tap on this text control focuses it when the gesture ends.
    pub(crate) touch_focus: bool,
    /// A press on it ends, without a click, when the pointer leaves it
    /// (`Element::cancel_press_on_exit`).
    pub(crate) cancel_on_exit: bool,
    /// A pointer press on it does not move focus to it
    /// (`Element::keeps_focus_on_press`).
    pub(crate) keeps_focus: bool,
    /// The group a focus manager moves in (`Element::focus_group`).
    pub(crate) focus_group: bool,
    /// It takes focus as it mounts (`Element::auto_focus`).
    pub(crate) auto_focus: bool,
}

pub(crate) struct SheetSwipe<'a> {
    pub(crate) edge: crate::components::Edge,
    pub(crate) ready: alloc::rc::Rc<Cell<bool>>,
    pub(crate) dismiss: Box<dyn Fn() + 'a>,
}

impl Handlers<'_> {
}

/// An element's handlers for the length of a dispatch: shared, so a handler
/// may remove the element meanwhile.
struct HandlersRef {
    handlers: graph::Held<Handlers<'static>>,
    /// A template's element: its handlers run as its row's meanwhile.
    _row: Option<crate::rx::InRow>,
}

impl core::ops::Deref for HandlersRef {
    type Target = Handlers<'static>;
    fn deref(&self) -> &Handlers<'static> {
        self.handlers.get()
    }
}

/// What a drag carries: text, files (paths), or the app's own value.
#[derive(Clone)]
pub enum DragData {
    /// Plain text.
    Text(String),
    /// Paths: files dragged in from the desktop, or offered by a source.
    Files(Vec<String>),
    /// An app's own payload (a row, a card), shared.
    App(alloc::rc::Rc<dyn core::any::Any>),
}

impl core::fmt::Debug for DragData {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            DragData::Text(t) => write!(f, "Text({t:?})"),
            DragData::Files(p) => write!(f, "Files({p:?})"),
            DragData::App(_) => f.write_str("App(..)"),
        }
    }
}

/// Where a drag source writes its data when a drag starts.
#[derive(Clone, Default)]
pub struct DragSlot(pub(crate) alloc::rc::Rc<core::cell::RefCell<Option<DragData>>>);

impl DragSlot {
    /// Hands `data` to the drag.
    pub fn set(&self, data: DragData) { *self.0.borrow_mut() = Some(data); }
}

/// Sent to the captured source even when a child intercepts bubbled moves.
/// The first move beyond the slop also requests the payload, exactly once.
#[derive(Clone)]
pub(crate) struct SourceDrag {
    pub(crate) start: Option<DragSlot>,
    pub(crate) from: (f32, f32),
    pub(crate) point: (f32, f32),
}

/// Data dropped on an element, and where in the window.
#[derive(Clone, Debug)]
pub struct DropEvent {
    /// What was dropped.
    pub data: DragData,
    /// Read access for files selected by the host. Empty for path-only offers.
    pub handles: Vec<crate::rx::components::FileHandle>,
    /// Where it was dropped, in window coordinates.
    pub position: (f32, f32),
}

/// How far the pointer moves with the button held before a press on a
/// drag source becomes a drag, and a press under `rx::Drag` stops being a
/// click.
pub(crate) const DRAG_SLOP: f32 = 4.0;

/// Drop `data` at window point `(x, y)`: the deepest element there with a
/// drop handler, or its nearest ancestor with one, takes it. For drags the
/// host delivers (files from the desktop) and for drags within the app.
/// Whether one took it.
pub fn drop_data(x: f32, y: f32, data: DragData) -> bool {
    drop_with_handles(x, y, data, Vec::new())
}

pub(crate) fn drop_with_handles(x: f32, y: f32, data: DragData, handles: Vec<crate::rx::components::FileHandle>) -> bool {
    settle();
    let path = graph::with(|graph| graph.hit(x, y).map(|hit| graph.path(hit))).flatten().unwrap_or_default();
    // `path` is deepest first.
    for el in &path {
        if let Some(handlers) = handlers_unplaced(*el) && !handlers.drop.is_empty() {
            for handler in &handlers.drop {
                handler(&DropEvent { data: data.clone(), handles: handles.clone(), position: (x, y) });
            }
            settle();
            return true;
        }
    }
    false
}

fn handlers(el: El) -> Option<(HandlersRef, Bounds)> {
    let (handlers, bounds) = graph::with(|graph| Some((graph.data(el)?.handlers()?, graph.bounds(el)?))).flatten()?;
    TARGET.with(|t| t.set(Some(el)));
    Some((HandlersRef { handlers, _row: row_of(el) }, bounds))
}

/// The template row `el`'s handlers run as, entered.
fn row_of(el: El) -> Option<crate::rx::InRow> {
    graph::with(|graph| graph.data(el)?.extra()?.row).flatten().map(crate::rx::InRow::enter)
}

crate::local::window_local! {
    /// The element whose handlers are being delivered to: where an app
    /// event emitted from one of them starts.
    static TARGET: Cell<Option<El>> = Cell::new(None);
}

/// Delivers `event` to the elements listening for its type, from the
/// element whose handler emitted it up through its ancestors (from a
/// portal, through the element that opened it): the nearest listener, or
/// every one when `E::BUBBLES`.
pub(crate) fn emit<E: crate::rx::AppEvent>(event: E) {
    let Some(from) = TARGET.with(Cell::get) else { return };
    let path = graph::with(|graph| graph.logical_path(from)).unwrap_or_default();
    let ty = core::any::TypeId::of::<E>();
    for el in path {
        let Some(handlers) = handlers_unplaced(el) else { continue };
        let mut heard = false;
        for (t, f) in &handlers.app {
            if *t == ty { f(&event); heard = true; }
        }
        if heard && !E::BUBBLES { break; }
    }
}

/// `el`'s handlers, laid out or not: focus is delivered to an element that
/// took it before its first layout (a dialog's first field).
fn handlers_unplaced(el: El) -> Option<HandlersRef> {
    let handlers = graph::with(|graph| graph.data(el)?.handlers()).flatten()?;
    TARGET.with(|t| t.set(Some(el)));
    Some(HandlersRef { handlers, _row: row_of(el) })
}

#[derive(Clone)]
pub(crate) enum ClipboardRequest {
    Read { cut: bool, out: alloc::rc::Rc<core::cell::RefCell<Option<String>>> },
    Paste(String),
}

/// Sends a host clipboard operation to the focused element, if it
/// registered for clipboard events.
pub(crate) fn clipboard(request: &ClipboardRequest) -> bool {
    settle();
    let focus = graph::with(|g| g.focus.focused.filter(|&el| {
        g.focus_exposed(el) && g.data(el).is_some_and(graph::Graph::takes_focus)
    })).flatten();
    {
        let Some(handlers) = focus.and_then(handlers_unplaced) else { return false };
        let Some(clipboard) = &handlers.clipboard else { return false };
        clipboard(request);
    }
    settle();
    true
}

#[derive(Clone, Copy)]
pub(crate) enum DismissCause {
    OutsidePress(Option<crate::view::ElementRef>),
    Escape,
    Scroll,
}

pub(crate) type DismissHandler = Box<dyn Fn(DismissCause)>;

/// Call the overlay dismiss handler `find` takes from the graph, if any.
fn call_dismiss(cause: DismissCause, find: impl FnOnce() -> Option<graph::Held<DismissHandler>>) -> bool {
    let Some(dismiss) = find() else { return false };
    (dismiss.get())(cause);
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
        touch: TOUCHING.with(Cell::get),
        accessibility_target: None,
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
        let _handling = crate::blame::Handling::new(el);
        (self.0)(el)
    }
}

/// Deliver along `path` in order until a handler stops propagation
/// (`routing::propagate`, verified).
fn dispatch(path: &[El], f: impl FnMut(El) -> bool) {
    crate::routing::propagate(&mut Each(f), path);
}

crate::local::ui_local! {
    // Whether a pointer press is held: between its down and its up.
}

crate::local::window_local! {
    static HELD: Cell<bool> = Cell::new(false);
}

crate::local::window_local! {
    static PRESS: Cell<u64> = Cell::new(0);
    // The last press that did its work as it went down.
    static PRESS_WORKED: Cell<Option<u64>> = const { Cell::new(None) };
}

crate::local::window_local! {
    // The button of the held press.
    static PRESS_BUTTON: Cell<MouseButton> = Cell::new(MouseButton::Left);
    static PRESS_AT: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
}

crate::local::window_local! {
    // The held press became a drag (`rx::Drag`, past `DRAG_SLOP`): its
    // release clicks nothing.
    static DRAGGED: Cell<bool> = Cell::new(false);
}

crate::local::window_local! {
    // The direction of Tab while it delivers focus (true: backwards).
    static TAB_DIRECTION: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Whether the focus being given came from Shift+Tab, moving back: a
/// collection entered that way focuses its last selected item, or its last
/// (React Aria's `useSelectableCollection` on focus).
pub fn tabbing_back() -> bool { TAB_DIRECTION.with(Cell::get) == Some(true) }

pub(crate) fn tabbing() -> bool { TAB_DIRECTION.with(Cell::get).is_some() }

/// The held press is a drag: its release delivers no click (a dragged
/// shape is not also clicked, nor the board under it).
pub(crate) fn press_dragged() { DRAGGED.with(|d| d.set(true)); }

/// The pointer press being held, by number; `None` between presses, and
/// for keyboard and assistive-technology input. An overlay that closes on
/// an outside press records it, so the click that ends the same press on
/// its trigger does not open it again.
pub fn current_press() -> Option<u64> {
    (HELD.with(Cell::get) && !graph::peek(|g| g.pointer.press_cancelled).unwrap_or(false)).then(|| PRESS.with(Cell::get))
}

/// The press held now did its work as it went down, as a list's row selects:
/// where it is let go no longer matters.
pub(crate) fn press_worked() { PRESS_WORKED.with(|worked| worked.set(current_press())); }

/// Whether the press held now did its work as it went down.
pub(crate) fn has_press_worked() -> bool { current_press().is_some_and(|id| PRESS_WORKED.with(Cell::get) == Some(id)) }

/// The overlay above a backdrop handled this press.
pub(crate) fn overlay_handled_press() -> bool {
    current_press().is_some() && graph::peek(|graph| graph.pointer.overlay_handled_press).unwrap_or(false)
}

/// The button of the press being held; `None` between presses.
pub fn held_button() -> Option<MouseButton> {
    HELD.with(Cell::get).then(|| PRESS_BUTTON.with(Cell::get))
}

crate::local::window_local! {
    // Work to settle once the press no longer needs its original layout.
    static AFTER_PRESS: core::cell::RefCell<Vec<(u64, crate::rx::HandlerId<()>)>> = const { core::cell::RefCell::new(Vec::new()) };
}

/// Schedule a scoped handler after the held press releases or cancels.
/// Returns false when there is no pointer press to wait for.
pub(crate) fn after_pointer_press(handler: crate::rx::HandlerId<()>) -> bool {
    let Some(press) = current_press() else { return false };
    AFTER_PRESS.with(|pending| pending.borrow_mut().push((press, handler)));
    true
}

pub(crate) fn settle_finished_presses() {
    AFTER_PRESS.with(|pending| {
        let mut pending = pending.borrow_mut();
        if pending.is_empty() { return; }
        let active = current_press();
        pending.retain(|&(press, handler)| {
            if active == Some(press) { return true; }
            crate::rx::after_settle(handler);
            false
        });
    });
}

/// The pointer moved to `(x, y)` with a button `held` or not, as a real
/// device reports a move. A move with no button held while a press is
/// still held is the release the window never saw (the button let go
/// outside the window): the press is released at `(x, y)` first, which
/// ends its drag without a click elsewhere, and then the pointer moves.
pub fn pointer_move_held(x: f32, y: f32, held: bool, modifiers: Modifiers) {
    if !held {
        if let Some(button) = held_button() {
            pointer_up(x, y, button, modifiers);
        }
    }
    pointer_move(x, y, modifiers);
}

/// What a click at `(x, y)` is for: the nearest element under it with a
/// click handler. One that only takes focus has it from the press already,
/// so where the release lands loses it nothing.
pub(crate) fn click_target(x: f32, y: f32) -> Option<El> {
    let path = graph::with(|graph| graph.hit(x, y).map(|hit| graph.path(hit))).flatten()?;
    path.into_iter().find(|&el| handlers_unplaced(el).is_some_and(|handlers| !handlers.click.is_empty()))
}

/// Whether `el` is a focus group (`Element::focus_group`).
pub(crate) fn is_focus_group(el: El) -> bool { handlers_unplaced(el).is_some_and(|h| h.focus_group) }

/// The pointer moved to `(x, y)`.
pub fn pointer_move(x: f32, y: f32, modifiers: Modifiers) { move_to(x, y, modifiers, true) }

/// Whatever is hovered no longer is: a finger touched the screen (a touch
/// hovers nothing, and ends a mouse's hover).
fn unhover() {
    let Some(left) = graph::with(|graph| {
        let (_, left) = crate::routing::hover_change::<crate::memory::Heap, El>(&graph.pointer.hovered, &[]);
        for &el in &left {
            graph.set_state_bit(el, HOVER, false);
        }
        graph.pointer.hovered = Vec::new();
        left
    }) else {
        return;
    };
    for el in left {
        if let Some((handlers, _)) = handlers(el) {
            for handler in &handlers.hover {
                handler(false);
            }
        }
    }
}

/// The pointer, or a finger pressing (`hover` false: it hovers nothing),
/// moved to `(x, y)`. A press held shows as pressed only while the pointer
/// is over what it pressed, as React Aria's `usePress` (released there, it
/// clicks nothing); on an element that asks, leaving it ends the press.
fn move_to(x: f32, y: f32, modifiers: Modifiers, hover: bool) {
    settle();
    // Past the slop, a press on a drag source starts a drag: the source
    // hands over its data and is marked dragging.
    let motion = graph::with(|graph| {
        let d = graph.pointer.drag.as_ref()?;
        let starting = d.data.is_none();
        if starting && libm::hypotf(x - d.from.0, y - d.from.1) <= DRAG_SLOP { return None; }
        Some((d.source, SourceDrag { start: starting.then(DragSlot::default), from: d.from, point: (x, y) }))
    }).flatten();
    if let Some((source, event)) = motion {
        if let Some(handlers) = handlers_unplaced(source) && let Some(handler) = &handlers.drag {
            handler(&event);
        }
        if let Some(slot) = event.start && let Some(data) = slot.0.borrow_mut().take() {
            graph::with(|graph| {
                if let Some(drag) = &mut graph.pointer.drag && drag.source == source {
                    drag.data = Some(data);
                    graph.set_state_bit(source, graph::DRAGGING, true);
                }
            });
        }
    }
    let Some((hit, pressed)) = graph::with(|graph| {
        graph.pointer.at = Some((x, y));
        let pressed = if graph.pointer.press_cancelled { Vec::new() } else { graph.pointer.pressed.clone() };
        (graph.hit(x, y), pressed)
    }) else {
        return;
    };
    // Hover: the hit element and its ancestors.
    let path = hit.and_then(|hit| graph::with(|graph| graph.path(hit))).unwrap_or_default();
    let mut pressed = pressed;
    if !pressed.is_empty() {
        let exits = pressed.iter().any(|&el| !path.contains(&el) && handlers_unplaced(el).is_some_and(|h| h.cancel_on_exit));
        if exits {
            cancel_press();
            pressed.clear();
        } else {
            graph::with(|graph| for &el in &pressed { graph.set_state_bit(el, ACTIVE, path.contains(&el)); });
        }
    }
    let hovered: &[El] = if hover { &path } else { &[] };
    let Some((entered, left)) = graph::with(|graph| {
        // `routing::hover_notes_alternate`: each element hears enter and
        // leave in turn, and was last told it is hovered exactly when it
        // is on the path.
        let (entered, left) = crate::routing::hover_change::<crate::memory::Heap, El>(&graph.pointer.hovered, hovered);
        for &el in &left {
            graph.set_state_bit(el, HOVER, false);
        }
        for &el in &entered {
            graph.set_state_bit(el, HOVER, true);
        }
        graph.pointer.hovered = hovered.to_vec();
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
    let is_pressed = !pressed.is_empty();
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

/// The pointer left the window. Hover and pressed paint clear. A captured
/// press can resume on re-entry unless its control cancels on exit.
pub fn pointer_leave() {
    settle();
    let pressed = graph::with(|graph| {
        graph.pointer.at = None;
        graph.clear_pointer_press_paint();
        graph.pointer.pressed.clone()
    }).unwrap_or_default();
    if pressed.iter().any(|&el| handlers_unplaced(el).is_some_and(|h| h.cancel_on_exit)) {
        cancel_press();
    }
    unhover();
    settle();
}

/// A button went down at `(x, y)`.
pub fn pointer_down(x: f32, y: f32, button: MouseButton, modifiers: Modifiers) {
    if crate::rx::drag::accessible_dragging() { return; }
    FLING.with(|f| f.borrow_mut().take());
    TOUCHING.with(|t| t.set(false));
    set_focus_modality(crate::focus::Modality::Pointer);
    press(x, y, button, modifiers);
}

crate::local::window_local! {
    static ASSISTIVE_TOUCH: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn assistive_touch_pressed() -> bool {
    pressed_by_touch() && ASSISTIVE_TOUCH.with(Cell::get)
}

/// Whether the latest press was a finger's ([`PointerEvent::touch`]).
pub fn pressed_by_touch() -> bool { TOUCHING.with(Cell::get) }

/// How long a finger rests without moving before its press is a long
/// press (a text field selects the word under it), in milliseconds.
pub const LONG_PRESS_MS: f64 = 500.0;

/// Keeps the current touch for a pointer interaction, such as dragging a
/// slider thumb or extending a long-press selection. Returns whether a
/// finger was down and had yet to start panning.
pub fn keep_touch() -> bool {
    let focus = TOUCH.with(|touch| match touch.borrow_mut().as_mut() {
        Some(t) if !t.panning => { t.keeps = true; Some(t.focus.take()) }
        _ => None,
    });
    if let Some(Some(el)) = focus { focus_touch(el); }
    focus.is_some()
}

fn focus_touch(el: El) {
    if graph::with(|g| g.focus_exposed(el)).unwrap_or(false) { focus_with(Some(el), false); }
}

pub(crate) fn touch_axis_drag_started(el: El) -> bool {
    TOUCH.with(|touch| touch.borrow().as_ref().is_some_and(|t| t.axis_drag_started == Some(el)))
}

/// A press at `(x, y)`, by a mouse button or a finger.
fn press(x: f32, y: f32, button: MouseButton, modifiers: Modifiers) {
    PRESS.with(|press| press.set(press.get().wrapping_add(1)));
    HELD.with(|held| held.set(true));
    PRESS_BUTTON.with(|b| b.set(button));
    PRESS_AT.with(|at| at.set((x, y)));
    DRAGGED.with(|d| d.set(false));
    graph::with(|graph| {
        graph.pointer.at = Some((x, y));
        graph.pointer.press_cancelled = false;
        graph.pointer.overlay_handled_press = false;
    });
    settle();
    let Some(hit) = graph::with(|graph| graph.hit(x, y)) else { return };
    // An overlay with a dismiss handler closes when a primary press is
    // outside it (React Aria's `useInteractOutside`: a right or middle
    // press is not an interaction with the page).
    if matches!(button, MouseButton::Left | MouseButton::Right) && dismiss_outside(hit, button) {
        graph::with(|graph| graph.pointer.overlay_handled_press = true);
    }
    let Some(hit) = graph::with(|graph| graph.hit(x, y)).flatten() else { return };
    let path = graph::with(|graph| graph.path(hit)).unwrap_or_default();
    if pressed_by_touch() {
        TOUCH.with(|touch| if let Some(touch) = touch.borrow_mut().as_mut() { touch.path.clone_from(&path); });
    }
    // Focus the nearest focusable element.
    let focus_target = graph::with(|graph| {
        let focusable: Vec<bool> = path.iter().map(|&el| graph.data(el).is_some_and(graph::Graph::takes_focus)).collect();
        crate::routing::first_flagged(&focusable).and_then(|i| path.get(i).copied())
    })
    .flatten();
    // A press on nothing focusable inside an open modal, menu or list
    // keeps focus where it is: it must not leave them.
    let keep = (focus_target.is_none() && graph::with(|graph| graph.top_modal().is_some() || graph.in_focus_scope(&path)).unwrap_or(false))
        || focus_target.and_then(handlers_unplaced).is_some_and(|h| h.keeps_focus);
    if button == MouseButton::Left && !keep {
        let deferred = focus_target.filter(|&el| pressed_by_touch() && handlers_unplaced(el).is_some_and(|h| h.touch_focus));
        let queued = deferred.is_some_and(|el| TOUCH.with(|touch| {
            let mut touch = touch.borrow_mut();
            if let Some(touch) = touch.as_mut() { touch.focus = Some(el); true }
            else { false }
        }));
        if !queued { focus_with(focus_target, false); }
    }
    graph::with(|graph| {
        for &el in &path {
            graph.set_state_bit(el, ACTIVE, true);
        }
        graph.pointer.pressed = path.clone();
        graph.pointer.drag = None;
    });
    // A press on a drag source (or inside one) may become a drag.
    if button == MouseButton::Left {
        let source = path.iter().rev().copied().find(|&el| handlers_unplaced(el).is_some_and(|h| h.drag.is_some()));
        graph::with(|graph| graph.pointer.drag = source.map(|el| graph::Drag { source: el, from: (x, y), data: None }));
    }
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
    if crate::rx::drag::accessible_dragging() { return; }
    release(x, y, button, modifiers);
    if AFTER_PRESS.with(|pending| !pending.borrow().is_empty()) { settle(); }
}

fn release(x: f32, y: f32, button: MouseButton, modifiers: Modifiers) {
    // The press ends with this release, after its click is delivered.
    struct Release;
    impl Drop for Release {
        fn drop(&mut self) {
            HELD.with(|held| held.set(false));
        }
    }
    let _release = Release;
    settle();
    let Some((pressed, outside, cancelled)) = graph::with(|graph| {
        graph.clear_pointer_press_paint();
        let pressed = core::mem::take(&mut graph.pointer.pressed);
        (pressed, graph.pointer.at.is_none(), graph.pointer.press_cancelled)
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
    if button != MouseButton::Left || cancelled {
        return;
    }
    // A drag in progress drops where it is released, and does not click.
    let dragged = graph::with(|graph| {
        let drag = graph.pointer.drag.take()?;
        graph.set_state_bit(drag.source, graph::DRAGGING, false);
        drag.data
    }).flatten();
    if outside {
        return;
    }
    if let Some(data) = dragged {
        drop_data(x, y, data);
        return;
    }
    if DRAGGED.with(|d| d.replace(false)) {
        return;
    }
    // The clicked elements: those pressed and still under the pointer,
    // deepest first (`routing::clicks_are_pressed_and_released`).
    // A pointer lifted just off what it pressed, its contact area still
    // over it, presses it: a fingertip (the touch slop around it) or a
    // pen's tip is no point.
    let (cw, ch) = CONTACT.with(Cell::get);
    let (sx, sy) = if TOUCHING.with(Cell::get) { (TOUCH_SLOP.max(cw / 2.0), TOUCH_SLOP.max(ch / 2.0)) } else { (cw / 2.0, ch / 2.0) };
    let near = (sx > 0.0 || sy > 0.0) && pressed.first().is_some_and(|el| !path.contains(el)) && pressed.iter().any(|&el| !path.contains(&el)
        && graph::with(|graph| graph.bounds(el)).flatten().is_some_and(|b| x >= b.x - sx && x <= b.right() + sx && y >= b.y - sy && y <= b.bottom() + sy));
    let path = if near { pressed.clone() } else { path };
    let stopped = Cell::new(false);
    let mut clicked = crate::routing::click_targets::<crate::memory::Heap, El>(&pressed, &path);
    // Mounting a menu can place it under the stationary pointer. Only a
    // deliberate movement from the press point can select on release.
    let moved = PRESS_AT.with(|at| {
        let (start_x, start_y) = at.get();
        libm::hypotf(x - start_x, y - start_y) > DRAG_SLOP
    });
    if moved && !pressed_by_touch() && let Some(item) = menu_release_item(&pressed, &path) {
        clicked.insert(0, item);
    }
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

/// A mouse can press a menu trigger or an item, then choose a different
/// item in the same menu tree by releasing over it.
fn menu_release_item(pressed: &[El], path: &[El]) -> Option<El> {
    let &origin = pressed.first()?;
    graph::with(|graph| {
        let declaration = |el| graph.data(el)?.extra()?.semantics.as_deref().map(|s| s.declared);
        let item = path.iter().copied().find(|&el| {
            declaration(el).is_some_and(|s| s.menu_release_item) && graph.focus_exposed(el)
        })?;
        if pressed.contains(&item) { return None; }
        let same_menu = graph.dismissable().iter().any(|&(layer, _)| {
            declaration(layer).is_some_and(|s| s.menu_dismissal.is_some())
                && graph.scope_contains(layer, item)
                && (graph.scope_contains(layer, origin) || graph.data(layer).and_then(|data| data.anchor())
                    .and_then(|anchor| anchor.to).is_some_and(|trigger| pressed.contains(&trigger)))
        });
        same_menu.then_some(item)
    }).flatten()
}

/// A click without a pointer, from `target` up through its ancestors:
/// keyboard and assistive-technology activation.
pub(crate) fn click_from(target: El, modifiers: Modifiers) {
    dispatch_click(target, modifiers, false);
}

fn dispatch_click(target: El, modifiers: Modifiers, accessibility: bool) {
    let path = graph::with(|graph| graph.path(target)).unwrap_or_default();
    let stopped = Cell::new(false);
    dispatch(&path, |el| {
        if let Some((handlers, bounds)) = handlers(el) {
            for handler in &handlers.click {
                let mut event = PointerEvent::synthetic(bounds);
                event.modifiers = modifiers;
                event.accessibility_target = accessibility.then_some(target);
                deliver(&**handler, event, &stopped);
            }
        }
        stopped.get()
    });
    settle();
}

pub(crate) fn a11y_click(target: El) {
    set_focus_modality(crate::focus::Modality::Virtual);
    if crate::rx::drag::activate_accessible(target) {
        if current_press().is_some() { cancel_press(); }
        settle();
    } else {
        dispatch_click(target, Modifiers::default(), true);
    }
}

/// The wheel scrolled by `delta` at `(x, y)`. Scroll containers under the
/// pointer scroll, innermost first, until one can move.
pub fn wheel(x: f32, y: f32, delta: (f32, f32), modifiers: Modifiers) {
    settle();
    let path = path_at(x, y);
    scroll_path(&path, (x, y), delta, modifiers);
}

/// The element under `(x, y)` now and its ancestors, deepest first.
fn path_at(x: f32, y: f32) -> Vec<El> {
    graph::with(|graph| graph.hit(x, y).map(|hit| graph.path(hit))).flatten().unwrap_or_default()
}

/// Scrolls by `delta` along `path` (deepest first): its wheel handlers
/// hear it, then the innermost scroll container on it that can move
/// takes it. A pan and its fling scroll the path they began on, wherever
/// the content under the finger has moved to since.
fn scroll_path(path: &[El], (x, y): (f32, f32), delta: (f32, f32), modifiers: Modifiers) {
    if path.is_empty() { return; }
    let path: Vec<El> = graph::with(|graph| path.iter().copied().filter(|&el| graph.data(el).is_some()).collect()).unwrap_or_default();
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
            if let Some((el, offset)) = path.iter().find_map(|&el| scroll_next(graph, el, delta).map(|o| (el, o))) {
                graph.scroll_to(el, offset);
                graph.geometry_changed();
                // What hangs from something that moved closes.
                return graph.scrolled_away(el);
            }
            Vec::new()
        })
        .unwrap_or_default()
        .into_iter()
        .for_each(|dismiss| (dismiss.get())(DismissCause::Scroll));
    }
    settle();
}

/// Whether a finger moving content by `delta` from over `path` pans
/// something: a scroll container on it that can move that way, or an
/// element that takes wheel input. Over nothing that pans, the finger
/// moves as a pointer does, and the press follows it out and back in.
fn pans(path: &[El], delta: (f32, f32)) -> bool {
    let wheel = path.iter().any(|&el| handlers_unplaced(el).is_some_and(|h| !h.wheel.is_empty()));
    wheel || graph::with(|graph| path.iter().any(|&el| scroll_next(graph, el, delta).is_some())).unwrap_or(false)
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

/// Whether the focused element shows a focus ring: the keyboard moved
/// focus there, not a pointer.
pub(crate) fn focus_is_visible() -> bool {
    graph::with(|graph| graph.focus.focused.and_then(|el| graph.data(el)).is_some_and(|data| data.state & FOCUS_VISIBLE != 0)).unwrap_or(false)
}

fn set_focus_modality(modality: crate::focus::Modality) {
    graph::with(|graph| graph.focus.modality = modality);
}

/// Focus `el` from assistive technology or the host (keyboard-like: it
/// shows a ring).
pub(crate) fn focus_element(el: El) {
    set_focus_modality(crate::focus::Modality::Virtual);
    focus_with(Some(el), true);
}

/// Move focus to `target`, showing a focus ring (focus-visible) when the
/// keyboard moved it.
pub(crate) fn focus(target: Option<El>) {
    focus_with(target, true);
}


/// Move focus to `target`; `visible` when the keyboard moved it, so it
/// shows a ring, and not when a pointer press did.
pub(crate) fn focus_with(target: Option<El>, visible: bool) {
    // App focus requests, accessibility actions and keyboard traversal
    // all respect the active containing scope.
    let clearing = target.is_none();
    let target = graph::with(|g| {
        let target = match target { Some(el) if !g.focus_exposed(el) => g.focus.focused.filter(|&f| g.focus_exposed(f)), other => other };
        match (target, g.containing_scope()) {
            (Some(el), Some(modal)) if !g.scope_contains(modal, el) =>
                g.focus.focused.filter(|&f| g.focus_exposed(f) && g.scope_contains(modal, f)).or_else(|| g.entry_focus(modal)).or(Some(modal)),
            (None, Some(modal)) => g.focus.focused
                .filter(|&f| g.scope_contains(modal, f) && g.focus_exposed(f) && g.data(f).is_some_and(graph::Graph::takes_focus))
                .or_else(|| g.entry_focus(modal)).or(Some(modal)),
            _ => target,
        }
    }).flatten();
    if !crate::rx::drag::allow_accessible_focus(target) { return; }
    let previous = graph::with(|graph| {
        let previous = graph.focus.focused;
        if let Some(target) = target && !(clearing && previous == Some(target)) {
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
        graph.focus.previous = previous;
        graph.focus.focused = target;
        if let Some(target) = target {
            graph.remember_in_landmarks(target);
            graph.remember_in_toolbar(target);
        }
        // Focus from the keyboard or the program scrolls the element into
        // view, as browsers do (`scrollIntoView({block: "nearest"})`),
        // once it is laid out; a click's focus does not move the page.
        if visible && let Some(target) = target {
            graph.after_layout(graph::AfterLayout::Reveal(target));
        }
        Some(previous)
    })
    .flatten();
    let Some(previous) = previous else { return };
    // Focus within: the elements focus left, then those it came into
    // (their common ancestors still have it, and hear nothing).
    let (left, entered) = graph::with(|graph| {
        let was = previous.map(|el| graph.path(el)).unwrap_or_default();
        let now = target.map(|el| graph.path(el)).unwrap_or_default();
        let left: Vec<El> = was.iter().copied().filter(|el| !now.contains(el)).collect();
        let entered: Vec<El> = now.iter().copied().filter(|el| !was.contains(el)).collect();
        (left, entered)
    })
    .unwrap_or_default();
    for (el, on) in previous.into_iter().map(|el| (el, false)).chain(target.into_iter().map(|el| (el, true))) {
        if let Some(handlers) = handlers_unplaced(el) {
            for handler in &handlers.focus {
                handler(on);
            }
        }
    }
    for (el, on) in left.into_iter().map(|el| (el, false)).chain(entered.into_iter().map(|el| (el, true))) {
        if let Some(handlers) = handlers_unplaced(el) {
            for handler in &handlers.focus_within {
                handler(on);
            }
        }
    }
}

fn dismiss_outside(hit: Option<El>, button: MouseButton) -> bool {
    let called = call_dismiss(DismissCause::OutsidePress(hit.map(crate::view::ElementRef)), || {
        graph::with(|graph| {
            // The topmost overlay is the most recently opened one that shows;
            // only it closes, and only for a press outside it
            // (`routing::dismisses`).
            let mut layers = graph.dismissable();
            let count = layers.len();
            let (el, dismiss) = layers.pop()?;
            let menu = |el| graph.data(el)?.extra()?.semantics.as_deref()?.declared.menu_dismissal;
            if let Some(kind) = menu(el) {
                if hit.is_some_and(|hit| graph.scope_contains(el, hit)) { return None; }
                let mut context = kind == crate::a11y::MenuDismissal::Context;
                let mut close = dismiss;
                for (parent, dismiss) in layers.into_iter().rev() {
                    let Some(kind) = menu(parent) else { continue; };
                    if !graph.scope_contains(parent, el) { continue; }
                    context |= kind == crate::a11y::MenuDismissal::Context;
                    if !hit.is_some_and(|hit| graph.scope_contains(parent, hit)) { close = dismiss; }
                }
                return (button == MouseButton::Left || context).then_some(close);
            }
            if button != MouseButton::Left { return None; }
            let inside = hit.is_some_and(|hit| graph.contains(el, hit));
            crate::routing::dismisses(count, inside).then_some(dismiss)
        })
        .flatten()
    });
    if called {
        settle();
    }
    called
}

crate::local::window_local! {
    // The key going down is an auto-repeat of one held.
    static REPEAT: Cell<bool> = const { Cell::new(false) };
    // The key going down is one an input method is composing with.
    static COMPOSING: Cell<bool> = const { Cell::new(false) };
    // The pointer's contact area (width, height) as its host reports it;
    // zero for a mouse.
    static CONTACT: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
}

/// The pointer's contact area for the presses and releases that follow,
/// `(width, height)` in logical pixels, as a host reports it (a pen's or
/// a finger's; a mouse's is zero). A release whose area still covers what
/// it pressed presses it.
pub fn set_contact(width: f32, height: f32) {
    CONTACT.with(|c| c.set((width.max(0.0), height.max(0.0))));
}

/// A key went down while an input method composes text: it is the input
/// method's, so only the shortcuts that ask ([`Shortcut::while_composing`](crate::keymap::Shortcut::while_composing))
/// run.
pub fn key_composing(key: Key, modifiers: Modifiers) {
    COMPOSING.with(|c| c.set(true));
    key_down(key, modifiers);
    COMPOSING.with(|c| c.set(false));
}

/// A key held down repeated: as [`key_down`], but what presses a button
/// or runs a shortcut does not happen again unless it asks to
/// ([`Shortcut::repeating`](crate::keymap::Shortcut::repeating)); moves
/// (arrows, Tab) go on.
pub fn key_repeat(key: Key, modifiers: Modifiers) {
    REPEAT.with(|r| r.set(true));
    key_down(key, modifiers);
    REPEAT.with(|r| r.set(false));
}

/// A key went down. It goes to the focused element and its ancestors; an
/// unhandled Tab moves focus, and an unhandled Escape dismisses the topmost
/// overlay.
pub fn key_down(key: Key, modifiers: Modifiers) {
    let repeat = REPEAT.with(Cell::get);
    settle();
    // Consume Escape before an enclosing dialog or shortcut can see it.
    if key == Key::Escape && current_press().is_some()
        && (DRAGGED.with(Cell::get) || graph::peek(|g| g.pointer.drag.as_ref().is_some_and(|d| d.data.is_some())).unwrap_or(false))
    {
        pointer_cancel();
        return;
    }
    let path = graph::with(|graph| graph.focus.focused.map(|el| graph.path(el)).unwrap_or_else(|| vec![graph.body])).unwrap_or_default();
    let primary_is_command = crate::platform::platform().primary_is_command();
    if COMPOSING.with(Cell::get) {
        let mut bound: Vec<crate::name::NameId> = Vec::new();
        for &el in &path {
            let Some((handlers, _)) = handlers(el) else { continue };
            bound.extend(handlers.shortcuts.iter().rev().filter(|(shortcut, _)| shortcut.composes() && shortcut.matches(&key, modifiers, primary_is_command) && (!repeat || shortcut.repeats())).map(|(_, action)| *action));
        }
        if !bound.is_empty() && run_actions(&bound) { settle(); }
        return;
    }
    // A key (not a shortcut chord) after a pointer focused the element:
    // the keyboard is in use, so it shows its ring (React Aria's modality).
    if !modifiers.control && !modifiers.platform && !(modifiers.alt && !primary_is_command) {
        set_focus_modality(crate::focus::Modality::Keyboard);
        graph::with(|graph| if let Some(el) = graph.focus.focused { graph.set_state_bit(el, FOCUS_VISIBLE, true); });
    }
    let stopped = Cell::new(false);
    dispatch(&path, |el| {
        if let Some((handlers, _)) = handlers(el) {
            for handler in &handlers.key_down {
                deliver(&**handler, KeyEvent { key: key.clone(), modifiers, repeat, stopped: Cell::new(false) }, &stopped);
            }
        }
        stopped.get()
    });
    settle();
    if stopped.get() {
        return;
    }
    // The actions bound to the key: first those the elements from the
    // focused one up bind (nearest first, newest first on each), then the
    // app's keymap. Each runs from the focused element up (with nothing
    // focused, from the window's content).
    let mut bound: Vec<crate::name::NameId> = Vec::new();
    for &el in &path {
        let Some((handlers, _)) = handlers(el) else { continue };
        bound.extend(handlers.shortcuts.iter().rev().filter(|(shortcut, _)| shortcut.matches(&key, modifiers, primary_is_command) && (!repeat || shortcut.repeats())).map(|(_, action)| *action));
    }
    bound.extend(crate::keymap::actions_for_press(&key, modifiers, repeat));
    if !bound.is_empty() && run_actions(&bound) {
        settle();
        return;
    }
    // Enter and Space on a focused button click it, as in the DOM: the
    // click starts at the button and bubbles.
    let space = key == Key::Space || key == Key::Char(' ');
    if (key == Key::Enter || space) && !modifiers.control && !modifiers.alt && !modifiers.platform && !repeat {
        let target = graph::with(|graph| graph.focus.focused.filter(|&el| graph.activates(el, space))).flatten();
        if let Some(target) = target {
            click_from(target, modifiers);
            return;
        }
        // An Enter nothing used: the nearest default action from the
        // focused element up (a dialog's submit).
        if key == Key::Enter && submit_along(&path) {
            settle();
            return;
        }
    }
    let kit = |action: crate::keymap::KitAction| bound.contains(&crate::name::intern(&action));
    let (next, previous) = (kit(crate::keymap::KitAction::FocusNext), kit(crate::keymap::KitAction::FocusPrevious));
    if next || previous {
        let back = previous && !next;
        let next = graph::with(|graph| graph.next_tab_focus(back)).flatten();
        TAB_DIRECTION.with(|b| b.set(Some(back)));
        focus(next);
        settle();
        TAB_DIRECTION.with(|b| b.set(None));
    } else if kit(crate::keymap::KitAction::NextLandmark) || kit(crate::keymap::KitAction::PreviousLandmark) {
        crate::focus::landmark(kit(crate::keymap::KitAction::NextLandmark));
    } else if kit(crate::keymap::KitAction::MainLandmark) {
        crate::focus::main_landmark();
    } else if kit(crate::keymap::KitAction::Dismiss) && call_dismiss(DismissCause::Escape, || graph::with(|graph| graph.dismissable().pop().map(|(_, dismiss)| dismiss)).flatten()) {
        settle();
    } else {
        // An arrow nothing used, inside an arrow-navigation region: focus
        // moves to the nearest focusable element that way.
        let direction = [
            (crate::keymap::KitAction::Left, (-1.0, 0.0)),
            (crate::keymap::KitAction::Right, (1.0, 0.0)),
            (crate::keymap::KitAction::Up, (0.0, -1.0)),
            (crate::keymap::KitAction::Down, (0.0, 1.0)),
        ].into_iter().find(|(action, _)| kit(*action)).map(|(_, d)| d);
        if let Some(direction) = direction {
            let next = graph::with(|graph| graph.spatial_next(direction)).flatten();
            if next.is_some() {
                focus(next);
                settle();
            }
        }
    }
}


/// Run the first handler for one of `bound` (newest binding first) on the
/// focused element or an ancestor, else on the window's content and its
/// ancestors. Whether one ran.
pub(crate) fn run_actions(bound: &[crate::name::NameId]) -> bool { run_actions_from(None, bound) }

/// [`run_actions`], from `from` up (a mounted element) instead of the
/// focused element.
pub(crate) fn run_actions_from(from: Option<El>, bound: &[crate::name::NameId]) -> bool {
    // From where it was asked for up; then, unheard (focus in an overlay,
    // or nowhere), from the window's root content.
    let (start, root) = graph::with(|graph| {
        let root = graph.children(graph.body).first().map(|&el| graph.path(el)).unwrap_or_else(|| vec![graph.body]);
        (from.or(graph.focus.focused).map(|el| graph.path(el)), root)
    })
    .unwrap_or_default();
    let run_local = |names: &[crate::name::NameId]| {
        !names.is_empty() && start.iter().chain(core::iter::once(&root)).any(|path| run_on(path, names))
    };
    // Preserve shortcut priority. A scoped binding ahead of a window
    // command gets the first chance, even when both use the same key.
    let mut first = 0;
    for (i, &name) in bound.iter().enumerate() {
        if let Some(handler) = crate::rx::authorized_handler(name) {
            if run_local(&bound[first..i]) || handler() { return true; }
            first = i + 1;
        }
    }
    run_local(&bound[first..])
}

/// Runs the first of `bound` that an element of `path` handles, nearest
/// first.
fn run_on(path: &[crate::graph::El], bound: &[crate::name::NameId]) -> bool {
    for &el in path {
        let Some((handlers, _)) = handlers(el) else { continue };
        for action in bound {
            if !crate::rx::enabled_now(*action) { continue; }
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
    let path = graph::with(|graph| graph.focus.focused.map(|el| graph.path(el)).unwrap_or_default()).unwrap_or_default();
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


/// A finger on the screen: where it went down and is now, whether it is
/// panning (scrolling what is under it) or pressing, and its recent
/// positions with their times (milliseconds), for the fling.
struct Touch {
    start: (f32, f32),
    /// Focus deferred until a text control gets a tap or claims the touch.
    focus: Option<El>,
    /// What it pans: the element under where it went down, with its
    /// ancestors. The content moves under the finger as it pans, so the
    /// path is captured before the gesture can change the layout.
    path: Vec<El>,
    last: (f32, f32),
    panning: bool,
    /// The pressed element drags with moves (a slider, a text field's
    /// selection): the touch stays a press.
    keeps: bool,
    axis_drag: Option<(El, crate::a11y::Orientation)>,
    axis_drag_started: Option<El>,
    /// A sheet that was fully shown when the touch began.
    sheet: Option<El>,
    samples: Vec<(f64, f32, f32)>,
}

/// Scrolling that goes on after a pan ends. Sample cumulative distance at
/// the frame timestamp so a late frame does not change the travel.
struct Fling {
    at: (f32, f32),
    /// What it scrolls: its pan's (`Touch::path`).
    path: Vec<El>,
    distance: (f64, f64),
    duration: f64,
    elapsed: f64,
    progress: f64,
}

impl Fling {
    fn new(touch: Touch, velocity: (f32, f32)) -> Option<Self> {
        // Chromium's Android MobileScroller uses a 160 dpi reference,
        // gravity, a tuning coefficient of .84 and scroll friction of .015.
        // Velocity here is in logical pixels per millisecond (DIP/ms).
        const RESISTANCE: f64 = 9.80665 * 39.37 * 160.0 * 0.84 * 0.015;
        const DECELERATION_RATE: f64 = 2.3582018;
        const INFLECTION: f64 = 0.35;
        let speed = libm::hypot(velocity.0 as f64, velocity.1 as f64);
        if !speed.is_finite() || speed < 0.05 { return None; }
        let ratio = INFLECTION * speed * 1000.0 / RESISTANCE;
        let duration = 1000.0 * libm::pow(ratio, 1.0 / (DECELERATION_RATE - 1.0));
        let travel = INFLECTION * duration;
        Some(Self {
            at: touch.last,
            path: touch.path,
            distance: (velocity.0 as f64 * travel, velocity.1 as f64 * travel),
            duration,
            elapsed: 0.0,
            progress: 0.0,
        })
    }

    fn advance(&mut self, ms: f64) -> ((f32, f32), bool) {
        self.elapsed = (self.elapsed + ms).min(self.duration);
        let t = self.elapsed / self.duration;
        // Invert the time axis of the cubic Bézier with control points
        // (.175, .5) and (.35, 1). The matching ordinate is the fraction
        // of the total distance traveled. The curve ends at zero speed.
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..20 {
            let u = (lo + hi) * 0.5;
            let v = 1.0 - u;
            let time = 3.0 * u * v * (0.175 * v + 0.35 * u) + u * u * u;
            if time < t { lo = u; } else { hi = u; }
        }
        let u = (lo + hi) * 0.5;
        let progress = u * (1.5 - 0.5 * u * u);
        let remaining = (1.0 - progress) * self.distance.0.abs().max(self.distance.1.abs());
        let done = t == 1.0 || remaining <= 0.1;
        let progress = if done { 1.0 } else { progress };
        let step = progress - core::mem::replace(&mut self.progress, progress);
        (((step * self.distance.0) as f32, (step * self.distance.1) as f32), done)
    }
}

crate::local::window_local! {
    static FLING: core::cell::RefCell<Option<Fling>> = const { core::cell::RefCell::new(None) };
}

crate::local::window_local! {
    static TOUCH: core::cell::RefCell<Option<Touch>> = const { core::cell::RefCell::new(None) };
    // Whether the latest press was a finger's: pointer events say so until
    // a mouse presses.
    static TOUCHING: Cell<bool> = const { Cell::new(false) };
}

/// How far (logical pixels) a finger moves before its press becomes a pan.
pub const TOUCH_SLOP: f32 = 8.0;

/// A finger went down at `(x, y)` at time `t` (milliseconds): a press, as
/// a button's, until it moves past `TOUCH_SLOP`. It stops a fling.
pub fn touch_down(x: f32, y: f32, t: f64) {
    touch_down_with(x, y, t, false);
}

pub(crate) fn assistive_touch_down(x: f32, y: f32, t: f64) {
    touch_down_with(x, y, t, true);
}

fn touch_down_with(x: f32, y: f32, t: f64, assistive: bool) {
    if crate::rx::drag::accessible_dragging() { return; }
    ASSISTIVE_TOUCH.with(|touch| touch.set(assistive));
    FLING.with(|f| f.borrow_mut().take());
    TOUCHING.with(|t| t.set(true));
    set_focus_modality(crate::focus::Modality::Pointer);
    settle();
    unhover();
    TOUCH.with(|touch| *touch.borrow_mut() = Some(Touch {
        start: (x, y), last: (x, y), panning: false, keeps: false, axis_drag: None, axis_drag_started: None,
        sheet: None, focus: None, samples: vec![(t, x, y)], path: Vec::new(),
    }));
    press(x, y, MouseButton::Left, Modifiers::default());
    let pressed = graph::with(|graph| graph.pointer.pressed.clone()).unwrap_or_default();
    let keeps = pressed.iter().any(|&el| handlers(el).is_some_and(|(h, _)| !h.mouse_move.is_empty() && !h.pans));
    let axis_drag = pressed.iter().find_map(|&el| handlers_unplaced(el)?.touch_drag_axis.map(|axis| (el, axis)));
    let sheet = pressed.into_iter().find(|&el| handlers_unplaced(el).is_some_and(|h| h.sheet_swipe.as_ref().is_some_and(|s| s.ready.get())));
    TOUCH.with(|touch| {
        if let Some(touch) = touch.borrow_mut().as_mut() {
            touch.keeps |= keeps;
            if !touch.keeps { touch.sheet = sheet; touch.axis_drag = axis_drag; }
        }
    });
}

/// The browser confirmed a native drag from an assistive touch. A
/// selection hold or a pan has no pending drag to start.
pub(crate) fn assistive_touch_drag() {
    settle();
    let Some(press) = current_press().filter(|_| assistive_touch_pressed()) else { return; };
    if crate::rx::drag::start_assistive_touch(press) {
        set_focus_modality(crate::focus::Modality::Virtual);
        cancel_press();
    }
}

/// The finger moved to `(x, y)` at time `t`. Past the slop it pans: the
/// press is let go without a click, and the content under where it went
/// down scrolls with it (as the wheel routes: the innermost scroll
/// container that can move).
pub fn touch_move(x: f32, y: f32, t: f64) {
    let step = TOUCH.with(|touch| {
        let mut touch = touch.borrow_mut();
        let touch = touch.as_mut()?;
        let delta = (touch.start.0 - x, touch.start.1 - y);
        let far = libm::hypotf(delta.0, delta.1) > TOUCH_SLOP;
        if !touch.panning && !touch.keeps && far && let Some((el, axis)) = touch.axis_drag.take() {
            let vertical = delta.1.abs() > delta.0.abs();
            if vertical == (axis == crate::a11y::Orientation::Vertical) {
                touch.axis_drag_started = Some(el);
                touch.keeps = true;
            }
        }
        let starts = !touch.panning && !touch.keeps && far && pans(&touch.path, delta);
        if starts { touch.panning = true; }
        // A pan that starts catches up from where the finger went down, so
        // the content stays under it.
        let from = if starts { touch.start } else { touch.last };
        let delta = (from.0 - x, from.1 - y);
        touch.last = (x, y);
        touch.samples.push((t, x, y));
        if touch.samples.len() > 8 {
            touch.samples.remove(0);
        }
        Some(touch.panning.then(|| (starts, delta, touch.path.clone())))
    });
    match step {
        Some(Some((starts, delta, path))) => {
            if starts {
                cancel_press();
            }
            settle();
            scroll_path(&path, (x, y), delta, Modifiers::default());
        }
        Some(None) => move_to(x, y, Modifiers::default(), false),
        None => {}
    }
}

/// The finger lifted at `(x, y)` at time `t`: a press releases (and may
/// click); a pan flings on at the finger's last speed.
pub fn touch_up(x: f32, y: f32, t: f64) {
    let Some(touch) = TOUCH.with(|touch| touch.borrow_mut().take()) else { return };
    if !touch.panning {
        if !finish_sheet_swipe(&touch, x, y) {
            if let Some(el) = touch.focus && current_press().is_some() {
                let distance = libm::hypotf(x - touch.start.0, y - touch.start.1);
                if distance <= TOUCH_SLOP && path_at(x, y).contains(&el) { focus_touch(el); }
            }
            pointer_up(x, y, MouseButton::Left, Modifiers::default());
        }
        return;
    }
    fling_on(touch, t);
}

/// Scroll and drag capture have the first claim to a touch. A remaining
/// outward swipe consumes the press so it cannot also click a control.
fn finish_sheet_swipe(touch: &Touch, x: f32, y: f32) -> bool {
    use crate::components::Edge;
    let Some(sheet) = touch.sheet.filter(|_| !touch.keeps) else { return false };
    let captured = graph::with(|graph| !graph.pointer.press_cancelled
        && graph.pointer.pressed.contains(&sheet)
        && graph.pointer.drag.as_ref().is_none_or(|drag| drag.data.is_none())
        && graph.focus_exposed(sheet)
        && graph.top_modal().is_some_and(|modal| graph.scope_contains(modal, sheet))).unwrap_or(false);
    if !captured { return false; }
    let Some((handlers, bounds)) = handlers(sheet) else { return false };
    let Some(swipe) = handlers.sheet_swipe.as_ref().filter(|swipe| swipe.ready.get()) else { return false };
    let (dx, dy) = (x - touch.start.0, y - touch.start.1);
    let (outward, across, extent) = match swipe.edge {
        Edge::Left => (-dx, dy, bounds.width),
        Edge::Right => (dx, dy, bounds.width),
        Edge::Top => (-dy, dx, bounds.height),
        Edge::Bottom => (dy, dx, bounds.height),
    };
    if outward <= TOUCH_SLOP || outward <= across.abs() { return false; }
    cancel_press();
    if outward >= (extent * 0.3).clamp(48.0, 120.0) {
        TARGET.with(|target| target.set(Some(sheet)));
        (swipe.dismiss)();
        settle();
    }
    true
}

/// A pan's content coasts on at the finger's speed over the last 100 ms
/// before `t`.
fn fling_on(touch: Touch, t: f64) {
    if crate::motion::reduced_motion() { return; }
    let mut recent = touch.samples.iter().filter(|s| (0.0..=100.0).contains(&(t - s.0)));
    if let (Some(first), Some(last)) = (recent.next(), recent.next_back()) {
        let dt = (t - first.0) as f32;
        if dt > 0.0 && t - last.0 <= 40.0 {
            let axis = |from: f32, to: f32| ((from - to) / dt).clamp(-8.0, 8.0);
            let velocity = (axis(first.1, last.1), axis(first.2, last.2));
            FLING.with(|f| *f.borrow_mut() = Fling::new(touch, velocity));
        }
    }
}

/// The touch was taken away (the browser's own gesture) at time `t`:
/// nothing clicks; a pan under way coasts on as if the finger lifted
/// where it last was.
pub fn touch_cancel(t: f64) {
    let Some(touch) = TOUCH.with(|touch| touch.borrow_mut().take()) else { return };
    if touch.panning {
        fling_on(touch, t);
    } else {
        cancel_press();
    }
}

/// The press held is taken away (the host's `pointercancel` for a mouse
/// or a pen, a finger's touch cancel): it ends without a click.
pub fn pointer_cancel() {
    if TOUCH.with(|touch| touch.borrow().is_some()) {
        touch_cancel(crate::tasks::now());
        return;
    }
    cancel_press();
}

/// Let go of the press without a click or a release handler: a pan took
/// the touch over, the pointer left an element that ends its press then,
/// or the host cancelled it.
fn cancel_press() {
    let pressed = graph::with(|graph| {
        graph.cancel_pointer_interaction();
        core::mem::take(&mut graph.pointer.pressed)
    }).unwrap_or_default();
    HELD.with(|held| held.set(false));
    // Clear capture before invoking user code. A nested cancellation or the
    // eventual physical release must never replay an end or commit a drop.
    for el in pressed.into_iter().rev() {
        if let Some(h) = handlers_unplaced(el) {
            for cancel in &h.drag_cancel { cancel(); }
        }
    }
    crate::rx::drag::cancel_pointer_drag();
    settle();
}

/// Advance a fling by `ms`: scroll by its speed, which decays, until it
/// stops or the content cannot move further.
pub(crate) fn fling(ms: f64) {
    if !ms.is_finite() || ms <= 0.0 { return; }
    let Some((at, path, delta)) = FLING.with(|state| {
        let mut state = state.borrow_mut();
        let fling = state.as_mut()?;
        let (delta, done) = fling.advance(ms);
        let step = (fling.at, fling.path.clone(), delta);
        if done { *state = None; }
        Some(step)
    }) else { return };
    if delta == (0.0, 0.0) { return; }
    let before = graph::with(|graph| graph.scroll_offsets_hash()).unwrap_or(0);
    scroll_path(&path, at, delta, Modifiers::default());
    let moved = graph::with(|graph| graph.scroll_offsets_hash()).unwrap_or(0) != before;
    if !moved && libm::hypotf(delta.0, delta.1) >= 0.5 {
        FLING.with(|f| *f.borrow_mut() = None);
    }
}

/// Whether a fling is under way (frames must keep coming).
pub fn flinging() -> bool {
    FLING.with(|f| f.borrow().is_some())
}

/// Runs the first default action (`.on(Submit, ..)`) along `path`, the
/// nearest element first. Whether one ran.
fn submit_along(path: &[El]) -> bool {
    for &el in path {
        let Some((handlers, _)) = handlers(el) else { continue };
        if let Some(submit) = handlers.submit.first() {
            submit();
            return true;
        }
    }
    false
}

/// Runs the nearest default action from `el` up: a submit button's form.
pub(crate) fn submit_at(el: El) {
    let path = graph::with(|graph| graph.logical_path(el)).unwrap_or_default();
    if submit_along(&path) { settle(); }
}
