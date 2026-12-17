//! The gallery in the identity locale (`docs/history/STYLING.md` §4.10): every word it
//! shows is a message, so every visible text run is a message's key, and
//! each key decodes as one of the gallery's messages.

use craft_ui::name::Message;
use craft_ui::env;
use craft_ui::strings::{self, Locale};
use craft_ui::web::WebApp;
use craft_ui_gallery::GalleryMessage;

/// Text in `run` outside `⟦…⟧` keys that has a letter: a literal.
fn literal(run: &str) -> Option<String> {
    let mut outside = String::new();
    let mut rest = run;
    while let Some(open) = rest.find('⟦') {
        outside.push_str(&rest[..open]);
        let close = rest[open..].find('⟧').map_or(rest.len(), |at| open + at + '⟧'.len_utf8());
        let key = &rest[open..close];
        let decoded = strings::identity_key(key).and_then(GalleryMessage::decode);
        assert!(decoded.is_some(), "{key} is not a gallery message");
        rest = &rest[close..];
    }
    outside.push_str(rest);
    (outside.chars().any(char::is_alphabetic) && !code(&outside)).then_some(outside)
}

/// A path or a name in code (`ui/tests`, `kit.rs › switch`,
/// `kit::switch::toggles`): the Tests page's tree shows the repository's
/// own names, which no language translates.
fn code(text: &str) -> bool {
    let text = text.trim();
    (text.contains('/') || text.contains("::") || text.contains(".rs") || text.contains('_'))
        && text.split(" › ").all(|part| !part.contains(' '))
}

#[test]
fn every_page_shows_only_messages() {
    env::set(env::Locale, Locale::Identity);
    let mut app = WebApp::rx(1280.0, 820.0, craft_ui_gallery::app);
    app.frame(0.0);
    let mut literals = Vec::new();
    for page in craft_ui_gallery::Page::ALL {
        app.harness().click(page);
        app.harness().advance(1000.0);
        app.frame(16.0);
        for run in app.harness().texts() {
            if let Some(text) = literal(&run) {
                literals.push(format!("{page:?}: {text:?}"));
            }
        }
        // By type: no English written in place (`Text::untranslated`) ships.
        for text in app.harness().untranslated_texts() {
            literals.push(format!("{page:?}: fixed {text:?}"));
        }
    }
    env::set(env::Locale, Locale::Translated);
    literals.dedup();
    assert!(literals.is_empty(), "text that never went through a message:\n{}", literals.join("\n"));
}
