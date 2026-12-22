//! Every file in locales/ is available to the application and its tests.
use crate::{GalleryMessage, ShellMsg};
use craft_ui::{intl, rx::Text, strings::Locales};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Language {
    English,
    Spanish,
    Arabic,
    Other(&'static str),
}

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

impl craft_ui::rx::ItemText for Language {
    fn item_text(&self) -> Text { self.label() }
}

impl Language {
    const fn registered(tag: &'static str) -> Self {
        match tag.as_bytes() {
            b"es" => Self::Spanish,
            b"ar" => Self::Arabic,
            _ => Self::Other(tag),
        }
    }

    pub fn for_tag(tag: &str) -> Self {
        if let Ok(language) = intl::Language::parse(tag) {
            for candidate in language.chain() {
                let tag = candidate.tag();
                if let Some(&found) = Self::ALL.iter().find(|lang| lang.tag() == tag) {
                    return found;
                }
            }
        }
        Self::English
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Spanish => "es",
            Self::Arabic => "ar",
            Self::Other(tag) => tag,
        }
    }

    pub(crate) fn label(self) -> Text {
        match self {
            Self::English => ShellMsg::English.into(),
            Self::Spanish => ShellMsg::Spanish.into(),
            Self::Arabic => ShellMsg::Arabic.into(),
            Self::Other(tag) => {
                let label = FILES.iter().find(|(language, _)| *language == self)
                    .and_then(|(_, file)| file.lines().next()?.strip_prefix("# language "))
                    .map(str::trim).filter(|name| !name.is_empty());
                Text::data(label.unwrap_or(tag))
            }
        }
    }

    pub(crate) fn region(self, host: intl::Language) -> intl::Language {
        if Self::for_tag(&host.tag()) == self
            && host.tag().split('-').next() == self.tag().split('-').next()
        {
            host
        } else {
            intl::Language::parse(self.tag()).expect("registered language")
        }
    }
}

pub(crate) fn locales() -> Locales<GalleryMessage> {
    FILES
        .iter()
        .fold(Locales::new("en"), |all, (language, file)| {
            all.include(language.tag(), file)
        })
}

#[test]
fn catalogs_cover_every_message() {
    for (language, source) in FILES {
        let tag = language.tag();
        let errors = GalleryMessage::check_catalog(tag, source);
        assert!(
            errors.is_empty(),
            "locales/{tag}.txt\n{}",
            errors.join("\n")
        );
    }
}
