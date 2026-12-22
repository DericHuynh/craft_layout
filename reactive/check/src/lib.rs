//! Notes for the errors rustc words in its own terms: the borrow checker
//! names the context (`cannot borrow `*cx` as mutable more than once`),
//! never the handles, and no library can reword it. `cargo craft check`
//! runs cargo with JSON diagnostics and, where an error is one of
//! craft_planes' or craft_ui's, adds a `help: craft: ..` line saying
//! what to write instead.
//!
//! rustc's JSON carries no types, so an error is recognized from its code,
//! its spans, and the source: the indexed name must be a context, bound
//! by a closure that a craft method hands one ([`CONTEXT_METHODS`]) or
//! by a parameter typed `Cx`, `Ctx`, `Ui` or `Sub`. A `Vec`
//! indexed the same way gets no note.

use serde_json::{Value, json};

mod methods;
pub use methods::CONTEXT_METHODS;

/// Methods std's iterators, options and collections share names with: a
/// closure parameter they bind is a context only if typed as one or named
/// `cx`.
const SHARED_NAMES: &[&str] = &[
    "all", "any", "count", "empty", "filter", "filter_map", "for_each", "inspect", "item",
    "line", "map", "new", "partition", "select", "sort_by", "sort_by_key", "split", "step",
    "sum", "text", "window",
];

/// The types a context has.
const CONTEXT_TYPES: &[&str] = &["Cx", "Ctx", "Ui", "Sub"];

/// The handle types a note in an escaping-borrow error may name.
const HANDLE_TYPES: &[&str] = &[
    "Input<", "State<", "Derived<", "Async<", "Writable<", "Keyed<", "Field<", "Entry<",
    "Resource<", "Optimistic<", "Projection<", "Family<", "Which<", "Effect<", "Handler<",
    "Task<", "Action<", "Scope<", "Child<",
];

/// How a name is bound where an error uses it.
#[derive(Debug, PartialEq, Eq)]
pub enum Binding {
    /// A closure parameter: the method the closure is passed to (none for
    /// `let f = |cx| ..`), and its type if written.
    Closure { callee: Option<String>, annotation: Option<String> },
    /// A function parameter and its type.
    Param { annotation: String },
    /// A `let`, and its type if written.
    Let { annotation: Option<String> },
}

impl Binding {
    /// Whether the name, bound so, is a craft context.
    pub fn is_context(&self, name: &str) -> bool {
        match self {
            Binding::Closure { annotation: Some(a), .. } | Binding::Param { annotation: a } | Binding::Let { annotation: Some(a) } => names_context(a),
            Binding::Let { annotation: None } => false,
            Binding::Closure { callee: Some(c), annotation: None } => CONTEXT_METHODS.contains(&c.as_str()) && (!SHARED_NAMES.contains(&c.as_str()) || name == "cx"),
            Binding::Closure { callee: None, annotation: None } => name == "cx",
        }
    }
}

fn names_context(annotation: &str) -> bool {
    let b = annotation.as_bytes();
    CONTEXT_TYPES.iter().any(|t| {
        annotation.match_indices(t).any(|(i, _)| {
            let before = i == 0 || !is_ident(b[i - 1]);
            let after = i + t.len() >= b.len() || !is_ident(b[i + t.len()]);
            before && after
        })
    })
}

fn is_ident(b: u8) -> bool { b.is_ascii_alphanumeric() || b == b'_' }

/// The last non-whitespace byte before `i`.
fn back(s: &[u8], mut i: usize) -> Option<usize> {
    while i > 0 {
        i -= 1;
        if !s[i].is_ascii_whitespace() { return Some(i); }
    }
    None
}

/// The first non-whitespace byte at or after `i`.
fn forward(s: &[u8], mut i: usize) -> Option<usize> {
    while i < s.len() {
        if !s[i].is_ascii_whitespace() { return Some(i); }
        i += 1;
    }
    None
}

/// The identifier ending at `end` (inclusive), and where it starts.
fn word_ending(s: &[u8], end: usize) -> Option<(usize, &str)> {
    if !is_ident(s[end]) { return None; }
    let mut start = end;
    while start > 0 && is_ident(s[start - 1]) { start -= 1; }
    Some((start, core::str::from_utf8(&s[start..=end]).ok()?))
}

/// The unmatched opening bracket before `i`, skipping balanced pairs.
fn unmatched_open(s: &[u8], mut i: usize, open: u8) -> Option<usize> {
    let mut depth = 0i32;
    while i > 0 {
        i -= 1;
        match s[i] {
            b')' | b']' | b'}' => depth += 1,
            b'(' | b'[' | b'{' => {
                if depth == 0 { return (s[i] == open).then_some(i); }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

/// The bracket matching the one at `i`.
fn matching_close(s: &[u8], i: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (j, &c) in s.iter().enumerate().skip(i) {
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 { return Some(j); }
            }
            _ => {}
        }
    }
    None
}

/// Text from `i` up to the first of `stops` outside brackets (`<>` too).
fn until(s: &[u8], i: usize, stops: &[u8]) -> String {
    let mut depth = 0i32;
    let mut j = i;
    while j < s.len() {
        let c = s[j];
        if depth == 0 && stops.contains(&c) { break; }
        match c {
            b'(' | b'[' | b'{' | b'<' => depth += 1,
            b')' | b']' | b'}' | b'>' => { if depth == 0 { break; } depth -= 1; }
            _ => {}
        }
        j += 1;
    }
    String::from_utf8_lossy(&s[i..j]).trim().to_string()
}

/// The method called with the parenthesis at `open`: the identifier before
/// it, past a turbofish.
fn callee(s: &[u8], open: usize) -> Option<String> {
    let mut end = back(s, open)?;
    if s[end] == b'>' {
        let mut depth = 0i32;
        loop {
            match s[end] { b'>' => depth += 1, b'<' => depth -= 1, _ => {} }
            if depth == 0 { break; }
            end = end.checked_sub(1)?;
        }
        end = back(s, end)?;
        if s[end] != b':' || end == 0 || s[end - 1] != b':' { return None; }
        end = back(s, end - 1)?;
    }
    word_ending(s, end).map(|(_, w)| w.to_string())
}

fn as_let(s: &[u8], start: usize, end: usize) -> Option<Binding> {
    let mut p = back(s, start)?;
    let (ws, w) = word_ending(s, p)?;
    if w == "mut" { p = back(s, ws)?; } else if w != "let" { return None; }
    let (_, w) = word_ending(s, p)?;
    if w != "let" { return None; }
    let next = forward(s, end);
    let annotation = next.filter(|&n| s[n] == b':').map(|n| until(s, n + 1, b"=;"));
    Some(Binding::Let { annotation })
}

/// A closure parameter, and where the closure's body ends.
fn as_closure_param(s: &[u8], start: usize, end: usize) -> Option<(Binding, usize)> {
    let param = |c: u8| is_ident(c) || c.is_ascii_whitespace() || b",:&<>'()[]".contains(&c);
    let mut open = start;
    loop {
        open = open.checked_sub(1)?;
        if s[open] == b'|' { break; }
        if !param(s[open]) { return None; }
    }
    let mut close = end;
    loop {
        if close >= s.len() { return None; }
        if s[close] == b'|' { break; }
        if !param(s[close]) { return None; }
        close += 1;
    }
    let mut before = back(s, open)?;
    if let Some((ws, "move")) = word_ending(s, before) { before = back(s, ws)?; }
    let called = match s[before] {
        b'(' => callee(s, before),
        b',' => callee(s, unmatched_open(s, before, b'(')?),
        b'=' | b'{' | b';' => None,
        _ => return None,
    };
    let after = forward(s, end);
    let annotation = after.filter(|&n| s[n] == b':').map(|n| until(s, n + 1, b",|"));
    let body = forward(s, close + 1)?;
    let body_end = if s[body] == b'{' {
        matching_close(s, body)?
    } else {
        let mut depth = 0i32;
        let mut j = body;
        while j < s.len() {
            match s[j] {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => { if depth == 0 { break; } depth -= 1; }
                b',' | b';' if depth == 0 => break,
                _ => {}
            }
            j += 1;
        }
        j
    };
    Some((Binding::Closure { callee: called, annotation }, body_end))
}

fn as_fn_param(s: &[u8], start: usize, end: usize) -> Option<Binding> {
    let colon = forward(s, end)?;
    if s[colon] != b':' || s.get(colon + 1) == Some(&b':') { return None; }
    let mut p = back(s, start)?;
    if let Some((ws, "mut")) = word_ending(s, p) { p = back(s, ws)?; }
    if s[p] != b'(' && s[p] != b',' { return None; }
    let open = if s[p] == b'(' { p } else { unmatched_open(s, p, b'(')? };
    let mut q = back(s, open)?;
    if s[q] == b'>' {
        let mut depth = 0i32;
        loop {
            match s[q] { b'>' => depth += 1, b'<' => depth -= 1, _ => {} }
            if depth == 0 { break; }
            q = q.checked_sub(1)?;
        }
        q = back(s, q)?;
    }
    let (ns, _) = word_ending(s, q)?;
    let (_, f) = word_ending(s, back(s, ns)?)?;
    if f != "fn" { return None; }
    Some(Binding::Param { annotation: until(s, colon + 1, b",)") })
}

/// How `name` is bound where it is used at byte `at` of `src`: the
/// nearest binding before it whose scope holds it.
pub fn binding(src: &str, at: usize, name: &str) -> Option<Binding> {
    let s = src.as_bytes();
    let at = at.min(s.len());
    let lo = at.saturating_sub(40_000);
    let hay = &src[lo..at];
    let mut starts: Vec<usize> = hay.match_indices(name).map(|(i, _)| lo + i).collect();
    starts.retain(|&i| (i == 0 || !is_ident(s[i - 1])) && (i + name.len() >= s.len() || !is_ident(s[i + name.len()])));
    for &start in starts.iter().rev() {
        let end = start + name.len();
        if let Some(b) = as_let(s, start, end) { return Some(b); }
        if let Some((b, body_end)) = as_closure_param(s, start, end) {
            if body_end >= at { return Some(b); }
            continue;
        }
        if let Some(b) = as_fn_param(s, start, end) { return Some(b); }
    }
    None
}

/// The method (`view` or `view_with_row`) that builds the table cell holding
/// byte `at`: `.column(|c| c.view(name, |cx, entry| ..))`.
fn cell_view(s: &[u8], at: usize) -> Option<&'static str> {
    let mut depth = 0i32;
    let mut found = None;
    for i in (0..at.min(s.len())).rev() {
        match s[i] {
            b')' | b']' | b'}' => depth += 1,
            b'(' | b'[' | b'{' if depth > 0 => depth -= 1,
            b'(' => {
                let Some(end) = back(s, i) else { continue };
                let Some((start, name)) = word_ending(s, end) else { continue };
                if back(s, start).is_none_or(|p| s[p] != b'.') { continue; }
                match name {
                    "view" => found = Some("view"),
                    "view_with_row" => found = Some("view_with_row"),
                    "column" if found.is_some() => return found,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    None
}

/// A closure kept in a `let` whose context names no scope.
struct UnscopedHandler {
    /// Its context parameter, and the type written for it.
    cx: String,
    ty: String,
    /// The cell it uses.
    handle: String,
    /// Whether that cell is made in a closure's scope, not a function's.
    inner: bool,
}

/// The unscoped handler that uses the cell the error at `p` is about
/// (`let count = cx.input(0); let add = |cx: &mut Ui| cx[count] += 1;`).
fn unscoped_handler(p: &Span) -> Option<UnscopedHandler> {
    let s = p.src.as_bytes();
    let equals = back(s, p.start).filter(|&i| s[i] == b'=');
    if let Some((_, handle)) = equals.and_then(|i| word_ending(s, back(s, i)?)) {
        return handler_using(p.src, handle, p.start, p.end, s.len());
    }
    // rustc can put the error on the whole expression whose closure makes
    // the cell (`view(|cx| ..)`): look for the cell and its handler in it.
    p.text().match_indices("let ").find_map(|(i, _)| {
        let at = p.start + i;
        if at > 0 && is_ident(s[at - 1]) { return None; }
        let equals = at + s.get(at..p.end)?.iter().position(|&b| b == b'=' || b == b';').filter(|&j| s[at + j] == b'=')?;
        let (_, handle) = word_ending(s, back(s, equals)?)?;
        let made = forward(s, equals + 1)?;
        let end = made + until(s, made, b";").len();
        let maker = p.src.get(made..end)?.split('.').next().unwrap_or("").trim();
        if !binding(p.src, made, maker).is_some_and(|b| b.is_context(maker)) { return None; }
        // A cell made in a function's own scope is not what this is about.
        handler_using(p.src, handle, made, end, p.end).filter(|h| h.inner)
    })
}

/// The first unscoped handler between `end` and `limit` that uses `handle`,
/// the cell that `src[made..end]` makes.
fn handler_using(src: &str, handle: &str, made: usize, end: usize, limit: usize) -> Option<UnscopedHandler> {
    let s = src.as_bytes();
    let maker = src.get(made..end)?.split('.').next().unwrap_or("").trim();
    let inner = matches!(binding(src, made, maker), Some(Binding::Closure { .. }));
    let used = format!("[{handle}");
    src.get(end..limit)?.match_indices(": &").find_map(|(i, _)| {
        let colon = end + i;
        let (start, name) = word_ending(s, back(s, colon)?)?;
        let (Binding::Closure { callee: None, annotation: Some(ty) }, body_end) = as_closure_param(s, start, start + name.len())? else { return None };
        let scoped = ty.split_once("<'").is_some_and(|(_, lifetime)| !lifetime.starts_with('_'));
        let uses = src.get(colon..body_end)?.match_indices(&used).any(|(at, _)| s.get(colon + at + used.len()).is_none_or(|&b| !is_ident(b)));
        (names_context(&ty) && !scoped && uses)
            .then(|| UnscopedHandler { cx: name.to_string(), ty, handle: handle.to_string(), inner })
    })
}

/// One span of a diagnostic, with the source it points into.
struct Span<'a> {
    src: &'a str,
    start: usize,
    end: usize,
    label: String,
    primary: bool,
}

impl Span<'_> {
    fn text(&self) -> &str { self.src.get(self.start..self.end).unwrap_or("") }
    /// The index of `name[..]` if the span is a name being indexed.
    fn index(&self) -> Option<&str> {
        let s = self.src.as_bytes();
        if s.get(self.end) != Some(&b'[') || !self.text().bytes().all(is_ident) { return None; }
        let close = matching_close(s, self.end)?;
        self.src.get(self.end + 1..close).map(str::trim)
    }
    fn is_context(&self) -> bool {
        let name = self.text();
        !name.is_empty() && name.bytes().all(is_ident) && binding(self.src, self.start, name).is_some_and(|b| b.is_context(name))
    }
    /// `cx[..]` on a craft context.
    fn context_index(&self) -> Option<&str> { if self.is_context() { self.index() } else { None } }
}

/// The craft notes for one rustc diagnostic (`message` of a cargo
/// `compiler-message`); `load` reads a span's file by its `file_name`.
pub fn explain(diagnostic: &Value, load: &mut dyn FnMut(&str) -> Option<String>) -> Vec<String> {
    let message = diagnostic["message"].as_str().unwrap_or("");
    // rustc gives its region errors no code.
    let code = diagnostic["code"]["code"].as_str().unwrap_or(message);
    let mut sources: Vec<(String, Option<String>)> = Vec::new();
    let raw: Vec<&Value> = diagnostic["spans"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    for span in &raw {
        let file = span["file_name"].as_str().unwrap_or("").to_string();
        if !sources.iter().any(|(f, _)| *f == file) { let text = load(&file); sources.push((file, text)); }
    }
    let spans: Vec<Span> = raw.iter().filter_map(|span| {
        let file = span["file_name"].as_str()?;
        let src = sources.iter().find(|(f, _)| f == file)?.1.as_deref()?;
        Some(Span {
            src,
            start: span["byte_start"].as_u64()? as usize,
            end: span["byte_end"].as_u64()? as usize,
            label: span["label"].as_str().unwrap_or("").to_string(),
            primary: span["is_primary"].as_bool().unwrap_or(false),
        })
    }).collect();
    let labeled = |l: &str| spans.iter().find(|s| s.label == l);
    let primary = spans.iter().find(|s| s.primary);
    let children: Vec<&str> = diagnostic["children"].as_array().map(|a| a.iter().filter_map(|c| c["message"].as_str()).collect()).unwrap_or_default();
    let mut notes = Vec::new();
    match code {
        "E0499" => {
            if let (Some(a), Some(b)) = (labeled("first mutable borrow occurs here"), labeled("second mutable borrow occurs here"))
                && let (Some(ia), Some(ib)) = (a.context_index(), b.context_index()) {
                let cx = a.text();
                let model = |i: &str| i.rsplit_once('.').map(|(m, _)| m.to_string());
                match (model(ia), model(ib)) {
                    (Some(ma), Some(mb)) if ma == mb => {
                        let (fa, fb) = (&ia[ma.len() + 1..], &ib[mb.len() + 1..]);
                        notes.push(format!("craft: `{cx}[..]` borrows all of `{cx}`, so two fields can't be held mutably at once this way. Use `let mut fields = {cx}.fields({ma});` and access `*fields.{fa}` and `*fields.{fb}`"));
                    }
                    _ => notes.push(format!("craft: `{cx}[..]` borrows all of `{cx}`, so two handles can't be held mutably at once. Write `{cx}[{ia}]`, then `{cx}[{ib}]`. Copy a value out first if needed. Wrap both writes in `{cx}.transaction(|{cx}| ..)` to deliver one change")),
                }
            }
        }
        "E0502" => {
            if let Some(p) = primary && let Some(other) = spans.iter().find(|s| !s.primary && s.label.ends_with("borrow occurs here"))
                && let (Some(ip), Some(io)) = (p.context_index(), other.context_index()) {
                let cx = p.text();
                if message.contains("as mutable because it is also borrowed as immutable") {
                    notes.push(format!("craft: `&{cx}[{io}]` keeps all of `{cx}` borrowed while it is used, so `{cx}[{ip}]` can't be written meanwhile. Copy the value out first (`let v = {cx}[{io}];`, or `.clone()`), then write"));
                } else {
                    notes.push(format!("craft: `&mut {cx}[{io}]` keeps all of `{cx}` borrowed while it is used, so `{cx}[{ip}]` can't be read meanwhile. Read `{cx}[{ip}]` into a value before taking `&mut {cx}[{io}]`"));
                }
            }
        }
        "E0596" => {
            if message.ends_with("as it is behind a `&` reference") && let Some(p) = primary && let Some(i) = p.context_index() {
                let cx = p.text();
                notes.push(format!("craft: a rule (`derive`, `writable`, an effect's compute or `style_with`) gets a read-only context. Write `{cx}[{i}]` in a handler or in the second callback of `{cx}.effect(..)`"));
            }
        }
        "E0594" => {
            // rustc can omit all default parameters, rendering Cx<Local, Dynamic> as Cx.
            let indexed = message.strip_prefix("cannot assign to data in an index of `")
                .and_then(|m| m.split(['<', '`']).next())
                .and_then(|ty| ty.rsplit("::").next())
                .is_some_and(|name| CONTEXT_TYPES.contains(&name));
            if indexed && let Some(p) = primary {
                let at = p.text();
                let handle = at.split_once('[').and_then(|(_, rest)| rest.split_once(']')).map(|(h, _)| h.trim()).unwrap_or("..");
                notes.push(format!("craft: `{handle}` is read-only. Write the inputs used by its rule, or use `cx.writable(..)` to allow overrides"));
            }
        }
        "E0521" => {
            let handle = children.iter().any(|c| c.contains("Fresh<")
                && HANDLE_TYPES.iter().any(|t| c.contains(&format!("`{t}"))));
            let scoped = spans.iter().any(|s| s.label.ends_with("only valid in the closure body") && {
                let name = s.text().trim_end_matches('|').trim();
                !name.is_empty() && name.bytes().all(is_ident) && binding(s.src, s.start + name.len(), name).is_some_and(|b| b.is_context(name))
            });
            if handle || scoped {
                notes.push("craft: a handle from `fresh` cannot outlive its root or child scope. Keep the value instead (`cx[h].clone()`), or create the handle in the outer scope and pass it in".to_string());
            }
        }
        "lifetime may not live long enough" => {
            if let Some(p) = primary && p.label.ends_with("must outlive `'static`") {
                let s = p.src.as_bytes();
                if let Some(handler) = unscoped_handler(p) {
                    let UnscopedHandler { cx, ty, handle, inner } = handler;
                    let named = ty.split('<').next().unwrap_or(&ty).trim();
                    notes.push(if inner {
                        format!("craft: `|{cx}: {ty}|` in a `let` is a closure for any scope, so it can't use `{handle}`, a cell of the row or branch being built, whose scope has no name here. Move `{handle}` and the closure into a `#[view]` function of their own, where a plain `{named}` names its scope")
                    } else {
                        format!("craft: `|{cx}: {ty}|` in a `let` is a closure for any scope, so it can't use the cells of this one. Name the scope they were made in: `fn view<'b>(cx: &mut Ui<'b>) -> View<'b>` and `|{cx}: {named}<'b>|`. Directly in the body of a `#[view]` function a plain `{named}` means that already")
                    });
                } else if let Some(view) = cell_view(s, p.start) {
                    notes.push(format!("craft: a cell built with `{view}` can't use the page's own cells, since its closure takes the row's context and entry apart. Use `cell`, which hands them over together: `c.cell(name, move |TableCell {{ cx, entry, row }}| ..)`"));
                }
            }
        }
        _ => {}
    }
    notes
}

/// `notes` added to a diagnostic: as `help` children, and to its rendered
/// text as `= help: ..` lines (styled as rustc's when `ansi`).
pub fn annotate(diagnostic: &mut Value, notes: &[String], ansi: bool) {
    if notes.is_empty() { return; }
    if let Some(children) = diagnostic["children"].as_array_mut() {
        for note in notes {
            children.push(json!({ "message": note, "code": null, "level": "help", "spans": [], "children": [], "rendered": null }));
        }
    }
    if let Some(rendered) = diagnostic["rendered"].as_str() {
        let plain = strip_ansi(rendered);
        let gutter = plain.lines().find_map(|l| { let t = l.trim_start(); t.starts_with('|').then(|| l.len() - t.len()) }).unwrap_or(1);
        let pad = " ".repeat(gutter);
        let body = rendered.trim_end_matches('\n');
        let mut out = String::from(body);
        // rustc opens its notes with an empty gutter line.
        let last = strip_ansi(body).lines().last().unwrap_or("").to_string();
        if !last.trim_start().starts_with("= ") {
            if ansi { out.push_str(&format!("\n{pad}\x1b[1m\x1b[94m|\x1b[0m")); } else { out.push_str(&format!("\n{pad}|")); }
        }
        for note in notes {
            if ansi { out.push_str(&format!("\n{pad}\x1b[1m\x1b[94m= \x1b[0m\x1b[1mhelp\x1b[0m: {note}")); } else { out.push_str(&format!("\n{pad}= help: {note}")); }
        }
        out.push_str(&rendered[body.len()..]);
        if !out.ends_with('\n') { out.push('\n'); }
        diagnostic["rendered"] = Value::String(out);
    }
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' { for d in chars.by_ref() { if d.is_ascii_alphabetic() { break; } } } else { out.push(c); }
    }
    out
}
