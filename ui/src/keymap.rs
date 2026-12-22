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

/// Derive the command's accessible label, optional icon and default shortcut.
///
/// ```
/// use craft_ui::{components::IconName, prelude::*};
/// #[messages]
/// enum Msg { #[text("Rename")] Rename }
///
/// #[derive(Clone, PartialEq, Eq, Hash, Debug, Action)]
/// enum Edit {
///     #[action(label = Msg::Rename, icon = IconName::Pencil, shortcut = "f2")]
///     Rename,
/// }
/// ```
pub use craft_macros::Action;

/// A command an element can run, bound to keys in the keymap.
pub trait Action: Name {
    /// Installed once when the command is used. Rebinding or unbinding
    /// remains authoritative when another control later uses the action.
    fn default_shortcut(&self) -> Option<Shortcut> { None }
}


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
    /// In a text field, delete back to the start of the word (Ctrl- or
    /// Alt-Backspace: Control's on Windows and Linux, Option's on macOS).
    DeleteWordBackward,
    /// In a text field, delete on to the end of the word (Ctrl- or
    /// Alt-Delete).
    DeleteWordForward,
    /// In a text field, delete back to the start of the line
    /// (Command-Backspace).
    DeleteToLineStart,
    /// In a text field, delete on to the end of the line (Command-Delete).
    DeleteToLineEnd,
    /// Move focus to the next landmark (F6).
    NextLandmark,
    /// Move focus to the previous landmark (Shift-F6).
    PreviousLandmark,
    /// Move focus to the main landmark (Alt-F6).
    MainLandmark,
}

impl Action for KitAction {}

/// A keystroke: a key and the modifiers held. `primary` is Command on
/// macOS and Control elsewhere, so one binding serves both.
#[derive(Clone, Copy, Debug)]
pub struct Shortcut {
    key: Key,
    primary: bool,
    shift: bool,
    alt: bool,
    control: bool,
    command: bool,
    /// It runs again while its key is held (auto-repeat).
    repeats: bool,
    /// It runs while an input method is composing.
    composes: bool,
    /// Only where the primary modifier is Command (Apple platforms).
    apple: bool,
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

/// Shortcuts are equal when they are the same keystroke, whether or not
/// they repeat.
impl PartialEq for Shortcut {
    fn eq(&self, other: &Self) -> bool {
        (self.key, self.primary, self.shift, self.alt, self.control, self.command) == (other.key, other.primary, other.shift, other.alt, other.control, other.command)
    }
}

impl Eq for Shortcut {}

impl core::hash::Hash for Shortcut {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        (self.key, self.primary, self.shift, self.alt, self.control, self.command).hash(state);
    }
}

impl Shortcut {
    /// `key` alone.
    pub const fn new(key: Key) -> Self {
        Shortcut { key, primary: false, shift: false, alt: false, control: false, command: false, repeats: false, composes: false, apple: false }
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

    /// Runs again while its key is held, at the keyboard's repeat rate (a
    /// zoom, a step). Without it a held key runs it once.
    pub const fn repeating(mut self) -> Self {
        self.repeats = true;
        self
    }

    /// Whether it runs again while its key is held ([`repeating`](Self::repeating)).
    pub const fn repeats(&self) -> bool { self.repeats }

    /// Runs even while an input method is composing text (its key is
    /// otherwise the input method's).
    pub const fn while_composing(mut self) -> Self {
        self.composes = true;
        self
    }

    /// Whether it runs while an input method composes ([`while_composing`](Self::while_composing)).
    pub const fn composes(&self) -> bool { self.composes }

    /// Only on platforms whose primary modifier is Command (macOS, iOS):
    /// a key that means something else elsewhere.
    pub const fn apple_only(mut self) -> Self {
        self.apple = true;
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
    /// `pagedown`, `menu`, `minus`, `f1`–`f24`), joined by `-`. ASCII, any case.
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
        (!self.apple || primary_is_command) && same_key(&self.key, key) && modifiers.shift == self.shift && modifiers.alt == self.alt && modifiers.control == control && modifiers.platform == command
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
    if eq(part, b"minus") {
        return Some(Key::Char('-'));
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
    // A default belongs to a command, not to each button that presents it.
    declared: alloc::collections::BTreeSet<NameId>,
}

impl Keymap {
    fn kit() -> Self {
        let mut bindings = Vec::new();
        // Moves go on while their key is held; dismissing and the context
        // menu happen once.
        let kit = |shortcut: Shortcut, action: KitAction| (if matches!(action, KitAction::Dismiss | KitAction::ContextMenu) { shortcut } else { shortcut.repeating() }, intern(&action));
        bindings.push(kit(Shortcut::new(Key::Escape), KitAction::Dismiss));
        // Ctrl-Tab moves focus too, out of a field where Tab types a tab
        // (bound before Tab, so Tab is the key shown).
        bindings.push(kit(Shortcut::new(Key::Tab).control(), KitAction::FocusNext));
        bindings.push(kit(Shortcut::new(Key::Tab).control().shift(), KitAction::FocusPrevious));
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
        // Control+Enter on macOS, where Shift+F10 is unusual (React Aria's
        // `useContextMenu`); elsewhere it is free for the app.
        bindings.push(kit(Shortcut::new(Key::Enter).control().apple_only(), KitAction::ContextMenu));
        bindings.push(kit(Shortcut::new(Key::F(6)), KitAction::NextLandmark));
        bindings.push(kit(Shortcut::new(Key::F(6)).shift(), KitAction::PreviousLandmark));
        bindings.push(kit(Shortcut::new(Key::F(6)).alt(), KitAction::MainLandmark));
        // A word with Control (Windows, Linux) or Option (macOS), the line
        // with Command.
        for (key, word, line) in [(Key::Backspace, KitAction::DeleteWordBackward, KitAction::DeleteToLineStart), (Key::Delete, KitAction::DeleteWordForward, KitAction::DeleteToLineEnd)] {
            bindings.push(kit(Shortcut::new(key).control(), word));
            bindings.push(kit(Shortcut::new(key).alt(), word));
            bindings.push(kit(Shortcut::new(key).command(), line));
        }
        Keymap { bindings, declared: Default::default() }
    }
}

crate::local::app_local! {
    static KEYMAP: RefCell<Keymap> = RefCell::new(Keymap::kit());
}

/// Intern a command and install its optional default once per keymap.
/// Explicit user bindings win even when added before mounting the control.
pub(crate) fn action_name(action: &impl Action) -> NameId {
    let name = intern(action);
    if let Some(shortcut) = action.default_shortcut() {
        KEYMAP.with(|keymap| {
            let mut map = keymap.borrow_mut();
            if map.declared.insert(name) && !map.bindings.iter().any(|(_, other)| *other == name) {
                map.bindings.insert(0, (shortcut, name));
            }
        });
    }
    name
}

/// Run `action` when `shortcut` is pressed (in addition to its other
/// shortcuts).
pub fn bind(shortcut: Shortcut, action: impl Action) {
    let action = intern(&action);
    KEYMAP.with(|keymap| keymap.borrow_mut().bindings.push((shortcut, action)));
}

/// Bind `action` to exactly `shortcuts`, removing its other bindings.
pub fn rebind(action: impl Action, shortcuts: impl IntoIterator<Item = Shortcut>) {
    let action = action_name(&action);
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
    shortcut_of(action_name(&action))
}

/// The actions bound to a key press, newest binding first.
pub(crate) fn actions_for(key: &Key, modifiers: Modifiers) -> Vec<NameId> {
    let primary_is_command = crate::platform::platform().primary_is_command();
    KEYMAP.with(|keymap| keymap.borrow().bindings.iter().rev().filter(|(shortcut, _)| shortcut.matches(key, modifiers, primary_is_command)).map(|(_, action)| *action).collect())
}

/// The actions a key press runs, newest binding first; for a held key's
/// auto-repeat (`repeat`), those whose shortcut repeats.
pub(crate) fn actions_for_press(key: &Key, modifiers: Modifiers, repeat: bool) -> Vec<NameId> {
    let primary_is_command = crate::platform::platform().primary_is_command();
    KEYMAP.with(|keymap| keymap.borrow().bindings.iter().rev().filter(|(shortcut, _)| shortcut.matches(key, modifiers, primary_is_command) && (!repeat || shortcut.repeats)).map(|(_, action)| *action).collect())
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

    /// Whether the keymap binds this key press to `action` (a text field's
    /// [`KitAction::DeleteWordBackward`]), among whatever else it runs.
    pub fn runs(&self, action: KitAction) -> bool {
        actions_for(&self.key, self.modifiers).contains(&intern(&action))
    }
}

// ------------------------------------------------------------ keymap files

/// One keymap of a [`KeymapFile`]: shortcuts bound to actions by name, in
/// an optional context.
///
/// In JSON, `{"context": "Editor", "bindings": {"mod-s": "Save"}}`: each
/// key a shortcut as [`Shortcut::parse`] reads it, each value an action's
/// name ([`register`]); no `context` for bindings that apply everywhere.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeymapSection {
    /// Where the bindings apply (`"Editor"`), or everywhere.
    pub context: Option<String>,
    /// Shortcut text and action name, in the file's order.
    pub bindings: Vec<(String, String)>,
}

impl KeymapSection {
    /// A section that applies everywhere.
    pub fn new(bindings: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>) -> Self {
        KeymapSection { context: None, bindings: bindings.into_iter().map(|(k, a)| (k.into(), a.into())).collect() }
    }

    /// A section for `context`.
    pub fn with_context(context: impl Into<String>, bindings: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>) -> Self {
        KeymapSection { context: Some(context.into()), ..Self::new(bindings) }
    }

    /// The action name `shortcut` (as written) is bound to here.
    pub fn get(&self, shortcut: &str) -> Option<&str> {
        self.bindings.iter().find(|(k, _)| k == shortcut).map(|(_, action)| action.as_str())
    }

    fn from_value(value: &crate::json::Value) -> Result<Self, KeymapFileError> {
        use crate::json::Value;
        let context = match value.get("context") {
            None | Some(Value::Null) => None,
            Some(Value::String(context)) => Some(context.clone()),
            Some(_) => return Err(KeymapFileError::Format(String::from("a context is a string"))),
        };
        let Some(Value::Object(members)) = value.get("bindings") else {
            return Err(KeymapFileError::Format(String::from("a keymap has an object of bindings")));
        };
        let bindings = members.iter().map(|(shortcut, action)| match action {
            Value::String(action) => Ok((shortcut.clone(), action.clone())),
            _ => Err(KeymapFileError::Format(alloc::format!("the action bound to {shortcut:?} is not a name"))),
        });
        Ok(KeymapSection { context, bindings: bindings.collect::<Result<_, _>>()? })
    }

    fn to_value(&self) -> crate::json::Value {
        use crate::json::Value;
        let mut members = Vec::new();
        if let Some(context) = &self.context { members.push((String::from("context"), Value::str(context.as_str()))); }
        members.push((String::from("bindings"), Value::Object(self.bindings.iter().map(|(k, a)| (k.clone(), Value::str(a.as_str()))).collect())));
        Value::Object(members)
    }
}

/// A binding of a [`KeymapFile`], listed with its context
/// ([`KeymapFile::bindings`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindingSpec {
    /// The shortcut as written (`"mod-s"`).
    pub keystrokes: String,
    /// The action's name.
    pub action_name: String,
    /// The section's context, if any.
    pub context: Option<String>,
}

/// Why a keymap file cannot be read or loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum KeymapFileError {
    /// Not JSON, or not a keymap or list of keymaps: why.
    Format(String),
    /// A shortcut that does not parse ([`Shortcut::parse`]), and why.
    Shortcut(String, ShortcutError),
    /// An action name nothing [`register`]ed.
    UnknownAction(String),
}

impl core::fmt::Display for KeymapFileError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            KeymapFileError::Format(why) => write!(f, "not a keymap: {why}"),
            KeymapFileError::Shortcut(text, why) => write!(f, "{text:?} is not a shortcut ({why:?})"),
            KeymapFileError::UnknownAction(name) => write!(f, "no action is named {name:?}"),
        }
    }
}

/// Keymaps as a file holds them: a collection of [`KeymapSection`]s, read
/// from and written to JSON, either one keymap object or a list of them.
/// Loading one ([`load`]) binds its actions by their registered names.
///
/// ```
/// use craft_ui::keymap::KeymapFile;
/// let file = KeymapFile::from_json(r#"[{"bindings": {"mod-s": "Save"}}, {"context": "Menu", "bindings": {"enter": "Select"}}]"#).unwrap();
/// assert_eq!(file.keymaps()[1].context.as_deref(), Some("Menu"));
/// assert_eq!(KeymapFile::from_json(&file.to_json()), Ok(file));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeymapFile {
    keymaps: Vec<KeymapSection>,
}

impl KeymapFile {
    /// No keymaps.
    pub fn new() -> Self { Self::default() }

    /// The keymaps in `json`: one keymap object or a list of them.
    pub fn from_json(json: &str) -> Result<Self, KeymapFileError> {
        let mut file = Self::new();
        file.load_json(json)?;
        Ok(file)
    }

    /// Adds the keymaps in `json` (one keymap object or a list of them)
    /// after those it has; nothing if it is not a keymap file.
    pub fn load_json(&mut self, json: &str) -> Result<(), KeymapFileError> {
        use crate::json::Value;
        let value = crate::json::parse(json).map_err(KeymapFileError::Format)?;
        let sections = match &value {
            Value::Array(items) => items.iter().map(KeymapSection::from_value).collect::<Result<Vec<_>, _>>()?,
            _ => alloc::vec![KeymapSection::from_value(&value)?],
        };
        self.keymaps.extend(sections);
        Ok(())
    }

    /// The keymaps as JSON: a list of keymap objects.
    pub fn to_json(&self) -> String {
        crate::json::Value::Array(self.keymaps.iter().map(KeymapSection::to_value).collect()).to_json()
    }

    /// Its keymaps, in order.
    pub fn keymaps(&self) -> &[KeymapSection] { &self.keymaps }

    /// Adds `keymap` after those it has.
    pub fn add(&mut self, keymap: KeymapSection) { self.keymaps.push(keymap); }

    /// Every binding of every keymap, in order, with its context.
    pub fn bindings(&self) -> Vec<BindingSpec> {
        self.keymaps.iter().flat_map(|keymap| keymap.bindings.iter().map(|(keystrokes, action_name)| BindingSpec {
            keystrokes: keystrokes.clone(),
            action_name: action_name.clone(),
            context: keymap.context.clone(),
        })).collect()
    }
}

impl KeymapFile {
    /// The keymaps for `context` (`None`: those that apply everywhere),
    /// resolved: each shortcut parsed and each action found by its
    /// registered name ([`register`]). Bind them on the subtree that is
    /// the context with [`Element::keymap`](crate::rx::Element::keymap),
    /// and show them with [`ContextKeymap::shortcut_for`]. An error if a
    /// shortcut or a name is wrong, as [`load`] gives.
    pub fn context(&self, context: Option<&str>) -> Result<ContextKeymap, KeymapFileError> {
        let mut bindings = Vec::new();
        for keymap in self.keymaps.iter().filter(|keymap| keymap.context.as_deref() == context) {
            for (text, name) in &keymap.bindings {
                let shortcut = Shortcut::parse(text).map_err(|why| KeymapFileError::Shortcut(text.clone(), why))?;
                let action = action_named(name).ok_or_else(|| KeymapFileError::UnknownAction(name.clone()))?;
                bindings.push((shortcut, action));
            }
        }
        Ok(ContextKeymap { context: context.map(String::from), bindings })
    }
}

/// A context's keymaps from a [`KeymapFile`], resolved
/// ([`KeymapFile::context`]): what a subtree binds
/// ([`Element::keymap`](crate::rx::Element::keymap)) and what its menus
/// and hints show for an action.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContextKeymap {
    context: Option<String>,
    bindings: Vec<(Shortcut, NameId)>,
}

impl ContextKeymap {
    /// The context (`None`: everywhere).
    pub fn name(&self) -> Option<&str> { self.context.as_deref() }

    /// The shortcut that runs `action` in this context: its own newest
    /// binding of it, else the app's keymap's ([`shortcut_for`]), as a
    /// key press inside the context finds them.
    pub fn shortcut_for(&self, action: impl Action) -> Option<Shortcut> {
        let id = intern(&action);
        self.bindings.iter().rev().find(|(_, bound)| *bound == id).map(|(shortcut, _)| *shortcut).or_else(|| shortcut_for(action))
    }

    /// [`shortcut_for`](Self::shortcut_for) the action registered as
    /// `name` ([`register`]); `None` when no action has that name.
    pub fn shortcut_named(&self, name: &str) -> Option<Shortcut> {
        let id = action_named(name)?;
        self.bindings.iter().rev().find(|(_, bound)| *bound == id).map(|(shortcut, _)| *shortcut).or_else(|| shortcut_of(id))
    }

    /// Its bindings, oldest first.
    pub(crate) fn bindings(&self) -> &[(Shortcut, NameId)] { &self.bindings }
}

/// The shortcut the action registered as `name` ([`register`]) is bound
/// to most recently in the app's keymap, as [`shortcut_for`].
pub fn shortcut_named(name: &str) -> Option<Shortcut> {
    shortcut_of(action_named(name)?)
}

fn shortcut_of(action: NameId) -> Option<Shortcut> {
    KEYMAP.with(|keymap| keymap.borrow().bindings.iter().rev().find(|(_, bound)| *bound == action).map(|(shortcut, _)| *shortcut))
}

crate::local::app_local! {
    // Action names for keymap files, newest last.
    static NAMES: RefCell<Vec<(String, NameId)>> = RefCell::new(Vec::new());
}

/// Names `action` `name` in keymap files ([`KeymapFile`], [`load`],
/// [`save`]); a later registration of the name wins. The kit's actions are
/// named by their variants (`"Dismiss"`, `"FocusNext"`, ...) unless
/// registered otherwise.
pub fn register(name: impl Into<String>, action: impl Action) {
    let action = intern(&action);
    NAMES.with(|names| names.borrow_mut().push((name.into(), action)));
}

/// The action registered as `name`, or the kit action of that name.
fn action_named(name: &str) -> Option<NameId> {
    NAMES.with(|names| names.borrow().iter().rev().find(|(n, _)| n == name).map(|(_, action)| *action))
        .or_else(|| KIT_NAMES.iter().find(|(n, _)| *n == name).map(|(_, action)| intern(action)))
}

/// The name `action` has in keymap files.
fn name_of(action: NameId) -> Option<String> {
    NAMES.with(|names| names.borrow().iter().rev().find(|(_, a)| *a == action).map(|(n, _)| n.clone()))
        .or_else(|| KIT_NAMES.iter().find(|(_, kit)| intern(kit) == action).map(|(n, _)| String::from(*n)))
}

const KIT_NAMES: [(&str, KitAction); 10] = [
    ("Dismiss", KitAction::Dismiss),
    ("FocusNext", KitAction::FocusNext),
    ("FocusPrevious", KitAction::FocusPrevious),
    ("Up", KitAction::Up),
    ("Down", KitAction::Down),
    ("Left", KitAction::Left),
    ("Right", KitAction::Right),
    ("First", KitAction::First),
    ("Last", KitAction::Last),
    ("ContextMenu", KitAction::ContextMenu),
];

/// Binds the keymaps of `file` that have no context, as [`bind`] does, in
/// order: each action by its registered name ([`register`]). Nothing is
/// bound if a shortcut or a name is wrong. A keymap with a context is for
/// the subtree that is that context: craft_ui binds a subtree's keys on
/// the subtree ([`KeymapFile::context`], `Element::keymap`).
pub fn load(file: &KeymapFile) -> Result<(), KeymapFileError> {
    let mut bound = Vec::new();
    for keymap in file.keymaps.iter().filter(|keymap| keymap.context.is_none()) {
        for (text, name) in &keymap.bindings {
            let shortcut = Shortcut::parse(text).map_err(|why| KeymapFileError::Shortcut(text.clone(), why))?;
            let action = action_named(name).ok_or_else(|| KeymapFileError::UnknownAction(name.clone()))?;
            bound.push((shortcut, action));
        }
    }
    KEYMAP.with(|keymap| keymap.borrow_mut().bindings.extend(bound));
    Ok(())
}

/// The keymap's bindings as a file of one keymap with no context, oldest
/// first, so that [`reset`] then [`load`] of it binds the same: those
/// whose actions have a name ([`register`]).
pub fn save() -> KeymapFile {
    let bindings = KEYMAP.with(|keymap| keymap.borrow().bindings.iter().filter_map(|(shortcut, action)| Some((shortcut.text(), name_of(*action)?))).collect());
    KeymapFile { keymaps: alloc::vec![KeymapSection { context: None, bindings }] }
}

impl Shortcut {
    /// The shortcut as [`parse`](Self::parse) reads it (`mod-shift-s`,
    /// `escape`, `f2`): for keymap files.
    pub fn text(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        for (on, name) in [(self.primary, "mod"), (self.command, "cmd"), (self.control, "ctrl"), (self.alt, "alt"), (self.shift, "shift")] {
            if on { parts.push(String::from(name)); }
        }
        parts.push(match self.key {
            Key::Char(' ') | Key::Space => String::from("space"),
            Key::Char('-') => String::from("minus"),
            Key::Char(c) => c.to_lowercase().collect(),
            Key::Enter => String::from("enter"),
            Key::Escape => String::from("escape"),
            Key::Tab => String::from("tab"),
            Key::Backspace => String::from("backspace"),
            Key::Delete => String::from("delete"),
            Key::Left => String::from("left"),
            Key::Right => String::from("right"),
            Key::Up => String::from("up"),
            Key::Down => String::from("down"),
            Key::Home => String::from("home"),
            Key::End => String::from("end"),
            Key::PageUp => String::from("pageup"),
            Key::PageDown => String::from("pagedown"),
            Key::ContextMenu => String::from("menu"),
            Key::F(n) => alloc::format!("f{n}"),
        });
        parts.join("-")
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
