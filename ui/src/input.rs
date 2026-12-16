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
    /// A right click on the element at a target.
    RightClick(Target<'a>),
    /// The pointer resting on the element at a target.
    Hover(Target<'a>),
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
    /// Files dropped at a point, by path.
    DropFiles {
        /// Window x, in pixels.
        x: f32,
        /// Window y, in pixels.
        y: f32,
        /// The dropped files' paths.
        paths: Vec<String>,
    },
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

/// A host that keeps the text form of everything sent through it: a
/// session to [`replay`] elsewhere.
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
        self.lines.push(input.to_string());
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
    /// - `click:TARGET`, `right-click:TARGET`, `hover:TARGET`, where a target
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
    ///   `paste:TEXT`; `drop:X,Y:PATH|PATH`.
    pub fn parse(text: &'a str) -> Result<Self, String> {
        if text == "leave" { return Ok(Input::PointerLeave); }
        let (verb, rest) = text.split_once(':').ok_or_else(|| format!("{text:?}: expected verb:argument"))?;
        Ok(match verb {
            "click" => Input::Click(target(rest)),
            "right-click" => Input::RightClick(target(rest)),
            "hover" => Input::Hover(target(rest)),
            "type" => Input::Type(Cow::Borrowed(rest)),
            "key" => {
                let (key, modifiers) = key(rest).ok_or_else(|| format!("unknown key {rest:?}"))?;
                Input::Press(key, modifiers)
            }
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
            "drop" => {
                let (at, paths) = rest.split_once(':').ok_or("drop:X,Y:PATH|PATH")?;
                let (x, y) = point(at)?;
                Input::DropFiles { x, y, paths: paths.split('|').filter(|p| !p.is_empty()).map(String::from).collect() }
            }
            _ => return Err(format!("unknown input {verb:?}")),
        })
    }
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
            Target::Named(name) => write!(f, "@{name}"),
            Target::Point(x, y) => write!(f, "{x},{y}"),
            Target::Role(role) => write!(f, "{role:?}"),
        };
        match self {
            Input::Click(at) => {
                f.write_str("click:")?;
                target(f, at)
            }
            Input::RightClick(at) => {
                f.write_str("right-click:")?;
                target(f, at)
            }
            Input::Hover(at) => {
                f.write_str("hover:")?;
                target(f, at)
            }
            Input::Press(key, modifiers) => {
                f.write_str("key:")?;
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
            Input::DropFiles { x, y, paths } => write!(f, "drop:{x},{y}:{}", paths.join("|")),
        }
    }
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
        for text in ["click:#Page::Tasks", "hover:Save", "click:12,30", "key:shift-Tab", "key:F2", "key:ctrl-s", "type:Hello", "scroll:#Ids::List:400", "wait:250", "resize:800x600", "right-click:5,6"] {
            let input = Input::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(input.to_string(), text, "{input:?}");
        }
        assert!(Input::parse("jump:here").is_err());
        assert!(Input::parse("key:hyper-x").is_err());
        assert!(matches!(Input::parse("key:Left"), Ok(Input::Press(Key::Left, _))));
    }
}
