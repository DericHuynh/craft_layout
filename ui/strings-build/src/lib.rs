//! Translations as resource files, compiled into `impl Strings<M>` by a
//! build script (`docs/history/STYLING.md` §5, phase K).
//!
//! A translator writes one file per language for a message enum, with no
//! Rust in it:
//!
//! ```text
//! # German for the task list.
//! Title = Aufgaben
//! Due = Fällig am { $0 }
//! Open = { $0 ->
//!     [one] { $0 } offene Aufgabe
//!    *[other] { $0 } offene Aufgaben
//! }
//! ```
//!
//! Each entry is a message's name and its text. `{ $0 }` is the message's
//! first argument, written as the app shows it (a date or a number for the
//! formatting region). `{ $0 -> … }` chooses a text by the plural category
//! of a numeric argument in the file's language (`zero`, `one`, `two`,
//! `few`, `many`, `other`; the one marked `*` is also used for the rest).
//! `{{` and `}}` are braces. A line that starts with space continues the
//! entry above it.
//!
//! A message with several texts (a tooltip, an accessible name, an access
//! key: `MessagePart`) has them under its value, each on an indented line
//! that starts with a dot, so a translator sees them together:
//!
//! ```text
//! Save = Speichern
//!     .tooltip = Das Dokument speichern
//!     .access-key = S
//! ```
//!
//! A term is a noun several messages share, with the forms the language
//! needs. Its name starts with a dash; it can vary by a named form, and
//! carry facts about itself (its gender, say) that messages choose by:
//!
//! ```text
//! -app = { $case ->
//!    *[nominative] die Aufgabenliste
//!     [dative] der Aufgabenliste
//! }
//!     .gender = feminine
//! Welcome = Willkommen bei { -app(case: "dative") }
//! Opened = { -app.gender ->
//!     [masculine] { -app } wurde geöffnet, er ist bereit
//!    *[other] { -app } wurde geöffnet, sie ist bereit
//! }
//! ```
//!
//! Terms belong to their file and are written into the messages when the
//! file is compiled: they cost nothing at run time.
//!
//! The app's build script compiles them:
//!
//! ```no_run
//! // build.rs
//! use craft_ui_strings::{Resource, build};
//! build(&[Resource::new("locales/de/tasks.ftl", "de", "crate::TaskMsg", "crate::task_msg_views", "German")], "strings.rs");
//! ```
//!
//! and the app includes the result, `include!(concat!(env!("OUT_DIR"), "/strings.rs"));`,
//! which defines `pub struct German;` with `impl Strings<TaskMsg> for German`.
//!
//! The build fails when a file is wrong, in the place that knows:
//!
//! - a file that does not parse fails in the build script, with its line;
//! - a message the enum has and the file lacks fails the compiler's
//!   exhaustiveness check on the generated `match` (unless the resource is
//!   [`partial`](Resource::partial), as a regional variant is);
//! - a name the enum does not have, an argument a message does not have, a
//!   text a message does not have, or (in a complete resource) one it has
//!   and the file lacks, fails a generated `const` assertion that names the
//!   file and the line.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// One resource file and the Rust it becomes.
#[derive(Clone, Debug)]
pub struct Resource {
    /// The file, relative to the package (or absolute).
    pub file: PathBuf,
    /// Its language, a BCP 47 tag: plural forms are chosen by its rules.
    pub language: String,
    /// The message enum's path where the result is included (`crate::TaskMsg`).
    pub message: String,
    /// The enum's views module (`TaskMsg`'s is `task_msg_views`).
    pub views: String,
    /// The name of the unit struct to define.
    pub name: String,
    /// Whether it may translate only some messages: it then says which
    /// (`Strings::has`) and what is over it answers the rest.
    pub partial: bool,
}

impl Resource {
    pub fn new(file: impl Into<PathBuf>, language: &str, message: &str, views: &str, name: &str) -> Self {
        Resource { file: file.into(), language: language.into(), message: message.into(), views: views.into(), name: name.into(), partial: false }
    }

    /// A resource that holds only what differs from the strings under it.
    pub fn partial(mut self) -> Self {
        self.partial = true;
        self
    }
}

/// What is wrong with a resource file, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize,
    pub message: String,
}

/// An argument as a pattern names it: `$0` by position, `$date` by a
/// struct variant's field.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Arg {
    Index(usize),
    Name(String),
}

impl Arg {
    /// The Rust that reads it from `args` (a `&[craft_ui::strings::Arg]`).
    fn read(&self) -> String {
        match self {
            Arg::Index(index) => format!("args.get({index})"),
            Arg::Name(name) => format!("::craft_ui::strings::arg(&args, {name:?})"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Element {
    Text(String),
    Arg(Arg),
    Select { arg: Arg, variants: Vec<(String, Vec<Element>)>, default: usize },
    /// `{ -name }` or `{ -name(form: "value") }`: gone once terms are resolved.
    Term { name: String, form: Option<(String, String)>, line: usize },
    /// `{ -name.fact -> … }`: gone once terms are resolved.
    TermSelect { name: String, fact: String, variants: Vec<(String, Vec<Element>)>, default: usize, line: usize },
    /// In a term: `{ $form -> … }`, its forms by name.
    Forms { form: String, variants: Vec<(String, Vec<Element>)>, default: usize },
}

/// A term: its text, and the facts messages may choose by.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Term {
    name: String,
    line: usize,
    pattern: Vec<Element>,
    facts: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    name: String,
    line: usize,
    pattern: Vec<Element>,
    /// Its other texts: the `MessagePart` variant, the line, the text.
    parts: Vec<(&'static str, usize, Vec<Element>)>,
}

/// A message's other texts: their names in a file, and `MessagePart`'s variants.
const PARTS: [(&str, &str); 5] = [("tooltip", "Tooltip"), ("label", "Label"), ("description", "Description"), ("placeholder", "Placeholder"), ("access-key", "AccessKey")];

/// `.name = text`, when an indented line starts one of a message's other texts.
fn attribute(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_start().strip_prefix('.')?;
    let (name, text) = rest.split_once('=')?;
    let name = name.trim();
    (!name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '-')).then_some((name, text))
}

const CATEGORIES: [(&str, &str); 6] = [("zero", "Zero"), ("one", "One"), ("two", "Two"), ("few", "Few"), ("many", "Many"), ("other", "Other")];

struct Parser {
    chars: Vec<char>,
    at: usize,
    line: usize,
    /// Parsing a term: it has forms and no arguments.
    term: bool,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += 1;
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    fn fail<T>(&self, message: impl Into<String>) -> Result<T, Diagnostic> {
        Err(Diagnostic { line: self.line, message: message.into() })
    }

    fn skip_space(&mut self, newlines: bool) {
        while self.peek().is_some_and(|c| c == ' ' || c == '\t' || (newlines && c == '\n')) {
            self.bump();
        }
    }

    /// `$0` (by position) or `$date` (a struct variant's field).
    fn argument(&mut self) -> Result<Arg, Diagnostic> {
        if self.peek().is_some_and(|c| c.is_ascii_digit()) {
            let mut digits = String::new();
            while let Some(c) = self.peek().filter(char::is_ascii_digit) {
                digits.push(c);
                self.bump();
            }
            return match digits.parse() {
                Ok(index) => Ok(Arg::Index(index)),
                Err(_) => self.fail("an argument is written `$0`, `$1`, … or `$name`"),
            };
        }
        let name = self.word();
        if name.is_empty() { return self.fail("an argument is written `$0`, `$1`, … or `$name`"); }
        Ok(Arg::Name(name))
    }

    /// Text and placeables to the end of the input; in a variant, to the
    /// end of its line or to the brace that closes its selection (then
    /// consumed, and reported).
    fn pattern(&mut self, variant: bool) -> Result<(Vec<Element>, bool), Diagnostic> {
        let mut out = Vec::new();
        let mut text = String::new();
        let mut closed = false;
        while let Some(c) = self.peek() {
            match c {
                '\n' if variant => break,
                '}' => {
                    self.bump();
                    if self.peek() == Some('}') {
                        self.bump();
                        text.push('}');
                    } else if variant {
                        closed = true;
                        break;
                    } else {
                        return self.fail("a `}` without its `{` (a brace in the text is written `}}`)");
                    }
                }
                '{' => {
                    self.bump();
                    if self.peek() == Some('{') {
                        self.bump();
                        text.push('{');
                    } else {
                        if !text.is_empty() {
                            out.push(Element::Text(std::mem::take(&mut text)));
                        }
                        out.push(self.placeable()?);
                    }
                }
                // A continuation line: one space in the text.
                '\n' => {
                    self.skip_space(true);
                    if if text.is_empty() { !out.is_empty() } else { !text.ends_with(' ') } {
                        text.push(' ');
                    }
                }
                other => {
                    self.bump();
                    text.push(other);
                }
            }
        }
        if !text.is_empty() {
            out.push(Element::Text(text));
        }
        // Space around the whole text is not part of it.
        if let Some(Element::Text(first)) = out.first_mut() {
            *first = first.trim_start().to_string();
        }
        if let Some(Element::Text(last)) = out.last_mut() {
            *last = last.trim_end().to_string();
        }
        out.retain(|element| !matches!(element, Element::Text(text) if text.is_empty()));
        Ok((out, closed))
    }

    /// A lowercase name: letters, digits and single dashes inside.
    fn word(&mut self) -> String {
        let mut word = String::new();
        while let Some(c) = self.peek() {
            let inside = c == '-' && !word.is_empty() && self.chars.get(self.at + 1).is_some_and(|next| next.is_ascii_alphanumeric());
            if !(c.is_ascii_lowercase() || c.is_ascii_digit() || inside) { break; }
            word.push(c);
            self.bump();
        }
        word
    }

    fn arrow(&mut self) -> bool {
        self.skip_space(false);
        if self.peek() == Some('-') && self.chars.get(self.at + 1) == Some(&'>') {
            self.bump();
            self.bump();
            true
        } else {
            false
        }
    }

    fn placeable(&mut self) -> Result<Element, Diagnostic> {
        self.skip_space(false);
        let line = self.line;
        match self.bump() {
            // A term: itself, one of its forms, or a choice by a fact about it.
            Some('-') => {
                let name = self.word();
                if name.is_empty() {
                    return self.fail("a term is written `{ -name }`");
                }
                if self.peek() == Some('.') {
                    self.bump();
                    let fact = self.word();
                    if fact.is_empty() || !self.arrow() {
                        return self.fail("a choice by a fact about a term: `{ -name.gender -> … }`");
                    }
                    let (variants, default) = self.variants(false)?;
                    return Ok(Element::TermSelect { name, fact, variants, default, line });
                }
                let mut form = None;
                if self.peek() == Some('(') {
                    self.bump();
                    self.skip_space(false);
                    let key = self.word();
                    self.skip_space(false);
                    let colon = self.bump() == Some(':');
                    self.skip_space(false);
                    let quoted = self.bump() == Some('"');
                    let value = self.word();
                    let closed = self.bump() == Some('"');
                    self.skip_space(false);
                    if key.is_empty() || value.is_empty() || !colon || !quoted || !closed || self.bump() != Some(')') {
                        return self.fail("a term's form is asked for as `{ -name(case: \"dative\") }`");
                    }
                    form = Some((key, value));
                }
                self.skip_space(false);
                if self.bump() != Some('}') {
                    return self.fail("`{ -name }` or `{ -name(case: \"dative\") }`");
                }
                Ok(Element::Term { name, form, line })
            }
            // In a term: its forms.
            Some('$') if self.term => {
                let form = self.word();
                if form.is_empty() || !self.arrow() {
                    return self.fail("a term has forms, not arguments: `{ $case -> … }`");
                }
                let (variants, default) = self.variants(false)?;
                Ok(Element::Forms { form, variants, default })
            }
            Some('$') => {
                let arg = self.argument()?;
                if self.arrow() {
                    // By plural category when every name is one, else by
                    // the argument's case (`[female]`, `[first-time]`).
                    let (mut variants, default) = self.variants(false)?;
                    if variants.iter().all(|(key, _)| CATEGORIES.iter().any(|(name, _)| name == key)) {
                        for (key, _) in &mut variants { if let Some(&(_, category)) = CATEGORIES.iter().find(|(name, _)| name == key) { *key = category.to_string(); } }
                    }
                    return Ok(Element::Select { arg, variants, default });
                }
                match self.bump() {
                    Some('}') => Ok(Element::Arg(arg)),
                    _ => self.fail("`{ $0 }`, or `{ $0 -> … }` to choose by its plural category"),
                }
            }
            _ => self.fail("a placeable is an argument or a term: `{ $0 }`, `{ -name }`"),
        }
    }

    /// The variants of a choice, to its closing brace, and which is the
    /// default: by plural category (`plural`), or by any name.
    fn variants(&mut self, plural: bool) -> Result<(Vec<(String, Vec<Element>)>, usize), Diagnostic> {
        let mut variants: Vec<(String, Vec<Element>)> = Vec::new();
        let mut default = None;
        loop {
            self.skip_space(true);
            match self.peek() {
                Some('}') => {
                    self.bump();
                    break;
                }
                None => return self.fail("a selection ends with `}`"),
                _ => {}
            }
            let starred = self.peek() == Some('*');
            if starred {
                self.bump();
            }
            if self.bump() != Some('[') {
                return self.fail("a variant starts with its name in brackets: `[one]`, `*[other]`");
            }
            let mut key = String::new();
            loop {
                match self.bump() {
                    Some(']') => break,
                    Some(c) if c.is_ascii_alphabetic() || (!plural && (c == '-' || c.is_ascii_digit())) => key.push(c),
                    _ if plural => return self.fail("a plural category: zero, one, two, few, many or other"),
                    _ => return self.fail("a variant's name is a lowercase word"),
                }
            }
            let category = if plural {
                match CATEGORIES.iter().find(|(name, _)| *name == key) {
                    Some(&(_, category)) => category,
                    None => return self.fail(format!("`{key}` is not a plural category (zero, one, two, few, many, other)")),
                }
            } else {
                key.as_str()
            };
            if category.is_empty() || variants.iter().any(|(taken, _)| taken == category) {
                return self.fail(format!("`[{key}]` twice"));
            }
            if starred {
                if default.is_some() {
                    return self.fail("one variant is the default (`*`), not two");
                }
                default = Some(variants.len());
            }
            let (pattern, closed) = self.pattern(true)?;
            variants.push((category.to_string(), pattern));
            if closed {
                break;
            }
        }
        match default {
            Some(default) => Ok((variants, default)),
            None => self.fail("a selection marks its default variant with `*`, as in `*[other]`"),
        }
    }
}

/// `pattern` with its terms written in: each `{ -name }` replaced by the
/// term's text in the form asked for (its default form otherwise), and each
/// choice by a fact about a term by the variant for that fact.
fn resolve(pattern: &[Element], terms: &[Term], inside: &mut Vec<String>, form: Option<&(String, String)>, at: usize) -> Result<Vec<Element>, Diagnostic> {
    let mut out: Vec<Element> = Vec::new();
    let mut push = |out: &mut Vec<Element>, elements: Vec<Element>| {
        for element in elements {
            match (out.last_mut(), element) {
                (Some(Element::Text(last)), Element::Text(more)) => last.push_str(&more),
                (_, other) => out.push(other),
            }
        }
    };
    for element in pattern {
        match element {
            Element::Text(_) | Element::Arg(_) => push(&mut out, vec![element.clone()]),
            Element::Select { arg, variants, default } => {
                let mut resolved = Vec::new();
                for (key, pattern) in variants {
                    resolved.push((key.clone(), resolve(pattern, terms, inside, form, at)?));
                }
                out.push(Element::Select { arg: arg.clone(), variants: resolved, default: *default });
            }
            Element::Term { name, form: asked, line } => {
                let Some(term) = terms.iter().find(|term| term.name == *name) else {
                    return Err(Diagnostic { line: *line, message: format!("there is no term `-{name}` in this file") });
                };
                if inside.contains(name) {
                    return Err(Diagnostic { line: *line, message: format!("the term `-{name}` contains itself") });
                }
                if let Some((key, _)) = asked
                    && !term.pattern.iter().any(|element| matches!(element, Element::Forms { .. }))
                {
                    return Err(Diagnostic { line: *line, message: format!("the term `-{name}` has one form: it does not vary by {key}") });
                }
                inside.push(name.clone());
                let text = resolve(&term.pattern, terms, inside, asked.as_ref(), *line)?;
                inside.pop();
                push(&mut out, text);
            }
            Element::TermSelect { name, fact, variants, default, line } => {
                let Some(term) = terms.iter().find(|term| term.name == *name) else {
                    return Err(Diagnostic { line: *line, message: format!("there is no term `-{name}` in this file") });
                };
                let Some((_, value)) = term.facts.iter().find(|(known, _)| known == fact) else {
                    return Err(Diagnostic { line: *line, message: format!("the term `-{name}` says nothing of its {fact} (`.{fact} = …` under it)") });
                };
                let chosen = variants.iter().position(|(key, _)| key == value).unwrap_or(*default);
                let text = resolve(&variants[chosen].1, terms, inside, form, at)?;
                push(&mut out, text);
            }
            // A term's forms, read where it is used: the one asked for, or its default.
            Element::Forms { form: own, variants, default } => {
                let chosen = match form {
                    Some((key, value)) if key == own => match variants.iter().position(|(name, _)| name == value) {
                        Some(found) => found,
                        None => return Err(Diagnostic { line: at, message: format!("the term has no {own} `{value}`") }),
                    },
                    Some((key, _)) => return Err(Diagnostic { line: at, message: format!("the term varies by {own}, not by {key}") }),
                    None => *default,
                };
                let text = resolve(&variants[chosen].1, terms, inside, None, at)?;
                push(&mut out, text);
            }
        }
    }
    Ok(out)
}

/// The entries of a resource file, in order.
fn parse(source: &str) -> Result<Vec<Entry>, Vec<Diagnostic>> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut terms: Vec<Term> = Vec::new();
    let mut problems = Vec::new();
    let lines: Vec<&str> = source.lines().collect();
    let mut index = 0;
    while index < lines.len() {
        let (line, number) = (lines[index], index + 1);
        index += 1;
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with([' ', '\t', '}']) {
            problems.push(Diagnostic { line: number, message: "this line continues nothing: an entry starts at the margin, as `Name = text`".into() });
            continue;
        }
        let Some((name, rest)) = line.split_once('=') else {
            problems.push(Diagnostic { line: number, message: "an entry is a message's name and its text: `Name = text`".into() });
            continue;
        };
        let name = name.trim();
        // A term: `-name`, lowercase.
        let term = name.strip_prefix('-');
        let sound_name = match term {
            Some(term) => !term.is_empty() && term.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && !term.ends_with('-'),
            None => !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !name.starts_with(|c: char| c.is_ascii_digit()),
        };
        if !sound_name {
            problems.push(Diagnostic { line: number, message: format!("`{name}` is not a message's name, nor a term's (`-name`)") });
            // Its lines are not another entry's.
            while index < lines.len() && lines[index].starts_with([' ', '\t', '}']) { index += 1; }
            continue;
        }
        // Its continuation: the lines under it that start with space, or
        // with the brace that closes a selection. A line that starts with
        // a dot begins one of its other texts.
        let mut texts: Vec<(Option<&str>, usize, String)> = vec![(None, number, String::from(rest))];
        while index < lines.len() && (lines[index].starts_with([' ', '\t', '}']) || (lines[index].trim().is_empty() && lines.get(index + 1).is_some_and(|next| next.starts_with([' ', '\t', '}'])))) {
            match attribute(lines[index]).filter(|_| lines[index].starts_with([' ', '\t'])) {
                Some((part, text)) => texts.push((Some(part), index + 1, String::from(text))),
                None => {
                    let body = &mut texts.last_mut().expect("the value").2;
                    body.push('\n');
                    body.push_str(lines[index]);
                }
            }
            index += 1;
        }
        if let Some(term) = term {
            if terms.iter().any(|known| known.name == term) {
                problems.push(Diagnostic { line: number, message: format!("the term `-{term}` is defined twice") });
                continue;
            }
            let mut defined = Term { name: term.to_string(), line: number, pattern: Vec::new(), facts: Vec::new() };
            let mut sound = true;
            for (fact, line, body) in texts {
                match fact {
                    None => {
                        let mut parser = Parser { chars: body.chars().collect(), at: 0, line, term: true };
                        match parser.pattern(false) {
                            Ok((pattern, _)) => defined.pattern = pattern,
                            Err(problem) => {
                                problems.push(problem);
                                sound = false;
                            }
                        }
                    }
                    // A fact about it: one word.
                    Some(fact) => {
                        let value = body.trim();
                        if value.is_empty() || !value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                            problems.push(Diagnostic { line, message: format!("a term's {fact} is one word") });
                            sound = false;
                        } else {
                            defined.facts.push((fact.to_string(), value.to_string()));
                        }
                    }
                }
            }
            if sound {
                terms.push(defined);
            }
            continue;
        }
        if entries.iter().any(|entry| entry.name == name) {
            problems.push(Diagnostic { line: number, message: format!("`{name}` is translated twice") });
            continue;
        }
        let mut entry = Entry { name: name.to_string(), line: number, pattern: Vec::new(), parts: Vec::new() };
        let mut sound = true;
        for (part, line, body) in texts {
            let mut parser = Parser { chars: body.chars().collect(), at: 0, line, term: false };
            let pattern = match parser.pattern(false) {
                Ok((pattern, _)) => pattern,
                Err(problem) => {
                    problems.push(problem);
                    sound = false;
                    continue;
                }
            };
            match part {
                None => entry.pattern = pattern,
                Some(part) => match PARTS.iter().find(|(written, _)| *written == part) {
                    Some(&(_, variant)) if entry.parts.iter().any(|(taken, _, _)| *taken == variant) => {
                        problems.push(Diagnostic { line, message: format!("`.{part}` twice") });
                        sound = false;
                    }
                    Some(&(_, variant)) => entry.parts.push((variant, line, pattern)),
                    None => {
                        problems.push(Diagnostic { line, message: format!("`.{part}` is not a text a message has (tooltip, label, description, placeholder, access-key)") });
                        sound = false;
                    }
                },
            }
        }
        if sound {
            entries.push(entry);
        }
    }
    // Terms are written into the messages that use them.
    for entry in &mut entries {
        let texts = core::iter::once(&mut entry.pattern).chain(entry.parts.iter_mut().map(|(_, _, pattern)| pattern));
        for pattern in texts {
            match resolve(pattern, &terms, &mut Vec::new(), None, entry.line) {
                Ok(resolved) => *pattern = resolved,
                Err(problem) => problems.push(problem),
            }
        }
    }
    if problems.is_empty() { Ok(entries) } else { Err(problems) }
}

/// The arguments a pattern uses, with the line of its entry.
fn arguments(pattern: &[Element], out: &mut Vec<Arg>) {
    for element in pattern {
        match element {
            Element::Text(_) => {}
            Element::Arg(arg) => out.push(arg.clone()),
            Element::Select { arg, variants, .. } => {
                out.push(arg.clone());
                for (_, pattern) in variants {
                    arguments(pattern, out);
                }
            }
            Element::Term { .. } | Element::TermSelect { .. } | Element::Forms { .. } => unreachable!("terms are resolved when a file is parsed"),
        }
    }
}

/// Statements that append `pattern` to `out`.
fn emit(pattern: &[Element], language: &str, indent: &str, code: &mut String) {
    for element in pattern {
        match element {
            Element::Text(text) => {
                let _ = writeln!(code, "{indent}out.push_str({text:?});");
            }
            Element::Arg(arg) => {
                let _ = writeln!(code, "{indent}if let ::core::option::Option::Some(arg) = {} {{ out.push_str(&arg.text); }}", arg.read());
            }
            Element::Select { arg, variants, default } => {
                let _ = writeln!(code, "{indent}match {}.and_then(|arg| arg.quantity.clone()).map(|quantity| ::craft_ui::intl::plural(&::craft_ui::language!({language:?}), quantity)) {{", arg.read());
                for (index, (category, pattern)) in variants.iter().enumerate() {
                    if index == *default { continue; }
                    let _ = writeln!(code, "{indent}    ::core::option::Option::Some(::craft_ui::intl::PluralCategory::{category}) => {{");
                    emit(pattern, language, &format!("{indent}        "), code);
                    let _ = writeln!(code, "{indent}    }}");
                }
                let _ = writeln!(code, "{indent}    _ => {{");
                emit(&variants[*default].1, language, &format!("{indent}        "), code);
                let _ = writeln!(code, "{indent}    }}");
                let _ = writeln!(code, "{indent}}}");
            }
            Element::Term { .. } | Element::TermSelect { .. } | Element::Forms { .. } => unreachable!("terms are resolved when a file is parsed"),
        }
    }
}

/// `source` (a resource file for `message` in `language`) as a run-time
/// catalog (`craft_ui::strings::Catalog`): what a build emits beside the
/// binary for each language, so a fixed typo needs no release and a web
/// app downloads only the languages it negotiates. `version` is the
/// schema version the binary was built at (the count of
/// `M.lock.migrations` versions), so a later binary migrates it as it
/// loads.
pub fn to_catalog(source: &str, message: &str, language: &str, version: u32) -> Result<String, Vec<Diagnostic>> {
    let entries = parse(source)?;
    let mut out = format!("# catalog {message} {language} version {version}\n");
    for entry in &entries {
        let _ = writeln!(out, "{} = {}", entry.name, catalog_text(&entry.pattern));
        for (variant, _, pattern) in &entry.parts {
            let written = PARTS.iter().find(|(_, v)| v == variant).map_or("", |(w, _)| w);
            let _ = writeln!(out, "{}.{written} = {}", entry.name, catalog_text(pattern));
        }
    }
    Ok(out)
}

/// A pattern as a catalog's text: arguments by position or name, a choice
/// as `{arg -> one: …; other: …}` over the whole text.
fn catalog_text(pattern: &[Element]) -> String {
    let plain = |pattern: &[Element]| {
        let mut out = String::new();
        for element in pattern {
            match element {
                Element::Text(text) => out.push_str(&text.replace('{', "{{").replace('}', "}}")),
                Element::Arg(Arg::Index(i)) => { let _ = write!(out, "{{{i}}}"); }
                Element::Arg(Arg::Name(n)) => { let _ = write!(out, "{{{n}}}"); }
                _ => {}
            }
        }
        out
    };
    match pattern.iter().position(|e| matches!(e, Element::Select { .. })) {
        None => plain(pattern),
        Some(at) => {
            let Element::Select { arg, variants, default } = &pattern[at] else { unreachable!() };
            let arg = match arg { Arg::Index(i) => i.to_string(), Arg::Name(n) => n.clone() };
            let plural = is_plural(variants);
            let cases: Vec<String> = variants.iter().enumerate().map(|(i, (category, inner))| {
                let name = if i == *default { String::from("other") } else { case_name(category, plural) };
                let mut whole: Vec<Element> = pattern[..at].to_vec();
                whole.extend(inner.iter().cloned());
                whole.extend(pattern[at + 1..].iter().cloned());
                format!("{name}: {}", plain(&whole))
            }).collect();
            format!("{{{arg} -> {}}}", cases.join("; "))
        }
    }
}

/// The app's root message enum (`message_root!`), found rather than
/// written (`ui/docs/design/REDESIGN.md` 3.10, fix 4): every `#[messages]` enum under `src`
/// with its module path from its file (`src/tasks/list.rs` is
/// `crate::tasks::list`), so no file names every feature's messages. A
/// build script writes it where the app `include!`s it:
///
/// ```ignore
/// // build.rs
/// let root = craft_ui_strings::message_root("src", "AppMessage", true).unwrap();
/// std::fs::write(format!("{}/messages.rs", std::env::var("OUT_DIR").unwrap()), root).unwrap();
/// // src/lib.rs
/// include!(concat!(env!("OUT_DIR"), "/messages.rs"));
/// ```
///
/// With `with_kit`, the kit's own messages are a variant too. An enum
/// declared in an inline `mod` block is not found (its file's path is not
/// its module's).
pub fn message_root(src: impl AsRef<std::path::Path>, name: &str, with_kit: bool) -> Result<String, String> {
    let src = src.as_ref();
    let mut found = Vec::new();
    let mut stack = vec![src.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.filter_map(Result::ok).map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() { stack.push(path); continue; }
            if path.extension().is_none_or(|e| e != "rs") { continue; }
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let module = module_of(src, &path);
            for (at, _) in text.match_indices("messages") {
                // `#[messages]`, `#[messages(..)]` or `#[craft_ui::messages]`,
                // then the enum it is on.
                let before = text[..at].trim_end_matches("craft_ui::");
                if !before.ends_with("#[") || text[at + 8..].starts_with(|c: char| c.is_alphanumeric() || c == '_') { continue; }
                let rest = &text[at..];
                let Some(e) = rest.find("enum ") else { continue };
                let after = &rest[e + 5..];
                let enum_name: String = after.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                if enum_name.is_empty() { continue; }
                found.push((enum_name.clone(), format!("{module}::{enum_name}")));
            }
        }
    }
    found.sort();
    found.dedup();
    let mut out = format!("// Generated by craft_ui_strings::message_root from {}. Declare messages with #[messages], not here.\n", src.display());
    let _ = writeln!(out, "craft_ui::message_root! {{");
    let _ = writeln!(out, "    /// Every message of the app: the root `#[messages]` enums compose into.");
    let _ = writeln!(out, "    pub enum {name} {{");
    if with_kit { let _ = writeln!(out, "        Kit(craft_ui::strings::KitMessage),"); }
    for (variant, path) in &found { let _ = writeln!(out, "        {variant}({path}),"); }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    Ok(out)
}

/// The module a source file is (`src/a/b.rs` is `crate::a::b`).
fn module_of(src: &std::path::Path, file: &std::path::Path) -> String {
    let relative = file.strip_prefix(src).unwrap_or(file);
    let mut parts: Vec<String> = relative.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    if let Some(last) = parts.last_mut() { *last = last.trim_end_matches(".rs").to_string(); }
    if matches!(parts.last().map(String::as_str), Some("lib" | "main" | "mod")) { parts.pop(); }
    let mut module = String::from("crate");
    for part in parts { module.push_str("::"); module.push_str(&part); }
    module
}

/// A message's shape, as its enum declares it: what an imported pattern
/// binds. The caller reads it from the enum (`TaskMsg::__arity(name)`,
/// `TaskMsg::__names(name)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    Unit,
    /// A tuple variant's argument count.
    Tuple(usize),
    /// A struct variant's field names, in order.
    Struct(Vec<String>),
}

/// `source` (a resource file for `message`'s strings in `language`) as a
/// `translations!` module: what a team moving to translations written in
/// Rust (`ui/docs/design/REDESIGN.md` 3.10, fix 2) runs once per file, with `shape`
/// telling each message's shape (`None`: the enum has no such message).
/// Each entry becomes the message's whole pattern (`TaskMsg::Due(a0)` for
/// `{ $0 }`, `TaskMsg::Due { date: date }` for `{ $date }`, an argument no
/// text uses bound as `_name`); a choice by plural category becomes
/// `plural!`, the text around it copied into each case; other texts follow
/// it as `{ Tooltip: "…" }`. Terms are written into the messages, as the
/// build does.
pub fn to_translations(source: &str, message: &str, name: &str, language: &str, shape: impl Fn(&str) -> Option<Shape>) -> Result<String, Vec<Diagnostic>> {
    let entries = parse(source)?;
    let unknown: Vec<Diagnostic> = entries.iter().filter(|e| shape(&e.name).is_none()).map(|e| Diagnostic { line: e.line, message: format!("{message} has no message `{}`", e.name) }).collect();
    if !unknown.is_empty() { return Err(unknown); }
    let mut out = String::new();
    let _ = writeln!(out, "// Imported from a resource file by craft_ui_strings::to_translations.");
    let _ = writeln!(out, "craft_ui::translations! {{ pub {name} for {message} as {language:?} {{");
    for entry in &entries {
        let mut used = Vec::new();
        arguments(&entry.pattern, &mut used);
        for (_, _, pattern) in &entry.parts { arguments(pattern, &mut used); }
        let pattern = pattern_for(message, &entry.name, &shape(&entry.name).expect("checked above"), &used);
        let mut line = format!("    {pattern} => {}", text_for(&entry.pattern));
        if !entry.parts.is_empty() {
            let parts: Vec<String> = entry.parts.iter().map(|(variant, _, pattern)| format!("{variant}: {}", text_for(pattern))).collect();
            line.push_str(&format!(" {{ {} }}", parts.join(", ")));
        }
        let _ = writeln!(out, "{line},");
    }
    let _ = writeln!(out, "}}}}");
    Ok(out)
}

/// The binding an argument gets in an imported pattern.
fn binding(arg: &Arg) -> String {
    match arg { Arg::Index(index) => format!("a{index}"), Arg::Name(name) => name.clone() }
}

/// The whole pattern of `variant`, each argument bound by its name (a
/// tuple variant's `a0`, `a1`), one no text uses as `_name`.
fn pattern_for(message: &str, variant: &str, shape: &Shape, used: &[Arg]) -> String {
    match shape {
        Shape::Unit => format!("{message}::{variant}"),
        Shape::Tuple(count) => {
            let bindings: Vec<String> = (0..*count).map(|i| if used.contains(&Arg::Index(i)) { format!("a{i}") } else { format!("_a{i}") }).collect();
            format!("{message}::{variant}({})", bindings.join(", "))
        }
        Shape::Struct(fields) => {
            let fields: Vec<String> = fields.iter().map(|f| if used.contains(&Arg::Name(f.clone())) { format!("{f}: {f}") } else { format!("{f}: _{f}") }).collect();
            format!("{message}::{variant} {{ {} }}", fields.join(", "))
        }
    }
}

/// Whether a choice's names are plural categories (as the parser stores
/// them: `One`), not an argument's cases.
fn is_plural(variants: &[(String, Vec<Element>)]) -> bool {
    variants.iter().all(|(key, _)| CATEGORIES.iter().any(|(_, category)| category == key))
}

/// A variant's name as written in a choice: a plural category's (`one`),
/// or a case as an identifier (`first-time` is `first_time`).
fn case_name(key: &str, plural: bool) -> String {
    if plural { return String::from(CATEGORIES.iter().find(|(_, v)| *v == key).map_or("other", |(n, _)| *n)); }
    let mut name: String = key.chars().map(|c| if c == '-' { '_' } else { c }).collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) { name.insert(0, '_'); }
    name
}

/// A pattern as a `translations!` text: a literal, `plural!` when it
/// chooses by a plural category, or `select!` by an argument's case.
fn text_for(pattern: &[Element]) -> String {
    match pattern.iter().position(|e| matches!(e, Element::Select { .. })) {
        None => format!("{:?}", literal(pattern)),
        Some(at) => {
            let Element::Select { arg, variants, default } = &pattern[at] else { unreachable!() };
            let plural = is_plural(variants);
            let cases: Vec<String> = variants.iter().enumerate().map(|(i, (category, inner))| {
                let name = if i == *default { String::from("other") } else { case_name(category, plural) };
                let mut whole: Vec<Element> = pattern[..at].to_vec();
                whole.extend(inner.iter().cloned());
                whole.extend(pattern[at + 1..].iter().cloned());
                format!("{name}: {}", text_for(&whole))
            }).collect();
            let mut cases = cases;
            cases.dedup();
            format!("{}!({}, {})", if plural { "plural" } else { "select" }, binding(arg), cases.join(", "))
        }
    }
}

/// A pattern with no choice as a template: its text with braces doubled,
/// its arguments as `{binding}`.
fn literal(pattern: &[Element]) -> String {
    let mut out = String::new();
    for element in pattern {
        match element {
            Element::Text(text) => out.push_str(&text.replace('{', "{{").replace('}', "}}")),
            Element::Arg(arg) => { out.push('{'); out.push_str(&binding(arg)); out.push('}'); }
            _ => {}
        }
    }
    out
}

/// The Rust for `resource`, whose file holds `source`: a unit struct and
/// its `impl Strings` for the resource's message enum.
pub fn generate(source: &str, resource: &Resource) -> Result<String, Vec<Diagnostic>> {
    let entries = parse(source)?;
    let Resource { file, language, message, views, name, partial } = resource;
    let file = file.display().to_string();
    let mut code = String::new();
    let _ = writeln!(code, "// Generated by craft_ui_strings from {file}. Edit that file, not this one.");
    let _ = writeln!(code, "/// `{language}` strings for `{message}`, compiled from `{file}`.");
    let _ = writeln!(code, "pub struct {name};");
    let _ = writeln!(code);
    // Checked while the app is built: every name is a message, and every
    // argument one of its.
    let _ = writeln!(code, "const _: () = {{");
    for entry in &entries {
        let _ = writeln!(code, "    ::core::assert!({message}::__arity({:?}).is_some(), {:?});", entry.name, format!("{file}:{}: there is no message `{}`", entry.line, entry.name));
        let mut used = Vec::new();
        arguments(&entry.pattern, &mut used);
        for (variant, line, pattern) in &entry.parts {
            arguments(pattern, &mut used);
            let written = PARTS.iter().find(|(_, v)| v == variant).map_or("", |(written, _)| written);
            let _ = writeln!(
                code,
                "    ::core::assert!({message}::__arity({:?}).is_none() || {message}::__part_template({:?}, ::craft_ui::strings::MessagePart::{variant}).is_some(), {:?});",
                entry.name, entry.name,
                format!("{file}:{line}: `{}` has no {written}", entry.name)
            );
        }
        // A complete resource has every text its messages have.
        if !*partial {
            for (written, variant) in PARTS {
                if entry.parts.iter().any(|(taken, _, _)| *taken == variant) { continue; }
                let _ = writeln!(
                    code,
                    "    ::core::assert!({message}::__part_template({:?}, ::craft_ui::strings::MessagePart::{variant}).is_none(), {:?});",
                    entry.name,
                    format!("{file}:{}: `{}` is missing its {written} (`.{written} = …`)", entry.line, entry.name)
                );
            }
        }
        used.dedup();
        for arg in used {
            let check = match &arg {
                Arg::Index(index) => format!("match {message}::__arity({:?}) {{ ::core::option::Option::Some(count) => {index} < count, ::core::option::Option::None => true }}", entry.name),
                Arg::Name(name) => format!("::craft_ui::strings::has_name({message}::__names({:?}), {name:?})", entry.name),
            };
            let written = match &arg { Arg::Index(index) => index.to_string(), Arg::Name(name) => name.clone() };
            let _ = writeln!(code, "    ::core::assert!({check}, {:?});", format!("{file}:{}: `{}` has no argument ${written}", entry.line, entry.name));
        }
    }
    let _ = writeln!(code, "}};");
    let _ = writeln!(code);
    let _ = writeln!(code, "impl ::craft_ui::strings::Strings<{message}> for {name} {{");
    let _ = writeln!(code, "    fn text(&self, message: &{message}) -> ::craft_ui::__private::String {{");
    let _ = writeln!(code, "        #[allow(unused_variables)]");
    let _ = writeln!(code, "        let args = message.__args();");
    let _ = writeln!(code, "        #[allow(unused_mut)]");
    let _ = writeln!(code, "        let mut out = ::craft_ui::__private::String::new();");
    let _ = writeln!(code, "        match message.as_exhaustive() {{");
    for entry in &entries {
        let _ = writeln!(code, "            {views}::Ref::{} {{ .. }} => {{", entry.name);
        emit(&entry.pattern, language, "                ", &mut code);
        let _ = writeln!(code, "            }}");
    }
    if *partial {
        let _ = writeln!(code, "            // What this resource leaves to the strings under it.");
        let _ = writeln!(code, "            #[allow(unreachable_patterns)]");
        let _ = writeln!(code, "            _ => return ::craft_ui::name::Message::english_marked(message),");
    }
    let _ = writeln!(code, "        }}");
    let _ = writeln!(code, "        out");
    let _ = writeln!(code, "    }}");
    if entries.iter().any(|entry| !entry.parts.is_empty()) {
        let _ = writeln!(code);
        let _ = writeln!(code, "    fn part(&self, message: &{message}, part: ::craft_ui::strings::MessagePart) -> ::core::option::Option<::craft_ui::__private::String> {{");
        let _ = writeln!(code, "        #[allow(unused_variables)]");
        let _ = writeln!(code, "        let args = message.__args();");
        let _ = writeln!(code, "        let mut out = ::craft_ui::__private::String::new();");
        let _ = writeln!(code, "        match (message.as_exhaustive(), part) {{");
        for entry in &entries {
            for (variant, _, pattern) in &entry.parts {
                let _ = writeln!(code, "            ({views}::Ref::{} {{ .. }}, ::craft_ui::strings::MessagePart::{variant}) => {{", entry.name);
                emit(pattern, language, "                ", &mut code);
                let _ = writeln!(code, "            }}");
            }
        }
        let _ = writeln!(code, "            _ => return ::core::option::Option::None,");
        let _ = writeln!(code, "        }}");
        let _ = writeln!(code, "        ::core::option::Option::Some(out)");
        let _ = writeln!(code, "    }}");
    }
    if *partial {
        let _ = writeln!(code);
        let _ = writeln!(code, "    fn has(&self, message: &{message}) -> bool {{");
        let arms: Vec<String> = entries.iter().map(|entry| format!("{views}::Ref::{} {{ .. }}", entry.name)).collect();
        if arms.is_empty() {
            let _ = writeln!(code, "        let _ = message;");
            let _ = writeln!(code, "        false");
        } else {
            let _ = writeln!(code, "        ::core::matches!(message.as_exhaustive(), {})", arms.join(" | "));
        }
        let _ = writeln!(code, "    }}");
    }
    let _ = writeln!(code, "}}");
    Ok(code)
}

/// For a build script: compile `resources` (paths relative to the package)
/// into `out_file` in `OUT_DIR`, and have cargo run the script again when
/// one of them changes. A file that cannot be read or does not parse stops
/// the build, with each problem and its line.
pub fn build(resources: &[Resource], out_file: &str) {
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR: `build` is for build scripts"));
    let mut code = String::new();
    let mut failed = false;
    for resource in resources {
        let path = root.join(&resource.file);
        println!("cargo:rerun-if-changed={}", path.display());
        match std::fs::read_to_string(&path) {
            Ok(source) => match generate(&source, resource) {
                Ok(generated) => {
                    code.push_str(&generated);
                    code.push('\n');
                }
                Err(problems) => {
                    failed = true;
                    for problem in problems {
                        eprintln!("error: {}:{}: {}", resource.file.display(), problem.line, problem.message);
                    }
                }
            },
            Err(error) => {
                failed = true;
                eprintln!("error: {}: {error}", resource.file.display());
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
    write_if_changed(&out_dir.join(out_file), &code);
}

fn write_if_changed(path: &Path, contents: &str) {
    if std::fs::read_to_string(path).is_ok_and(|existing| existing == contents) {
        return;
    }
    std::fs::write(path, contents).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resource() -> Resource {
        Resource::new("locales/de/tasks.ftl", "de", "crate::TaskMsg", "crate::task_msg_views", "German")
    }

    #[test]
    fn text_arguments_and_braces() {
        let entries = parse("# German.\nTitle = Aufgaben\n\nDue =   Fällig am { $0 }  \nSet = {{ { $1 }, { $0 } }}\n").unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0], Entry { name: "Title".into(), line: 2, pattern: vec![Element::Text("Aufgaben".into())], parts: Vec::new() });
        assert_eq!(entries[1].pattern, [Element::Text("Fällig am ".into()), Element::Arg(Arg::Index(0))]);
        assert_eq!(entries[2].pattern, [Element::Text("{ ".into()), Element::Arg(Arg::Index(1)), Element::Text(", ".into()), Element::Arg(Arg::Index(0)), Element::Text(" }".into())]);
    }

    #[test]
    fn a_selection_by_plural_category() {
        let source = "Open = { $0 ->\n    [one] { $0 } offene Aufgabe\n   *[other] { $0 } offene Aufgaben\n}\nNext = Weiter\n";
        let entries = parse(source).unwrap();
        assert_eq!(entries.len(), 2);
        let Element::Select { arg, variants, default } = &entries[0].pattern[0] else { panic!("{:?}", entries[0]) };
        assert_eq!((arg.clone(), *default), (Arg::Index(0), 1));
        assert_eq!(variants[0], ("One".to_string(), vec![Element::Arg(Arg::Index(0)), Element::Text(" offene Aufgabe".into())]));
        assert_eq!(variants[1].1, [Element::Arg(Arg::Index(0)), Element::Text(" offene Aufgaben".into())]);
        // Text around a selection, and the selection closed on its last line.
        let entries = parse("Left = Noch { $0 ->\n    [one] eine\n   *[other] { $0 } }\n    übrig\n").unwrap();
        assert!(matches!(&entries[0].pattern[..], [Element::Text(before), Element::Select { .. }, Element::Text(after)] if before == "Noch " && after == " übrig"), "{:?}", entries[0].pattern);
    }

    #[test]
    fn a_long_text_continues_on_indented_lines() {
        let entries = parse("Help = Die erste Zeile\n    und die zweite.\nNext = Weiter\n").unwrap();
        assert_eq!(entries[0].pattern, [Element::Text("Die erste Zeile und die zweite.".into())]);
        assert_eq!(entries[1].name, "Next");
    }

    #[test]
    fn a_message_with_several_texts() {
        let source = "Save = Speichern\n    .tooltip = { $0 } speichern\n        (alles)\n    .access-key = S\nNext = Weiter\n";
        let entries = parse(source).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].pattern, [Element::Text("Speichern".into())]);
        assert_eq!(entries[0].parts, [
            ("Tooltip", 2, vec![Element::Arg(Arg::Index(0)), Element::Text(" speichern (alles)".into())]),
            ("AccessKey", 4, vec![Element::Text("S".into())]),
        ]);
        let problems = parse("Save = Speichern\n    .hint = x\n    .tooltip = a\n    .tooltip = b\n").unwrap_err();
        assert_eq!(problems.iter().map(|problem| problem.line).collect::<Vec<_>>(), [2, 4]);
        // Generated: a `part` method, each text asserted against the enum,
        // and (complete resources) every other text asserted absent.
        let code = generate(source, &resource()).unwrap();
        assert!(code.contains("fn part(&self, message: &crate::TaskMsg, part: ::craft_ui::strings::MessagePart)"));
        assert!(code.contains("(crate::task_msg_views::Ref::Save { .. }, ::craft_ui::strings::MessagePart::Tooltip) => {"));
        assert!(code.contains("locales/de/tasks.ftl:2: `Save` has no tooltip"), "{code}");
        assert!(code.contains("locales/de/tasks.ftl:1: `Save` is missing its label"), "{code}");
        assert!(code.contains("locales/de/tasks.ftl:5: `Next` is missing its tooltip"), "{code}");
        let partial = generate(source, &resource().partial()).unwrap();
        assert!(!partial.contains("is missing its"));
    }

    #[test]
    fn terms_are_written_into_the_messages() {
        let source = "\
-app = { $case ->
   *[nominative] die Aufgabenliste
    [dative] der Aufgabenliste
}
    .gender = feminine
-maker = Acme
Welcome = Willkommen bei { -app(case: \"dative\") } von { -maker }
Opened = { -app.gender ->
    [masculine] { -app } ist bereit, er wartet
   *[other] { -app } ist bereit, sie wartet
}
Count = { $0 ->
    [one] eine Aufgabe in { -app(case: \"dative\") }
   *[other] { $0 } Aufgaben in { -app(case: \"dative\") }
}
";
        let entries = parse(source).unwrap();
        assert_eq!(entries.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>(), ["Welcome", "Opened", "Count"]);
        assert_eq!(entries[0].pattern, [Element::Text("Willkommen bei der Aufgabenliste von Acme".into())]);
        assert_eq!(entries[1].pattern, [Element::Text("die Aufgabenliste ist bereit, sie wartet".into())]);
        let Element::Select { variants, .. } = &entries[2].pattern[0] else { panic!("{:?}", entries[2]) };
        assert_eq!(variants[0].1, [Element::Text("eine Aufgabe in der Aufgabenliste".into())]);
        assert_eq!(variants[1].1, [Element::Arg(Arg::Index(0)), Element::Text(" Aufgaben in der Aufgabenliste".into())]);
        // What can go wrong, each with its line.
        let wrong = |source: &str| parse(source).unwrap_err().into_iter().map(|problem| (problem.line, problem.message)).collect::<Vec<_>>();
        assert!(matches!(&wrong("A = { -nobody }\n")[..], [(1, message)] if message.contains("no term `-nobody`")));
        assert!(matches!(&wrong("-a = x\nA = { -a(case: \"dative\") } y\n")[..], [(2, _)]), "{:?}", wrong("-a = x\nA = { -a(case: \"dative\") } y\n"));
        assert!(matches!(&wrong("-a = { $case ->\n   *[nominative] x\n}\nA = { -a(case: \"dative\") }\n")[..], [(4, message)] if message.contains("no case `dative`")));
        assert!(matches!(&wrong("-a = x\nA = { -a.gender ->\n   *[other] y\n}\n")[..], [(2, message)] if message.contains("says nothing of its gender")));
        assert!(matches!(&wrong("-a = { -b }\n-b = { -a }\nA = { -a }\n")[..], [(_, message)] if message.contains("contains itself")));
        assert!(matches!(&wrong("-a = { $0 }\n")[..], [(1, message)] if message.contains("forms, not arguments")));
    }

    #[test]
    fn a_resource_file_imports_as_translations() {
        let source = "Title = Aufgaben\nDue = Fällig am { $0 }\nAssigned = { $who } hat { $count }\nOpen = Noch { $0 ->\n    [one] eine Aufgabe\n   *[other] { $0 } Aufgaben\n} übrig\nSave = Speichern\n    .tooltip = Das {{Dokument}} speichern\n";
        let shape = |name: &str| Some(match name {
            "Title" | "Save" => Shape::Unit,
            "Due" | "Open" => Shape::Tuple(1),
            "Assigned" => Shape::Struct(vec!["who".into(), "count".into(), "since".into()]),
            _ => return None,
        });
        let code = to_translations(source, "TaskMsg", "German", "de", shape).unwrap();
        assert!(code.contains(r#"craft_ui::translations! { pub German for TaskMsg as "de" {"#), "{code}");
        assert!(code.contains(r#"    TaskMsg::Title => "Aufgaben","#), "{code}");
        assert!(code.contains(r#"    TaskMsg::Due(a0) => "Fällig am {a0}","#), "{code}");
        assert!(code.contains(r#"    TaskMsg::Assigned { who: who, count: count, since: _since } => "{who} hat {count}","#), "{code}");
        assert!(code.contains(r#"    TaskMsg::Open(a0) => plural!(a0, one: "Noch eine Aufgabe übrig", other: "Noch {a0} Aufgaben übrig"),"#), "{code}");
        assert!(code.contains(r#"    TaskMsg::Save => "Speichern" { Tooltip: "Das {{Dokument}} speichern" },"#), "{code}");
        let unknown = to_translations("Gone = Weg\n", "TaskMsg", "German", "de", shape).unwrap_err();
        assert!(unknown[0].message.contains("no message `Gone`"), "{unknown:?}");
    }

    #[test]
    fn a_resource_file_emits_a_catalog() {
        let source = "Title = Aufgaben\nDue = Fällig am { $day }\nOpen = Noch { $0 ->\n    [one] eine Aufgabe\n   *[other] { $0 } Aufgaben\n} übrig\nSave = Speichern\n    .tooltip = Das {{Dokument}} speichern\n";
        let catalog = to_catalog(source, "TaskMsg", "de", 2).unwrap();
        assert_eq!(catalog, "# catalog TaskMsg de version 2\nTitle = Aufgaben\nDue = Fällig am {day}\nOpen = {0 -> one: Noch eine Aufgabe übrig; other: Noch {0} Aufgaben übrig}\nSave = Speichern\nSave.tooltip = Das {{Dokument}} speichern\n");
    }

    #[test]
    fn the_root_is_found_in_the_sources() {
        let dir = std::env::temp_dir().join(format!("craft_root_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("tasks")).unwrap();
        std::fs::write(dir.join("lib.rs"), "#[craft_ui::messages]\npub enum ShellMsg { #[text(\"Quit\")] Quit }\nmod tasks;\n").unwrap();
        std::fs::write(dir.join("tasks/mod.rs"), "pub mod list;\n").unwrap();
        std::fs::write(dir.join("tasks/list.rs"), "/// Tasks.\n#[messages(namespace = \"tasks\")]\npub enum TaskMsg { #[text(\"Tasks\")] Title }\n").unwrap();
        let root = message_root(&dir, "AppMessage", true).unwrap();
        assert!(root.contains("    pub enum AppMessage {\n        Kit(craft_ui::strings::KitMessage),\n        ShellMsg(crate::ShellMsg),\n        TaskMsg(crate::tasks::list::TaskMsg),\n    }"), "{root}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn problems_come_with_their_lines() {
        // `[lots]` is no plural category, but a case: a choice by case.
        let problems = parse("  stray\nTitle = A\nTitle = B\nnot an entry\nOpen = { $0 ->\n    [one] eins\n}\nBad = { $ }\nMany = { $0 ->\n   *[lots] viel\n}\n").unwrap_err();
        let lines: Vec<usize> = problems.iter().map(|problem| problem.line).collect();
        assert_eq!(lines, [1, 3, 4, 7, 8], "{problems:#?}");
        assert!(problems[0].message.contains("continues nothing"));
        assert!(problems[1].message.contains("twice"));
        assert!(problems[3].message.contains("default"));
    }

    #[test]
    fn the_generated_code_checks_names_and_arguments() {
        let code = generate("Title = Aufgaben\nDue = Fällig am { $0 }\nOpen = { $0 ->\n    [one] eine\n   *[other] { $0 }\n}\n", &resource()).unwrap();
        assert!(code.contains("pub struct German;"));
        assert!(code.contains("impl ::craft_ui::strings::Strings<crate::TaskMsg> for German"));
        assert!(code.contains("crate::task_msg_views::Ref::Due { .. } => {"));
        assert!(code.contains(r#"out.push_str("Fällig am ");"#) && code.contains("if let ::core::option::Option::Some(arg) = args.get(0) { out.push_str(&arg.text); }"));
        assert!(code.contains(r#"::craft_ui::language!("de")"#) && code.contains("PluralCategory::One"));
        // Names and arguments are asserted against the enum, with the file and the line.
        assert!(code.contains(r#"crate::TaskMsg::__arity("Due").is_some(), "locales/de/tasks.ftl:2: there is no message `Due`""#), "{code}");
        assert!(code.contains("locales/de/tasks.ftl:3: `Open` has no argument $0"), "{code}");
        // A complete resource has no fallback arm: a missing message is the
        // compiler's error. A partial one says which messages it has.
        assert!(!code.contains("_ => return") && !code.contains("fn has"));
        let partial = generate("Title = Pendenzen\n", &resource().partial()).unwrap();
        assert!(partial.contains("_ => return ::craft_ui::name::Message::english_marked(message),"));
        assert!(partial.contains("::core::matches!(message.as_exhaustive(), crate::task_msg_views::Ref::Title { .. })"));
    }

    #[test]
    fn a_choice_by_case_imports_as_select() {
        let source = "Invited = { $pronoun ->\n    [she] Sie hat dich eingeladen\n    [first-time] Willkommen\n   *[other] Du wurdest eingeladen\n}\nOpen = { $0 ->\n    [one] eins\n   *[other] viele\n}\n";
        let shape = |name: &str| match name { "Invited" => Some(Shape::Struct(vec![String::from("pronoun")])), "Open" => Some(Shape::Tuple(1)), _ => None };
        let rust = to_translations(source, "Msg", "German", "de", shape).unwrap();
        assert!(rust.contains("select!(pronoun, she: \"Sie hat dich eingeladen\", first_time: \"Willkommen\", other: \"Du wurdest eingeladen\")"), "{rust}");
        assert!(rust.contains("plural!("), "a choice by category stays plural!: {rust}");
        let catalog = to_catalog(source, "Msg", "de", 1).unwrap();
        assert!(catalog.contains("{pronoun -> she: Sie hat dich eingeladen; first_time: Willkommen; other: Du wurdest eingeladen}"), "{catalog}");
    }
}
