//! Code split into what each run of it is, for syntax colors: the kit's
//! [`CodeEditor`](crate::rx::components::CodeEditor) and Markdown's code
//! blocks.
//!
//! A tokenizer, not a parser: it knows each language's comments, strings,
//! numbers, keywords and type names, which is what coloring needs. It runs
//! over the whole text at once, so a block comment or a string spanning
//! lines colors every line it covers, and nothing past where it ends.
//! Text past [`MAX_HIGHLIGHT_BYTES`] is left plain.
//!
//! The colors are [`SyntaxColors`]: the app theme's by default, so code
//! follows the light or dark surface it is drawn on, or colors pinned by
//! the app ([`CodeHighlighting`], an environment key, which also turns
//! highlighting off).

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
    /// YAML.
    Yaml,
    /// HTML.
    Html,
    /// XML (and SVG).
    Xml,
    /// CSS.
    Css,
    /// C.
    C,
    /// C++.
    Cpp,
    /// Objective-C.
    ObjectiveC,
    /// Go.
    Go,
    /// Java.
    Java,
    /// Ruby.
    Ruby,
    /// PHP.
    Php,
    /// SQL.
    Sql,
    /// Markdown.
    Markdown,
}

/// Each language's names, as fences and file extensions spell them: the
/// first is the language's own (lowercase), the rest its aliases.
const NAMES: &[(Language, &[&str])] = &[
    (Language::Rust, &["rust", "rs"]),
    (Language::Python, &["python", "py"]),
    (Language::JavaScript, &["javascript", "js", "jsx", "mjs", "typescript", "ts", "tsx"]),
    (Language::Json, &["json", "jsonc"]),
    (Language::Toml, &["toml"]),
    (Language::Shell, &["bash", "sh", "shell", "zsh", "console"]),
    (Language::Yaml, &["yaml", "yml"]),
    (Language::Html, &["html", "htm", "xhtml"]),
    (Language::Xml, &["xml", "svg"]),
    (Language::Css, &["css"]),
    (Language::C, &["c", "h"]),
    (Language::Cpp, &["cpp", "c++", "cc", "cxx", "hpp"]),
    (Language::ObjectiveC, &["objective-c", "objc", "m"]),
    (Language::Go, &["go", "golang"]),
    (Language::Java, &["java"]),
    (Language::Ruby, &["ruby", "rb"]),
    (Language::Php, &["php"]),
    (Language::Sql, &["sql"]),
    (Language::Markdown, &["markdown", "md"]),
];

/// The names a fence gives code that is in no language.
const PLAIN_NAMES: &[&str] = &["text", "plaintext", "plain", "none", "txt"];

/// Past this many bytes, code is left plain: a megabyte of pasted log is
/// not worth a frame.
pub const MAX_HIGHLIGHT_BYTES: usize = 256 * 1024;

impl Language {
    /// Every language, `Plain` first.
    pub const ALL: [Language; 20] = [
        Language::Plain, Language::Rust, Language::Python, Language::JavaScript, Language::Json, Language::Toml, Language::Shell,
        Language::Yaml, Language::Html, Language::Xml, Language::Css, Language::C, Language::Cpp, Language::ObjectiveC,
        Language::Go, Language::Java, Language::Ruby, Language::Php, Language::Sql, Language::Markdown,
    ];

    /// The language a fence's tag (```` ```rs ````) or a file's extension
    /// names, case aside (`golang` and `go` are one, as are `yml` and
    /// `yaml`); `Plain` for one it does not know.
    pub fn from_name(name: &str) -> Language {
        let name = name.trim().to_ascii_lowercase();
        let name = name.rsplit('.').next().unwrap_or("");
        NAMES.iter().find(|(_, names)| names.contains(&name)).map_or(Language::Plain, |&(language, _)| language)
    }

    /// Whether `name` is a fence's way of saying the code is in no
    /// language (`text`, `plaintext`, `plain`, `none`, `txt`), case aside.
    pub fn names_none(name: &str) -> bool {
        PLAIN_NAMES.iter().any(|p| p.eq_ignore_ascii_case(name.trim()))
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
            Language::Yaml => "YAML",
            Language::Html => "HTML",
            Language::Xml => "XML",
            Language::Css => "CSS",
            Language::C => "C",
            Language::Cpp => "C++",
            Language::ObjectiveC => "Objective-C",
            Language::Go => "Go",
            Language::Java => "Java",
            Language::Ruby => "Ruby",
            Language::Php => "PHP",
            Language::Sql => "SQL",
            Language::Markdown => "Markdown",
        }
    }

    fn rules(self) -> Rules {
        const C_KEYWORDS: &[&str] = &["auto", "break", "case", "char", "const", "continue", "default", "define", "do", "double", "else", "enum", "extern", "float", "for", "goto", "if", "include", "inline", "int", "long", "NULL", "register", "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef", "union", "unsigned", "void", "volatile", "while"];
        const CPP_KEYWORDS: &[&str] = &["auto", "bool", "break", "case", "catch", "char", "class", "const", "constexpr", "continue", "default", "define", "delete", "do", "double", "else", "enum", "explicit", "extern", "false", "float", "for", "friend", "if", "include", "inline", "int", "long", "namespace", "new", "noexcept", "nullptr", "operator", "override", "private", "protected", "public", "return", "short", "signed", "sizeof", "static", "struct", "switch", "template", "this", "throw", "true", "try", "typedef", "typename", "union", "unsigned", "using", "virtual", "void", "volatile", "while"];
        const OBJC_KEYWORDS: &[&str] = &["break", "case", "char", "const", "continue", "default", "do", "double", "else", "enum", "float", "for", "if", "implementation", "import", "in", "int", "interface", "id", "long", "nil", "NO", "property", "protocol", "return", "self", "static", "struct", "super", "switch", "typedef", "void", "while", "YES"];
        let c_like = |keywords: &'static [&'static str]| Rules { line: &["//"], block: Some(("/*", "*/")), quotes: &['"'], chars: true, keywords, capital_types: true, ..Rules::NONE };
        match self {
            Language::Plain => Rules::NONE,
            Language::Rust => Rules {
                line: &["//"], block: Some(("/*", "*/")), nested: true, quotes: &['"'], multiline_strings: true, chars: true,
                keywords: &["as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while"],
                capital_types: true, ..Rules::NONE
            },
            Language::Python => Rules {
                quotes: &['"', '\''], hash_comments: true,
                keywords: &["and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "True", "try", "while", "with", "yield"],
                capital_types: true, ..Rules::NONE
            },
            Language::JavaScript => Rules {
                line: &["//"], block: Some(("/*", "*/")), quotes: &['"', '\'', '`'],
                keywords: &["async", "await", "break", "case", "catch", "class", "const", "continue", "default", "delete", "do", "else", "export", "extends", "false", "finally", "for", "from", "function", "if", "import", "in", "instanceof", "interface", "let", "new", "null", "of", "return", "static", "super", "switch", "this", "throw", "true", "try", "type", "typeof", "undefined", "var", "void", "while", "yield"],
                capital_types: true, ..Rules::NONE
            },
            Language::Json => Rules { quotes: &['"'], keywords: &["true", "false", "null"], ..Rules::NONE },
            Language::Toml => Rules { quotes: &['"', '\''], hash_comments: true, keywords: &["true", "false"], ..Rules::NONE },
            Language::Shell => Rules {
                quotes: &['"', '\''], multiline_strings: true, hash_comments: true,
                keywords: &["case", "do", "done", "elif", "else", "esac", "exit", "export", "fi", "for", "function", "if", "in", "local", "return", "then", "until", "while"],
                ..Rules::NONE
            },
            Language::Yaml => Rules { quotes: &['"', '\''], hash_comments: true, keywords: &["true", "false", "null", "yes", "no", "on", "off"], ..Rules::NONE },
            Language::Html | Language::Xml => Rules { block: Some(("<!--", "-->")), quotes: &['"', '\''], tags: true, ..Rules::NONE },
            Language::Css => Rules { block: Some(("/*", "*/")), quotes: &['"', '\''], keywords: &["important", "inherit", "initial", "none", "auto"], ..Rules::NONE },
            Language::C => c_like(C_KEYWORDS),
            Language::Cpp => c_like(CPP_KEYWORDS),
            Language::ObjectiveC => c_like(OBJC_KEYWORDS),
            Language::Go => Rules {
                quotes: &['"', '`'],
                keywords: &["break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough", "false", "for", "func", "go", "goto", "if", "import", "interface", "map", "nil", "package", "range", "return", "select", "struct", "switch", "true", "type", "var"],
                ..c_like(&[])
            },
            Language::Java => c_like(&["abstract", "boolean", "break", "byte", "case", "catch", "char", "class", "continue", "default", "do", "double", "else", "enum", "extends", "false", "final", "finally", "float", "for", "if", "implements", "import", "instanceof", "int", "interface", "long", "new", "null", "package", "private", "protected", "public", "return", "short", "static", "super", "switch", "synchronized", "this", "throw", "throws", "true", "try", "var", "void", "while"]),
            Language::Ruby => Rules {
                quotes: &['"', '\'', '`'], hash_comments: true,
                keywords: &["alias", "and", "begin", "break", "case", "class", "def", "defined", "do", "else", "elsif", "end", "ensure", "false", "for", "if", "in", "module", "next", "nil", "not", "or", "redo", "rescue", "retry", "return", "self", "super", "then", "true", "undef", "unless", "until", "when", "while", "yield"],
                capital_types: true, ..Rules::NONE
            },
            Language::Php => Rules {
                line: &["//"], block: Some(("/*", "*/")), quotes: &['"', '\''], hash_comments: true,
                keywords: &["abstract", "array", "as", "break", "case", "catch", "class", "const", "continue", "default", "do", "echo", "else", "elseif", "extends", "false", "final", "finally", "for", "foreach", "function", "if", "implements", "interface", "namespace", "new", "null", "private", "protected", "public", "return", "static", "switch", "throw", "true", "try", "use", "while"],
                capital_types: true, ..Rules::NONE
            },
            Language::Sql => Rules {
                line: &["--"], block: Some(("/*", "*/")), quotes: &['\'', '"'], fold_case: true,
                keywords: &["and", "as", "asc", "by", "create", "delete", "desc", "distinct", "drop", "false", "from", "group", "having", "in", "insert", "into", "is", "join", "left", "limit", "not", "null", "on", "or", "order", "primary", "key", "select", "set", "table", "true", "union", "update", "values", "where", "with"],
                ..Rules::NONE
            },
            Language::Markdown => Rules { quotes: &['`'], ..Rules::NONE },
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
    /// Block comments nest (Rust's): each opener needs its own closer.
    nested: bool,
    quotes: &'static [char],
    /// Strings run past a newline (else one ends at its line's end).
    multiline_strings: bool,
    /// `'x'` is a character; a `'` that does not close soon is a lifetime.
    chars: bool,
    hash_comments: bool,
    keywords: &'static [&'static str],
    /// Keywords match in any case (SQL's `SELECT` and `select`).
    fold_case: bool,
    capital_types: bool,
    /// Markup: the name after `<` or `</` is a tag, colored as a keyword.
    tags: bool,
}

impl Rules {
    const NONE: Rules = Rules { line: &[], block: None, nested: false, quotes: &[], multiline_strings: false, chars: false, hash_comments: false, keywords: &[], fold_case: false, capital_types: false, tags: false };
}

/// The runs of `text` that are something, in order, without overlaps;
/// what lies between them is plain.
pub fn tokens(language: Language, text: &str) -> Vec<(Range<usize>, Token)> {
    tokens_through(language, text, text.len())
}

fn tokens_through(language: Language, text: &str, end: usize) -> Vec<(Range<usize>, Token)> {
    let rules = language.rules();
    let mut out = Vec::new();
    if language == Language::Plain || text.len() > MAX_HIGHLIGHT_BYTES { return out; }
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < end {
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
            let end = block_end(text, i + open.len(), open, close, rules.nested);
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
            let keyword = rules.keywords.iter().any(|k| *k == word || (rules.fold_case && k.eq_ignore_ascii_case(word)));
            let tag = rules.tags && (text[..i].ends_with('<') || text[..i].ends_with("</"));
            let token = if keyword || tag { Some(Token::Keyword) }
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

/// Highlight just the requested range when no grammar is available. The
/// scanner still sees enough source to classify tokens crossing either edge.
pub(crate) fn styled_viewport(language: Language, text: &crate::rx::editor_viewport::IndexedDocument, range: Range<usize>, colors: &SyntaxColors) -> crate::rx::Text {
    let source = text.slice(0..text.len());
    styled_document_tokens(text, tokens_through(language, &source, range.end).into_iter().filter_map(|(span, token)| {
        let overlap = span.start.max(range.start)..span.end.min(range.end);
        (overlap.start < overlap.end).then_some((overlap, token))
    }), colors)
}

/// Where a block comment whose opener ends at `from` ends: after its
/// closer, else at the text's end. Nested, each opener inside needs a
/// closer of its own.
fn block_end(text: &str, from: usize, open: &str, close: &str, nested: bool) -> usize {
    let mut depth = 1;
    let mut i = from;
    while i < text.len() {
        let rest = &text[i..];
        if rest.starts_with(close) {
            i += close.len();
            depth -= 1;
            if depth == 0 { return i; }
        } else if nested && rest.starts_with(open) {
            i += open.len();
            depth += 1;
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    text.len()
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

/// The colors code is drawn in, one for each kind of token (a type's
/// name is set in semibold, a comment in italics, each in addition).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyntaxColors {
    /// Keywords.
    pub keyword: crate::style::Color,
    /// Strings and characters.
    pub string: crate::style::Color,
    /// Numbers.
    pub number: crate::style::Color,
    /// Calls and definitions.
    pub function: crate::style::Color,
    /// Comments.
    pub comment: crate::style::Color,
}

impl SyntaxColors {
    /// The app theme's: theme tokens, so code takes the colors of the
    /// theme it is drawn in (light on a light surface, dark on a dark one,
    /// an app's own theme's), each readable on its background (WCAG AA).
    pub fn app() -> Self {
        let colors = crate::theme::colors();
        SyntaxColors { keyword: colors.magenta, string: colors.red, number: colors.blue, function: colors.blue, comment: colors.muted_foreground }
    }

    /// These colors as `theme` has them, fixed: the same whatever the
    /// surface (`SyntaxColors::app().resolved(&Theme::dark())` pins the
    /// dark theme's).
    pub fn resolved(self, theme: &crate::theme::Theme) -> Self {
        let fixed = |c: crate::style::Color| crate::style::Color::Fixed(c.resolve(theme));
        SyntaxColors { keyword: fixed(self.keyword), string: fixed(self.string), number: fixed(self.number), function: fixed(self.function), comment: fixed(self.comment) }
    }
}

/// How code is highlighted: the value of [`CodeHighlighting`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SyntaxTheme {
    /// In the app theme's colors ([`SyntaxColors::app`]), which follow
    /// the surface the code is drawn on.
    #[default]
    FollowApp,
    /// Always in these colors, whatever the app's theme.
    Pinned(SyntaxColors),
    /// Not at all: code is drawn plain.
    Off,
}

impl SyntaxTheme {
    /// The colors code is drawn in; `None` when highlighting is off.
    pub fn colors(self) -> Option<SyntaxColors> {
        match self {
            SyntaxTheme::FollowApp => Some(SyntaxColors::app()),
            SyntaxTheme::Pinned(colors) => Some(colors),
            SyntaxTheme::Off => None,
        }
    }
}

/// How a window's (or, provided, a subtree's) Markdown code blocks are
/// highlighted ([`SyntaxTheme`]): in the app theme's colors unless the app
/// pins its own or turns highlighting off.
///
/// ```no_run
/// use craft_ui::{env, highlight::{CodeHighlighting, SyntaxTheme}};
/// // Code blocks drawn plain, app-wide.
/// env::set(CodeHighlighting, SyntaxTheme::Off);
/// ```
pub struct CodeHighlighting;

impl crate::env::EnvKey for CodeHighlighting {
    type Value = SyntaxTheme;
    fn default() -> SyntaxTheme { SyntaxTheme::FollowApp }
}

/// `text` in `language`, drawn in `colors`: keywords, strings, numbers,
/// comments and calls each in their own color, types in semibold,
/// comments in italics.
pub fn styled(language: Language, text: &str, colors: &SyntaxColors) -> crate::rx::Text {
    styled_tokens(text, tokens(language, text), colors)
}

/// `text` drawn in `colors` by `tokens` (in order, without overlaps), as
/// [`styled`] draws a language's: from another highlighter (craft_syntax's,
/// `LiveHighlight` with the `syntax` feature).
pub fn styled_tokens(text: &str, tokens: impl IntoIterator<Item = (Range<usize>, Token)>, colors: &SyntaxColors) -> crate::rx::Text {
    crate::rx::Text::styled_data(String::from(text), token_runs(text.len(), |at| text.is_char_boundary(at), tokens, colors))
}

pub(crate) fn styled_document_tokens(text: &crate::rx::editor_viewport::IndexedDocument, tokens: impl IntoIterator<Item = (Range<usize>, Token)>, colors: &SyntaxColors) -> crate::rx::Text {
    crate::rx::Text::styled_document(text.clone(), token_runs(text.len(), |at| text.is_char_boundary(at), tokens, colors))
}

fn token_runs(len: usize, is_boundary: impl Fn(usize) -> bool, tokens: impl IntoIterator<Item = (Range<usize>, Token)>, colors: &SyntaxColors) -> Vec<crate::view::SpanRange> {
    use crate::view::SpanRange;
    let tokens = tokens.into_iter();
    let mut runs = Vec::with_capacity(tokens.size_hint().0);
    let mut at = 0;
    for (range, token) in tokens {
        if range.start < at || range.start >= range.end || range.end > len
            || !is_boundary(range.start) || !is_boundary(range.end) { continue; }
        let color = match token {
            Token::Keyword => Some(colors.keyword),
            Token::String => Some(colors.string),
            Token::Number => Some(colors.number),
            Token::Function => Some(colors.function),
            Token::Comment => Some(colors.comment),
            Token::Type => None,
        };
        runs.push(SpanRange {
            start: range.start as u32,
            end: range.end as u32,
            weight: (token == Token::Type).then_some(crate::style::FontWeight::SEMIBOLD.0),
            italic: (token == Token::Comment).then_some(true),
            color,
            decoration: None,
            font: None,
        });
        at = range.end;
    }
    runs
}

#[cfg(feature = "syntax")]
pub use live::LiveHighlight;
#[cfg(feature = "syntax")]
pub(crate) use live::ViewportHighlight;

/// Highlighting by craft_syntax (feature `syntax`): Rust, JSON, TOML and JavaScript parsed,
/// and kept through edits.
#[cfg(feature = "syntax")]
mod live {
    use super::{Language, Token};
    use crate::rx::editor_viewport::{IndexedDocument, edit_bounds};
    use alloc::rc::Rc;
    use alloc::string::String;
    use alloc::sync::Arc;
    use alloc::vec::Vec;
    use core::cell::RefCell;
    use core::ops::Range;
    use craft_syntax::highlight::{Class, HighlightPrefix, Highlighter};
    use craft_syntax::reactive::Syntax;
    use craft_syntax::{Document, NodeId};

    type Compiled = Option<(Arc<craft_syntax::Language>, Rc<Highlighter>)>;

    /// The languages kept parsed, by their craft_syntax names.
    const SHIPPED: [(Language, &str); 4] = [(Language::Rust, "rust"), (Language::Json, "json"), (Language::Toml, "toml"), (Language::JavaScript, "javascript")];

    crate::local::ui_local! {
        /// Each language's grammar and highlight query, compiled once.
        static COMPILED: RefCell<[Option<Compiled>; 4]> = RefCell::new([None, None, None, None]);
    }

    /// `language`'s grammar and highlighter (`langs::by_name` and its
    /// highlight query), compiled at the first call.
    fn compiled(language: Language) -> Compiled {
        let i = SHIPPED.iter().position(|(l, _)| *l == language)?;
        COMPILED.with(|c| {
            let mut c = c.borrow_mut();
            if c[i].is_none() {
                let name = SHIPPED[i].1;
                let made = (|| {
                    let lang = craft_syntax::langs::by_name(name)?;
                    let (query, _, _) = craft_syntax::langs::queries(name)?;
                    let h = Highlighter::new(lang.clone(), query).ok()?;
                    Some((lang, Rc::new(h)))
                })();
                c[i] = Some(made);
            }
            c[i].clone().flatten()
        })
    }

    fn token(class: Class) -> Token {
        match class {
            Class::Comment => Token::Comment,
            Class::String => Token::String,
            Class::Number => Token::Number,
            Class::Keyword => Token::Keyword,
            Class::Type => Token::Type,
            Class::Function => Token::Function,
        }
    }

    /// A source prefix sufficient to parse the viewport's grammatical
    /// context. Keeping the document lets edits and scrolls reuse its tree;
    /// queries and painted spans are confined to the requested bytes.
    pub(crate) struct ViewportHighlight {
        doc: Document,
        source: Option<IndexedDocument>,
        prefix: HighlightPrefix,
        highlighter: Rc<Highlighter>,
        captures: hashbrown::HashMap<NodeId, Vec<craft_syntax::highlight::Captured>>,
        last_range: Range<usize>,
        tokens: Vec<(Range<usize>, Token)>,
    }

    impl ViewportHighlight {
        pub(crate) fn new(language: Language) -> Option<Self> {
            let (lang, highlighter) = compiled(language)?;
            Some(Self { doc: Document::parse(lang, String::new()), source: None, prefix: HighlightPrefix::default(), highlighter, captures: hashbrown::HashMap::new(), last_range: 0..0, tokens: Vec::new() })
        }

        pub(crate) fn tokens(&mut self, document: &IndexedDocument, range: Range<usize>) -> &[(Range<usize>, Token)] {
            // Keep two lines of lookahead and extend the available
            // prefix when a lexer probe crosses its end.
            let wanted = document.line_start((document.row_at(range.end) + 2).min(document.lines()));
            let existing = self.doc.text();
            let edit = document.edit_after(self.source.as_ref());
            let unchanged = if self.source.as_ref() == Some(document) { true } else {
                let start = edit.map_or(0, |edit| edit.start);
                let changed_lookahead = self.prefix.invalidate(start);
                self.source = Some(document.clone());
                start > existing.len() && !changed_lookahead
            };
            if unchanged && wanted <= existing.len() && range == self.last_range { return &self.tokens; }
            if !unchanged || wanted > existing.len() {
                // Reuse the parser's own buffer when it already covers
                // the requested rows. Local edits need one range read.
                let patched = edit.filter(|edit| edit.old_end <= self.doc.text().len()
                    && edit.new_end <= wanted.saturating_add(1024));
                if let Some(edit) = patched {
                    self.doc.edit(edit.old_range(), &document.slice(edit.new_range()));
                }
                let parsed = self.doc.text().len();
                let existing_end = if (unchanged || patched.is_some()) && wanted <= parsed {
                    self.prefix.end_available(self.doc.language(), self.doc.text(), wanted, parsed == document.len())
                } else { None };
                let end = if let Some(end) = existing_end {
                    if parsed > end { self.doc.edit(end..parsed, ""); }
                    end
                } else {
                    let mut available = wanted.saturating_add(1024).min(document.len());
                    let (text, end) = loop {
                        while !document.is_char_boundary(available) { available += 1; }
                        let text = document.slice(0..available);
                        if let Some(end) = self.prefix.end_available(self.doc.language(), &text, wanted, available == document.len()) {
                            break (text, end);
                        }
                        available += available.max(1024).min(document.len() - available);
                    };
                    let prefix = &text[..end];
                    if unchanged || patched.is_some() {
                        if parsed < end { self.doc.edit(parsed..parsed, &prefix[parsed..]); }
                        if parsed > end { self.doc.edit(end..parsed, ""); }
                    } else if let Some(edit) = edit.filter(|edit| edit.old_end <= parsed && edit.new_end <= end) {
                        self.doc.edit(edit.old_range(), &prefix[edit.new_range()]);
                        let now = self.doc.text().len();
                        if now < end { self.doc.edit(now..now, &prefix[now..]); }
                        if now > end { self.doc.edit(end..now, ""); }
                    } else if prefix != self.doc.text() {
                        let (start, suffix) = edit_bounds(self.doc.text(), prefix);
                        self.doc.edit(start..parsed - suffix, &prefix[start..end - suffix]);
                    }
                    end
                };
                if !self.doc.pending().is_empty() {
                    for node in self.doc.reparse().removed { self.captures.remove(&node); }
                    crate::stages::count("editor.parsed_prefix_bytes", end);
                }
            }
            let tree = self.doc.tree();
            let chunks = self.highlighter.chunks_in(tree, range.clone());
            for chunk in &chunks {
                self.captures.entry(chunk.node).or_insert_with(|| {
                    self.highlighter.chunk_captures(tree.node(chunk.node).expect("live chunk"), chunk.whole, self.doc.text())
                });
            }
            let spans = craft_syntax::highlight::paint(chunks.iter().map(|chunk| (chunk, self.captures[&chunk.node].as_slice())));
            self.tokens.clear();
            self.tokens.extend(spans.into_iter().filter_map(|span| {
                let start = span.range.start.max(range.start);
                let end = span.range.end.min(range.end);
                if start >= end { return None; }
                Some((start..end, token(self.highlighter.class(span.capture)?)))
            }));
            self.last_range = range;
            &self.tokens
        }
    }

    /// A text kept parsed through edits, its highlight spans kept per chunk
    /// of its tree (craft_syntax's reactive layer, in a context of its
    /// own). A new text is compared with the last (the bytes between their
    /// common start and end are the edit), that edit is reparsed, and only
    /// the chunks it made are matched again.
    pub struct LiveHighlight {
        cx: craft_planes::Cx,
        syntax: Syntax,
        text: String,
        tokens: Rc<Vec<(Range<usize>, Token)>>,
        /// Chunks matched since [`LiveHighlight::take_matched`].
        matched: usize,
    }

    impl LiveHighlight {
        /// Parses `text` as `language`: `None` for a language craft_syntax
        /// has no grammar for (all but Rust, JSON, TOML and JavaScript).
        pub fn new(language: Language, text: &str) -> Option<LiveHighlight> {
            let (lang, highlighter) = compiled(language)?;
            let mut cx = craft_planes::Cx::new();
            let syntax = Syntax::with_highlighter(&mut cx, lang, highlighter, String::from(text));
            let mut live = LiveHighlight { cx, syntax, text: String::from(text), tokens: Rc::new(Vec::new()), matched: 0 };
            live.refresh();
            Some(live)
        }

        /// Whether `language` is highlighted this way.
        pub fn covers(language: Language) -> bool { compiled(language).is_some() }

        /// The tokens of `text`, which replaces the last text: the change
        /// between them reparsed and matched again alone.
        pub fn tokens(&mut self, text: &str) -> Rc<Vec<(Range<usize>, Token)>> {
            if text != self.text {
                let (old, new) = (self.text.as_bytes(), text.as_bytes());
                let mut pre = old.iter().zip(new).take_while(|(a, b)| a == b).count();
                while !text.is_char_boundary(pre) || !self.text.is_char_boundary(pre) { pre -= 1; }
                let most = old.len().min(new.len()) - pre;
                let mut post = old.iter().rev().zip(new.iter().rev()).take(most).take_while(|(a, b)| a == b).count();
                while !text.is_char_boundary(new.len() - post) || !self.text.is_char_boundary(old.len() - post) { post -= 1; }
                self.syntax.edit(&mut self.cx, pre..old.len() - post, &text[pre..new.len() - post]);
                self.text = String::from(text);
                self.refresh();
            }
            self.tokens.clone()
        }

        fn refresh(&mut self) {
            let spans = self.cx[self.syntax.spans()].clone();
            let h = self.syntax.highlighter();
            self.tokens = Rc::new(spans.iter().filter_map(|s| Some((s.range.clone(), token(h.class(s.capture)?)))).collect());
            self.matched += self.syntax.take_matched().len();
        }

        /// How many chunks were matched since the last call: the whole
        /// tree's at first, an edit's few after.
        pub fn take_matched(&mut self) -> usize { core::mem::take(&mut self.matched) }

        /// How many chunks the tree has now.
        pub fn chunks(&self) -> usize { let doc = self.syntax.document(); self.syntax.highlighter().chunks(doc.tree()).len() }

        /// How many chunks have captures kept (the live ones, and the last
        /// tree's until the next edit).
        pub fn kept(&self) -> usize { self.syntax.kept() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::Token::*;
    use alloc::vec;

    #[cfg(feature = "syntax")]
    #[test]
    fn viewport_syntax_preserves_multiline_context_and_matches_full_highlighting_after_edit() {
        let mut text = alloc::string::String::from("fn show() {\n    let raw = r##\"opening\ninside raw string\nclosing\"##;\n    /* comment above\nstill a comment */\n    let value = 42;\n}\n");
        for _ in 0..100 { text.push_str("fn offscreen() {}\n"); }
        let mut window = ViewportHighlight::new(Language::Rust).unwrap();
        let mut full = LiveHighlight::new(Language::Rust, &text).unwrap();
        let mut document = crate::rx::editor_viewport::IndexedDocument::open(&text);
        for (old, replacement) in [("", ""), ("42", "'x'"), ("'x'", "120")] {
            if old == "'x'" {
                text = text.replace("let raw", "let renamed");
                document = crate::rx::editor_viewport::IndexedDocument::open(&text);
            }
            if !old.is_empty() {
                let start = text.find(old).unwrap();
                let range = start..start + old.len();
                text.replace_range(range.clone(), replacement);
                document = document.replace(range, replacement);
            }
            let from = text.find("inside raw").unwrap();
            let to = text.find("}\n").unwrap();
            let expected: Vec<_> = full.tokens(&text).iter().filter_map(|(span, token)| {
                let overlap = span.start.max(from)..span.end.min(to);
                (overlap.start < overlap.end).then_some((overlap, *token))
            }).collect();
            assert_eq!(window.tokens(&document, from..to), expected);
        }
    }

    #[cfg(feature = "syntax")]
    #[test]
    fn viewport_extends_a_partial_source_through_a_long_token() {
        let body = "long raw-string continuation\n".repeat(200);
        let text = alloc::format!("fn f() {{ let title = r#\"start\n{body}\"#; }}");
        let document = crate::rx::editor_viewport::IndexedDocument::open(&text);
        let mut viewport = ViewportHighlight::new(Language::Rust).unwrap();
        let mut full = LiveHighlight::new(Language::Rust, &text).unwrap();
        let start = text.find("long raw").unwrap();
        let end = start + "long raw-string continuation\n".len();
        let expected = full.tokens(&text).iter().filter_map(|(span, token)| {
            let overlap = span.start.max(start)..span.end.min(end);
            (overlap.start < overlap.end).then_some((overlap, *token))
        }).collect::<Vec<_>>();
        assert!(!expected.is_empty());
        assert_eq!(viewport.tokens(&document, start..end), expected);
    }

    #[cfg(feature = "syntax")]
    #[test]
    fn viewport_lexer_discards_checkpoints_after_a_changed_multiline_delimiter() {
        use craft_syntax::highlight::HighlightPrefix;
        let lang = craft_syntax::langs::rust::language();
        let old = "fn test() {\n let raw = r#\"a\ninside string\nend\"#;\n let n = 42;\n}\n";
        let new = old.replace("r#\"", "r##\"") + "\"##";
        let boundary = old.find("inside string").unwrap() + 3;
        let mut prefix = HighlightPrefix::default();
        let before = prefix.end(&lang, old, boundary);
        assert!(before < old.len());
        assert!(prefix.invalidate(old.find("r#\"").unwrap() + 2));
        let expected = HighlightPrefix::default().end(&lang, &new, boundary + 1);
        assert_eq!(expected, new.len());
        assert_eq!(prefix.end(&lang, &new, boundary + 1), expected);
    }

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
