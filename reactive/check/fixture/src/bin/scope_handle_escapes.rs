use craft_reactive::{model, root};
model! { #[derive(Clone, PartialEq)] pub struct Settings: SettingsCells, SettingsFields { pub enabled: bool, pub volume: f32 } }
fn main() { root(|cx| {
    let x = cx.input(1u32); let y = cx.input(2u32);
    let settings = cx.model(Settings { enabled: false, volume: 0.5 });
    let _ = (x, y, settings);
    let mut kept = None;
    let (child, _) = cx.scope(|s| { kept = Some(s.input(5u32)); });
    cx.dispose_scope(child);
    let _ = kept;
}); }
