//! One input vocabulary for everything that drives a UI (`ui/docs/design/REDESIGN.md`
//! 3.8): what a user does at a target (`click:#Page::Tasks`), and what a
//! device sends at a point (`down:12,30:left`, `wheel:12,30:0,40`,
//! `compose:に`). Every host translates its events into it and every test
//! driver produces it: a [`Host`] takes one [`Input`] at a time
//! ([`Host::send`]). An `Input` has a text form that [`Input::parse`] reads
//! and `Display` writes, so a session recorded in one host
//! ([`Recorder`]) replays in another ([`replay`]): a bug met in the
//! browser, replayed in a native test.
//!
//! [`Harness`]: crate::app::Harness

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::app::Target;
use crate::events::{Key, Modifiers, MouseButton};
use alloc::borrow::Cow;
use core::fmt;

/// One thing a user does.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Input<'a> {
    /// A click on the element at a target.
    Click(Target<'a>),
    /// Activates a control through its accessibility action.
    A11yActivate(Target<'a>),
    /// Moves focus through the accessibility API.
    A11yFocus(Target<'a>),
    /// A touch screen reader's long press followed by a browser dragstart.
    AssistiveLongPress(Target<'a>),
    /// A right click on the element at a target.
    RightClick(Target<'a>),
    /// A click with Shift held, on the element at a target.
    ShiftClick(Target<'a>),
    /// The pointer resting on the element at a target.
    Hover(Target<'a>),
    /// The pointer moves to a target with the given modifiers held.
    HoverWithModifiers(Target<'a>, Modifiers),
    /// A key, with modifiers held.
    Press(Key, Modifiers),
    /// Text typed into the focused element.
    Type(Cow<'a, str>),
    /// Scroll the element at a target by pixels (down is positive).
    Scroll(Target<'a>, f32),
    /// Let time pass, in milliseconds.
    Wait(f64),
    /// Resize the window.
    Resize(f32, f32),
    /// The pointer moving to a window point.
    PointerMove {
        /// Window x, in pixels.
        x: f32,
        /// Window y, in pixels.
        y: f32,
        /// Modifier keys held.
        modifiers: Modifiers,
    },
    /// The pointer left the window: nothing under it is hovered (`leave`).
    PointerLeave,
    /// A button going down at a point.
    PointerDown {
        /// Window x, in pixels.
        x: f32,
        /// Window y, in pixels.
        y: f32,
        /// Which button.
        button: MouseButton,
        /// Modifier keys held.
        modifiers: Modifiers,
    },
    /// A button coming up at a point.
    PointerUp {
        /// Window x, in pixels.
        x: f32,
        /// Window y, in pixels.
        y: f32,
        /// Which button.
        button: MouseButton,
        /// Modifier keys held.
        modifiers: Modifiers,
    },
    /// The wheel turning at a point, by pixels (down and right positive).
    Wheel {
        /// Window x, in pixels.
        x: f32,
        /// Window y, in pixels.
        y: f32,
        /// Horizontal distance, in pixels (right is positive).
        dx: f32,
        /// Vertical distance, in pixels (down is positive).
        dy: f32,
        /// Modifier keys held.
        modifiers: Modifiers,
    },
    /// A finger on the screen at a point, at a time in milliseconds.
    Touch {
        /// Where the touch is in its life.
        phase: TouchPhase,
        /// Window x, in pixels.
        x: f32,
        /// Window y, in pixels.
        y: f32,
        /// When it happened, in milliseconds.
        t: f64,
    },
    /// Text an input method is composing (shown, not yet committed).
    Compose(Cow<'a, str>),
    /// Text an input method committed.
    Commit(Cow<'a, str>),
    /// Text pasted into the focused element.
    Paste(Cow<'a, str>),
    /// The platform's text input replaced UTF-16 positions `start..end` of
    /// the focused field's text (an input method's word, an
    /// autocorrection, dictation), the selection then at `selection` of
    /// the new text or after `text` (`crate::editing::replace`).
    ReplaceText {
        /// Where the replaced text starts, in UTF-16 code units.
        start: usize,
        /// Where it ends, in UTF-16 code units.
        end: usize,
        /// The text put there.
        text: Cow<'a, str>,
        /// The anchor and caret after, in UTF-16 code units of the new text.
        selection: Option<(usize, usize)>,
    },
    /// A finger's tap on the element at a target.
    Tap(Target<'a>),
    /// A finger resting on the element at a target past a long press
    /// ([`LONG_PRESS_MS`](crate::events::LONG_PRESS_MS)), then lifting.
    LongPress(Target<'a>),
    /// A finger going down on the element at a target, moving by `dx`,
    /// `dy` pixels, and lifting (a selection handle dragged).
    TouchDrag(Target<'a>, f32, f32),
    /// An input method underlines parts of what it composes in the focused
    /// field (`crate::editing::mark_composition`).
    MarkComposition(Vec<crate::editing::CompositionMark>),
    /// The platform's text input selected UTF-16 positions `anchor` to
    /// `caret` of the focused field (a selection handle dragged).
    SelectText {
        /// Where the selection starts, in UTF-16 code units.
        anchor: usize,
        /// Its moving end, in UTF-16 code units.
        caret: usize,
    },
    /// Preview an external file drag and assert the operation it offers.
    FileDragPreview(Target<'a>, Vec<String>, crate::rx::collection::dnd::DropOperation),
    /// Files dropped at a point, by path.
    DropFiles {
        /// Window x, in pixels.
        x: f32,
        /// Window y, in pixels.
        y: f32,
        /// The dropped files' paths.
        paths: Vec<String>,
    },
    /// A press on the element at `from`, dragged to `to` (at its `edge`)
    /// and released there: by the mouse, or by a finger after a long press
    /// (`touch`). With `hold`, the press stays down at `to` until a
    /// [`Release`](Input::Release).
    DragTo {
        /// Where the press starts.
        from: Target<'a>,
        /// Where it goes.
        to: Target<'a>,
        /// Which part of `to`.
        edge: Edge,
        /// By a finger, after a long press.
        touch: bool,
        /// Kept held at `to`.
        hold: bool,
    },
    /// The press held lifts where the pointer is.
    Release,
    /// The pointer press lifts with the given modifiers held.
    ReleaseWithModifiers(Modifiers),
    /// The mouse's main button going down on the element at a target, and
    /// held until a [`Release`](Input::Release) (moves meanwhile with
    /// `hover:`).
    Hold(Target<'a>),
    /// A finger going down on the element at a target, and resting there
    /// until a [`Release`](Input::Release).
    TouchHold(Target<'a>),
    /// The press held lifts just below the element at a target (four
    /// pixels past its bottom edge), without moving there first: a
    /// fingertip's contact that lands off its edge.
    LiftNear(Target<'a>),
    /// The host takes the press held away (`pointercancel`): it ends
    /// without a click.
    Cancel,
    /// A key held down repeating, with modifiers held.
    Repeat(Key, Modifiers),
    /// A key down while an input method composes text.
    Composing(Key, Modifiers),
    /// The pointer's contact area for what follows, width and height.
    Contact(f32, f32),
    /// The finger held moves to the element at a target.
    TouchMove(Target<'a>),
    /// The window is deactivated (`false`: another tab or window is
    /// in front) or activated again.
    Window(bool),
    /// Focus leaves the app's elements (the page's own `blur()`): nothing
    /// has it.
    Blur,
    /// The platform's copy of the focused field's selection (`copy`).
    Copy,
    /// The platform's cut of it (`cut`).
    Cut,
    /// Files dropped on the element at a target, at its `edge`.
    DropOn(Target<'a>, Edge, Vec<String>),
}

/// Which part of an element a drag goes to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Edge {
    /// Its middle.
    #[default]
    Center,
    /// Just inside its top edge.
    Top,
    /// Just inside its bottom edge.
    Bottom,
    /// Just inside its left edge.
    Left,
    /// Just inside its right edge.
    Right,
}

impl Edge {
    pub(crate) fn point(self, b: crate::paint::Bounds, (x, y): (f32, f32)) -> (f32, f32) {
        match self {
            Edge::Center => (x, y),
            Edge::Top => (x, b.y + 2.0),
            Edge::Bottom => (x, b.bottom() - 2.0),
            Edge::Left => (b.x + 2.0, y),
            Edge::Right => (b.right() - 2.0, y),
        }
    }
}

/// A target with an edge after it: `TARGET @top`.
fn edged(text: &str) -> (Target<'_>, Edge) {
    let text = text.trim();
    if let Some(t) = text.strip_suffix(" @top") { return (target(t.trim()), Edge::Top); }
    if let Some(t) = text.strip_suffix(" @bottom") { return (target(t.trim()), Edge::Bottom); }
    if let Some(t) = text.strip_suffix(" @left") { return (target(t.trim()), Edge::Left); }
    if let Some(t) = text.strip_suffix(" @right") { return (target(t.trim()), Edge::Right); }
    (target(text), Edge::Center)
}

/// Where a touch is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    /// The finger touched down.
    Start,
    /// The finger moved.
    Move,
    /// The finger lifted.
    End,
    /// The system took the touch away, such as for a gesture.
    Cancel,
}

/// What takes [`Input`]: a test harness, the web host, the desktop
/// runner. Each translates its own events into `Input` and nothing else,
/// so anything one host can be driven by drives the others.
pub trait Host {
    /// Does `input`; an input naming a target that matches no element does
    /// nothing, and says which.
    fn send(&mut self, input: Input<'_>) -> Result<(), String>;
    /// The window's accessible tree now.
    fn semantics(&self) -> Vec<crate::a11y::A11yNode>;
}

impl Input<'_> {
    /// Decide before delivery, while the receiving field still has focus.
    /// Suppress individual printable keys as well as bulk edits.
    pub(crate) fn recording(&self, host: &impl Host) -> Option<String> {
        let writes_text = matches!(self,
            Self::Type(_) | Self::Compose(_) | Self::Commit(_) | Self::Paste(_) | Self::ReplaceText { .. }
            | Self::Press(Key::Char(_) | Key::Space, _) | Self::Repeat(Key::Char(_) | Key::Space, _)
            | Self::Composing(_, _));
        if writes_text && host.semantics().iter().any(|n| n.focused && n.password.is_some()) {
            return None;
        }
        Some(self.to_string())
    }
}

/// A session to [`replay`] elsewhere. Password edits are deliberately
/// omitted. Supply a test credential separately if replay needs one.
pub struct Recorder<H> {
    host: H,
    lines: Vec<String>,
}

impl<H: Host> Recorder<H> {
    /// Records what is sent to `host`.
    pub fn new(host: H) -> Self { Recorder { host, lines: Vec::new() } }
    /// The inputs sent so far, one text line each.
    pub fn lines(&self) -> &[String] { &self.lines }
    /// The host, and what was sent to it.
    pub fn into_parts(self) -> (H, Vec<String>) { (self.host, self.lines) }
    /// The host being recorded.
    pub fn host(&mut self) -> &mut H { &mut self.host }
}

impl<H: Host> Host for Recorder<H> {
    fn send(&mut self, input: Input<'_>) -> Result<(), String> {
        if let Some(line) = input.recording(&self.host) { self.lines.push(line); }
        self.host.send(input)
    }
    fn semantics(&self) -> Vec<crate::a11y::A11yNode> { self.host.semantics() }
}

/// Sends each recorded line to `host`, in order; the first that does not
/// parse or names no element stops it, with its line number.
pub fn replay(host: &mut impl Host, lines: &[impl AsRef<str>]) -> Result<(), String> {
    for (n, line) in lines.iter().enumerate() {
        let input = Input::parse(line.as_ref()).map_err(|e| alloc::format!("line {}: {e}", n + 1))?;
        host.send(input).map_err(|e| alloc::format!("line {}: {e}", n + 1))?;
    }
    Ok(())
}

impl<'a> Input<'a> {
    /// An input from its text form:
    ///
    /// - `click:TARGET`, `right-click:TARGET`, `shift-click:TARGET`, `hover:TARGET`, where a target
    ///   is `#` and an id's text form (`#Page::Issues / Issues::Row(42)`),
    ///   `X,Y` for a point, or text;
    /// - `key:NAME`, optionally with modifiers (`key:shift-Tab`,
    ///   `key:ctrl-s`, `key:F2`), names as `shortcut!` takes them;
    /// - `type:TEXT`, `scroll:TARGET:PIXELS`, `wait:MILLISECONDS`,
    ///   `resize:WIDTHxHEIGHT`;
    /// - a device's: `move:X,Y`, `down:X,Y:BUTTON`, `up:X,Y:BUTTON`,
    ///   `wheel:X,Y:DX,DY`, each with modifiers after (`down:4,8:left:shift+cmd`),
    ///   `leave` (the pointer left the window),
    ///   buttons `left`, `right`, `middle`; `touch:PHASE:X,Y:T` (`start`,
    ///   `move`, `end`, `cancel`); `compose:TEXT`, `commit:TEXT`,
    ///   `paste:TEXT`; `drop:X,Y:PATH|PATH`;
/// - a finger's at a target: `tap:TARGET`, `long-press:TARGET`,
///   `touch-drag:TARGET:DX,DY`, `touch-hold:TARGET` (resting until
///   `release`); the mouse's held: `press:TARGET`; the press held lifted
///   off a target's edge, `lift-near:TARGET`, or taken away, `cancel`;
/// - `key-repeat:NAME`, a held key repeating; `key-composing:NAME`, a key
///   an input method composes with; `contact:W,H`, the pointer's contact
///   area; `touch-move:TARGET`, the finger held moving there;
///   `deactivate` and `activate`,
///   the window; `blur`, focus leaving the app;
/// - `a11y-activate:TARGET` and `a11y-focus:TARGET`, activation and focus
///   through the accessibility API; `a11y-long-press:TARGET` for a
///   touch screen reader's drag gesture;
/// - a drag between targets: `drag:FROM -> TO`, `TO @top` or `TO @bottom`
///   for its edge, `long-press-drag:FROM -> TO` by a finger, `drag-hold:FROM -> TO`
///   held until `release`; files dropped on one: `drop-on:PATH|PATH -> TO`;
///   preview an external file drag: `file-drag-preview:copy:TYPE|TYPE -> TO`;
/// - the platform's text input: `replace:START,END:ANCHOR,CARET|-:TEXT`,
///   `select:ANCHOR,CARET`, `marks:START,END,STYLE[,thick];...`.
    pub fn parse(text: &'a str) -> Result<Self, String> {
        if text == "leave" { return Ok(Input::PointerLeave); }
        if text == "release" { return Ok(Input::Release); }
        if text == "cancel" { return Ok(Input::Cancel); }
        if text == "blur" { return Ok(Input::Blur); }
        if text == "deactivate" { return Ok(Input::Window(false)); }
        if text == "activate" { return Ok(Input::Window(true)); }
        if text == "copy" { return Ok(Input::Copy); }
        if text == "cut" { return Ok(Input::Cut); }
        let (verb, rest) = text.split_once(':').ok_or_else(|| format!("{text:?}: expected verb:argument"))?;
        Ok(match verb {
            "click" => Input::Click(target(rest)),
            "a11y-activate" => Input::A11yActivate(target(rest)),
            "a11y-focus" => Input::A11yFocus(target(rest)),
            "a11y-long-press" => Input::AssistiveLongPress(target(rest)),
            "right-click" => Input::RightClick(target(rest)),
            "shift-click" => Input::ShiftClick(target(rest)),
            "hover" => Input::Hover(target(rest)),
            "hover-with" => {
                let (at, keys) = rest.rsplit_once(':').ok_or("hover-with:TARGET:MODIFIERS")?;
                Input::HoverWithModifiers(target(at), modifiers(Some(keys))?)
            }
            "release-with" => Input::ReleaseWithModifiers(modifiers(Some(rest))?),
            "type" => Input::Type(Cow::Borrowed(rest)),
            "key" | "key-repeat" | "key-composing" => {
                let (key, modifiers) = key(rest).ok_or_else(|| format!("unknown key {rest:?}"))?;
                match verb { "key" => Input::Press(key, modifiers), "key-repeat" => Input::Repeat(key, modifiers), _ => Input::Composing(key, modifiers) }
            }
            "contact" => {
                let (w, h) = rest.split_once(',').ok_or("contact:W,H")?;
                Input::Contact(w.parse().map_err(|_| "contact:W,H")?, h.parse().map_err(|_| "contact:W,H")?)
            }
            "touch-move" => Input::TouchMove(target(rest)),
            "press" => Input::Hold(target(rest)),
            "touch-hold" => Input::TouchHold(target(rest)),
            "lift-near" => Input::LiftNear(target(rest)),
            "scroll" => {
                let (at, dy) = rest.rsplit_once(':').ok_or("scroll:TARGET:PIXELS")?;
                Input::Scroll(target(at), dy.parse().map_err(|_| "scroll pixels must be a number")?)
            }
            "wait" => Input::Wait(rest.parse().map_err(|_| "wait takes milliseconds")?),
            "resize" => {
                let (w, h) = rest.split_once('x').ok_or("resize:WIDTHxHEIGHT")?;
                Input::Resize(w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?)
            }
            "move" => {
                let mut parts = rest.split(':');
                let (x, y) = point(parts.next().unwrap_or(""))?;
                Input::PointerMove { x, y, modifiers: modifiers(parts.next())? }
            }
            "down" | "up" => {
                let mut parts = rest.split(':');
                let (x, y) = point(parts.next().unwrap_or(""))?;
                let button = match parts.next() {
                    Some("left") | None => MouseButton::Left,
                    Some("right") => MouseButton::Right,
                    Some("middle") => MouseButton::Middle,
                    Some(other) => return Err(format!("unknown button {other:?}")),
                };
                let modifiers = modifiers(parts.next())?;
                if verb == "down" { Input::PointerDown { x, y, button, modifiers } } else { Input::PointerUp { x, y, button, modifiers } }
            }
            "wheel" => {
                let mut parts = rest.split(':');
                let (x, y) = point(parts.next().unwrap_or(""))?;
                let (dx, dy) = point(parts.next().ok_or("wheel:X,Y:DX,DY")?)?;
                Input::Wheel { x, y, dx, dy, modifiers: modifiers(parts.next())? }
            }
            "touch" => {
                let mut parts = rest.split(':');
                let phase = match parts.next() {
                    Some("start") => TouchPhase::Start,
                    Some("move") => TouchPhase::Move,
                    Some("end") => TouchPhase::End,
                    Some("cancel") => TouchPhase::Cancel,
                    _ => return Err(String::from("touch:start|move|end|cancel:X,Y:T")),
                };
                let (x, y) = point(parts.next().unwrap_or(""))?;
                let t = parts.next().unwrap_or("0").parse().map_err(|_| "touch time must be a number")?;
                Input::Touch { phase, x, y, t }
            }
            "compose" => Input::Compose(Cow::Borrowed(rest)),
            "commit" => Input::Commit(Cow::Borrowed(rest)),
            "paste" => Input::Paste(Cow::Borrowed(rest)),
            "replace" => {
                let usage = "replace:START,END:ANCHOR,CARET|-:TEXT";
                let mut parts = rest.splitn(3, ':');
                let (start, end) = units(parts.next().unwrap_or("")).ok_or(usage)?;
                let selection = match parts.next().ok_or(usage)? { "-" => None, at => Some(units(at).ok_or(usage)?) };
                Input::ReplaceText { start, end, selection, text: Cow::Borrowed(parts.next().ok_or(usage)?) }
            }
            "drag" | "drag-hold" | "long-press-drag" => {
                let (from, to) = rest.split_once(" -> ").ok_or("drag:FROM -> TO[ @top|@bottom|@left|@right]")?;
                let (to, edge) = edged(to);
                Input::DragTo { from: target(from.trim()), to, edge, touch: verb == "long-press-drag", hold: verb == "drag-hold" }
            }
            "file-drag-preview" => {
                use crate::rx::collection::dnd::DropOperation;
                let usage = "file-drag-preview:move|copy|link|cancel:TYPE|TYPE -> TARGET";
                let (offer, target_text) = rest.split_once(" -> ").ok_or(usage)?;
                let (operation, types) = offer.split_once(':').ok_or(usage)?;
                let operation = match operation {
                    "move" => DropOperation::Move,
                    "copy" => DropOperation::Copy,
                    "link" => DropOperation::Link,
                    "cancel" => DropOperation::Cancel,
                    _ => return Err(usage.into()),
                };
                Input::FileDragPreview(target(target_text), types.split('|').filter(|mime| !mime.is_empty()).map(String::from).collect(), operation)
            }
            "drop-on" => {
                let (paths, to) = rest.split_once(" -> ").ok_or("drop-on:PATH|PATH -> TARGET[ @top|@bottom|@left|@right]")?;
                let (to, edge) = edged(to);
                Input::DropOn(to, edge, paths.split('|').filter(|p| !p.is_empty()).map(String::from).collect())
            }
            "tap" => Input::Tap(target(rest)),
            "long-press" => Input::LongPress(target(rest)),
            "touch-drag" => {
                let (at, by) = rest.rsplit_once(':').ok_or("touch-drag:TARGET:DX,DY")?;
                let (dx, dy) = point(by)?;
                Input::TouchDrag(target(at), dx, dy)
            }
            "marks" => Input::MarkComposition(rest.split(';').filter(|m| !m.is_empty()).map(mark).collect::<Option<Vec<_>>>().ok_or("marks:START,END,solid|dotted|dashed|wavy|none[,thick];...")?),
            "select" => {
                let (anchor, caret) = units(rest).ok_or("select:ANCHOR,CARET")?;
                Input::SelectText { anchor, caret }
            }
            "drop" => {
                let (at, paths) = rest.split_once(':').ok_or("drop:X,Y:PATH|PATH")?;
                let (x, y) = point(at)?;
                Input::DropFiles { x, y, paths: paths.split('|').filter(|p| !p.is_empty()).map(String::from).collect() }
            }
            _ => return Err(format!("unknown input {verb:?}")),
        })
    }
}

/// A composition mark from `START,END,STYLE` with `,thick` after for a
/// thick line.
fn mark(text: &str) -> Option<crate::editing::CompositionMark> {
    use crate::editing::UnderlineStyle;
    let mut parts = text.split(',');
    let start = parts.next()?.trim().parse().ok()?;
    let end = parts.next()?.trim().parse().ok()?;
    let style = match parts.next()?.trim() {
        "none" => UnderlineStyle::None,
        "solid" => UnderlineStyle::Solid,
        "dotted" => UnderlineStyle::Dotted,
        "dashed" => UnderlineStyle::Dashed,
        "wavy" => UnderlineStyle::Wavy,
        _ => return None,
    };
    let thick = match parts.next() { None => false, Some("thick") => true, Some(_) => return None };
    Some(crate::editing::CompositionMark { start, end, style, thick })
}

/// `A,B` as two positions.
fn units(text: &str) -> Option<(usize, usize)> {
    let (a, b) = text.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// `X,Y` as two numbers.
fn point(text: &str) -> Result<(f32, f32), String> {
    let (x, y) = text.split_once(',').ok_or_else(|| format!("{text:?}: expected X,Y"))?;
    Ok((x.trim().parse().map_err(|_| format!("bad number {x:?}"))?, y.trim().parse().map_err(|_| format!("bad number {y:?}"))?))
}

/// Modifiers as `shift+ctrl+alt+cmd`, or none.
fn modifiers(text: Option<&str>) -> Result<Modifiers, String> {
    let mut m = Modifiers::default();
    for name in text.unwrap_or("").split('+').filter(|n| !n.is_empty()) {
        match name {
            "shift" => m.shift = true,
            "ctrl" => m.control = true,
            "alt" => m.alt = true,
            "cmd" => m.platform = true,
            other => return Err(format!("unknown modifier {other:?}")),
        }
    }
    Ok(m)
}

/// Modifiers in the text form, after a `:`; nothing when none is held.
fn write_modifiers(f: &mut fmt::Formatter<'_>, m: &Modifiers) -> fmt::Result {
    let names: Vec<&str> = [(m.shift, "shift"), (m.control, "ctrl"), (m.alt, "alt"), (m.platform, "cmd")].into_iter().filter(|(held, _)| *held).map(|(_, n)| n).collect();
    if names.is_empty() { Ok(()) } else { write!(f, ":{}", names.join("+")) }
}

/// `#id text`, `X,Y`, or text.
fn target(text: &str) -> Target<'_> {
    if !text.starts_with('#')
        && let Some((x, y)) = text.split_once(',')
        && let (Ok(x), Ok(y)) = (x.trim().parse(), y.trim().parse())
    {
        return Target::Point(x, y);
    }
    Target::from(text)
}

/// A key and its modifiers from `shift-Tab`, `ctrl-s`, `F2`; the key
/// names of `shortcut!`, and also `Left`/`Right`/`Up`/`Down`.
fn key(text: &str) -> Option<(Key, Modifiers)> {
    let shortcut = crate::keymap::Shortcut::parse(text).ok()?;
    let primary_is_command = crate::platform::platform().primary_is_command();
    Some((*shortcut.key(), shortcut.modifiers(primary_is_command)))
}

impl fmt::Display for Input<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let target = |f: &mut fmt::Formatter<'_>, target: &Target<'_>| match target {
            Target::Id(id) => write!(f, "#{id}"),
            Target::IdText(text) => write!(f, "#{text}"),
            Target::Text(text) => f.write_str(text),
            Target::Part(text) => write!(f, "text={text}"),
            Target::Named(name) => write!(f, "@{name}"),
            Target::Point(x, y) => write!(f, "{x},{y}"),
            Target::Role(role) => write!(f, "{role}"),
        };
        match self {
            Input::Click(at) => {
                f.write_str("click:")?;
                target(f, at)
            }
            Input::A11yActivate(at) => { f.write_str("a11y-activate:")?; target(f, at) }
            Input::A11yFocus(at) => { f.write_str("a11y-focus:")?; target(f, at) }
            Input::AssistiveLongPress(at) => { f.write_str("a11y-long-press:")?; target(f, at) }
            Input::RightClick(at) => {
                f.write_str("right-click:")?;
                target(f, at)
            }
            Input::ShiftClick(at) => {
                f.write_str("shift-click:")?;
                target(f, at)
            }
            Input::Hover(at) => {
                f.write_str("hover:")?;
                target(f, at)
            }
            Input::HoverWithModifiers(at, keys) => {
                f.write_str("hover-with:")?;
                target(f, at)?;
                write_modifiers(f, keys)
            }
            Input::Contact(w, h) => write!(f, "contact:{w},{h}"),
            Input::TouchMove(at) => { f.write_str("touch-move:")?; target(f, at) }
            Input::Press(key, modifiers) | Input::Repeat(key, modifiers) | Input::Composing(key, modifiers) => {
                f.write_str(match self { Input::Repeat(..) => "key-repeat:", Input::Composing(..) => "key-composing:", _ => "key:" })?;
                for (held, name) in [(modifiers.platform, "cmd-"), (modifiers.control, "ctrl-"), (modifiers.alt, "alt-"), (modifiers.shift, "shift-")] {
                    if held {
                        f.write_str(name)?;
                    }
                }
                f.write_str(&key_name(key))
            }
            Input::Type(text) => write!(f, "type:{text}"),
            Input::Scroll(at, dy) => {
                f.write_str("scroll:")?;
                target(f, at)?;
                write!(f, ":{dy}")
            }
            Input::Wait(ms) => write!(f, "wait:{ms}"),
            Input::Resize(w, h) => write!(f, "resize:{w}x{h}"),
            Input::PointerMove { x, y, modifiers } => { write!(f, "move:{x},{y}")?; write_modifiers(f, modifiers) }
            Input::PointerLeave => f.write_str("leave"),
            Input::PointerDown { x, y, button, modifiers } | Input::PointerUp { x, y, button, modifiers } => {
                let verb = if matches!(self, Input::PointerDown { .. }) { "down" } else { "up" };
                let name = match button { MouseButton::Left => "left", MouseButton::Right => "right", _ => "middle" };
                write!(f, "{verb}:{x},{y}:{name}")?;
                write_modifiers(f, modifiers)
            }
            Input::Wheel { x, y, dx, dy, modifiers } => { write!(f, "wheel:{x},{y}:{dx},{dy}")?; write_modifiers(f, modifiers) }
            Input::Touch { phase, x, y, t } => {
                let phase = match phase { TouchPhase::Start => "start", TouchPhase::Move => "move", TouchPhase::End => "end", TouchPhase::Cancel => "cancel" };
                write!(f, "touch:{phase}:{x},{y}:{t}")
            }
            Input::Compose(text) => write!(f, "compose:{text}"),
            Input::Commit(text) => write!(f, "commit:{text}"),
            Input::Paste(text) => write!(f, "paste:{text}"),
            Input::ReplaceText { start, end, text, selection } => match selection {
                Some((anchor, caret)) => write!(f, "replace:{start},{end}:{anchor},{caret}:{text}"),
                None => write!(f, "replace:{start},{end}:-:{text}"),
            },
            Input::SelectText { anchor, caret } => write!(f, "select:{anchor},{caret}"),
            Input::Tap(at) => { f.write_str("tap:")?; target(f, at) }
            Input::LongPress(at) => { f.write_str("long-press:")?; target(f, at) }
            Input::TouchDrag(at, dx, dy) => { f.write_str("touch-drag:")?; target(f, at)?; write!(f, ":{dx},{dy}") }
            Input::MarkComposition(marks) => {
                use crate::editing::UnderlineStyle;
                f.write_str("marks:")?;
                for (i, m) in marks.iter().enumerate() {
                    let style = match m.style { UnderlineStyle::None => "none", UnderlineStyle::Solid => "solid", UnderlineStyle::Dotted => "dotted", UnderlineStyle::Dashed => "dashed", UnderlineStyle::Wavy => "wavy" };
                    write!(f, "{}{},{},{style}{}", if i > 0 { ";" } else { "" }, m.start, m.end, if m.thick { ",thick" } else { "" })?;
                }
                Ok(())
            }
            Input::FileDragPreview(to, types, operation) => {
                use crate::rx::collection::dnd::DropOperation;
                let operation = match operation {
                    DropOperation::Move => "move",
                    DropOperation::Copy => "copy",
                    DropOperation::Link => "link",
                    DropOperation::Cancel => "cancel",
                };
                write!(f, "file-drag-preview:{operation}:{} -> ", types.join("|"))?;
                target(f, to)
            }
            Input::DropFiles { x, y, paths } => write!(f, "drop:{x},{y}:{}", paths.join("|")),
            Input::DragTo { from, to, edge, touch, hold } => {
                f.write_str(if *touch { "long-press-drag:" } else if *hold { "drag-hold:" } else { "drag:" })?;
                target(f, from)?;
                f.write_str(" -> ")?;
                target(f, to)?;
                edge_name(f, *edge)
            }
            Input::Release => f.write_str("release"),
            Input::ReleaseWithModifiers(keys) => { f.write_str("release-with")?; write_modifiers(f, keys) }
            Input::Hold(at) => { f.write_str("press:")?; target(f, at) }
            Input::TouchHold(at) => { f.write_str("touch-hold:")?; target(f, at) }
            Input::LiftNear(at) => { f.write_str("lift-near:")?; target(f, at) }
            Input::Cancel => f.write_str("cancel"),
            Input::Window(active) => f.write_str(if *active { "activate" } else { "deactivate" }),
            Input::Blur => f.write_str("blur"),
            Input::Copy => f.write_str("copy"),
            Input::Cut => f.write_str("cut"),
            Input::DropOn(to, edge, paths) => {
                write!(f, "drop-on:{} -> ", paths.join("|"))?;
                target(f, to)?;
                edge_name(f, *edge)
            }
        }
    }
}

/// An edge's suffix in the text form.
fn edge_name(f: &mut fmt::Formatter<'_>, edge: Edge) -> fmt::Result {
    f.write_str(match edge {
        Edge::Center => "",
        Edge::Top => " @top",
        Edge::Bottom => " @bottom",
        Edge::Left => " @left",
        Edge::Right => " @right",
    })
}

/// A key's name in the text form.
fn key_name(key: &Key) -> String {
    match key {
        Key::Char(c) => c.to_string(),
        Key::F(n) => format!("F{n}"),
        Key::Enter => "Enter".into(),
        Key::Escape => "Escape".into(),
        Key::Tab => "Tab".into(),
        Key::Backspace => "Backspace".into(),
        Key::Delete => "Delete".into(),
        Key::Space => "Space".into(),
        Key::Left => "Left".into(),
        Key::Right => "Right".into(),
        Key::Up => "Up".into(),
        Key::Down => "Down".into(),
        Key::Home => "Home".into(),
        Key::End => "End".into(),
        Key::PageUp => "PageUp".into(),
        Key::PageDown => "PageDown".into(),
        Key::ContextMenu => "Menu".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_read_and_write_their_text_form() {
        for text in ["press:Save", "touch-hold:Save", "key-composing:a", "contact:20,20", "touch-move:Save", "lift-near:Save", "cancel", "key-repeat:Down", "deactivate", "activate", "blur", "a11y-activate:@Dismiss", "click:#Page::Tasks", "hover:Save", "click:12,30", "key:shift-Tab", "key:F2", "key:ctrl-s", "type:Hello", "scroll:#Ids::List:400", "wait:250", "resize:800x600", "right-click:5,6"] {
            let input = Input::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(input.to_string(), text, "{input:?}");
        }
        assert!(Input::parse("jump:here").is_err());
        assert!(Input::parse("key:hyper-x").is_err());
        assert!(matches!(Input::parse("key:Left"), Ok(Input::Press(Key::Left, _))));
    }
}
