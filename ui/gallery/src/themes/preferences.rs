//! Browser-only preference I/O. Test replays and embedded stories create
//! deterministic local themes and must never overwrite a visitor's choices.

use super::{Custom, Preset, ThemeMsg};
use craft_ui::style::rgb;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    System,
    Fixed(Preset),
}

impl Choice {
    pub(super) fn title(self) -> ThemeMsg {
        match self {
            Self::System => ThemeMsg::System,
            Self::Fixed(preset) => preset.title(),
        }
    }

    pub(super) fn resolve(
        self,
        cx: &craft_ui::rx::Ctx<'_>,
        custom: &Custom,
    ) -> craft_ui::theme::Theme {
        use craft_ui::{condition::Pref, env};
        match self {
            Self::System if env::get(cx, env::Pref(Pref::Dark)) => Preset::Dark,
            Self::System => Preset::Light,
            Self::Fixed(preset) => preset,
        }
        .theme(custom)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Preferences {
    pub ui: Choice,
    pub components: Choice,
    pub custom: Custom,
}

impl Preferences {
    pub fn new(choice: Choice) -> Self {
        Self {
            ui: choice,
            components: choice,
            custom: Custom {
                dark: true,
                accent: rgb(0x8b5cf6),
                radius: 10.,
            },
        }
    }
}

// This versioned format is also read synchronously in www/index.html,
// before Wasm, fonts or the GPU device are available. Store intent: an OS
// change never turns a System preference into an explicit override.
#[cfg(any(test, all(target_arch = "wasm32", feature = "gpu")))]
mod storage {
    use super::*;
    use alloc::string::String;
    use craft_ui::style::Rgba;

    const NAMES: &[(&str, Choice)] = &[
        ("system", Choice::System),
        ("dark", Choice::Fixed(Preset::Dark)),
        ("light", Choice::Fixed(Preset::Light)),
        ("midnight", Choice::Fixed(Preset::Midnight)),
        ("ocean", Choice::Fixed(Preset::Ocean)),
        ("forest", Choice::Fixed(Preset::Forest)),
        ("rose", Choice::Fixed(Preset::Rose)),
        ("sunset", Choice::Fixed(Preset::Sunset)),
        ("wireframe", Choice::Fixed(Preset::Wireframe)),
        ("custom", Choice::Fixed(Preset::Custom)),
    ];

    impl Preferences {
        fn decode(value: &str) -> Option<Self> {
            if value.len() > 40 {
                return None;
            }
            let mut fields = value.split('|');
            let choice = |key: &str| {
                NAMES
                    .iter()
                    .find(|(name, _)| *name == key)
                    .map(|(_, choice)| *choice)
            };
            let ui = choice(fields.next()?)?;
            let components = choice(fields.next()?)?;
            let dark = match fields.next()? {
                "1" => true,
                "0" => false,
                _ => return None,
            };
            let hex = fields.next()?;
            if !(matches!(hex.len(), 7 | 9)
                && hex.starts_with('#')
                && hex[1..].bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return None;
            }
            let accent = Rgba::parse_hex(hex)?;
            let radius = fields.next()?;
            let r: u8 = radius.parse().ok()?;
            if fields.next().is_some() || r > 20 || alloc::format!("{r}") != radius {
                return None;
            }
            Some(Self {
                ui,
                components,
                custom: Custom {
                    dark,
                    accent,
                    radius: r as f32,
                },
            })
        }

        fn encode(&self) -> String {
            let name = |choice| {
                NAMES
                    .iter()
                    .find(|(_, p)| *p == choice)
                    .expect("stored theme")
                    .0
            };
            let c = &self.custom;
            alloc::format!(
                "{}|{}|{}|{}|{}",
                name(self.ui),
                name(self.components),
                c.dark as u8,
                craft_ui::rx::components::hex_code(c.accent),
                c.radius as u8
            )
        }
    }

    #[cfg(all(target_arch = "wasm32", feature = "gpu"))]
    mod browser {
        use super::*;
        use craft_ui::web::wasm_bindgen::{self, prelude::*};
        const KEY: &str = "craft.gallery.theme.v1";

        // localStorage can throw even on read, e.g. inside a sandbox.
        #[wasm_bindgen]
        extern "C" {
            #[wasm_bindgen(catch, js_namespace = localStorage, js_name = getItem)]
            fn read(key: &str) -> Result<Option<String>, JsValue>;
            #[wasm_bindgen(catch, js_namespace = localStorage, js_name = setItem)]
            fn write(key: &str, value: &str) -> Result<(), JsValue>;
        }

        impl Preferences {
            pub fn load() -> Self {
                read(KEY)
                    .ok()
                    .flatten()
                    .as_deref()
                    .and_then(Self::decode)
                    .unwrap_or_else(|| Self::new(Choice::System))
            }

            pub fn save(&self) {
                let _ = write(KEY, &self.encode());
            }
        }
    }

    #[test]
    fn settings_round_trip_both_scopes_and_custom_colors() {
        for ui in Preset::ALL {
            for &(_, components) in NAMES {
                let mut pref = Preferences::new(Choice::Fixed(ui));
                pref.components = components;
                pref.custom = Custom {
                    dark: false,
                    accent: rgb(0x1188cc),
                    radius: 20.,
                };
                assert_eq!(Preferences::decode(&pref.encode()), Some(pref));
            }
        }
        let stored = "custom|system|0|#11AACC88|0";
        assert_eq!(Preferences::decode(stored).unwrap().encode(), stored);
        for bad in [
            "",
            "light",
            "light|unknown|0|#6688cc|2",
            "light|system|1|#···|2",
            "light|system|1|#+10000|2",
            "light|system|1|#110000|01",
            "ocean|rose|0|#abcdef|21",
            "forest|dark|1|#aaa|5",
            "light|system|0|#110033|1|0",
        ] {
            assert!(Preferences::decode(bad).is_none(), "{bad}");
        }
    }
}
