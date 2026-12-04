use craft_reactive::{model, root};
model! { #[derive(Clone, PartialEq)] pub struct Settings: SettingsCells, SettingsFields { pub enabled: bool, pub volume: f32 } }
fn main() { root(|cx| {
    let x = cx.input(1u32); let y = cx.input(2u32);
    let settings = cx.model(Settings { enabled: false, volume: 0.5 });
    let _ = (x, y, settings);
    let d = cx.derive(move |cx| { cx[x] += 1; 0u32 });
    let e = cx.derive(move |cx| { let r = &mut cx[y]; *r });
    let _ = (d, e);
}); }
