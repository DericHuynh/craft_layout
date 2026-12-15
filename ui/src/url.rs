//! URLs that may be opened: a newtype whose scheme is checked when it is
//! made, so text from users (a comment linking to a site) can't open
//! `javascript:` or `file:` URLs through a [`Link`](crate::rx::components::Link)
//! or the [`Platform`](crate::platform::Platform).

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::borrow::Cow;

/// A URL with an allowed scheme. Make one with [`Url::parse`] (text from
/// anywhere), [`Url::parse_with_schemes`] (to allow more schemes) or
/// [`Url::from_static`] (a literal, checked at compile time in a `const`).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Url<'a> {
    text: Cow<'a, str>,
}

/// Why text is not an allowed [`Url`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum UrlError {
    /// No `scheme:` at the start (a relative URL, or not a URL).
    NoScheme,
    /// A scheme that is not allowed, such as `javascript` or `file`.
    Scheme,
    /// Whitespace or a control character, which browsers would remove (so
    /// `java\tscript:` runs as `javascript:`).
    Character,
    /// An `http` or `https` URL without `//` and a host.
    NoHost,
    /// Nothing after the scheme.
    Empty,
}

impl core::fmt::Display for UrlError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            UrlError::NoScheme => "the URL has no scheme",
            UrlError::Scheme => "the URL's scheme is not allowed",
            UrlError::Character => "the URL contains whitespace or a control character",
            UrlError::NoHost => "the URL has no host",
            UrlError::Empty => "the URL is empty after its scheme",
        })
    }
}

/// The schemes [`Url::parse`] allows.
pub const DEFAULT_SCHEMES: &[&str] = &["https", "http", "mailto"];

impl<'a> Url<'a> {
    /// `text` as a URL whose scheme is `https`, `http` or `mailto`.
    pub fn parse(text: impl Into<Cow<'a, str>>) -> Result<Self, UrlError> {
        Self::parse_with_schemes(text, DEFAULT_SCHEMES)
    }

    /// `text` as a URL whose scheme is one of `schemes` (compared ignoring
    /// ASCII case): the opt-in for schemes beyond the defaults, such as an
    /// app's own.
    pub fn parse_with_schemes(text: impl Into<Cow<'a, str>>, schemes: &[&str]) -> Result<Self, UrlError> {
        let text = text.into();
        check(text.as_bytes(), schemes)?;
        Ok(Url { text })
    }

    /// The URL's text.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The scheme, lowercase as written or not (`https`).
    pub fn scheme(&self) -> &str {
        let end = self.text.find(':').unwrap_or(0);
        &self.text[..end]
    }

    /// The text, borrowed when it was borrowed (for the element's `href`).
    pub(crate) fn text(&self) -> Cow<'a, str> {
        self.text.clone()
    }

    /// The same URL, owning its text.
    pub fn into_owned(self) -> Url<'static> {
        Url { text: Cow::Owned(self.text.into_owned()) }
    }

    /// The same URL, borrowed.
    pub fn borrow(&self) -> Url<'_> {
        Url { text: Cow::Borrowed(&self.text) }
    }
}

impl Url<'static> {
    /// A literal URL with a default scheme. Panics when it is not one, which
    /// in a `const` is a compile error:
    ///
    /// ```
    /// use craft_ui::url::Url;
    /// const DOCS: Url<'static> = Url::from_static("https://example.com/docs");
    /// ```
    ///
    /// ```compile_fail
    /// use craft_ui::url::Url;
    /// const BAD: Url<'static> = Url::from_static("javascript:alert(1)");
    /// ```
    pub const fn from_static(text: &'static str) -> Self {
        match check(text.as_bytes(), DEFAULT_SCHEMES) {
            Ok(()) => Url { text: Cow::Borrowed(text) },
            Err(_) => panic!("not an allowed URL"),
        }
    }
}

impl core::fmt::Display for Url<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.text)
    }
}

/// Check `text` against `schemes`.
const fn check(text: &[u8], schemes: &[&str]) -> Result<(), UrlError> {
    // No whitespace or controls anywhere: browsers strip them before parsing.
    let mut i = 0;
    while i < text.len() {
        let b = text[i];
        if b <= b' ' || b == 0x7f {
            return Err(UrlError::Character);
        }
        i += 1;
    }
    // scheme = ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ), then ':'.
    let mut colon = 0;
    loop {
        if colon >= text.len() {
            return Err(UrlError::NoScheme);
        }
        let b = text[colon];
        if b == b':' {
            break;
        }
        let ok = b.is_ascii_alphabetic() || (colon > 0 && (b.is_ascii_digit() || b == b'+' || b == b'-' || b == b'.'));
        if !ok {
            return Err(UrlError::NoScheme);
        }
        colon += 1;
    }
    if colon == 0 {
        return Err(UrlError::NoScheme);
    }
    let mut allowed = false;
    let mut s = 0;
    while s < schemes.len() {
        if eq_ignore_case(text, colon, schemes[s].as_bytes()) {
            allowed = true;
        }
        s += 1;
    }
    if !allowed {
        return Err(UrlError::Scheme);
    }
    let rest = text.len() - colon - 1;
    if rest == 0 {
        return Err(UrlError::Empty);
    }
    if eq_ignore_case(text, colon, b"http") || eq_ignore_case(text, colon, b"https") {
        // `//` and at least one host byte before any path, query or fragment.
        if rest < 3 || text[colon + 1] != b'/' || text[colon + 2] != b'/' {
            return Err(UrlError::NoHost);
        }
        let first = text[colon + 3];
        if first == b'/' || first == b'?' || first == b'#' {
            return Err(UrlError::NoHost);
        }
    }
    Ok(())
}

/// Whether `text[..len]` equals `scheme`, ignoring ASCII case.
const fn eq_ignore_case(text: &[u8], len: usize, scheme: &[u8]) -> bool {
    if len != scheme.len() {
        return false;
    }
    let mut i = 0;
    while i < len {
        if text[i].to_ascii_lowercase() != scheme[i].to_ascii_lowercase() {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowed_schemes_parse() {
        for ok in ["https://example.com", "HTTP://example.com/a?b#c", "mailto:someone@example.com", "https://x"] {
            assert!(Url::parse(ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn script_and_file_urls_are_refused() {
        assert_eq!(Url::parse("javascript:alert(1)"), Err(UrlError::Scheme));
        assert_eq!(Url::parse("JaVaScRiPt:alert(1)"), Err(UrlError::Scheme));
        assert_eq!(Url::parse("data:text/html,<script>"), Err(UrlError::Scheme));
        assert_eq!(Url::parse("file:///etc/passwd"), Err(UrlError::Scheme));
        assert_eq!(Url::parse("vbscript:x"), Err(UrlError::Scheme));
    }

    #[test]
    fn characters_browsers_strip_are_refused() {
        // Each would run as `javascript:` in a browser.
        for bad in ["java\tscript:alert(1)", "java\nscript:alert(1)", " javascript:alert(1)", "\u{1}javascript:x", "https://example.com/a b"] {
            assert_eq!(Url::parse(bad), Err(UrlError::Character), "{bad:?}");
        }
    }

    #[test]
    fn malformed_urls_are_refused() {
        assert_eq!(Url::parse("example.com"), Err(UrlError::NoScheme));
        assert_eq!(Url::parse("/relative/path"), Err(UrlError::NoScheme));
        assert_eq!(Url::parse(":nothing"), Err(UrlError::NoScheme));
        assert_eq!(Url::parse("1http://x"), Err(UrlError::NoScheme));
        assert_eq!(Url::parse("https:example.com"), Err(UrlError::NoHost));
        assert_eq!(Url::parse("https:///path"), Err(UrlError::NoHost));
        assert_eq!(Url::parse("mailto:"), Err(UrlError::Empty));
    }

    #[test]
    fn more_schemes_are_an_opt_in() {
        assert_eq!(Url::parse("myapp:open/42"), Err(UrlError::Scheme));
        let url = Url::parse_with_schemes("myapp:open/42", &["myapp"]).unwrap();
        assert_eq!(url.scheme(), "myapp");
        assert_eq!(url.as_str(), "myapp:open/42");
    }
}
