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
use super::{Arg, MessagePart, Schema, Strings, fill};
use crate::name::Message;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

/// A language's strings for `M`, loaded at run time ([`Catalog::load`]).
pub struct Catalog<M> {
    language: crate::intl::Language,
    embedded_tag: Option<&'static str>,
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

impl Entry {
    fn key(&self) -> (&str, Option<&'static str>) {
        (&self.name, self.part.map(MessagePart::name))
    }
}

enum Text {
    Plain(String),
    /// A choice by the plural category of an argument (its name or index).
    Plural(String, Vec<(crate::intl::PluralCategory, String)>),
    /// A choice by an argument's case (`super::MessageArg::case`), `other`
    /// for the rest.
    Select(String, Vec<(String, String)>),
}

impl Text {
    fn fits(&self, message: &Schema) -> bool {
        let fits = |s: &str| super::template_fits_args(s, message.arity, message.names);
        match self {
            Self::Plain(t) => fits(t),
            Self::Plural(arg, cases) => names_arg(arg, message) && cases.iter().all(|(_, t)| fits(t)),
            Self::Select(arg, cases) => names_arg(arg, message) && cases.iter().all(|(_, t)| fits(t)),
        }
    }

    /// The selector, if present, also consumes an argument on every branch.
    fn each_template(&mut self, mut visit: impl FnMut(Option<&str>, Option<&str>, &mut String)) {
        match self {
            Self::Plain(t) => visit(None, None, t),
            Self::Plural(arg, cases) => for (category, t) in cases { visit(Some(arg), Some(category_name(*category)), t); },
            Self::Select(arg, cases) => for (case, t) in cases { visit(Some(arg), Some(case), t); },
        }
    }
}

fn unescape(template: &mut String) {
    if !template.contains('\\') { return; }
    let mut chars = template.chars().peekable();
    let mut out = String::with_capacity(template.len());
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek() {
                Some('n') => { chars.next(); out.push('\n'); continue; }
                Some('s') => { chars.next(); out.push(' '); continue; }
                Some('\\') => { chars.next(); out.push('\\'); continue; }
                _ => {}
            }
        }
        out.push(c);
    }
    *template = out;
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

    /// Load the section for `namespace` (a message enum's `NAMESPACE`) in
    /// a bundled catalog. Each section starts with `# catalog Name tag version N`.
    /// The static tag also supplies the subtree language and reading direction.
    /// Embedded templates support `\n`, `\s` (a space) and `\\`. Only templates
    /// are unescaped, so inserted values always remain literal.
    pub fn embedded(source: &str, namespace: &str, tag: &'static str) -> Self {
        let mut section = None;
        let mut problems = Vec::new();
        for (offset, _) in source.match_indices("# catalog ") {
            if offset != 0 && source.as_bytes()[offset - 1] != b'\n' { continue; }
            let tail = &source[offset..];
            let mut header = tail.lines().next().unwrap_or_default().split_whitespace().skip(2);
            if header.next() != Some(namespace) || header.next() != Some(tag) { continue; }
            if section.is_some() { problems.push(alloc::format!("duplicate catalog {namespace} {tag}")); }
            section = Some(tail.split_once("\n# catalog ").map_or(tail, |(body, _)| body));
        }
        if section.is_none() { problems.push(alloc::format!("missing catalog {namespace} {tag}")); }
        let mut catalog = Self::load(section.unwrap_or_default());
        catalog.problems.extend(problems);
        catalog.embedded_tag = Some(tag);
        for entry in &mut catalog.entries {
            entry.text.each_template(|_, _, template| unescape(template));
        }
        catalog
    }

    /// Reads `text` as [`load`](Self::load) does, first bringing it from the
    /// version it was built at to the binary's by `migrations` (the text of
    /// `M.lock.migrations`): a renamed message's entry moves to its new
    /// name, a renamed field's placeholders follow it, a deleted message's
    /// entry goes, and a reworded one stays (stale by its stamp).
    pub fn load_migrating(text: &str, migrations: &str) -> Self {
        let mut catalog = Catalog { embedded_tag: None, language: crate::intl::Language::english(), version: 0, entries: Vec::new(), problems: Vec::new(), stamps: Vec::new(), _m: core::marker::PhantomData };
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
            match parse_entry(head, body) {
                Ok(entry) => raw.push((n + 1, entry)),
                Err(problem) => catalog.problems.push(alloc::format!("line {}: {problem}", n + 1)),
            }
        }
        catalog.migrate(&mut raw, migrations);
        // Checked against the binary's messages, after migrating.
        let schema: BTreeMap<_, _> = M::schema().iter().map(|s| (s.name, s)).collect();
        for (line, entry) in raw {
            let Some(&message) = schema.get(entry.name.as_str()) else {
                catalog.problems.push(alloc::format!("line {line}: {} has no message `{}`", core::any::type_name::<M>(), entry.name));
                continue;
            };
            if !entry.text.fits(message) { catalog.problems.push(alloc::format!("line {line}: `{}` names an argument it does not have", entry.name)); continue; }
            if let (Some(stamp), None) = (entry.stamp, entry.part) { catalog.stamps.push((message.name, stamp)); }
            catalog.entries.push(entry);
        }
        // Stable order keeps the first definition when a permissive runtime
        // catalog (or a migration) supplies the same key more than once.
        catalog.entries.sort_by(|a, b| a.key().cmp(&b.key()));
        catalog
    }

    /// The text of `name`'s entry (its main text, or `part`'s), as the
    /// catalog writes it: what an export to a vendor carries.
    pub fn entry(&self, name: &str, part: Option<MessagePart>) -> Option<String> {
        let entry = self.find(name, part)?;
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

    fn find(&self, name: &str, part: Option<MessagePart>) -> Option<&Entry> {
        let key = (name, part.map(MessagePart::name));
        let index = self.entries.partition_point(|entry| entry.key() < key);
        self.entries.get(index).filter(|entry| entry.key() == key)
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

/// Check one complete embedded catalog, including its header. Unlike the
/// runtime loader, this requires a translation for every message and part.
/// Diagnostics count from the header's one-based line in the original file.
/// A missing entry is reported at the header, where its section starts.
/// Each choice must retain the English placeholders or use them as selectors.
/// Optional stamps, when present, are checked against the part's own English.
pub fn validate_section<M: Message>(section: &str, namespace: &str, tag: &str, first_line: usize) -> Vec<String> {
    validate_schema(M::schema(), section, namespace, tag, first_line)
}

fn validate_schema(schema: &[Schema], section: &str, namespace: &str, tag: &str, first_line: usize) -> Vec<String> {
    let mut problems = Vec::new();
    let mut lines = section.lines();
    let header = lines.next().unwrap_or_default().strip_prefix("# catalog ").unwrap_or_default();
    let mut fields = header.split_whitespace();
    if fields.next() != Some(namespace) || fields.next() != Some(tag)
        || fields.next() != Some("version") || fields.next().and_then(|s| s.parse::<u32>().ok()).is_none()
        || fields.next().is_some() || crate::intl::Language::parse(tag).is_err()
    {
        problems.push(alloc::format!("line {first_line}: expected `# catalog {namespace} {tag} version N`"));
    }

    let mut required = BTreeMap::new();
    for message in schema {
        required.insert(String::from(message.name), (message, message.english));
        for &(variant, english) in message.parts {
            if let Some(part) = part_of_variant(variant) {
                required.insert(alloc::format!("{}.{}", message.name, part.name()), (message, english));
            }
        }
    }

    let mut seen = BTreeMap::new();
    for (i, line) in lines.enumerate() {
        let number = first_line + 1 + i;
        if line.starts_with("# catalog ") {
            problems.push(alloc::format!("line {number}: unexpected catalog header in {namespace} {tag}: {line}"));
        }
        if line.starts_with('#') || line.trim().is_empty() { continue; }
        let line = line.trim_end();
        let Some((head, body)) = line.split_once(" = ").or_else(|| line.strip_suffix(" =").map(|head| (head, ""))) else {
            problems.push(alloc::format!("line {number}: {namespace}::{line}: expected `Name = text`"));
            continue;
        };
        let key = head.split_once(" #").map_or(head, |(key, _)| key).trim();
        let mut report = |reason: &str| problems.push(alloc::format!("line {number}: {namespace}::{key}: {reason}"));
        let first = seen.entry(key).or_insert(number);
        if *first != number {
            report(&alloc::format!("duplicate entry (first on line {first})"));
            continue;
        }
        let Some((message, english)) = required.remove(key) else {
            report("unknown message or part");
            continue;
        };
        let mut entry = match parse_entry(head, body) {
            Ok(entry) => entry,
            Err(problem) => { report(&problem); continue; }
        };
        if head.contains(" #") {
            let expected = if entry.part.is_some() { super::stamp(english, message.arity, message.names) } else { message.stamp };
            match entry.stamp {
                None => report("invalid translation stamp"),
                Some(stamp) if stamp != expected => report(&alloc::format!("stale translation (expected #{expected:08x}), source now {english:?}")),
                _ => {}
            }
        }
        if !entry.text.fits(message) {
            report("unknown argument or unmatched brace");
            continue;
        }
        let mut cases = BTreeSet::new();
        entry.text.each_template(|selector, case, template| {
            if let Some(case) = case {
                // Normalize the same way as same_case during selection.
                let normalized: String = case.chars().filter(|&c| c != '-' && c != '_')
                    .map(|c| c.to_ascii_lowercase()).collect();
                if normalized.is_empty() {
                    report("empty case name");
                } else if !cases.insert(normalized) {
                    report(&alloc::format!("duplicate case `{case}`"));
                }
            }
            unescape(template);
            if template.trim().is_empty() {
                report("empty translation");
                return;
            }
            for arg in placeholders(english) {
                if Some(arg) != selector && !placeholders(template).any(|name| name == arg) {
                    report(&alloc::format!("missing argument `{{{arg}}}`"));
                }
            }
        });
    }
    for key in required.keys() {
        problems.push(alloc::format!("line {first_line}: {namespace}::{key}: missing translation"));
    }
    problems
}

/// Both inputs have already passed `template_fits_args`. Ignore literal
/// doubled braces, including ones surrounding an actual placeholder.
fn placeholders(mut template: &str) -> impl Iterator<Item = &str> {
    core::iter::from_fn(move || loop {
        let (_, tail) = template.split_once('{')?;
        if let Some(rest) = tail.strip_prefix('{') {
            template = rest;
            continue;
        }
        let (arg, rest) = tail.split_once('}')?;
        template = rest;
        return Some(arg);
    })
}

fn parse_entry(head: &str, body: &str) -> Result<Entry, String> {
    let (head, stamp) = match head.split_once(" #") {
        Some((head, stamp)) => (head, u32::from_str_radix(stamp.trim(), 16).ok()),
        None => (head, None),
    };
    let (name, part) = match head.trim().split_once('.') {
        Some((name, part)) => (name, Some(part_named(part).ok_or_else(|| alloc::format!("no text `.{part}`"))?)),
        None => (head.trim(), None),
    };
    let text = parse_text(body).ok_or_else(|| String::from("a choice is `{arg -> one: …; other: …}`"))?;
    Ok(Entry { name: String::from(name), part, text, stamp })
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
    fn language(&self) -> Option<&'static str> { self.embedded_tag }

    fn text(&self, message: &M) -> String {
        match self.find(message.variant_name(), None) {
            Some(entry) => self.render(&entry.text, &message.args()),
            None => message.english_marked(),
        }
    }

    fn part(&self, message: &M, part: MessagePart) -> Option<String> {
        self.find(message.variant_name(), Some(part)).map(|entry| self.render(&entry.text, &message.args()))
    }

    fn has(&self, message: &M) -> bool { self.find(message.variant_name(), None).is_some() }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[crate::messages]
    pub enum Example {
        #[text("Save", Tooltip = "Save {{file}}")] Save,
        #[text("{0} files in {1}")] Files(u32, String),
        #[text("Hello {name}", Label = "Greeting")] Hello { name: String },
    }

    fn check(section: &str) -> Vec<String> {
        validate_section::<Example>(section, Example::NAMESPACE, "es", 41)
    }

    #[test]
    fn isolated_section_accepts_reordered_arguments_and_localized_choices() {
        let section = r"# catalog Example es version 2
# The label intentionally needs no name.
Hello.label = Saludo
Hello = Hola, {{{name}}}
Files = {0 -> one: Un archivo en {1}; other: En {1} hay {0} archivos}
Save.tooltip = Guardar {{archivo}}
Save = Guardar\narchivo";
        assert_eq!(check(section), Vec::<String>::new());
        let stamp = crate::strings::stamp("Save {{file}}", 0, &[]);
        let stamped = section.replace("Save.tooltip =", &alloc::format!("Save.tooltip #{stamp:08x} ="));
        assert_eq!(check(&stamped), Vec::<String>::new());
        let catalog = Catalog::<Example>::embedded(section, Example::NAMESPACE, "es");
        assert!(catalog.problems.is_empty(), "{:?}", catalog.problems);
        assert_eq!(catalog.version(), 2);
        assert_eq!(catalog.language(), Some("es"));
        assert_eq!(catalog.text(&Example::Save), "Guardar\narchivo");
        assert_eq!(catalog.part(&Example::Save, MessagePart::Tooltip).as_deref(), Some("Guardar {archivo}"));
        let files = catalog.text(&Example::Files(1, "Casa".into()));
        assert_eq!(crate::strings::strip_isolates(&files).0, "Un archivo en Casa");
    }

    #[test]
    fn diagnostics_identify_the_file_line_and_message_part() {
        let problems = check(r"# catalog Example es version 1
Save = Guardar
Save #12345678 = Repetido
Save.tooltip = \s\n
Save.label = Etiqueta
Gone = Obsoleto
Files = {0 -> one: Un archivo; other: {0} archivos en {1}}
Hello = Hola {who}");
        for expected in [
            "line 43: Example::Save: duplicate entry (first on line 42)",
            "line 44: Example::Save.tooltip: empty translation",
            "line 45: Example::Save.label: unknown message or part",
            "line 46: Example::Gone: unknown message or part",
            "line 47: Example::Files: missing argument `{1}`",
            "line 48: Example::Hello: unknown argument",
            "line 41: Example::Hello.label: missing translation",
        ] {
            assert!(problems.iter().any(|p| p.contains(expected)), "{expected}: {problems:?}");
        }
    }

    #[test]
    fn check_header_stamps_missing_keys_and_literal_braces() {
        let problems = check(r"# catalog Example ar version 1
Save.tooltip #00000000 = Guardar
Files = {1} archivos {{0}}
Hello #oops = Hola {name}
Hello.label = ");
        for expected in [
            "line 41: expected `# catalog Example es version N`",
            "line 42: Example::Save.tooltip: stale translation",
            "line 43: Example::Files: missing argument `{0}`",
            "line 44: Example::Hello: invalid translation stamp",
            "line 45: Example::Hello.label: empty translation",
            "line 41: Example::Save: missing translation",
        ] {
            assert!(problems.iter().any(|p| p.contains(expected)), "{expected}: {problems:?}");
        }
    }

    #[test]
    fn choices_reject_duplicate_categories_and_equivalent_case_names() {
        let problems = check(r"# catalog Example es version 1
Files = {0 -> one: {1}; one: {1}; other: {1}}
Hello = {name -> first_time: Hola; FirstTime: Otra vez; other: Buenas}");
        assert!(problems.iter().any(|p| p.contains("line 42: Example::Files: duplicate case")));
        assert!(problems.iter().any(|p| p.contains("line 43: Example::Hello: duplicate case")));
        let malformed = check("# catalog Example es version 1\nFiles = {999999999999999999999999999999}");
        assert!(malformed.iter().any(|p| p.contains("line 42: Example::Files: unknown argument")));
    }

    #[test]
    fn runtime_lookup_preserves_first_entry_for_each_key_after_migration() {
        let catalog = Catalog::<Example>::load_migrating(
            "Save.tooltip = first tip\nOld = first\nFiles = {0} {1}\nSave = last\nSave.tooltip = last tip",
            "# version 1\nrename Old -> Save",
        );
        assert!(catalog.problems.is_empty());
        assert_eq!(catalog.text(&Example::Save), "first");
        assert_eq!(catalog.entry("Save", Some(MessagePart::Tooltip)).as_deref(), Some("first tip"));
        assert_eq!(catalog.entry("Save", Some(MessagePart::Label)), None);
        assert_eq!(catalog.entry("Hello", None), None);
        assert!(catalog.has(&Example::Files(2, String::new())));
    }
}
