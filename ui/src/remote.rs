//! The script protocol (`docs/history/STYLING.md` §4.10): what `craft_ui_script` says to
//! a running app, one request per line and one response per line, the same
//! over the desktop runner's socket and the web host's `craft_script`
//! export (which a script reaches over CDP).
//!
//! - `semantics`: the accessibility tree as JSON (`a11y::to_json`, with
//!   each element's id in `key`);
//! - `aria`: the tree as an ARIA snapshot (`a11y::aria::snapshot`), its YAML
//!   in a JSON string;
//! - `audit`: the accessibility audit (`a11y::audit`) as a SARIF 2.1.0 log;
//! - `input FORM`: do an [`Input`](crate::input::Input) in its text form
//!   (`input click:120,40`), answered `ok` or `error: …`;
//! - `locale identity|pseudo|pseudo-rtl|translated`: switch the tool locale (text
//!   already shown keeps its text; set it before the app mounts);
//! - `ping`: `ok`.
//!
//! A script runs the app in the identity locale, so labels are message keys
//! (`⟦KitMessage::Close⟧`) it decodes into the app's message type.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::app::Harness;
use alloc::string::String;

/// The response to one request line.
pub fn respond(harness: &mut Harness, line: &str) -> String {
    let line = line.trim_end_matches(['\r', '\n']);
    let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
    match verb {
        "ping" => "ok".into(),
        "semantics" => crate::a11y::to_json(&harness.accessibility()),
        "aria" => {
            let mut out = String::new();
            crate::a11y::escape(&mut out, &harness.aria_snapshot());
            out
        }
        "audit" => crate::a11y::audit::to_sarif(&harness.audit(), "app"),
        "input" => match crate::input::Input::parse(rest) {
            Ok(input) => match crate::input::Host::send(harness, input) {
                Ok(()) => "ok".into(),
                Err(error) => alloc::format!("error: {error}"),
            },
            Err(error) => alloc::format!("error: {error}"),
        },
        "locale" => match parse_locale(rest) {
            Some(locale) => {
                crate::env::set(crate::env::Locale, locale);
                "ok".into()
            }
            None => alloc::format!("error: unknown locale {rest:?}"),
        },
        _ => alloc::format!("error: unknown request {verb:?}"),
    }
}

/// A tool locale by name: `identity`, `pseudo`, `pseudo-rtl` or `translated`.
pub fn parse_locale(name: &str) -> Option<crate::strings::Locale> {
    use crate::strings::Locale;
    match name.trim() {
        "identity" => Some(Locale::Identity),
        "pseudo" => Some(Locale::Pseudo),
        "pseudo-rtl" => Some(Locale::PseudoRtl),
        "translated" => Some(Locale::Translated),
        _ => None,
    }
}
