//! Actions and the keymap (`docs/history/STYLING.md` §4.8–4.9).
//!
//! A keystroke is a [`Shortcut`], built from the event types
//! (`Shortcut::new(Key::F(2))`, `Shortcut::primary(Key::Char('s')).shift()`)
//! or checked at compile time with [`shortcut!`](crate::shortcut). The
//! keymap binds shortcuts to [`Action`]s: an app's own enums, or the kit's
//! [`KitAction`]s, which is how the kit's fixed keys (Escape closes, arrows
//! move, Tab moves focus) can be rebound. An element runs an action with
//! `.on(action, handler)`: a key press runs the actions bound to it
//! from the focused element up. Menus and key chips display what the keymap
//! binds, so what is shown is what runs.
//!
//! ```
//! use craft_ui::keymap::{self, Action, KitAction};
//! use craft_ui::prelude::*;
//! use craft_ui::shortcut;
//!
//! #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
//! enum Edit { Rename }
//! impl Action for Edit {}
//!
//! keymap::bind(shortcut!("f2"), Edit::Rename);
//! assert_eq!(keymap::shortcut_for(Edit::Rename), Some(Shortcut::new(Key::F(2))));
//! // Escape closes dialogs and menus; make it `q` instead:
//! keymap::rebind(KitAction::Dismiss, [shortcut!("q")]);
//! # keymap::reset();
//! ```

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::events::{Key, KeyEvent, Modifiers};
use crate::name::{Name, NameId, intern};
use core::cell::RefCell;
use crate::open_enum;

/// A command an element can run, bound to keys in the keymap.
pub trait Action: Name {}

/// The kit's own commands, bound to their usual keys by default. Rebind them
/// with [`rebind`].
#[open_enum]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum KitAction {
    /// Close the topmost overlay (Escape).
    Dismiss,
    /// Move focus to the next stop (Tab).
    FocusNext,
    /// Move focus to the previous stop (Shift-Tab).
    FocusPrevious,
    /// Move up (Up arrow) within a widget: a menu, list, tab bar, radio
    /// group or slider.
    Up,
    /// Move down (Down arrow).
    Down,
    /// Move left (Left arrow).
    Left,
    /// Move right (Right arrow).
    Right,
    /// To the first item.
    First,
    /// To the last item.
    Last,
    /// Open the focused element's context menu (Menu, Shift-F10).
    ContextMenu,
}

impl Action for KitAction {}

/// A keystroke: a key and the modifiers held. `primary` is Command on
/// macOS and Control elsewhere, so one binding serves both.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Shortcut {
    key: Key,
    primary: bool,
    shift: bool,
    alt: bool,
    control: bool,
    command: bool,
}

/// Why text is not a shortcut.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum ShortcutError {
    /// A part that is neither a modifier nor a key name.
    UnknownName,
    /// No key, or more than one.
    Key,
}

impl Shortcut {
    /// `key` alone.
    pub const fn new(key: Key) -> Self {
        Shortcut { key, primary: false, shift: false, alt: false, control: false, command: false }
    }

    /// `key` with the primary modifier (Command on macOS, Control elsewhere).
    pub const fn primary(key: Key) -> Self {
        Shortcut { primary: true, ..Shortcut::new(key) }
    }

    /// With Shift held too.
    pub const fn shift(mut self) -> Self {
        self.shift = true;
        self
    }

    /// With Alt (Option on macOS) held too.
    pub const fn alt(mut self) -> Self {
        self.alt = true;
        self
    }

    /// Control itself, on every platform.
    pub const fn control(mut self) -> Self {
        self.control = true;
        self
    }

    /// Command (the Windows key elsewhere), on every platform.
    pub const fn command(mut self) -> Self {
        self.command = true;
        self
    }

    /// The key pressed, without its modifiers.
    pub const fn key(&self) -> &Key {
        &self.key
    }

    /// The modifiers to hold, on a platform whose primary modifier is
    /// Command (`primary_is_command`) or Control.
    pub fn modifiers(&self, primary_is_command: bool) -> Modifiers {
        Modifiers {
            shift: self.shift,
            alt: self.alt,
            control: self.control || (self.primary && !primary_is_command),
            platform: self.command || (self.primary && primary_is_command),
        }
    }

    /// Parse `mod-shift-s`: modifiers (`mod`/`primary`, `cmd`, `ctrl`, `alt`,
    /// `shift`) then one key (a letter or digit, `enter`, `escape`, `tab`,
    /// `space`, `backspace`, `delete`, arrows, `home`, `end`, `pageup`,
    /// `pagedown`, `menu`, `f1`–`f24`), joined by `-`. ASCII, any case.
    pub const fn parse(text: &str) -> Result<Self, ShortcutError> {
        let bytes = text.as_bytes();
        let mut shortcut = Shortcut::new(Key::Escape);
        let mut key: Option<Key> = None;
        let mut start = 0;
        while start <= bytes.len() {
            let mut end = start;
            while end < bytes.len() && bytes[end] != b'-' {
                end += 1;
            }
            // A `-` key itself: an empty part followed by another `-`.
            let part = slice(bytes, start, end);
            match modifier(part) {
                Some(b'p') => shortcut.primary = true,
                Some(b'c') => shortcut.command = true,
                Some(b't') => shortcut.control = true,
                Some(b'a') => shortcut.alt = true,
                Some(b's') => shortcut.shift = true,
                _ => {
                    if key.is_some() {
                        return Err(ShortcutError::Key);
                    }
                    key = match named_key(part) {
                        Some(found) => Some(found),
                        None => return Err(ShortcutError::UnknownName),
                    };
                }
            }
            start = end + 1;
        }
        match key {
            Some(key) => {
                shortcut.key = key;
                Ok(shortcut)
            }
            None => Err(ShortcutError::Key),
        }
    }

    /// Whether a key press is this shortcut. `primary_is_command` says what
    /// the primary modifier is on this platform.
    pub fn matches(&self, key: &Key, modifiers: Modifiers, primary_is_command: bool) -> bool {
        let (command, control) = match (self.primary, primary_is_command) {
            (true, true) => (true, self.control),
            (true, false) => (self.command, true),
            (false, _) => (self.command, self.control),
        };
        same_key(&self.key, key) && modifiers.shift == self.shift && modifiers.alt == self.alt && modifiers.control == control && modifiers.platform == command
    }

    /// The shortcut as the platform writes it: key-cap symbols on Apple
    /// platforms (`⌘⇧S`, `F2`, `Esc`), words joined by `+` elsewhere
    /// (`Ctrl+Shift+S`). Which one follows the primary modifier
    /// ([`platform::primary_is_command`](crate::platform::primary_is_command),
    /// which a web host sets from the browser's OS).
    pub fn symbols(&self) -> String {
        self.written(crate::platform::platform().primary_is_command())
    }

    /// `symbols` with Apple's key caps (`apple`) or words.
    pub fn written(&self, apple: bool) -> String {
        self.caps_written(apple).join(if apple { "" } else { "+" })
    }

    /// The keys to press, one by one as the platform writes each
    /// (`["⌘", "⇧", "S"]`, `["Ctrl", "Shift", "S"]`): for
    /// [`Kbd::combo`](crate::rx::components::Kbd::combo).
    pub fn caps(&self) -> Vec<String> {
        self.caps_written(crate::platform::platform().primary_is_command())
    }

    /// `caps` with Apple's key caps (`apple`) or words.
    pub fn caps_written(&self, apple: bool) -> Vec<String> {
        use crate::strings::KitMessage;
        let word = |message: KitMessage| crate::strings::text(&message);
        let command = self.command || (self.primary && apple);
        let control = self.control || (self.primary && !apple);
        let mut caps = Vec::new();
        if apple {
            for (on, cap) in [(command, '⌘'), (control, '⌃'), (self.alt, '⌥'), (self.shift, '⇧')] {
                if on { caps.push(String::from(cap)); }
            }
        } else {
            for (on, name) in [(control, KitMessage::ControlKey), (self.alt, KitMessage::AltKey), (self.shift, KitMessage::ShiftKey), (command, KitMessage::SuperKey)] {
                if on { caps.push(word(name)); }
            }
        }
        let named = |apple_cap: char, name: KitMessage| if apple { String::from(apple_cap) } else { word(name) };
        caps.push(match &self.key {
            Key::Char(c) => c.to_uppercase().collect(),
            Key::Enter => named('↵', KitMessage::EnterKey),
            Key::Escape => word(KitMessage::EscapeKey),
            Key::Tab => named('⇥', KitMessage::TabKey),
            Key::Backspace => named('⌫', KitMessage::BackspaceKey),
            Key::Delete => named('⌦', KitMessage::DeleteKey),
            Key::Space => word(KitMessage::SpaceKey),
            Key::Left => String::from('←'),
            Key::Right => String::from('→'),
            Key::Up => String::from('↑'),
            Key::Down => String::from('↓'),
            Key::Home => word(KitMessage::HomeKey),
            Key::End => word(KitMessage::EndKey),
            Key::PageUp => word(KitMessage::PageUpKey),
            Key::PageDown => word(KitMessage::PageDownKey),
            Key::ContextMenu => word(KitMessage::MenuKey),
            Key::F(n) => alloc::format!("F{n}"),
        });
        caps
    }
}

/// Letters compare ignoring case (Shift is a modifier of its own); a space
/// typed as a character is the Space key.
fn same_key(a: &Key, b: &Key) -> bool {
    match (a, b) {
        (Key::Char(a), Key::Char(b)) => a.eq_ignore_ascii_case(b),
        (Key::Space, Key::Char(' ')) | (Key::Char(' '), Key::Space) => true,
        _ => a == b,
    }
}

/// A shortcut from text, checked at compile time: `shortcut!("mod-shift-s")`.
#[macro_export]
macro_rules! shortcut {
    ($text:literal) => {
        const {
            match $crate::keymap::Shortcut::parse($text) {
                Ok(shortcut) => shortcut,
                Err(_) => panic!(concat!("not a shortcut: ", $text)),
            }
        }
    };
}

const fn slice(bytes: &[u8], start: usize, end: usize) -> &[u8] {
    let (_, rest) = bytes.split_at(start);
    let (part, _) = rest.split_at(end - start);
    part
}

const fn eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i].to_ascii_lowercase() != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// `p` primary, `c` command, `t` control, `a` alt, `s` shift.
const fn modifier(part: &[u8]) -> Option<u8> {
    if eq(part, b"mod") || eq(part, b"primary") {
        Some(b'p')
    } else if eq(part, b"cmd") || eq(part, b"command") || eq(part, b"super") || eq(part, b"platform") {
        Some(b'c')
    } else if eq(part, b"ctrl") || eq(part, b"control") {
        Some(b't')
    } else if eq(part, b"alt") || eq(part, b"option") {
        Some(b'a')
    } else if eq(part, b"shift") {
        Some(b's')
    } else {
        None
    }
}

const fn named_key(part: &[u8]) -> Option<Key> {
    if part.len() == 1 && part[0].is_ascii_alphanumeric() {
        return Some(Key::Char(part[0].to_ascii_lowercase() as char));
    }
    if part.len() == 1 && part[0].is_ascii_punctuation() {
        return Some(Key::Char(part[0] as char));
    }
    if eq(part, b"enter") || eq(part, b"return") {
        return Some(Key::Enter);
    }
    if eq(part, b"escape") || eq(part, b"esc") {
        return Some(Key::Escape);
    }
    if eq(part, b"tab") {
        return Some(Key::Tab);
    }
    if eq(part, b"space") {
        return Some(Key::Space);
    }
    if eq(part, b"backspace") {
        return Some(Key::Backspace);
    }
    if eq(part, b"delete") || eq(part, b"del") {
        return Some(Key::Delete);
    }
    if eq(part, b"up") {
        return Some(Key::Up);
    }
    if eq(part, b"down") {
        return Some(Key::Down);
    }
    if eq(part, b"left") {
        return Some(Key::Left);
    }
    if eq(part, b"right") {
        return Some(Key::Right);
    }
    if eq(part, b"home") {
        return Some(Key::Home);
    }
    if eq(part, b"end") {
        return Some(Key::End);
    }
    if eq(part, b"pageup") {
        return Some(Key::PageUp);
    }
    if eq(part, b"pagedown") {
        return Some(Key::PageDown);
    }
    if eq(part, b"menu") || eq(part, b"contextmenu") {
        return Some(Key::ContextMenu);
    }
    if (part.len() == 2 || part.len() == 3) && (part[0] == b'f' || part[0] == b'F') {
        let mut n: u32 = 0;
        let mut i = 1;
        while i < part.len() {
            if !part[i].is_ascii_digit() {
                return None;
            }
            n = n * 10 + (part[i] - b'0') as u32;
            i += 1;
        }
        if n >= 1 && n <= 24 {
            return Some(Key::F(n as u8));
        }
    }
    None
}

/// Shortcuts bound to actions. Later bindings come first: an app's binding
/// of a shortcut wins over the kit's.
struct Keymap {
    bindings: Vec<(Shortcut, NameId)>,
}

impl Keymap {
    fn kit() -> Self {
        let mut bindings = Vec::new();
        let kit = |shortcut: Shortcut, action: KitAction| (shortcut, intern(&action));
        bindings.push(kit(Shortcut::new(Key::Escape), KitAction::Dismiss));
        bindings.push(kit(Shortcut::new(Key::Tab), KitAction::FocusNext));
        bindings.push(kit(Shortcut::new(Key::Tab).shift(), KitAction::FocusPrevious));
        bindings.push(kit(Shortcut::new(Key::Up), KitAction::Up));
        bindings.push(kit(Shortcut::new(Key::Down), KitAction::Down));
        bindings.push(kit(Shortcut::new(Key::Left), KitAction::Left));
        bindings.push(kit(Shortcut::new(Key::Right), KitAction::Right));
        bindings.push(kit(Shortcut::new(Key::Home), KitAction::First));
        bindings.push(kit(Shortcut::new(Key::End), KitAction::Last));
        bindings.push(kit(Shortcut::new(Key::ContextMenu), KitAction::ContextMenu));
        bindings.push(kit(Shortcut::new(Key::F(10)).shift(), KitAction::ContextMenu));
        Keymap { bindings }
    }
}

crate::local::app_local! {
    static KEYMAP: RefCell<Keymap> = RefCell::new(Keymap::kit());
}

/// Run `action` when `shortcut` is pressed (in addition to its other
/// shortcuts).
pub fn bind(shortcut: Shortcut, action: impl Action) {
    let action = intern(&action);
    KEYMAP.with(|keymap| keymap.borrow_mut().bindings.push((shortcut, action)));
}

/// Bind `action` to exactly `shortcuts`, removing its other bindings.
pub fn rebind(action: impl Action, shortcuts: impl IntoIterator<Item = Shortcut>) {
    let action = intern(&action);
    KEYMAP.with(|keymap| {
        let mut keymap = keymap.borrow_mut();
        keymap.bindings.retain(|(_, bound)| *bound != action);
        keymap.bindings.extend(shortcuts.into_iter().map(|shortcut| (shortcut, action)));
    });
}

/// Remove every binding of `shortcut`.
pub fn unbind(shortcut: Shortcut) {
    KEYMAP.with(|keymap| keymap.borrow_mut().bindings.retain(|(bound, _)| *bound != shortcut));
}

/// Go back to the kit's bindings alone.
pub fn reset() {
    KEYMAP.with(|keymap| *keymap.borrow_mut() = Keymap::kit());
}

/// The shortcut `action` is bound to most recently: what menus and
/// tooltips display.
pub fn shortcut_for(action: impl Action) -> Option<Shortcut> {
    let action = intern(&action);
    KEYMAP.with(|keymap| keymap.borrow().bindings.iter().rev().find(|(_, bound)| *bound == action).map(|(shortcut, _)| *shortcut))
}

/// The actions bound to a key press, newest binding first.
pub(crate) fn actions_for(key: &Key, modifiers: Modifiers) -> Vec<NameId> {
    let primary_is_command = crate::platform::platform().primary_is_command();
    KEYMAP.with(|keymap| keymap.borrow().bindings.iter().rev().filter(|(shortcut, _)| shortcut.matches(key, modifiers, primary_is_command)).map(|(_, action)| *action).collect())
}

/// Whether a key press runs `action`.
#[cfg(test)]
pub(crate) fn runs(key: &Key, modifiers: Modifiers, action: KitAction) -> bool {
    actions_for(key, modifiers).contains(&intern(&action))
}

impl KeyEvent {
    /// The kit action this key press runs, if any: what widgets match on, so
    /// that rebinding a [`KitAction`] changes their keys too.
    pub fn kit_action(&self) -> Option<KitAction> {
        const MOVES: [KitAction; 10] = [
            KitAction::Up,
            KitAction::Down,
            KitAction::Left,
            KitAction::Right,
            KitAction::First,
            KitAction::Last,
            KitAction::FocusNext,
            KitAction::FocusPrevious,
            KitAction::Dismiss,
            KitAction::ContextMenu,
        ];
        let bound = actions_for(&self.key, self.modifiers);
        MOVES.into_iter().find(|action| bound.contains(&intern(action)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_parse_at_compile_time_and_at_run_time() {
        const SAVE: Shortcut = crate::shortcut!("mod-shift-s");
        assert_eq!(SAVE, Shortcut::primary(Key::Char('s')).shift());
        assert_eq!(Shortcut::parse("F2"), Ok(Shortcut::new(Key::F(2))));
        assert_eq!(Shortcut::parse("cmd-enter"), Ok(Shortcut::new(Key::Enter).command()));
        assert_eq!(Shortcut::parse("ctrl-f13"), Ok(Shortcut::new(Key::F(13)).control()));
        assert_eq!(Shortcut::parse("hyper-x"), Err(ShortcutError::UnknownName));
        assert_eq!(Shortcut::parse("shift"), Err(ShortcutError::Key));
        assert_eq!(Shortcut::parse("a-b"), Err(ShortcutError::Key));
        assert_eq!(Shortcut::parse("f25"), Err(ShortcutError::UnknownName));
    }

    #[test]
    fn primary_is_command_on_macos_and_control_elsewhere() {
        let save = Shortcut::primary(Key::Char('s'));
        let cmd = Modifiers { platform: true, ..Modifiers::default() };
        let ctrl = Modifiers { control: true, ..Modifiers::default() };
        assert!(save.matches(&Key::Char('s'), cmd, true) && !save.matches(&Key::Char('s'), ctrl, true));
        assert!(save.matches(&Key::Char('S'), ctrl, false) && !save.matches(&Key::Char('s'), cmd, false));
        assert!(!save.matches(&Key::Char('s'), Modifiers::default(), true), "the modifier is required");
    }

    #[test]
    fn symbols_read_as_key_caps() {
        assert_eq!(crate::shortcut!("cmd-shift-s").written(true), "⌘⇧S");
        assert_eq!(crate::shortcut!("mod-shift-s").written(true), "⌘⇧S");
        assert_eq!(crate::shortcut!("f2").written(true), "F2");
        assert_eq!(crate::shortcut!("esc").written(true), "Esc");
        assert_eq!(crate::shortcut!("backspace").written(true), "⌫");
        assert_eq!(crate::shortcut!("mod-enter").written(true), "⌘↵");
        // Off Apple platforms, words: the primary modifier is Control.
        assert_eq!(crate::shortcut!("mod-shift-s").written(false), "Ctrl+Shift+S");
        assert_eq!(crate::shortcut!("mod-enter").written(false), "Ctrl+Enter");
        assert_eq!(crate::shortcut!("backspace").written(false), "Backspace");
        assert_eq!(crate::shortcut!("f2").written(false), "F2");
    }

    #[test]
    fn rebinding_replaces_and_binding_adds() {
        reset();
        assert!(runs(&Key::Escape, Modifiers::default(), KitAction::Dismiss));
        rebind(KitAction::Dismiss, [crate::shortcut!("q")]);
        assert!(!runs(&Key::Escape, Modifiers::default(), KitAction::Dismiss));
        assert!(runs(&Key::Char('q'), Modifiers::default(), KitAction::Dismiss));
        bind(crate::shortcut!("w"), KitAction::Dismiss);
        assert_eq!(shortcut_for(KitAction::Dismiss), Some(Shortcut::new(Key::Char('w'))), "the newest binding is the one shown");
        reset();
    }
}
