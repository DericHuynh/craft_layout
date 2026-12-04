//! Phase K's first gates (`STYLING.md` §5): plural categories by language,
//! a German date under English messages, and a negotiated chain of strings
//! that falls back message by message.

use craft_ui::intl::{self, Catalog, Date, DateStyle, Language, ListKind, PluralCategory, Quantity};
use craft_ui::language;
use craft_ui::prelude::*;
use craft_ui::strings::{self, MessagePart, Strings};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { A, B, C }
impl Names<kind::Id> for Ids {}

craft_ui::messages! {
    /// What a task list says.
    pub enum TaskMsg in task_msg_views {
        Title => "Tasks",
        Due(Date) => "Due {0}",
        Open(Quantity) => "{0} open",
        Archive => "Archive",
    }
}

#[test]
fn polish_and_arabic_plurals_by_category() {
    use PluralCategory::*;
    let polish = language!("pl");
    let of = |language: &Language, numbers: &[u32]| numbers.iter().map(|&n| intl::plural(language, n)).collect::<Vec<_>>();
    assert_eq!(of(&polish, &[1, 2, 3, 4, 5, 11, 12, 21, 22, 25, 100, 102]), [One, Few, Few, Few, Many, Many, Many, Many, Few, Many, Many, Few]);
    // A fraction is its own category in Polish, whatever its integer part.
    assert_eq!(intl::plural(&polish, Quantity::decimal(1.5, 1).unwrap()), Other);
    let arabic = language!("ar");
    assert_eq!(of(&arabic, &[0, 1, 2, 3, 10, 11, 99, 100, 101, 102, 103]), [Zero, One, Two, Few, Few, Many, Many, Other, Other, Other, Few]);
    // English: one and other, and the digits shown count ("1.0 files").
    let english = Language::english();
    assert_eq!(of(&english, &[0, 1, 2]), [Other, One, Other]);
    assert_eq!(intl::plural(&english, Quantity::decimal(1.0, 1).unwrap()), Other);
    // Ordinals: 1st, 2nd, 3rd, 4th, 11th, 21st.
    assert_eq!([1u32, 2, 3, 4, 11, 21].map(|n| intl::ordinal(&english, n)), [One, Two, Few, Other, Other, One]);
    // A language with no rules of its own takes the root's.
    assert_eq!(intl::plural(&Language::parse("tlh").unwrap(), 1u32), Other);
}

#[test]
fn languages_are_checked_and_fall_back_by_dropping_subtags() {
    assert_eq!(Language::parse("de_ch").unwrap(), language!("de-CH"));
    assert_eq!(language!("de-CH").tag(), "de-CH");
    assert!(Language::parse("not a tag").is_err());
    let tags = |language: Language| language.chain().iter().map(Language::tag).collect::<Vec<_>>();
    assert_eq!(tags(language!("zh-Hant-TW")), ["zh-Hant-TW", "zh-Hant", "zh"]);
    assert_eq!(tags(language!("de-CH")), ["de-CH", "de"]);
    assert_eq!(tags(language!("pl")), ["pl"]);
}

#[test]
fn numbers_dates_and_lists_follow_the_region() {
    let (english, german, french) = (Language::english(), language!("de"), language!("fr"));
    assert_eq!(intl::number_in(&english, 1234567u32), "1,234,567");
    assert_eq!(intl::number_in(&german, 1234567u32), "1.234.567");
    assert_eq!(intl::number_in(&german, Quantity::decimal(1234.5, 2).unwrap()), "1.234,50");
    assert_eq!(intl::number_in(&english, Quantity::shortest(0.25).unwrap()), "0.25");
    assert_eq!(intl::number_in(&english, -42i32), "-42");
    let day = Date::new(2026, 12, 1).unwrap();
    assert_eq!(intl::date_in(&english, day, DateStyle::Medium), "Dec 1, 2026");
    assert_eq!(intl::date_in(&german, day, DateStyle::Medium), "01.12.2026");
    assert_eq!(intl::date_in(&german, day, DateStyle::Long), "1. Dezember 2026");
    assert_eq!(intl::date_in(&german, day, DateStyle::Full), "Dienstag, 1. Dezember 2026");
    assert_eq!(intl::date_in(&english, day, DateStyle::Short), "12/1/26");
    assert!(Date::new(2026, 2, 30).is_none() && Date::new(2026, 13, 1).is_none());
    assert_eq!(intl::list_in(&english, &["a", "b", "c"], ListKind::And), "a, b, and c");
    assert_eq!(intl::list_in(&german, &["a", "b", "c"], ListKind::And), "a, b und c");
    assert_eq!(intl::list_in(&french, &["a", "b"], ListKind::Or), "a ou b");
    assert_eq!(intl::list_in(&english, &["only"], ListKind::And), "only");
}

#[test]
fn a_german_date_under_english_messages() {
    let day = Date::new(2026, 12, 1).unwrap();
    // No strings are provided: the messages are in English. The region is
    // a part of its own, so the date and the number inside them are German
    // under `with_region`, and English beside it.
    let app = Harness::rx(600.0, 200.0, move |_| column().items_start()
        .child(env::provide(env::Region, language!("de"), move |_| column()
            .child(label(TaskMsg::Due(day)).id(Ids::A))
            .child(label(TaskMsg::Open(Quantity::from(12500u32))).id(Ids::B))
            .into()))
        .into());
    assert_eq!(app.text(Ids::A), "Due 01.12.2026");
    assert_eq!(app.text(Ids::B), "12.500 open");
    let app = Harness::rx(600.0, 200.0, move |_| column().items_start()
        .child(label(TaskMsg::Due(day)).id(Ids::A))
        .child(label(TaskMsg::Open(Quantity::from(12500u32))).id(Ids::B))
        .into());
    assert_eq!(app.text(Ids::A), "Due Dec 1, 2026");
    assert_eq!(app.text(Ids::B), "12,500 open");
    // A message's key is the same in every region.
    use craft_ui::name::Message;
    assert_eq!(TaskMsg::Due(day).encode(), "TaskMsg::Due(2026-12-01)");
    assert_eq!(TaskMsg::decode("TaskMsg::Due(2026-12-01)"), Some(TaskMsg::Due(day)));
}

/// German for some task messages: what a translation in progress has.
struct German;

impl Strings<TaskMsg> for German {
    fn text(&self, message: &TaskMsg) -> String {
        match message.as_exhaustive() {
            task_msg_views::Ref::Title => "Aufgaben".into(),
            task_msg_views::Ref::Due(day) => format!("Fällig am {}", intl::date(*day, DateStyle::Long)),
            _ => unreachable!("has() says which"),
        }
    }

    fn has(&self, message: &TaskMsg) -> bool {
        matches!(message.as_exhaustive(), task_msg_views::Ref::Title | task_msg_views::Ref::Due(_))
    }
}

/// Swiss German: only what differs from German.
struct SwissGerman;

impl Strings<TaskMsg> for SwissGerman {
    fn text(&self, _: &TaskMsg) -> String {
        "Pendenzen".into()
    }

    fn has(&self, message: &TaskMsg) -> bool {
        matches!(message.as_exhaustive(), task_msg_views::Ref::Title)
    }
}

#[test]
fn a_negotiated_chain_falls_back_message_by_message() {
    let catalog = || Catalog::<TaskMsg>::new().with(language!("de"), German).with(language!("de-CH"), SwissGerman);
    // Swiss German is asked for, then French (which the catalog lacks).
    let chain = catalog().negotiate(&[language!("de-CH"), language!("fr")]);
    assert_eq!(chain.languages().map(Language::tag).collect::<Vec<_>>(), ["de-CH", "de"]);
    let day = Date::new(2026, 12, 1).unwrap();
    let app = Harness::rx(600.0, 200.0, move |_| {
        let strings = catalog().negotiate(&[language!("de-CH"), language!("fr")]);
        env::refine(env::Messages::<TaskMsg>::KEY, strings, move |_| env::provide(env::Region, language!("de-CH"), move |_| column().items_start()
            .child(label(TaskMsg::Title).id(Ids::A))
            .child(label(TaskMsg::Due(day)).id(Ids::B))
            .child(label(TaskMsg::Archive).id(Ids::C))
            .into()))
    });
    // The title from Swiss German, the due date from German (written for
    // the Swiss region), and the message neither has from English.
    assert_eq!(app.text(Ids::A), "Pendenzen");
    assert_eq!(app.text(Ids::B), "Fällig am 1. Dezember 2026");
    assert_eq!(app.text(Ids::C), "Archive");
    // German alone, for someone in Austria; nothing for someone who asks
    // for Polish only: English.
    let chain = catalog().negotiate(&[language!("de-AT")]);
    assert_eq!(chain.languages().map(Language::tag).collect::<Vec<_>>(), ["de"]);
    assert_eq!(chain.text(&TaskMsg::Title), "Aufgaben");
    let chain = catalog().negotiate(&[language!("pl")]);
    assert_eq!(chain.languages().count(), 0);
    assert_eq!(chain.text(&TaskMsg::Title), "Tasks");
}

craft_ui::messages! {
    /// A toolbar's words: some with a tooltip and an access key beside the value.
    pub enum ToolMsg in tool_msg_views {
        Save(String) => "Save {0}" { Tooltip: "Save {0} to disk", AccessKey: "S" },
        Close => "Close",
    }
}

/// German for the toolbar: every text of each message it has.
struct GermanTools;

impl Strings<ToolMsg> for GermanTools {
    fn text(&self, message: &ToolMsg) -> String {
        match message.as_exhaustive() {
            tool_msg_views::Ref::Save(name) => format!("{name} speichern"),
            tool_msg_views::Ref::Close => "Schließen".into(),
        }
    }

    fn part(&self, message: &ToolMsg, part: MessagePart) -> Option<String> {
        match (message.as_exhaustive(), part) {
            (tool_msg_views::Ref::Save(name), MessagePart::Tooltip) => Some(format!("{name} auf die Festplatte schreiben")),
            // The access key is left to English.
            _ => None,
        }
    }
}

#[test]
fn a_message_carries_its_other_texts() {
    use craft_ui::name::Message;
    let save = ToolMsg::Save("notes.txt".into());
    // English, from the declaration.
    assert_eq!(strings::part(&save, MessagePart::Tooltip).as_deref(), Some("Save notes.txt to disk"));
    assert_eq!(strings::part(&save, MessagePart::AccessKey).as_deref(), Some("S"));
    assert_eq!(strings::part(&save, MessagePart::Placeholder), None);
    assert_eq!(strings::part(&ToolMsg::Close, MessagePart::Tooltip), None);
    assert_eq!(save.english(), "Save notes.txt");
    // Translated together: the tooltip from German, the access key (which
    // German leaves out) from English.
    let app = Harness::rx(600.0, 200.0, move |_| env::refine(env::Messages::<ToolMsg>::KEY, GermanTools, move |_| {
        let save = ToolMsg::Save("notes.txt".into());
        column().items_start()
            .child(label(save.clone()).id(Ids::A))
            .child(label(Text::part(save.clone(), MessagePart::Tooltip).expect("a tooltip")).id(Ids::B))
            .child(label(Text::part(save, MessagePart::AccessKey).expect("an access key")).id(Ids::C))
            .into()
    }));
    assert_eq!(app.text(Ids::A), "notes.txt speichern");
    assert_eq!(app.text(Ids::B), "notes.txt auf die Festplatte schreiben");
    assert_eq!(app.text(Ids::C), "S");
    // A negotiated chain answers each text from the first language that has it.
    let chain = Catalog::<ToolMsg>::new().with(language!("de"), GermanTools).negotiate(&[language!("de-AT")]);
    assert_eq!(chain.part(&ToolMsg::Save("a".into()), MessagePart::Tooltip).map(|text| strings::strip_isolates(&text).0).as_deref(), Some("a auf die Festplatte schreiben"));
    assert_eq!(chain.part(&ToolMsg::Save("a".into()), MessagePart::AccessKey).as_deref(), Some("S"));
    // In the identity locale a text shows its message's key and its name.
    env::set(env::Locale, strings::Locale::Identity);
    let key = strings::part(&ToolMsg::Save("a".into()), MessagePart::Tooltip);
    env::set(env::Locale, strings::Locale::Translated);
    assert_eq!(key.as_deref(), Some(r#"⟦ToolMsg::Save("a").tooltip⟧"#));
}

#[test]
fn a_button_takes_all_a_message_says() {
    use craft_ui::rx::components::Button;
    let mut app = Harness::rx(600.0, 200.0, move |_| env::refine(env::Messages::<ToolMsg>::KEY, GermanTools, move |_| column().items_start()
        .child(Button::new(ToolMsg::Save("notes.txt".into())).id(Ids::A))
        .child(Button::new(ToolMsg::Close).id(Ids::B))
        .into()));
    // The label is the message's value.
    assert!(app.texts().iter().any(|text| text == "notes.txt speichern"), "{:?}", app.texts());
    let tooltip = "notes.txt auf die Festplatte schreiben";
    assert!(!app.texts().iter().any(|text| text == tooltip));
    // Its tooltip is the message's, shown on hover; a message without one gives none.
    app.hover(Ids::A).advance(2000.0);
    assert!(app.texts().iter().any(|text| text == tooltip), "{:?}", app.texts());
    app.hover(Ids::B).advance(2000.0);
    assert_eq!(app.texts().iter().filter(|text| !["notes.txt speichern", "Schließen"].contains(&text.as_str())).count(), 0, "{:?}", app.texts());
}
