//! Declarative VS Code snippets. Expand simple placeholders once, as plain text.
use crate::{Choice, Cmd};
use exthost::scan::ScannedExtension;
use serde_json::Value;

pub struct Snippet {
    scope: Vec<String>,
    prefix: String,
    label: String,
    body: String,
}
impl Snippet {
    pub(super) fn choice(&self, language: &str, query: &str) -> Option<Choice> {
        if !self.scope.is_empty() && !self.scope.iter().any(|s| s == language) {
            return None;
        }
        if !self.prefix.starts_with(query) {
            return None;
        }
        Some(Choice::new(
            &self.prefix,
            format!("Snippet · {}", self.label),
            Cmd::Insert(self.body.clone()),
        ))
    }
}
fn plain(body: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && matches!(chars.peek(), Some('$' | '\\' | '}')) {
            out.push(chars.next()?);
            continue;
        }
        if c != '$' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('0'..='9') => while chars.next_if(char::is_ascii_digit).is_some() {},
            Some('{') => {
                chars.next();
                let mut token = String::new();
                loop {
                    match chars.next()? {
                        '}' => break,
                        '$' | '{' => return None,
                        c => token.push(c),
                    }
                }
                let (index, default) = token.split_once(':').unwrap_or((&token, ""));
                index.parse::<u32>().ok()?;
                out.push_str(default)
            }
            Some(c) if c.is_alphabetic() || *c == '_' => return None,
            _ => out.push('$'),
        }
    }
    Some(out)
}
fn parse(source: &str, language: Option<&str>) -> Vec<Snippet> {
    let mut entries = Vec::new();
    let mut errors = vec![];
    let Some(Value::Object(snippets)) =
        config::json::parse(source, &mut errors, Default::default())
    else {
        return entries;
    };
    if !errors.is_empty() {
        return entries;
    }
    for (label, snippet) in snippets {
        let value = &snippet["body"];
        let text = match value {
            Value::String(text) => text.clone(),
            Value::Array(lines) => lines
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n"),
            _ => continue,
        };
        let Some(body) = plain(&text) else { continue };
        let prefix = &snippet["prefix"];
        let prefixes = prefix
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(std::slice::from_ref(prefix));
        for p in prefixes.iter().filter_map(Value::as_str) {
            let scope = language
                .or_else(|| snippet["scope"].as_str())
                .unwrap_or("")
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
            entries.push(Snippet {
                scope,
                prefix: p.to_string(),
                label: label.clone(),
                body: body.clone(),
            })
        }
    }
    entries
}
pub fn read(extensions: &[ScannedExtension]) -> Vec<Snippet> {
    let mut result = Vec::new();
    for ext in extensions {
        let Ok(folder) = ext.location.canonicalize() else {
            continue;
        };
        for item in ext.description["contributes"]["snippets"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let Some(relative) = item["path"].as_str() else {
                continue;
            };
            if let Ok(file) = folder.join(relative).canonicalize()
                && file.starts_with(&folder)
                && file
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() <= 1024 * 1024)
                && let Ok(json) = std::fs::read_to_string(file)
            {
                result.extend(parse(&json, item["language"].as_str()))
            }
        }
    }
    result
}
#[test]
fn jsonc_scopes_and_defaults() {
    let items = parse(
        r#"{
        // sample
        "Output":{"prefix":["pr","print"],"body":["println!(\"${1:hello}\");","$0"],},
    }"#,
        Some("rust"),
    );
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].body, "println!(\"hello\");\n");
    assert!(items[0].choice("rust", "p").is_some());
    assert!(items[1].choice("go", "p").is_none());
}
