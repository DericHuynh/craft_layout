//! One input vocabulary for everything that drives a UI: the [`Harness`],
//! the desktop runner's `--do` steps, the differential harness and scripts
//! over the web host. An [`Input`] is a value, with a text form
//! (`click:#Page::Tasks`, `key:shift-Tab`, `type:Hello`) that
//! [`Input::parse`] reads and `Display` writes.
//!
//! [`Harness`]: crate::app::Harness

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::app::Target;
use crate::events::{Key, Modifiers};
use alloc::borrow::Cow;
use core::fmt;

/// One thing a user does.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Input<'a> {
    Click(Target<'a>),
    RightClick(Target<'a>),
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
    ///   `resize:WIDTHxHEIGHT`.
    pub fn parse(text: &'a str) -> Result<Self, String> {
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
            _ => return Err(format!("unknown input {verb:?}")),
        })
    }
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
