//! Several windows: the main window opens inspectors, each its own window
//! with its own state; a value set in one (`HostCell`) shows in all.
//!
//! cargo run --release --example windows
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.
use craft_ui::rx::components::Button;
use craft_ui::prelude::*;
use craft_ui::window::open_window;

fn main() {
    let options = craft_ui_desktop::Options::from_args("Windows").unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2);
    });
    if let Err(error) = craft_ui_desktop::run(options, app(HostCell::new(String::from("nothing yet")))) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

/// The main window. `note` is app-wide: every window reads it.
fn app(note: HostCell<String>) -> impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b> {
    move |cx| {
        let opened = cx.input(0u32);
        let note_main = note.clone();
        column()
            .p_6()
            .gap_3()
            .items_start()
            .child(text(move |cx| Text::data(format!("Shared note: {}", note_main.get(cx)))))
            .child(Button::new(craft_ui::rx::Text::fixed("Open an inspector")).primary().on_click({
                let note = note.clone();
                move |cx| {
                    cx.ctx()[opened] += 1;
                    let n = cx.ctx()[opened];
                    let note = note.clone();
                    open_window(&format!("Inspector {n}"), (320.0, 200.0), move |cx| {
                        // This window's own counter: other windows never see it.
                        let clicks = cx.input(0u32);
                        let shown = note.clone();
                        column()
                            .p_4()
                            .gap_2()
                            .child(text(move |cx| Text::data(format!("Inspector {n}: {} clicks", cx[clicks]))))
                            .child(text(move |cx| Text::data(format!("Shared note: {}", shown.get(cx)))))
                            .child(Button::new(craft_ui::rx::Text::fixed("Click")).on_click(move |cx| cx.ctx()[clicks] += 1))
                            .child(Button::new(craft_ui::rx::Text::fixed("Set the shared note")).outline().on_click(move |_| note.set(format!("set by inspector {n}"))))
                            .into()
                    });
                }
            }))
            .into()
    }
}
