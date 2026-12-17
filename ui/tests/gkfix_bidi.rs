//! GPUI-Kit's paragraph-direction tests (`input/bidi.rs`'s
//! `detect_base_direction`, and `input/state.rs`'s per-line and per-offset
//! direction), ported to `craft_ui::intl`'s [`direction`],
//! [`line_direction`] and [`direction_at`]: a text's or a line's direction
//! by its first strong character (Unicode's P2 and P3, HTML's `dir=auto`).
//! GPUI-Kit's detection defaults to left to right; here `direction` says
//! `None` for text with nothing strong, and the caller's direction stands
//! (`Dir::Ltr` in these tests, GPUI-Kit's default).

use craft_ui::intl::{direction, direction_at, line_direction};
use craft_ui::style::Dir;

/// GPUI-Kit's `detect_base_direction`: the first strong character's
/// direction, else left to right.
fn detect(text: &str) -> Dir {
direction(text).unwrap_or(Dir::Ltr)
}

// input/bidi.rs

#[test]
fn test_empty_string() {
    assert_eq!(direction(""), None);
    assert_eq!(detect(""), Dir::Ltr);
}

#[test]
fn test_whitespace_only() {
    assert_eq!(direction("   "), None);
    assert_eq!(detect("   "), Dir::Ltr);
}

#[test]
fn test_numbers_only() {
    assert_eq!(direction("12345"), None);
    assert_eq!(detect("12345"), Dir::Ltr);
    // Neutral text takes the element's direction.
    assert_eq!(direction("12345").unwrap_or(Dir::Rtl), Dir::Rtl);
}

#[test]
fn test_punctuation_only() {
    assert_eq!(direction("!@#$%"), None);
    assert_eq!(detect("!@#$%"), Dir::Ltr);
}

#[test]
fn test_latin_text() {
    assert_eq!(detect("Hello world"), Dir::Ltr);
}

#[test]
fn test_arabic_text() {
    assert_eq!(detect("مرحبا بالعالم"), Dir::Rtl);
}

#[test]
fn test_hebrew_text() {
    assert_eq!(detect("שלום עולם"), Dir::Rtl);
}

#[test]
fn test_mixed_ltr_first() {
    assert_eq!(detect("Hello مرحبا"), Dir::Ltr);
}

#[test]
fn test_mixed_rtl_first() {
    assert_eq!(detect("مرحبا Hello"), Dir::Rtl);
}

#[test]
fn test_numbers_before_arabic() {
    assert_eq!(detect("123 مرحبا"), Dir::Rtl);
}

#[test]
fn test_numbers_before_latin() {
    assert_eq!(detect("123 Hello"), Dir::Ltr);
}

#[test]
fn test_punctuation_before_hebrew() {
    assert_eq!(detect("... שלום"), Dir::Rtl);
}

#[test]
fn test_greek_text() {
    assert_eq!(detect("Γειά σου κόσμε"), Dir::Ltr);
}

#[test]
fn test_cyrillic_text() {
    assert_eq!(detect("Привет мир"), Dir::Ltr);
}

#[test]
fn test_chinese_text() {
    assert_eq!(detect("你好世界"), Dir::Ltr);
}

#[test]
fn test_japanese_text() {
    assert_eq!(detect("こんにちは"), Dir::Ltr);
}

/// Not GPUI-Kit's: an isolate's letters (U+2068 to U+2069) do not set
/// the direction (P2 skips them).
#[test]
fn isolated_letters_are_skipped() {
    assert_eq!(direction("\u{2068}Hello\u{2069} שלום"), Some(Dir::Rtl));
    assert_eq!(direction("\u{2067}שלום\u{2069}"), None);
}

// input/state.rs

#[test]
fn test_line_direction_ltr() {
    assert_eq!(line_direction("Hello world", 0, Dir::Ltr), Dir::Ltr);
}

#[test]
fn test_line_direction_rtl_arabic() {
    assert_eq!(line_direction("مرحبا بالعالم", 0, Dir::Ltr), Dir::Rtl);
}

#[test]
fn test_line_direction_rtl_hebrew() {
    assert_eq!(line_direction("שלום עולם", 0, Dir::Ltr), Dir::Rtl);
}

#[test]
fn test_line_direction_mixed_lines() {
    let text = "Hello\nمرحبا\nWorld";
    assert_eq!(line_direction(text, 0, Dir::Ltr), Dir::Ltr);
    assert_eq!(line_direction(text, 1, Dir::Ltr), Dir::Rtl);
    assert_eq!(line_direction(text, 2, Dir::Ltr), Dir::Ltr);
}

#[test]
fn test_direction_at_offset_ltr() {
    let text = "Hello world";
    assert_eq!(direction_at(text, 0, Dir::Ltr), Dir::Ltr);
    assert_eq!(direction_at(text, 5, Dir::Ltr), Dir::Ltr);
    assert_eq!(direction_at(text, 11, Dir::Ltr), Dir::Ltr);
}

#[test]
fn test_direction_at_offset_rtl() {
    let text = "مرحبا";
    assert_eq!(direction_at(text, 0, Dir::Ltr), Dir::Rtl);
    assert_eq!(direction_at(text, 5, Dir::Ltr), Dir::Rtl);
}

#[test]
fn test_direction_at_offset_multiline() {
    let text = "Hello\nמילים";
    assert_eq!(direction_at(text, 0, Dir::Ltr), Dir::Ltr);
    assert_eq!(direction_at(text, 5, Dir::Ltr), Dir::Ltr, "the break belongs to the line it ends");
    assert_eq!(direction_at(text, 6, Dir::Ltr), Dir::Rtl);
    assert_eq!(direction_at(text, text.len(), Dir::Ltr), Dir::Rtl);
    assert_eq!(direction_at(text, text.len() + 10, Dir::Ltr), Dir::Rtl, "past the end: the last line");
}

#[test]
fn test_empty_line_inherits_direction() {
    let text = "مرحبا\n\nWorld";
    assert_eq!(line_direction(text, 0, Dir::Ltr), Dir::Rtl);
    assert_eq!(line_direction(text, 1, Dir::Ltr), Dir::Rtl);
    assert_eq!(line_direction(text, 2, Dir::Ltr), Dir::Ltr);
    // A trailing empty line, where a caret goes after Enter, too.
    assert_eq!(line_direction("שלום\n", 1, Dir::Ltr), Dir::Rtl);
    // Neutral lines first take the element's direction.
    assert_eq!(line_direction("123\nabc", 0, Dir::Rtl), Dir::Rtl);
}

#[test]
fn test_numbers_before_rtl() {
    assert_eq!(line_direction("123 مرحبا", 0, Dir::Ltr), Dir::Rtl);
}

#[test]
fn test_line_direction_out_of_bounds() {
    assert_eq!(line_direction("Hello", 100, Dir::Ltr), Dir::Ltr);
    assert_eq!(line_direction("Hello", 100, Dir::Rtl), Dir::Rtl, "the element's direction");
}
