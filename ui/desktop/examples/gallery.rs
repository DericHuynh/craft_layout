//! The pattern gallery in a desktop window.
//!
//! `cargo run --release --example gallery -- --do 'click:#Page::Tasks' --do shot:tasks.png --quit`
//!
//! To apply supported Rust edits while the window is open on Linux:
//! `cargo run --example gallery --features gallery-auto`

fn main() {
    let options =
        craft_ui_desktop::Options::from_args("craft_ui Gallery").unwrap_or_else(|error| {
            eprintln!("{error}");
            std::process::exit(2);
        });
    #[cfg(all(feature = "gallery-auto", debug_assertions, target_os = "linux"))]
    let _automatic = craft_ui_gallery::watch_gallery().expect("Cannot watch gallery sources");
    #[cfg(all(feature = "gallery-rules", debug_assertions, target_os = "linux"))]
    let _watcher = {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../gallery/src/pages/task_rules.rs");
        // SAFETY: enabling gallery-rules opts into native compilation of
        // this trusted local checkout. The example uses pure scalar rules.
        let watcher = unsafe { craft_ui_gallery::watch_rules(&path) }
            .unwrap_or_else(|error| panic!("Cannot watch {}: {error}", path.display()));
        eprintln!("Watching {}", path.display());
        watcher
    };
    if let Err(error) = craft_ui_desktop::run(options, craft_ui_gallery::app) {
        eprintln!("craft_ui: {error}");
        std::process::exit(1);
    }
}
