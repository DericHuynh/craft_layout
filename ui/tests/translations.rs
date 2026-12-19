//! Translations written in Rust (`ui/docs/design/REDESIGN.md` 3.10, fix 2): the module
//! below is what `craft_ui_strings::to_translations` writes for a resource
//! file, compiled as it is.

use craft_ui::prelude::*;
use craft_ui::strings::{Strings, strip_isolates};

#[messages]
pub enum TaskMsg {
    #[text("Tasks")] Title,
    #[text("Due on {0}")] Due(String),
    #[text("{who} has {count} tasks since {since}")] Assigned { who: String, count: u32, since: String },
    #[text("{0} tasks left")] Open(u32),
    #[text("Save", Tooltip = "Save the document")] Save,
}

// Imported from a resource file by craft_ui_strings::to_translations.
craft_ui::translations! { pub German for TaskMsg as "de" {
    TaskMsg::Title => "Aufgaben",
    TaskMsg::Due(a0) => "Fällig am {a0}",
    TaskMsg::Assigned { who: who, count: count, since: _since } => "{who} hat {count}",
    TaskMsg::Open(a0) => plural!(a0, one: "Noch eine Aufgabe übrig", other: "Noch {a0} Aufgaben übrig"),
    TaskMsg::Save => "Speichern" { Tooltip: "Das {{Dokument}} speichern" },
}}

fn german(message: &TaskMsg) -> String { strip_isolates(&German.text(message)).0 }

#[test]
fn an_imported_translation_compiles_and_reads_its_bindings() {
    assert_eq!(german(&TaskMsg::Title), "Aufgaben");
    assert_eq!(german(&TaskMsg::Due("3. Mai".into())), "Fällig am 3. Mai");
    assert_eq!(german(&TaskMsg::Assigned { who: "Ana".into(), count: 2, since: "Mai".into() }), "Ana hat 2");
    assert_eq!(german(&TaskMsg::Open(1)), "Noch eine Aufgabe übrig");
    assert_eq!(german(&TaskMsg::Open(5)), "Noch 5 Aufgaben übrig");
    assert_eq!(German.part(&TaskMsg::Save, craft_ui::strings::MessagePart::Tooltip).as_deref(), Some("Das {Dokument} speichern"));
    assert_eq!(German.part(&TaskMsg::Title, craft_ui::strings::MessagePart::Tooltip), None);
}

#[test]
fn an_app_shows_its_messages_in_the_translation() {
    let app = Harness::rx(300.0, 100.0, |_| env::refine(env::Messages::<TaskMsg>::KEY, German, |_| column()
        .child(label(TaskMsg::Open(3)))
        .child(craft_ui::rx::components::Button::new(TaskMsg::Save))
        ));
    assert_eq!(app.texts(), ["Noch 3 Aufgaben übrig", "Speichern"]);
}

/// Who a message is about.
#[messages]
pub enum Pronoun {
    #[text("she")] She,
    #[text("he")] He,
    #[text("they")] They,
}

/// A product's messages, naming the product and a person.
#[messages]
pub enum ShopMsg {
    #[text("Welcome to Nimbus")] Welcome,
    #[text("{who} invited you to their team")] Invited { who: String, pronoun: Pronoun },
    #[text("Your plan: {name}")] Plan { name: String },
}

craft_ui::translations! { pub GermanShop for ShopMsg as "de" {
    terms { Brand: "Nimbus", Team: "Arbeitsbereich" }
    ShopMsg::Welcome => "Willkommen bei {-Brand}",
    ShopMsg::Invited { who: w, pronoun: p } => select!(p, She: "{w} hat dich in ihren {-Team} eingeladen", He: "{w} hat dich in seinen {-Team} eingeladen", other: "{w} hat dich in den {-Team} eingeladen"),
    ShopMsg::Plan { name: n } => select!(n, Pro: "{-Brand} Pro", other: "{-Brand}: {n}"),
}}

#[test]
fn terms_are_shared_words_of_the_translations() {
    use craft_ui::strings::{Strings, strip_isolates};
    assert_eq!(strip_isolates(&GermanShop.text(&ShopMsg::Welcome)).0, "Willkommen bei Nimbus");
}

#[test]
fn select_chooses_by_a_message_argument_s_case_or_a_string_s_value() {
    use craft_ui::strings::{Strings, strip_isolates};
    let invited = |pronoun| strip_isolates(&GermanShop.text(&ShopMsg::Invited { who: "Ada".into(), pronoun })).0;
    assert_eq!(invited(Pronoun::She), "Ada hat dich in ihren Arbeitsbereich eingeladen");
    assert_eq!(invited(Pronoun::He), "Ada hat dich in seinen Arbeitsbereich eingeladen");
    assert_eq!(invited(Pronoun::They), "Ada hat dich in den Arbeitsbereich eingeladen", "no case of its own: other");
    let plan = |name: &str| strip_isolates(&GermanShop.text(&ShopMsg::Plan { name: name.into() })).0;
    assert_eq!(plan("Pro"), "Nimbus Pro");
    assert_eq!(plan("Basic"), "Nimbus: Basic");
}

/// A subtree given a translation is in its language: a message type shown
/// there with no strings in that language is recorded (once), and one
/// translated too is not.
#[test]
fn a_message_type_left_untranslated_in_a_subtree_is_noticed() {
    use craft_ui::strings::{clear_untranslated, untranslated};
    clear_untranslated();
    #[view]
    fn shown(_: &mut Ui) { column().child(label(TaskMsg::Title)).child(label(ShopMsg::Welcome)).child(label(ShopMsg::Welcome)) }
    let _english = Harness::rx(300.0, 100.0, shown);
    assert!(untranslated().is_empty(), "English everywhere: nothing to translate");
    let _half = Harness::rx(300.0, 100.0, move |_| env::refine(env::Messages::<TaskMsg>::KEY, German, shown));
    let missing = untranslated();
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert!(missing[0].is::<ShopMsg>() && missing[0].language == "de");
    clear_untranslated();
    let _whole = Harness::rx(300.0, 100.0, move |_| env::refine(env::Messages::<TaskMsg>::KEY, German, move |_| env::refine(env::Messages::<ShopMsg>::KEY, GermanShop, shown)));
    assert!(untranslated().is_empty(), "{:?}", untranslated());
}

craft_ui::language_pack! { pub GermanPack = German, GermanShop }

/// A language pack refines every message type it has at once.
#[test]
fn a_language_pack_translates_each_of_its_types() {
    use craft_ui::strings::{clear_untranslated, untranslated};
    clear_untranslated();
    let app = Harness::rx(300.0, 100.0, |_| env::refine(env::Translation, GermanPack, |_| column()
        .child(label(TaskMsg::Title))
        .child(label(ShopMsg::Welcome))
        ));
    assert_eq!(app.texts(), ["Aufgaben", "Willkommen bei Nimbus"]);
    assert!(untranslated().iter().all(|u| !u.is::<TaskMsg>() && !u.is::<ShopMsg>()));
}

/// Another crate's enum (a backend's) shown through a message enum: the
/// mapping is a match, so a new value there does not compile here.
mod backend { #[derive(Clone, Copy, PartialEq, Debug)] pub enum Priority { Low, High } }
#[messages] pub enum PriorityMsg { #[text("Low")] Low, #[text("High")] High }
craft_ui::messages_for! { backend::Priority => PriorityMsg { Low, High } }

#[test]
fn another_crates_enum_is_shown_through_a_message() {
    let app = Harness::rx(300.0, 100.0, |_| label(PriorityMsg::from(backend::Priority::High)).into());
    assert_eq!(app.texts(), ["High"]);
}

#[messages] pub enum Side { #[text("start")] Start, #[text("end")] End }
craft_ui::translations! { pub Arabic for Side as "ar" { Side::Start => "بداية", Side::End => "نهاية" } }

#[test]
fn browser_language_changes_flip_only_the_inherited_layout() {
    use craft_ui::{language, web::WebApp};
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    enum Id { Start, End, FixedStart, FixedEnd }
    impl Names<kind::Id> for Id {}

    let mut app = WebApp::rx(300.0, 200.0, |_| {
        env::set_system_language(language!("he-IL"));
        column()
            .child(row().w(px(300.0)).child(label(Side::Start).id(Id::Start)).child(label(Side::End).id(Id::End)))
            .child(env::refine(env::Messages::<TaskMsg>::KEY, German, |_| row().w(px(300.0))
                .child(label(TaskMsg::Title).id(Id::FixedStart)).child(label(TaskMsg::Save).id(Id::FixedEnd))))
            .into()
    });
    for (locale, rtl) in [("he-IL", true), ("en-US", false), ("he-IL", true), ("ja-JP", false), ("pt-PT", false)] {
        let h = app.harness();
        env::set_system_language(craft_ui::intl::Language::parse(locale).unwrap());
        assert_eq!(env::window(env::Region).tag(), locale);
        assert_eq!(h.bounds(Id::Start).x > h.bounds(Id::End).x, rtl);
        assert!(h.bounds(Id::FixedStart).x < h.bounds(Id::FixedEnd).x);
        assert_eq!(h.text(Id::FixedStart), "Aufgaben");
    }
}

/// A translation written right to left lays its subtree out that way.
#[test]
fn a_right_to_left_translation_lays_its_subtree_out_right_to_left() {
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Ids { A, B }
    impl Names<kind::Id> for Ids {}
    #[view]
    fn page(_: &mut Ui) { row().w(px(300.0)).child(label(Side::Start).id(Ids::A)).child(label(Side::End).id(Ids::B)) }
    let ltr = Harness::rx(300.0, 100.0, page);
    assert!(ltr.bounds(Ids::A).x < ltr.bounds(Ids::B).x);
    let rtl = Harness::rx(300.0, 100.0, move |_| env::refine(env::Messages::<Side>::KEY, Arabic, page));
    assert!(rtl.bounds(Ids::A).x > rtl.bounds(Ids::B).x, "the first child at the right: {:?} {:?}", rtl.bounds(Ids::A), rtl.bounds(Ids::B));
}
