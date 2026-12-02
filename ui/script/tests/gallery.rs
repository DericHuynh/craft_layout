//! A script and a Rust test sharing one lookup
//! (`craft_ui_gallery::lookups::airplane_switch`; the Rust side is
//! `gallery/tests/lookups.rs`), over both transports.

use craft_ui::strings::Locale;
use craft_ui_gallery::{GalleryMessage, app as gallery, lookups};
use craft_ui_script::{Cdp, Desktop, Script, Transport};

/// The script: open the Controls page, find the switch, flip it, and see it
/// on. The same over any transport.
fn flip_airplane_mode(transport: impl Transport) {
    let mut script = Script::<GalleryMessage, _>::new(transport);
    script.input("click:#Page::Controls").unwrap();
    let tree = script.tree().unwrap();
    let switch = lookups::airplane_switch(&tree.root).expect("the shared lookup finds the switch over the script protocol");
    assert_eq!(switch.states.checked, Some(false));
    script.click(&tree, switch).unwrap();
    let tree = script.tree().unwrap();
    assert_eq!(lookups::airplane_switch(&tree.root).and_then(|node| node.states.checked), Some(true));
    // Every label with words decodes as one of the gallery's messages;
    // what is left is numbers and symbols (canonical in this locale).
    let untyped: Vec<_> = tree
        .root
        .walk()
        .filter_map(|node| node.label.clone().try_into_exhaustive().err())
        .filter(|untyped| !matches!(untyped, craft_ui::a11y::Untyped::Text(text) if !text.chars().any(char::is_alphabetic)))
        .collect();
    assert!(untyped.is_empty(), "{untyped:?}");
}

#[test]
fn a_script_over_the_desktop_protocol() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || craft_ui_script::headless::serve(listener, 1280.0, 820.0, Locale::Identity, gallery));
    flip_airplane_mode(Desktop::connect(address).unwrap());
}

/// Over CDP, against the web build: needs `gallery/build.sh` run, and
/// `CRAFT_CDP=HOST:PORT` naming a Chromium whose DevTools listen there with
/// the gallery open at `?locale=identity`.
#[test]
fn a_script_over_cdp() {
    let Ok(at) = std::env::var("CRAFT_CDP") else {
        eprintln!("skipped: set CRAFT_CDP=HOST:PORT (a Chromium with the gallery at ?locale=identity)");
        return;
    };
    let (host, port) = at.rsplit_once(':').expect("HOST:PORT");
    flip_airplane_mode(Cdp::first_page(host, port.parse().unwrap()).unwrap());
}
