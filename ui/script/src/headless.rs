//! A windowless app serving the script protocol, as the desktop runner
//! does with `--script`: for CI, and for testing scripts without a display.

use craft_ui::rx::{Ui, View};
use craft_ui::web::WebApp;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

/// Serve `app` in a `width × height` window on `listener`, one connection
/// at a time, until the listener closes. Starts in `locale`.
pub fn serve(listener: TcpListener, width: f32, height: f32, locale: craft_ui::strings::Locale, app: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b>) -> std::io::Result<()> {
    craft_ui::env::set(craft_ui::env::Locale, locale);
    let mut app = WebApp::rx(width, height, app);
    let mut now = 0.0;
    app.frame(now);
    for stream in listener.incoming() {
        let stream = stream?;
        let mut writer = stream.try_clone()?;
        for line in BufReader::new(stream).lines() {
            let response = craft_ui::remote::respond(app.harness(), &line?);
            now += 16.0;
            app.frame(now);
            // A notification is not answered.
            if !response.is_empty() {
                writeln!(writer, "{response}")?;
            }
        }
    }
    Ok(())
}
