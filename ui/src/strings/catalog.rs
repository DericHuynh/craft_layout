//! Translations loaded at run time (`ui/docs/design/REDESIGN.md` 3.10, fix 1 and fix 5
//! layer 4): a language as data beside the binary, fetched when it is
//! negotiated, checked against the messages the binary has when it loads,
//! and brought up to the binary's schema by the migrations recorded since
//! it was built.
//!
//! A catalog is text, an entry a line:
//!
//! ```text
//! # catalog TaskMsg de version 3
//! Title = Aufgaben
//! DueOn #3f2a1b2c = Fällig am {day}
//! Open = {0 -> one: Noch eine Aufgabe übrig; other: Noch {0} Aufgaben übrig}
//! Save.tooltip = Das {{Dokument}} speichern
//! ```
//!
//! A message's name, optionally the stamp of the English it was made from,
//! and its text: arguments by position (`{0}`) or field (`{day}`), a choice
//! by plural category (`{0 -> one: …; other: …}`, the whole text) or by
//! an argument's case (`{who -> she: …; other: …}`), braces
//! doubled. `Name.part` is one of its other texts (`tooltip`, `label`,
//! `description`, `placeholder`, `access-key`).

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::{Arg, MessagePart, Strings, fill};
use crate::name::Message;
use alloc::string::String;
use alloc::vec::Vec;

/// A language's strings for `M`, loaded at run time ([`Catalog::load`]).
pub struct Catalog<M> {
    language: crate::intl::Language,
    version: u32,
    entries: Vec<Entry>,
    /// What did not load, a line each: shown by the app's tooling, never
    /// fatal (a message falls back to the chain).
    pub problems: Vec<String>,
    stamps: Vec<(&'static str, u32)>,
    _m: core::marker::PhantomData<fn() -> M>,
}

struct Entry {
    name: String,
    part: Option<MessagePart>,
    text: Text,
    stamp: Option<u32>,
}

enum Text {
    Plain(String),
    /// A choice by the plural category of an argument (its name or index).
    Plural(String, Vec<(crate::intl::PluralCategory, String)>),
    /// A choice by an argument's case (`super::MessageArg::case`), `other`
    /// for the rest.
    Select(String, Vec<(String, String)>),
}

/// A part's name in a catalog.
fn part_named(name: &str) -> Option<MessagePart> {
    Some(match name {
        "tooltip" => MessagePart::Tooltip,
        "label" => MessagePart::Label,
        "description" => MessagePart::Description,
        "placeholder" => MessagePart::Placeholder,
        "access-key" => MessagePart::AccessKey,
        _ => return None,
    })
}

impl<M: Message> Catalog<M> {
    /// Reads `text`, keeping the entries whose message the binary has and
    /// whose texts name only its arguments; the rest are [`problems`](Self::problems).
    pub fn load(text: &str) -> Self { Self::load_migrating(text, "") }

    /// Reads `text` as [`load`](Self::load) does, first bringing it from the
    /// version it was built at to the binary's by `migrations` (the text of
    /// `M.lock.migrations`): a renamed message's entry moves to its new
    /// name, a renamed field's placeholders follow it, a deleted message's
    /// entry goes, and a reworded one stays (stale by its stamp).
    pub fn load_migrating(text: &str, migrations: &str) -> Self {
        let mut catalog = Catalog { language: crate::intl::Language::english(), version: 0, entries: Vec::new(), problems: Vec::new(), stamps: Vec::new(), _m: core::marker::PhantomData };
        let mut raw = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim_end();
            if let Some(header) = line.strip_prefix("# catalog ") {
                let words: Vec<&str> = header.split_whitespace().collect();
                if let Some(tag) = words.get(1) && let Ok(language) = crate::intl::Language::parse(tag) { catalog.language = language; }
                if let Some(at) = words.iter().position(|w| *w == "version") && let Some(v) = words.get(at + 1).and_then(|v| v.parse().ok()) { catalog.version = v; }
                continue;
            }
            if line.trim().is_empty() || line.starts_with('#') { continue; }
            let Some((head, body)) = line.split_once(" = ") else { catalog.problems.push(alloc::format!("line {}: expected `Name = text`", n + 1)); continue };
            let (head, stamp) = match head.split_once(" #") {
                Some((head, stamp)) => (head, u32::from_str_radix(stamp.trim(), 16).ok()),
                None => (head, None),
            };
            let (name, part) = match head.trim().split_once('.') {
                Some((name, part)) => match part_named(part) {
                    Some(part) => (name, Some(part)),
                    None => { catalog.problems.push(alloc::format!("line {}: no text `.{part}`", n + 1)); continue }
                },
                None => (head.trim(), None),
            };
            let Some(text) = parse_text(body) else { catalog.problems.push(alloc::format!("line {}: a choice is `{{arg -> one: …; other: …}}`", n + 1)); continue };
            raw.push((n + 1, Entry { name: String::from(name), part, text, stamp }));
        }
        catalog.migrate(&mut raw, migrations);
        // Checked against the binary's messages, after migrating.
        let schema = M::schema();
        for (line, entry) in raw {
            let Some(message) = schema.iter().find(|s| s.name == entry.name) else {
                catalog.problems.push(alloc::format!("line {line}: {} has no message `{}`", core::any::type_name::<M>(), entry.name));
                continue;
            };
            let fits = match &entry.text {
                Text::Plain(t) => super::template_fits_args(t, message.arity, message.names),
                Text::Plural(arg, cases) => cases.iter().all(|(_, t)| super::template_fits_args(t, message.arity, message.names)) && names_arg(arg, message),
                Text::Select(arg, cases) => cases.iter().all(|(_, t)| super::template_fits_args(t, message.arity, message.names)) && names_arg(arg, message),
            };
            if !fits { catalog.problems.push(alloc::format!("line {line}: `{}` names an argument it does not have", entry.name)); continue; }
            if let (Some(stamp), None) = (entry.stamp, entry.part) { catalog.stamps.push((message.name, stamp)); }
            catalog.entries.push(entry);
        }
        catalog
    }

    /// The text of `name`'s entry (its main text, or `part`'s), as the
    /// catalog writes it: what an export to a vendor carries.
    pub fn entry(&self, name: &str, part: Option<MessagePart>) -> Option<String> {
        let entry = self.entries.iter().find(|e| e.name == name && e.part == part)?;
        Some(match &entry.text {
            Text::Plain(t) => t.clone(),
            Text::Plural(arg, cases) => {
                let cases: Vec<String> = cases.iter().map(|(c, t)| alloc::format!("{}: {t}", category_name(*c))).collect();
                alloc::format!("{{{arg} -> {}}}", cases.join("; "))
            }
            Text::Select(arg, cases) => {
                let cases: Vec<String> = cases.iter().map(|(c, t)| alloc::format!("{c}: {t}")).collect();
                alloc::format!("{{{arg} -> {}}}", cases.join("; "))
            }
        })
    }

    /// The schema version it is at (its header's, after migrating).
    pub fn version(&self) -> u32 { self.version }

    /// Applies the migrations after this catalog's version to `entries`.
    fn migrate(&mut self, entries: &mut Vec<(usize, Entry)>, migrations: &str) {
        let mut version = 0u32;
        for line in migrations.lines() {
            if let Some(v) = line.strip_prefix("# version ") { version = v.trim().parse().unwrap_or(version); continue; }
            if version <= self.version { continue; }
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.as_slice() {
                ["rename", from, "->", to] => {
                    for (_, entry) in entries.iter_mut() { if entry.name == *from { entry.name = String::from(*to); } }
                }
                ["rename-field", from, "->", to] => {
                    let (Some((message, old)), Some((_, new))) = (from.split_once('.'), to.split_once('.')) else { continue };
                    let (old_ref, new_ref) = (alloc::format!("{{{old}}}"), alloc::format!("{{{new}}}"));
                    for (_, entry) in entries.iter_mut().filter(|(_, e)| e.name == message) {
                        match &mut entry.text {
                            Text::Plain(t) => *t = t.replace(&old_ref, &new_ref),
                            Text::Plural(arg, cases) => {
                                if arg == old { *arg = String::from(new); }
                                for (_, t) in cases { *t = t.replace(&old_ref, &new_ref); }
                            }
                            Text::Select(arg, cases) => {
                                if arg == old { *arg = String::from(new); }
                                for (_, t) in cases { *t = t.replace(&old_ref, &new_ref); }
                            }
                        }
                    }
                }
                ["delete", name] => entries.retain(|(_, e)| e.name != *name),
                // A changed English: the entry stays, its stamp now stale.
                ["reword", _] | [] => {}
                _ => self.problems.push(alloc::format!("migration not understood: {line}")),
            }
        }
        self.version = self.version.max(version);
    }

    fn find(&self, message: &M, part: Option<MessagePart>) -> Option<&Entry> {
        let name = message.variant_name();
        self.entries.iter().find(|e| e.name == name && e.part == part)
    }

    fn render(&self, text: &Text, args: &[Arg]) -> String {
        match text {
            Text::Plain(t) => fill(t, args),
            Text::Plural(arg, cases) => {
                let category = super::arg(args, arg).and_then(|a| a.quantity.clone())
                    .map_or(crate::intl::PluralCategory::Other, |q| crate::intl::plural(&self.language, q));
                let chosen = cases.iter().find(|(c, _)| *c == category).or_else(|| cases.iter().find(|(c, _)| *c == crate::intl::PluralCategory::Other));
                chosen.map_or_else(String::new, |(_, t)| fill(t, args))
            }
            Text::Select(arg, cases) => {
                let case = super::arg(args, arg).and_then(|a| a.case.clone());
                let chosen = cases.iter().find(|(c, _)| case.as_deref().is_some_and(|case| super::same_case(case, c))).or_else(|| cases.iter().find(|(c, _)| c == "other"));
                chosen.map_or_else(String::new, |(_, t)| fill(t, args))
            }
        }
    }
}

/// Whether a choice's argument is one of `message`'s.
fn names_arg(arg: &str, message: &super::Schema) -> bool {
    match arg.parse::<usize>() {
        Ok(index) => message.names.is_empty() && index < message.arity,
        Err(_) => message.names.contains(&arg),
    }
}

/// `{0 -> one: …; other: …}` (by plural category), `{who -> she: …;
/// other: …}` (by case; any name that is not a category), or plain text.
fn parse_text(body: &str) -> Option<Text> {
    let inner = body.strip_prefix('{').and_then(|b| b.strip_suffix('}'));
    let Some((arg, cases)) = inner.and_then(|i| i.split_once(" -> ")) else { return Some(Text::Plain(String::from(body))) };
    let mut out = Vec::new();
    for case in cases.split("; ") {
        let (name, text) = case.split_once(": ")?;
        out.push((String::from(name.trim()), String::from(text)));
    }
    if !out.iter().any(|(name, _)| name == "other") { return None; }
    let arg = String::from(arg.trim());
    Some(if out.iter().all(|(name, _)| super::category_named(name).is_some()) {
        Text::Plural(arg, out.into_iter().filter_map(|(name, text)| Some((super::category_named(&name)?, text))).collect())
    } else {
        Text::Select(arg, out)
    })
}

impl<M: Message> Strings<M> for Catalog<M> {
    fn text(&self, message: &M) -> String {
        match self.find(message, None) {
            Some(entry) => self.render(&entry.text, &message.args()),
            None => message.english_marked(),
        }
    }

    fn part(&self, message: &M, part: MessagePart) -> Option<String> {
        self.find(message, Some(part)).map(|entry| self.render(&entry.text, &message.args()))
    }

    fn has(&self, message: &M) -> bool { self.find(message, None).is_some() }

    fn stamps(&self) -> Vec<(&'static str, u32)> { self.stamps.clone() }
}

/// A plural category's name in a catalog.
fn category_name(category: crate::intl::PluralCategory) -> &'static str {
    use crate::intl::PluralCategory as P;
    match category { P::Zero => "zero", P::One => "one", P::Two => "two", P::Few => "few", P::Many => "many", P::Other => "other" }
}

/// A part's name in a catalog.
pub(crate) fn part_name(part: MessagePart) -> &'static str {
    match part {
        MessagePart::Tooltip => "tooltip",
        MessagePart::Label => "label",
        MessagePart::Description => "description",
        MessagePart::Placeholder => "placeholder",
        MessagePart::AccessKey => "access-key",
    }
}

/// A part by its name in `#[messages]` (`Tooltip`).
pub(crate) fn part_of_variant(name: &str) -> Option<MessagePart> {
    Some(match name { "Tooltip" => MessagePart::Tooltip, "Label" => MessagePart::Label, "Description" => MessagePart::Description, "Placeholder" => MessagePart::Placeholder, "AccessKey" => MessagePart::AccessKey, _ => return None })
}
