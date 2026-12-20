//! Several windows: the main window opens inspectors, each its own window
//! with its own state; a value set in one (`HostCell`) shows in all.
//!
//! cargo run --release --example windows
use craft_ui::rx::components::Button;
use craft_ui::prelude::*;
use craft_ui::window::open_window;

#[messages]
enum Msg {
    #[text("Shared note: {0}")] SharedNote(String),
    #[text("Open an inspector")] OpenInspector,
    #[text("Inspector {0}")] Inspector(u32),
    #[text("Inspector {0}: {1} clicks")] Clicks(u32, u32),
    #[text("Click")] Click,
    #[text("Set the shared note")] SetNote,
}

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
            .child(text(move |cx| Msg::SharedNote(note_main.get(cx))))
            .child(Button::new(Msg::OpenInspector).primary().on_click({
                let note = note.clone();
                move |cx| {
                    cx[opened] += 1;
                    let n = cx[opened];
                    let note = note.clone();
                    open_window(&craft_ui::strings::text(&Msg::Inspector(n)), (320.0, 200.0), move |cx| {
                        // This window's own counter: other windows never see it.
                        let clicks = cx.input(0u32);
                        let shown = note.clone();
                        column()
                            .p_4()
                            .gap_2()
                            .child(text(move |cx| Msg::Clicks(n, cx[clicks])))
                            .child(text(move |cx| Msg::SharedNote(shown.get(cx))))
                            .child(Button::new(Msg::Click).on_click(move |cx| cx[clicks] += 1))
                            .child(Button::new(Msg::SetNote).outline().on_click(move |_| note.set(format!("set by inspector {n}"))))
                            .into()
                    });
                }
            }))
            .into()
    }
}
