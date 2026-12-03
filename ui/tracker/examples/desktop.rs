//! Tracker in a desktop window: `cargo run --release --example desktop`.
fn main() {
    tracker::bind_keys();
    let options = craft_ui_desktop::Options::from_args("Tracker").unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2);
    });
    if let Err(error) = craft_ui_desktop::run(options, tracker::app(tracker::model::Data::seeded())) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
