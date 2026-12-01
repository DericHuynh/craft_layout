//! The pattern gallery in a desktop window.
//!
//! `cargo run --release --example gallery -- --do 'click:#Page::Tasks' --do shot:tasks.png --quit`

fn main() {
    let options = craft_ui_desktop::Options::from_args("craft_ui Gallery").unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2);
    });
    if let Err(error) = craft_ui_desktop::run(options, craft_ui_gallery::gallery) {
        eprintln!("craft_ui: {error}");
        std::process::exit(1);
    }
}
