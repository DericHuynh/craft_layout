//! Code split into what each run of it is, for syntax colors: the kit's
//! [`CodeEditor`](crate::rx::components::CodeEditor) and Markdown's code
//! blocks.
//!
//! A tokenizer, not a parser: it knows each language's comments, strings,
//! numbers, keywords and type names, which is what coloring needs. It runs
//! over the whole text at once, so a block comment or a string spanning
//! lines colors every line it covers, and nothing past where it ends.

use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

/// A language the highlighter knows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Language {
    /// No colors.
    #[default]
    Plain,
    /// Rust.
    Rust,
    /// Python.
    Python,
    /// JavaScript and TypeScript.
    JavaScript,
    /// JSON.
    Json,
    /// TOML.
    Toml,
    /// A shell script.
    Shell,
}

impl Language {
    /// Every language, `Plain` first.
    pub const ALL: [Language; 7] = [Language::Plain, Language::Rust, Language::Python, Language::JavaScript, Language::Json, Language::Toml, Language::Shell];

    /// The language a fence's tag (```` ```rs ````) or a file's extension
    /// names; `Plain` for one it does not know.
    pub fn from_name(name: &str) -> Language {
        let name = name.trim().to_ascii_lowercase();
        let name = name.rsplit('.').next().unwrap_or("");
        match name {
            "rust" | "rs" => Language::Rust,
            "python" | "py" => Language::Python,
            "javascript" | "js" | "jsx" | "mjs" | "typescript" | "ts" | "tsx" => Language::JavaScript,
            "json" | "jsonc" => Language::Json,
            "toml" => Language::Toml,
            "sh" | "bash" | "shell" | "zsh" | "console" => Language::Shell,
            _ => Language::Plain,
        }
    }

    /// Its name, for a status line.
    pub fn name(self) -> &'static str {
        match self {
            Language::Plain => "Plain text",
            Language::Rust => "Rust",
            Language::Python => "Python",
            Language::JavaScript => "JavaScript",
            Language::Json => "JSON",
            Language::Toml => "TOML",
            Language::Shell => "Shell",
        }
    }

    fn rules(self) -> Rules {
        match self {
            Language::Plain => Rules::NONE,
            Language::Rust => Rules {
                line: &["//"], block: Some(("/*", "*/")), quotes: &['"'], multiline_strings: true, chars: true, hash_comments: false,
                keywords: &["as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while"],
                capital_types: true,
            },
            Language::Python => Rules {
                line: &[], block: None, quotes: &['"', '\''], multiline_strings: false, chars: false, hash_comments: true,
                keywords: &["and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "True", "try", "while", "with", "yield"],
                capital_types: true,
            },
            Language::JavaScript => Rules {
                line: &["//"], block: Some(("/*", "*/")), quotes: &['"', '\'', '`'], multiline_strings: false, chars: false, hash_comments: false,
                keywords: &["async", "await", "break", "case", "catch", "class", "const", "continue", "default", "delete", "do", "else", "export", "extends", "false", "finally", "for", "from", "function", "if", "import", "in", "instanceof", "interface", "let", "new", "null", "of", "return", "static", "super", "switch", "this", "throw", "true", "try", "type", "typeof", "undefined", "var", "void", "while", "yield"],
                capital_types: true,
            },
            Language::Json => Rules { line: &[], block: None, quotes: &['"'], multiline_strings: false, chars: false, hash_comments: false, keywords: &["true", "false", "null"], capital_types: false },
            Language::Toml => Rules { line: &[], block: None, quotes: &['"', '\''], multiline_strings: false, chars: false, hash_comments: true, keywords: &["true", "false"], capital_types: false },
            Language::Shell => Rules {
                line: &[], block: None, quotes: &['"', '\''], multiline_strings: true, chars: false, hash_comments: true,
                keywords: &["case", "do", "done", "elif", "else", "esac", "exit", "export", "fi", "for", "function", "if", "in", "local", "return", "then", "until", "while"],
                capital_types: false,
            },
        }
    }
}

/// What a run of code is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Token {
    /// A comment.
    Comment,
    /// A string or character literal.
    String,
    /// A number.
    Number,
    /// A keyword (and `true`, `false`, `null`).
    Keyword,
    /// A type's name (by its capital: `Vec`, `Option`).
    Type,
    /// A name followed by `(`: a call or a definition.
    Function,
}

struct Rules {
    line: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    quotes: &'static [char],
    /// Strings run past a newline (else one ends at its line's end).
    multiline_strings: bool,
    /// `'x'` is a character; a `'` that does not close soon is a lifetime.
    chars: bool,
    hash_comments: bool,
    keywords: &'static [&'static str],
    capital_types: bool,
}

impl Rules {
    const NONE: Rules = Rules { line: &[], block: None, quotes: &[], multiline_strings: false, chars: false, hash_comments: false, keywords: &[], capital_types: false };
}

/// The runs of `text` that are something, in order, without overlaps;
/// what lies between them is plain.
pub fn tokens(language: Language, text: &str) -> Vec<(Range<usize>, Token)> {
    let rules = language.rules();
    let mut out = Vec::new();
    if language == Language::Plain { return out; }
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let c = rest.chars().next().unwrap();
        // Comments.
        if rules.line.iter().any(|l| rest.starts_with(l)) || (rules.hash_comments && c == '#' && !(language == Language::Shell && i > 0 && !bytes[i - 1].is_ascii_whitespace())) {
            let end = rest.find('\n').map_or(text.len(), |n| i + n);
            out.push((i..end, Token::Comment));
            i = end;
            continue;
        }
        if let Some((open, close)) = rules.block && rest.starts_with(open) {
            let end = rest[open.len()..].find(close).map_or(text.len(), |n| i + open.len() + n + close.len());
            out.push((i..end, Token::Comment));
            i = end;
            continue;
        }
        // Strings (a Rust `'` is a character only when it closes after one).
        if rules.quotes.contains(&c) || (rules.chars && c == '\'') {
            if c == '\'' && rules.chars {
                let mut chars = rest[1..].char_indices();
                let close = match chars.next() {
                    Some((_, '\\')) => rest[2..].find('\'').map(|n| n + 3),
                    Some((_, ch)) => (rest[1 + ch.len_utf8()..].starts_with('\'')).then_some(2 + ch.len_utf8()),
                    None => None,
                };
                match close {
                    Some(len) => { out.push((i..i + len, Token::String)); i += len; }
                    None => i += 1, // a lifetime's tick
                }
                continue;
            }
            // Python's and TOML's triple quotes run across lines.
            let triple = !rules.multiline_strings && rest.len() >= 3 && rest[..3].chars().all(|x| x == c) && c != '`';
            let end = if triple { string_end(text, i + 3, &rest[..3], true) } else { string_end(text, i + c.len_utf8(), &rest[..c.len_utf8()], rules.multiline_strings || c == '`') };
            out.push((i..end, Token::String));
            i = end;
            continue;
        }
        if c.is_ascii_digit() && !(i > 0 && is_word(bytes[i - 1] as char)) {
            let len = rest.char_indices().find(|&(_, x)| !(x.is_ascii_alphanumeric() || x == '_' || x == '.')).map_or(rest.len(), |(n, _)| n);
            // `1..2` is two numbers.
            let len = rest[..len].find("..").unwrap_or(len);
            out.push((i..i + len, Token::Number));
            i += len;
            continue;
        }
        if is_word(c) {
            let len = rest.char_indices().find(|&(_, x)| !is_word(x)).map_or(rest.len(), |(n, _)| n);
            let word = &rest[..len];
            let after = rest[len..].trim_start_matches([' ', '\t']);
            let token = if rules.keywords.contains(&word) { Some(Token::Keyword) }
                else if after.starts_with('(') || (language == Language::Rust && after.starts_with('!')) { Some(Token::Function) }
                else if rules.capital_types && word.chars().next().is_some_and(char::is_uppercase) { Some(Token::Type) }
                else { None };
            if let Some(token) = token { out.push((i..i + len, token)); }
            i += len;
            continue;
        }
        i += c.len_utf8();
    }
    out
}

fn is_word(c: char) -> bool { c.is_alphanumeric() || c == '_' || c == '$' }

/// Where a string opened by `quote` and starting at `from` ends: after its
/// closing quote, else at its line's end (`multiline`: the text's end).
fn string_end(text: &str, from: usize, quote: &str, multiline: bool) -> usize {
    let mut i = from;
    while i < text.len() {
        let rest = &text[i..];
        if rest.starts_with('\\') { i += 1 + rest[1..].chars().next().map_or(0, char::len_utf8); continue; }
        if rest.starts_with(quote) { return i + quote.len(); }
        if rest.starts_with('\n') && !multiline { return i; }
        i += rest.chars().next().unwrap().len_utf8();
    }
    text.len()
}

/// `text`'s tokens as each byte's, for tests and for coloring by line.
pub fn per_byte(language: Language, text: &str) -> Vec<Option<Token>> {
    let mut out = alloc::vec![None; text.len()];
    for (range, token) in tokens(language, text) { for b in &mut out[range] { *b = Some(token); } }
    out
}

/// The words of each token, for reading a highlight in a test.
pub fn describe(language: Language, text: &str) -> Vec<(Token, String)> {
    tokens(language, text).into_iter().map(|(r, t)| (t, String::from(&text[r]))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::Token::*;
    use alloc::vec;

    fn d(language: Language, text: &str) -> Vec<(Token, &'static str)> {
        describe(language, text).into_iter().map(|(t, s)| (t, &*alloc::boxed::Box::leak(s.into_boxed_str()))).collect()
    }

    #[test]
    fn rust_keywords_types_strings_and_lifetimes() {
        assert_eq!(d(Language::Rust, "fn main() { let s: &'a str = \"hi\\\"\"; let c = 'x'; Vec::new(); println!(\"{}\", 1.5); }"), vec![
            (Keyword, "fn"), (Function, "main"), (Keyword, "let"), (String, "\"hi\\\"\""), (Keyword, "let"), (String, "'x'"),
            (Type, "Vec"), (Function, "new"), (Function, "println"), (String, "\"{}\""), (Number, "1.5"),
        ]);
    }

    /// gpuikit's `test_line_after_block_comment_is_highlighted_as_code`.
    #[test]
    fn the_line_after_a_block_comment_is_code() {
        let text = "const before = 1;\n/* opening a block comment\nstill inside the comment */\nfunction after() { return 2; }";
        let bytes = per_byte(Language::JavaScript, text);
        let last = text.rfind("function").unwrap();
        assert_eq!(bytes[last], Some(Keyword));
        assert_eq!(bytes[text.rfind("after").unwrap()], Some(Function));
        assert!(bytes[last..].iter().all(|t| *t != Some(Comment)));
        assert_eq!(bytes[text.find("still").unwrap()], Some(Comment), "the comment's second line");
    }

    /// gpuikit's `test_line_comment_terminates_at_end_of_line`.
    #[test]
    fn a_line_comment_ends_at_its_line() {
        let text = "// a line comment\nfunction after() { return 2; }";
        let bytes = per_byte(Language::JavaScript, text);
        assert!(bytes[text.find('\n').unwrap()..].iter().all(|t| *t != Some(Comment)));
    }

    /// gpuikit's `test_unterminated_python_string_ends_at_its_newline`.
    #[test]
    fn an_unterminated_python_string_ends_at_its_line() {
        let text = "x = 'unterminated\ny = 2\nz = 3";
        assert_eq!(d(Language::Python, text), vec![(String, "'unterminated"), (Number, "2"), (Number, "3")]);
    }

    #[test]
    fn python_triple_quotes_and_hash_comments() {
        assert_eq!(d(Language::Python, "def f(x):  # doc\n    return \"\"\"a\nb\"\"\""), vec![
            (Keyword, "def"), (Function, "f"), (Comment, "# doc"), (Keyword, "return"), (String, "\"\"\"a\nb\"\"\""),
        ]);
    }

    #[test]
    fn json_toml_and_shell() {
        assert_eq!(d(Language::Json, "{\"a\": [1, true, null]}"), vec![(String, "\"a\""), (Number, "1"), (Keyword, "true"), (Keyword, "null")]);
        assert_eq!(d(Language::Toml, "name = \"ui\" # the crate"), vec![(String, "\"ui\""), (Comment, "# the crate")]);
        assert_eq!(d(Language::Shell, "echo a#b # note"), vec![(Comment, "# note")], "a # inside a word is not a comment");
    }

    #[test]
    fn names_and_plain_text() {
        assert_eq!(Language::from_name("rs"), Language::Rust);
        assert_eq!(Language::from_name("main.py"), Language::Python);
        assert_eq!(Language::from_name("tsx"), Language::JavaScript);
        assert_eq!(Language::from_name("cobol"), Language::Plain);
        assert!(tokens(Language::Plain, "fn main() {}").is_empty());
        assert!(tokens(Language::Rust, "").is_empty());
        assert_eq!(d(Language::Rust, "for i in 0..10 {}"), vec![(Keyword, "for"), (Keyword, "in"), (Number, "0"), (Number, "10")]);
    }
}
