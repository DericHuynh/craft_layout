//! Launch the interactive box office with the desktop host.
fn main() -> Result<(), String> {
    let options = craft_ui_desktop::Options::from_args("House Lights • Box office")?;
    #[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
    let _watcher = house_lights::watch()?;
    craft_ui_desktop::run(options, house_lights::app)
}
