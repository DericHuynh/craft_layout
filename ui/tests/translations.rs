//! Translations written in Rust (`REDESIGN.md` 3.10, fix 2): the module
//! below is what `craft_ui_strings::to_translations` writes for a resource
//! file, compiled as it is.

use craft_ui::prelude::*;
use craft_ui::strings::{Strings, strip_isolates};

craft_ui::messages! {
    pub enum TaskMsg in task_msg_views {
        Title => "Tasks",
        Due(String) => "Due on {0}",
        Assigned { who: String, count: u32, since: String } => "{who} has {count} tasks since {since}",
        Open(u32) => "{0} tasks left",
        Save => "Save" { Tooltip: "Save the document" },
    }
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
        .into()));
    assert_eq!(app.texts(), ["Noch 3 Aufgaben übrig", "Speichern"]);
}
